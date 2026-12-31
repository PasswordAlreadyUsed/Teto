//! The local end of a browser sign-in, shared by the services that have one: they send the
//! browser back to `http://localhost:42429/callback` with the authorization code. [`Provider`]
//! trades it for tokens the way most of them do.
//!
//! Every function here blocks: run them on a background thread.

use std::collections::hash_map::RandomState;
use std::fmt;
use std::hash::BuildHasher;
use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use serde::Deserialize;
use sha2::{Digest as _, Sha256};

use crate::domain::upload::Problem;
use crate::services::limit::Limiter;
use crate::services::mal::url_encode;
use crate::services::tls;
use crate::services::upload::{Failure, call};

/// Where the registered redirect URI lands.
pub const CALLBACK_ADDRESS: &str = "127.0.0.1:42429";
/// How long the browser has to come back.
pub const CALLBACK_WAIT: Duration = Duration::from_secs(600);
/// How long a just-cancelled sign-in is given to release the port.
const BIND_WAIT: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(100);

/// Why no code came back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallbackError {
    /// The caller raised its cancel flag.
    Cancelled,
    TimedOut,
    /// The service redirected with an `error` instead of a code.
    Denied(String),
    /// The port could not be opened or read.
    Unavailable(String),
}

impl fmt::Display for CallbackError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cancelled => f.write_str("sign-in cancelled"),
            Self::TimedOut => f.write_str("the browser took too long"),
            Self::Denied(reason) => write!(f, "authorization refused ({reason})"),
            Self::Unavailable(message) => write!(f, "no way back from the browser: {message}"),
        }
    }
}

impl std::error::Error for CallbackError {}

/// A random string from the PKCE alphabet, for the `state` parameter and
/// MyAnimeList's plain code verifier. Seeded from the system through
/// [`RandomState`].
pub fn random_token(length: usize) -> String {
    const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-._~";
    let keys = RandomState::new();
    (0..length)
        .map(|at| CHARSET[(keys.hash_one(at) % CHARSET.len() as u64) as usize] as char)
        .collect()
}

/// Opens the callback port, waiting briefly for a cancelled sign-in to
/// release it.
pub fn bind(address: &str, cancel: &AtomicBool) -> Result<TcpListener, CallbackError> {
    let deadline = Instant::now() + BIND_WAIT;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CallbackError::Cancelled);
        }
        match TcpListener::bind(address) {
            Ok(listener) => return Ok(listener),
            Err(error) if Instant::now() >= deadline => {
                return Err(CallbackError::Unavailable(format!(
                    "port unavailable ({error})"
                )));
            }
            Err(_) => std::thread::sleep(POLL),
        }
    }
}

/// Serves the callback until the browser brings the code back. Requests
/// without one (favicon) and tabs left over from another attempt (a
/// different `state`) are answered and ignored.
pub fn wait_for_code(
    listener: &TcpListener,
    state: &str,
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<String, CallbackError> {
    wait_for(listener, "code", state, cancel, timeout)
}

/// The same for a service that brings what it signs in with under another `name`.
pub fn wait_for(
    listener: &TcpListener,
    name: &str,
    state: &str,
    cancel: &AtomicBool,
    timeout: Duration,
) -> Result<String, CallbackError> {
    let unreadable = |error: std::io::Error| CallbackError::Unavailable(error.to_string());
    listener.set_nonblocking(true).map_err(unreadable)?;
    let deadline = Instant::now() + timeout;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(CallbackError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(CallbackError::TimedOut);
        }
        let mut stream = match listener.accept() {
            Ok((stream, _)) => stream,
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                std::thread::sleep(POLL);
                continue;
            }
            Err(error) => return Err(unreadable(error)),
        };
        let Some(query) = read_query(&mut stream) else {
            continue;
        };
        let returned = parameter(&query, "state").unwrap_or_default();
        if !returned.is_empty() && returned != state {
            respond(
                &mut stream,
                "200 OK",
                "This tab is from an earlier attempt.",
            );
            continue;
        }
        if let Some(reason) = parameter(&query, "error") {
            respond(
                &mut stream,
                "200 OK",
                "Sign-in refused. You can close this tab.",
            );
            return Err(CallbackError::Denied(reason));
        }
        match parameter(&query, name).filter(|code| !code.is_empty()) {
            Some(code) => {
                respond(
                    &mut stream,
                    "200 OK",
                    "Signed in. You can close this tab and go back to Teto.",
                );
                return Ok(code);
            }
            None => respond(&mut stream, "404 Not Found", ""),
        }
    }
}

/// What a service answered to a code or to a refresh token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    pub access: String,
    pub refresh: Option<String>,
}

/// A service that signs in the standard way: an authorization code, proved by the SHA-256 of a
/// secret only this program knows (PKCE), then tokens that are renewed.
pub struct Provider {
    /// The address both pages are under, without a slash at the end.
    pub base: &'static str,
    pub scope: &'static str,
    /// What the application registered on the service sends the browser back to.
    pub redirect: &'static str,
    pub user_agent: &'static str,
}

/// Signing in is rare: this only keeps two tries apart.
static LIMITER: Limiter = Limiter::new(Duration::from_secs(1), None);

impl Provider {
    pub fn authorize_url(&self, client_id: &str, verifier: &str, state: &str) -> String {
        let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
        format!(
            "{}/oauth/authorize?response_type=code&client_id={}&redirect_uri={}&scope={}&state={}&code_challenge={challenge}&code_challenge_method=S256",
            self.base,
            url_encode(client_id),
            url_encode(self.redirect),
            url_encode(self.scope),
            url_encode(state),
        )
    }

    /// Trades the code the browser brought back for tokens. Blocking.
    pub fn exchange(
        &self,
        client: (&str, Option<&str>),
        code: &str,
        verifier: &str,
    ) -> Result<Tokens, Failure> {
        self.tokens(
            self.base,
            client,
            &[
                ("grant_type", "authorization_code"),
                ("code", code),
                ("redirect_uri", self.redirect),
                ("code_verifier", verifier),
            ],
        )
    }

    /// Trades a refresh token for new tokens. Blocking.
    pub fn renew(&self, client: (&str, Option<&str>), refresh: &str) -> Result<Tokens, Failure> {
        self.tokens(
            self.base,
            client,
            &[("grant_type", "refresh_token"), ("refresh_token", refresh)],
        )
    }

    fn tokens(
        &self,
        base: &str,
        (client_id, secret): (&str, Option<&str>),
        fields: &[(&str, &str)],
    ) -> Result<Tokens, Failure> {
        let secret = secret.filter(|secret| !secret.is_empty());
        let client = [("client_id", Some(client_id)), ("client_secret", secret)];
        let form = fields
            .iter()
            .map(|(name, value)| (*name, *value))
            .chain(
                client
                    .into_iter()
                    .filter_map(|(name, value)| Some((name, value?))),
            )
            .map(|(name, value)| format!("{name}={}", url_encode(value)))
            .collect::<Vec<_>>()
            .join("&");
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .max_redirects(0)
            .tls_config(tls::system_roots())
            .build()
            .into();
        let reply = call(&LIMITER, 1, || {
            agent
                .post(format!("{base}/oauth/token"))
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("Accept", "application/json")
                .header("User-Agent", self.user_agent)
                .send(form.as_str())
        })?;
        match reply.status {
            200..=299 => {}
            // A code or a token that is no longer good is answered this way too.
            400 | 401 => return Err(Problem::SignIn.into()),
            status => {
                return Err(reply
                    .failure(status)
                    .unwrap_or_else(|| Problem::Garbled.into()));
            }
        }
        #[derive(Deserialize)]
        struct Raw {
            access_token: String,
            refresh_token: Option<String>,
        }
        let raw: Raw = serde_json::from_slice(&reply.body).map_err(|_| Problem::Garbled)?;
        if raw.access_token.is_empty() {
            return Err(Problem::Garbled.into());
        }
        Ok(Tokens {
            access: raw.access_token,
            refresh: raw.refresh_token.filter(|token| !token.is_empty()),
        })
    }
}

/// The query string of the request's first line.
fn read_query(stream: &mut TcpStream) -> Option<String> {
    // On Windows an accepted socket inherits the listener's non-blocking mode.
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut request = Vec::new();
    let mut buffer = [0u8; 1024];
    while !request.windows(2).any(|pair| pair == b"\r\n") && request.len() < 16 * 1024 {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => request.extend_from_slice(&buffer[..read]),
        }
    }
    let text = String::from_utf8_lossy(&request);
    let target = text.lines().next()?.split_whitespace().nth(1)?;
    Some(
        target
            .split_once('?')
            .map_or_else(String::new, |(_, query)| query.to_owned()),
    )
}

fn parameter(query: &str, name: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| percent_decode(value))
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let escaped = match bytes[at] {
            b'%' => bytes
                .get(at + 1..at + 3)
                .and_then(|hex| std::str::from_utf8(hex).ok())
                .and_then(|hex| u8::from_str_radix(hex, 16).ok()),
            _ => None,
        };
        match escaped {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn respond(stream: &mut TcpStream, status: &str, message: &str) {
    let body = format!("<html><body style=\"font-family:sans-serif\">{message}</body></html>");
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Sends each request line in turn to a fresh callback and returns what it settled on.
    fn callback(targets: &[&str]) -> Result<String, CallbackError> {
        let listener = TcpListener::bind("127.0.0.1:0").expect("local listener");
        let address = listener.local_addr().expect("local address");
        let targets: Vec<String> = targets.iter().map(|target| (*target).to_owned()).collect();
        let browser = std::thread::spawn(move || {
            for target in targets {
                let mut stream = TcpStream::connect(address).expect("connects");
                // sent late and in two parts, as a slow browser would
                std::thread::sleep(Duration::from_millis(150));
                stream.write_all(b"GET ").expect("writes");
                stream
                    .write_all(format!("{target} HTTP/1.1\r\n\r\n").as_bytes())
                    .expect("writes");
                let _ = stream.read_to_end(&mut Vec::new());
            }
        });
        let found = wait_for_code(
            &listener,
            "mine",
            &AtomicBool::new(false),
            Duration::from_secs(5),
        );
        browser.join().expect("browser thread");
        found
    }

    #[test]
    fn returns_the_code_past_noise_and_stale_tabs() {
        let code = callback(&[
            "/favicon.ico",
            "/callback?code=old&state=other",
            "/callback?code=a%2Fb&state=mine",
        ]);
        assert_eq!(code.as_deref(), Ok("a/b"));
    }

    #[test]
    fn a_refusal_ends_the_wait() {
        let refused = callback(&["/callback?error=access_denied&state=mine"]);
        assert_eq!(refused, Err(CallbackError::Denied("access_denied".into())));
    }

    #[test]
    fn a_raised_flag_cancels() {
        let listener = TcpListener::bind("127.0.0.1:0").expect("local listener");
        let found = wait_for_code(&listener, "mine", &AtomicBool::new(true), CALLBACK_WAIT);
        assert_eq!(found, Err(CallbackError::Cancelled));
    }

    #[test]
    fn tokens_are_long_enough_and_differ() {
        let first = random_token(64);
        assert_eq!(first.len(), 64);
        assert_ne!(first, random_token(64));
    }
}
