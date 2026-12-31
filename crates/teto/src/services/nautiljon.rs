//! Nautiljon client (web session, no official API).
//!
//! Nautiljon exposes no public API: login goes through the form at `membre/login.php`, and the
//! session lives in cookies, exactly as in the old Teto (C++), whose login flow was ported here.
//! The difference, the one that makes the login truly persistent rather than semi-persistent (~24
//! h, lifetime of the session cookie in the old Teto), is:
//!
//! - the username **and the password** are stored in the platform's vault (keys
//!   [`USERNAME_SECRET`] / [`PASSWORD_SECRET`]), never in clear text, never logged;
//! - the cookie jar is itself serialized to the vault ([`COOKIES_SECRET`]): at startup,
//!   [`restore_or_login`] first replays the saved cookies;
//! - if the cookie has expired, an **automatic re-login** with the credentials from the vault gets
//!   a new one, without any action from the user. The session therefore no longer breaks after 24
//!   h: it can only fail if the account or the password has changed.
//!
//! Login flow (reverse-engineered from the old Teto): anonymous warm-up on the home page (the site
//! refuses bots when cold), reading the form (hidden field `login_k`), POST
//! `application/x-www-form-urlencoded` with `lcookie=1`, manual following of redirects while
//! reapplying the jar, then a check on the home page: an anonymous page always contains the link
//! `id="btn_insc"`, a logged-in page does not.
//!
//! Blocking functions: call them from GPUI's background executor.

pub mod list;

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::domain::page;
use crate::domain::work::Work;
use crate::services::limit::Limiter;
use crate::services::tls;

/// Key of the secret vault that holds the Nautiljon username.
pub const USERNAME_SECRET: &str = "nautiljon.username";
/// Key of the secret vault that holds the Nautiljon password.
pub const PASSWORD_SECRET: &str = "nautiljon.password";
/// Key of the vault that holds the serialized cookie jar (one `name=value` line per cookie, as in
/// the old Teto).
pub const COOKIES_SECRET: &str = "nautiljon.cookies";

/// Base URL of the site.
const BASE_URL: &str = "https://www.nautiljon.com";
/// Login page (form + POST).
const LOGIN_URL: &str = "https://www.nautiljon.com/membre/login.php";
/// Home page: used for the warm-up and for the session check.
const HOME_URL: &str = "https://www.nautiljon.com/";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) \
AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0 Safari/537.36";
/// Marker of an anonymous page: the "Connexion / Inscription" button.
const ANON_MARKER: &str = "id=\"btn_insc\"";
/// Maximum size accepted for HTML pages.
const MAX_BYTES: u64 = 4 * 1024 * 1024;

/// The site announces no limit, and answers 429 to whoever goes too fast. Posters and the list
/// share this one; the list spaces itself out much more on its own.
static LIMITER: Limiter = Limiter::new(Duration::from_secs(1), Some(20));
/// The site has just refused a request (403, 429, Cloudflare challenge): nothing more is asked of
/// it, posters included, until [`resume`] or the next launch.
static REFUSED: AtomicBool = AtomicBool::new(false);

/// Allows requests to the site again, since the user asked for it.
pub fn resume() {
    REFUSED.store(false, Ordering::Relaxed);
}

/// Errors of the Nautiljon client. No message contains a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NautiljonError {
    /// The site refused the credentials (the site's own message, or a generic one).
    Invalid(String),
    /// The site blocked the request or changed its structure.
    Unavailable(String),
    /// No answer: no network, or a timeout.
    Unreachable { timed_out: bool },
}

impl fmt::Display for NautiljonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(message) => write!(f, "{message}"),
            Self::Unavailable(message) => write!(f, "cannot reach Nautiljon: {message}"),
            Self::Unreachable { timed_out: true } => f.write_str("Nautiljon does not answer"),
            Self::Unreachable { timed_out: false } => f.write_str("cannot connect to Nautiljon"),
        }
    }
}

impl std::error::Error for NautiljonError {}

fn agent() -> ureq::Agent {
    // Rustls + WebPKI roots (same reason as with AniList), and no automatic redirects: the login
    // POST is followed by hand, so the cookie jar is reapplied at each hop.
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .max_redirects(0)
        .http_status_as_error(false)
        .tls_config(tls::config())
        .build()
        .into()
}

/// An HTTP response from the site (status, `Location` header, decoded body).
struct Page {
    status: u16,
    location: Option<String>,
    /// The body is a message for the user, most often a refusal (`X-Ajax-Message`).
    message: bool,
    /// Cloudflare put a challenge in place of the page (`cf-mitigated`).
    mitigated: bool,
    body: String,
}

/// Minimal cookie jar: `(nom, valeur)` pairs, in order of arrival.
type Jar = Vec<(String, String)>;

fn jar_set(jar: &mut Jar, name: &str, value: &str) {
    if value.is_empty() {
        jar.retain(|(existing, _)| existing != name);
    } else if let Some((_, slot)) = jar.iter_mut().find(|(existing, _)| existing == name) {
        *slot = value.to_owned();
    } else {
        jar.push((name.to_owned(), value.to_owned()));
    }
}

fn jar_header(jar: &Jar) -> Option<String> {
    if jar.is_empty() {
        None
    } else {
        Some(
            jar.iter()
                .map(|(name, value)| format!("{name}={value}"))
                .collect::<Vec<_>>()
                .join("; "),
        )
    }
}

/// Serializes the jar (one `name=value` line per cookie), in the format of the old Teto, read back
/// by [`jar_parse`].
fn jar_serialize(jar: &Jar) -> String {
    let mut out = String::new();
    for (name, value) in jar {
        out.push_str(name);
        out.push('=');
        out.push_str(value);
        out.push('\n');
    }
    out
}

fn jar_parse(serialized: &str) -> Jar {
    let mut jar = Vec::new();
    for line in serialized.lines() {
        let line = line.trim();
        if let Some((name, value)) = line.split_once('=') {
            let name = name.trim();
            if !name.is_empty() {
                jar_set(&mut jar, name, value.trim());
            }
        }
    }
    jar
}

/// Reads a `Set-Cookie` header: `(nom, valeur, suppression)`. The attributes (path, domain…) are
/// ignored: the site is single-host,
//  except for an explicit expiry, which clears the cookie.
fn parse_set_cookie(header: &str) -> Option<(String, String, bool)> {
    let mut parts = header.split(';');
    let first = parts.next()?.trim();
    let (name, value) = first.split_once('=')?;
    let name = name.trim().to_owned();
    if name.is_empty() {
        return None;
    }
    let value = value.trim().to_owned();
    let mut delete = value.is_empty();
    for attribute in parts {
        let attribute = attribute.trim().to_ascii_lowercase();
        if attribute == "max-age=0" || attribute.starts_with("expires=thu, 01 jan 1970") {
            delete = true;
        }
    }
    Some((name, if delete { String::new() } else { value }, delete))
}

/// Absorbs the `Set-Cookie` headers of a response into the jar.
fn absorb_cookies(jar: &mut Jar, response: &ureq::http::Response<ureq::Body>) {
    for (key, value) in response.headers().iter() {
        if key.as_str().eq_ignore_ascii_case("set-cookie") {
            let text = String::from_utf8_lossy(value.as_bytes()).into_owned();
            if let Some((name, cookie_value, delete)) = parse_set_cookie(&text) {
                if delete {
                    jar_set(jar, &name, "");
                } else {
                    jar_set(jar, &name, &cookie_value);
                }
            }
        }
    }
}

/// Runs a request while applying and absorbing the jar. HTTP error responses (403, 404…) come back
/// as [`Page`] values rather than errors: only a transport failure is an error.
///
/// Transport: the site sits behind Cloudflare, which refuses (with an "Attention Required" page)
/// the TLS/HTTP fingerprints of Rustls, OpenSSL, WinHTTP and .NET, verified by probes on this
/// machine, while the system `curl` gets through. Requests therefore go through the system `curl`
/// binary when it is present (Windows 10+, macOS, Linux), falling back to ureq otherwise.
fn fetch(
    jar: &mut Jar,
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Result<Page, NautiljonError> {
    if REFUSED.load(Ordering::Relaxed) {
        return Err(NautiljonError::Unavailable(
            "the site refused a request, nothing more is sent to it".into(),
        ));
    }
    LIMITER.wait();
    let page = match fetch_via_curl(jar, method, url, headers, body)? {
        Some(page) => page,
        None => fetch_via_ureq(jar, method, url, headers, body)?,
    };
    if page.mitigated || matches!(page.status, 403 | 429) {
        log::warn!(
            "nautiljon: the site refused a request (HTTP {})",
            page.status
        );
        REFUSED.store(true, Ordering::Relaxed);
    }
    Ok(page)
}

/// End-of-output marker of curl, followed by the HTTP code (%{http_code}).
const CURL_STATUS_MARKER: &[u8] = b"\n__TETO_HTTP_STATUS__:";

/// System curl command, **without a console window** on Windows: without this, each request
/// (several per anime change) makes a terminal flash on screen.
fn curl_command() -> std::process::Command {
    let command = std::process::Command::new(curl_binary());
    #[cfg(windows)]
    let command = {
        use std::os::windows::process::CommandExt;
        let mut command = command;
        // CREATE_NO_WINDOW
        command.creation_flags(0x0800_0000);
        command
    };
    command
}

/// A value as curl's configuration reads it, on a single line.
fn curl_quoted(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for letter in value.chars() {
        match letter {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            letter => quoted.push(letter),
        }
    }
    quoted.push('"');
    quoted
}

fn curl_binary() -> std::path::PathBuf {
    #[cfg(windows)]
    {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let candidate = std::path::Path::new(&root).join("System32\\curl.exe");
        if candidate.exists() {
            return candidate;
        }
    }
    std::path::PathBuf::from("curl")
}

fn parse_curl_headers(text: &str) -> (Vec<String>, Option<String>) {
    let mut cookies = Vec::new();
    let mut location = None;
    for line in text.lines() {
        let lower = line.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("set-cookie:") {
            cookies.push(line[line.len() - rest.len()..].trim().to_owned());
        } else if let Some(rest) = lower.strip_prefix("location:") {
            location = Some(line[line.len() - rest.len()..].trim().to_owned());
        }
    }
    (cookies, location)
}

/// True if this header is in the response.
fn has_header(text: &str, name: &str) -> bool {
    text.lines()
        .filter_map(|line| line.split_once(':'))
        .any(|(header, _)| header.trim().eq_ignore_ascii_case(name))
}

fn rfind_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .rposition(|window| window == needle)
}

/// Request through the system `curl`. `Ok(None)` = curl not found (the caller falls back to ureq);
/// `Err` = transport failure. The address, the headers and the body go on stdin: the command line
/// can be read by other programs, and they carry the account, its session and its tokens.
fn fetch_via_curl(
    jar: &mut Jar,
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Result<Option<Page>, NautiljonError> {
    use std::io::Write as _;
    use std::process::Stdio;

    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let sequence = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let headers_path = std::env::temp_dir().join(format!(
        "teto-nautiljon-{}-{sequence}.headers",
        std::process::id()
    ));
    let _ = std::fs::remove_file(&headers_path);

    let args: Vec<std::ffi::OsString> = vec![
        "-sS".into(),
        "--http1.1".into(),
        "--max-time".into(),
        "15".into(),
        "-D".into(),
        headers_path.clone().into(),
        "-w".into(),
        format!(
            "\n{}%{{http_code}}",
            String::from_utf8_lossy(CURL_STATUS_MARKER).trim()
        )
        .into(),
        "-K".into(),
        "-".into(),
    ];
    let mut config = format!("url = {}\n", curl_quoted(url));
    let cookie = jar_header(jar).map(|cookie| format!("Cookie: {cookie}"));
    let headers = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}"));
    for header in headers.chain(cookie) {
        config.push_str(&format!("header = {}\n", curl_quoted(&header)));
    }
    if method == "POST" {
        let body = curl_quoted(body.unwrap_or_default());
        config.push_str(&format!("data-raw = {body}\n"));
    }

    let mut command = curl_command();
    command
        .args(&args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let _ = std::fs::remove_file(&headers_path);
            return Ok(None);
        }
        Err(error) => {
            let _ = std::fs::remove_file(&headers_path);
            return Err(NautiljonError::Unavailable(format!(
                "cannot start the system's curl ({:?})",
                error.kind()
            )));
        }
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(config.as_bytes());
    }
    let output = child.wait_with_output().map_err(|error| {
        NautiljonError::Unavailable(format!("the system's curl failed ({:?})", error.kind()))
    })?;
    let headers_text = std::fs::read_to_string(&headers_path).unwrap_or_default();
    let _ = std::fs::remove_file(&headers_path);
    if !output.status.success() {
        // Code 28 is a timeout, the others an impossible connection.
        let timed_out = output.status.code() == Some(28);
        return Err(NautiljonError::Unreachable { timed_out });
    }
    let (cookies, location) = parse_curl_headers(&headers_text);
    for cookie in &cookies {
        if let Some((name, value, delete)) = parse_set_cookie(cookie) {
            jar_set(jar, &name, if delete { "" } else { &value });
        }
    }
    let marker_at = rfind_bytes(&output.stdout, CURL_STATUS_MARKER)
        .ok_or_else(|| NautiljonError::Unavailable("incomplete curl answer".into()))?;
    let status_text =
        String::from_utf8_lossy(&output.stdout[marker_at + CURL_STATUS_MARKER.len()..]);
    let status: u16 = status_text
        .trim()
        .parse()
        .map_err(|_| NautiljonError::Unavailable("unreadable HTTP status (curl)".into()))?;
    Ok(Some(Page {
        status,
        location,
        message: has_header(&headers_text, "x-ajax-message"),
        mitigated: has_header(&headers_text, "cf-mitigated"),
        body: decode_html(&output.stdout[..marker_at]),
    }))
}

/// Request through ureq (fallback without the system curl; see `fetch`).
fn fetch_via_ureq(
    jar: &mut Jar,
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&str>,
) -> Result<Page, NautiljonError> {
    let agent = agent();
    fn decorate<S>(
        mut request: ureq::RequestBuilder<S>,
        headers: &[(&str, &str)],
        jar: &Jar,
    ) -> ureq::RequestBuilder<S> {
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        if let Some(cookie) = jar_header(jar) {
            request = request.header("Cookie", cookie);
        }
        request
    }
    let sent = if method == "POST" {
        match body {
            Some(body) => decorate(agent.post(url), headers, jar).send(body),
            None => decorate(agent.post(url), headers, jar).send_empty(),
        }
    } else {
        decorate(agent.get(url), headers, jar).call()
    };
    let mut response = match sent {
        Ok(response) => response,
        Err(ureq::Error::StatusCode(code)) => {
            return Ok(Page {
                status: code,
                location: None,
                message: false,
                mitigated: false,
                body: String::new(),
            });
        }
        Err(error) => return Err(map_error(error)),
    };
    absorb_cookies(jar, &response);
    let status = response.status().as_u16();
    let location = response
        .headers()
        .get("location")
        .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
    let message = response.headers().contains_key("x-ajax-message");
    let mitigated = response.headers().contains_key("cf-mitigated");
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|_| NautiljonError::Unavailable("cannot read the answer".into()))?;
    Ok(Page {
        status,
        location,
        message,
        mitigated,
        body: decode_html(&bytes),
    })
}

/// Decodes a page from the site: UTF-8 if possible, otherwise a byte-to-character fallback (the
/// site sometimes serves Latin-1; the markers used are ASCII).
fn decode_html(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_owned(),
        Err(_) => bytes.iter().map(|byte| *byte as char).collect(),
    }
}

/// True if the page is an anonymous page (login button present).
fn is_anonymous(body: &str) -> bool {
    body.contains(ANON_MARKER)
}

/// Isolates the form that contains a password field (port of the old Teto).
fn extract_login_form(html: &str) -> Option<String> {
    let password = html
        .find("type=\"password\"")
        .or_else(|| html.find("type='password'"))?;
    let start = html[..password].rfind("<form")?;
    let end = html[password..]
        .find("</form>")
        .map_or(html.len(), |offset| password + offset);
    Some(html[start..end].to_owned())
}

/// Value of an attribute in a tag (`name="…"` or `name='…'`).
fn attribute(tag: &str, name: &str) -> String {
    for quote in ['"', '\''] {
        let pattern = format!("{name}={quote}");
        if let Some(start) = tag.find(&pattern) {
            let start = start + pattern.len();
            if let Some(end_offset) = tag[start..].find(quote) {
                return tag[start..start + end_offset].to_owned();
            }
        }
    }
    String::new()
}

/// All the `name`/`value` pairs of the `<input>` elements of an HTML fragment (port of the old
/// Teto, handling single quotes too).
fn parse_inputs(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(found) = html[pos..].find("<input") {
        let start = pos + found;
        let Some(end_offset) = html[start..].find('>') else {
            break;
        };
        let end = start + end_offset;
        let tag = &html[start..end];
        out.push((attribute(tag, "name"), attribute(tag, "value")));
        pos = end;
    }
    out
}

/// Builds the urlencoded body of the login POST from the form read: identifies the user and
/// password fields, passes the others through unchanged (including the `login_k` token), and forces
/// the "stay logged in" box (`lcookie=1`): port of the old Teto.
fn build_login_body(form: &str, username: &str, password: &str) -> String {
    let mut user_field: Option<String> = None;
    let mut pass_field: Option<String> = None;
    let mut hiddens: Vec<String> = Vec::new();
    for (name, value) in parse_inputs(form) {
        if name.is_empty() {
            continue;
        }
        let lower = name.to_ascii_lowercase();
        let known_token = lower == "login_k";
        if !known_token && pass_field.is_none() && lower.contains("pass") {
            pass_field = Some(name);
            continue;
        }
        if !known_token
            && user_field.is_none()
            && !lower.contains("cookie")
            && (lower == "login"
                || lower == "pseudo"
                || lower == "username"
                || lower.contains("mail")
                || lower.contains("user"))
        {
            user_field = Some(name);
            continue;
        }
        let value = if lower == "lcookie" {
            "1".to_owned()
        } else {
            value
        };
        hiddens.push(format!(
            "{}={}",
            crate::services::mal::url_encode(&name),
            crate::services::mal::url_encode(&value)
        ));
    }
    let mut body = format!(
        "{}={}&{}={}",
        crate::services::mal::url_encode(user_field.as_deref().unwrap_or("login")),
        crate::services::mal::url_encode(username),
        crate::services::mal::url_encode(pass_field.as_deref().unwrap_or("pass")),
        crate::services::mal::url_encode(password),
    );
    if !hiddens.is_empty() {
        body.push('&');
        body.push_str(&hiddens.join("&"));
    }
    if !body.contains("lcookie") {
        body.push_str("&lcookie=1");
    }
    body
}

/// Removes the tags from an HTML fragment (the site's error messages).
fn strip_tags(fragment: &str) -> String {
    let mut out = String::with_capacity(fragment.len());
    let mut in_tag = false;
    for ch in fragment.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.trim().to_owned()
}

/// The site's refusal message, in the `<div id="errors">…` block that the POST returns with HTTP
/// 200 when the credentials are wrong.
fn extract_error_message(body: &str) -> Option<String> {
    let start = body
        .find("id=\"errors\"")
        .or_else(|| body.find("id='errors'"))?;
    let rest = &body[start..];
    let strong_start = rest.find("<strong>")? + "<strong>".len();
    let strong_end = rest[strong_start..].find("</strong>")? + strong_start;
    let message = strip_tags(&rest[strong_start..strong_end]);
    if message.is_empty() {
        None
    } else {
        Some(message)
    }
}

/// Resolves a redirect target that may be relative.
fn resolve_redirect(location: &str) -> String {
    if location.starts_with("http") {
        location.to_owned()
    } else if let Some(path) = location.strip_prefix('/') {
        format!("{BASE_URL}/{path}")
    } else {
        format!("{BASE_URL}/{location}")
    }
}

/// Full login through the form, as in the old Teto. Returns `(user name, serialized jar)`: the jar
/// is what is stored in the vault for the next startups.
pub fn login(username: &str, password: &str) -> Result<(String, String), NautiljonError> {
    let mut jar: Jar = Vec::new();

    // 0) Warm-up: anonymous session (the site refuses bots when cold).
    let warm = fetch(
        &mut jar,
        "GET",
        HOME_URL,
        &[("User-Agent", USER_AGENT)],
        None,
    )?;
    if warm.status != 200 {
        return Err(NautiljonError::Unavailable(format!(
            "the home page answered HTTP {}",
            warm.status
        )));
    }

    // 1) Login page: session + form + `login_k` token.
    let page = fetch(
        &mut jar,
        "GET",
        LOGIN_URL,
        &[("User-Agent", USER_AGENT), ("Referer", HOME_URL)],
        None,
    )?;
    if page.status != 200 {
        return Err(NautiljonError::Unavailable(format!(
            "the sign-in page answered HTTP {}",
            page.status
        )));
    }
    if is_cloudflare(&page.body) {
        return Err(cloudflare_error());
    }
    let form = extract_login_form(&page.body).ok_or_else(|| {
        NautiljonError::Unavailable("no sign-in form found (did the page change?)".into())
    })?;

    // 2) POST of the credentials, without automatic following of redirects.
    let body = build_login_body(&form, username, password);
    let mut response = fetch(
        &mut jar,
        "POST",
        LOGIN_URL,
        &[
            ("User-Agent", USER_AGENT),
            ("Referer", LOGIN_URL),
            ("Origin", BASE_URL),
            ("Content-Type", "application/x-www-form-urlencoded"),
        ],
        Some(&body),
    )?;

    // 3) Immediate verdict: anti-bot challenge, or refusal by the site (HTTP 200 + form rendered
    //    again with the error block).
    if is_cloudflare(&response.body) {
        return Err(cloudflare_error());
    }
    if let Some(reason) = extract_error_message(&response.body) {
        return Err(NautiljonError::Invalid(reason));
    }

    // 4) Redirects followed by hand, cookies reapplied at each hop.
    let mut hops = 0;
    while (300..400).contains(&response.status) && hops < 5 {
        let Some(location) = &response.location else {
            break;
        };
        let target = resolve_redirect(location);
        response = fetch(
            &mut jar,
            "GET",
            &target,
            &[("User-Agent", USER_AGENT), ("Referer", LOGIN_URL)],
            None,
        )?;
        hops += 1;
    }

    // 5) Check on the logged-in home page.
    verify_home(&mut jar).map(|()| (username.to_owned(), jar_serialize(&jar)))
}

/// Session restore **or** automatic re-login: the "100% persistent" path. First the saved cookies;
/// if they have expired, a new login with the credentials from the vault. Returns `(user name,
/// serialized jar)`, up to date in both cases.
pub fn restore_or_login(
    cookies_serialized: Option<&str>,
    username: &str,
    password: &str,
) -> Result<(String, String), NautiljonError> {
    if let Some(serialized) = cookies_serialized.filter(|text| !text.trim().is_empty()) {
        let mut jar = jar_parse(serialized);
        if !jar.is_empty() && verify_home(&mut jar).is_ok() {
            return Ok((username.to_owned(), jar_serialize(&jar)));
        }
    }
    login(username, password)
}

/// Result of a search for an anime on the Nautiljon side: the numeric ID kept, the slug of its
/// page, its title on the site, the URL of its poster and the up-to-date cookie jar (to be stored
/// back in the vault). The slug is filled in only if it has been **verified** by a parsed page:
/// never a slug merely derived from the title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnimeLookup {
    pub id: Option<u32>,
    pub slug: String,
    pub title: Option<String>,
    pub image_url: Option<String>,
    pub cookies: String,
}

/// Slug variants to try for a title, in order: base form, the ": " separator turned into "-" (a
/// common convention of the site's pages for subtitles), ":" stuck to the preceding word turned
/// into "-", separator removed. Deduplicated, empty ones dropped. The canonical slug cannot always
/// be deduced from the title: we try, and verify it against the page itself (see [`lookup_anime`]),
/// never with a table of special cases.
pub fn slug_variants(title: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |slug: String| {
        if !slug.is_empty() && !out.contains(&slug) {
            out.push(slug);
        }
    };
    push(slugify(title));
    let dashed = title.replace(": ", " - ").replace(':', "-");
    push(slugify(&dashed));
    push(slugify(&title.replace(':', "-")));
    push(slugify(&title.replace(": ", " ").replace(':', "")));
    // Hyphens removed (e.g. "Jidai-hen" becomes "jidaihen" in the site's slugs), spaces collapsed
    // so as not to produce "++".
    let collapse = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    push(slugify(&collapse(&title.replace('-', ""))));
    push(slugify(&collapse(&dashed.replace('-', ""))));
    // Split season parts: the site often suffixes "Part 1" / "Part 2" where the ODB title stops at
    // the season.
    let base_slug = slugify(title);
    let words: Vec<&str> = title.split_whitespace().collect();
    if words.iter().any(|word| word.eq_ignore_ascii_case("season")) {
        push(format!("{base_slug}+part+1"));
        push(format!("{base_slug}+part+2"));
    }
    // Final season written out in full becomes a bare number ("Ken 4th Season" becomes "ken+4").
    if words.len() >= 2 && words[words.len() - 1].eq_ignore_ascii_case("season") {
        let ordinal = words[words.len() - 2];
        let digits: String = ordinal
            .chars()
            .take_while(|ch| ch.is_ascii_digit())
            .collect();
        let rest = &ordinal[digits.len()..];
        if !digits.is_empty() && matches!(rest, "st" | "nd" | "rd" | "th") {
            let mut shortened: Vec<&str> = words[..words.len() - 2].to_vec();
            shortened.push(&digits);
            push(slugify(&shortened.join(" ")));
        }
    }
    out
}

/// Slug of a Nautiljon page, the site's convention (port of the old Teto): title in lowercase,
/// spaces as `+`, accents removed.
pub fn slugify(title: &str) -> String {
    let mut out = String::with_capacity(title.len());
    for ch in title.chars() {
        if ch == ' ' {
            out.push('+');
        } else if ch.is_ascii() {
            out.push(ch.to_ascii_lowercase());
        }
    }
    out
}

fn html_unescape(text: &str) -> String {
    text.replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
}

/// First digits following a needle (`s=anime&id=8290`…).
fn digits_after(body: &str, needle: &str) -> Option<u32> {
    let start = body.find(needle)? + needle.len();
    let digits: String = body[start..]
        .chars()
        .take_while(|ch| ch.is_ascii_digit())
        .collect();
    digits.parse().ok()
}

/// Reads an `/animes/<slug>.html` page: `(id, title, poster)`.
///
/// Based on the real pages dumped by the old Teto:
/// - id: `s=anime&id=N` (ajax widgets), otherwise `ep_N','vu',N` (member progress), otherwise
///   `id_elt=N`;
/// - title: `<title>Titre - Anime</title>`;
/// - poster: the anchor `title="Affiche Originale"` points to `/images/anime/…` (fallback: the
///   `img` with `itemprop="image"`).
fn parse_fiche(body: &str) -> (Option<u32>, Option<String>, Option<String>) {
    let title = body.find("<title>").and_then(|start| {
        let start = start + "<title>".len();
        let end = body[start..].find("</title>")? + start;
        let mut title = body[start..end].trim();
        for suffix in [" - Anime", " - Manga"] {
            if title.len() >= suffix.len()
                && title[title.len() - suffix.len()..].eq_ignore_ascii_case(suffix)
            {
                title = title[..title.len() - suffix.len()].trim();
            }
        }
        (!title.is_empty()).then(|| html_unescape(title))
    });

    let id = digits_after(body, "s=anime&id=")
        .or_else(|| {
            // "ep_8290','vu',…": the member token for progress.
            let mut pos = 0;
            while let Some(found) = body[pos..].find("ep_") {
                let start = pos + found + 3;
                let digits: String = body[start..]
                    .chars()
                    .take_while(|ch| ch.is_ascii_digit())
                    .collect();
                if !digits.is_empty() && body[start + digits.len()..].starts_with("','vu'") {
                    return digits.parse().ok();
                }
                pos = start;
            }
            None
        })
        .or_else(|| digits_after(body, "id_elt="));

    let image_url = fiche_image_url(body).map(|href| {
        if href.starts_with("http") {
            href
        } else if let Some(path) = href.strip_prefix('/') {
            format!("{BASE_URL}/{path}")
        } else {
            format!("{BASE_URL}/{href}")
        }
    });

    (id, title, image_url)
}

fn fiche_image_url(body: &str) -> Option<String> {
    attribute_value(body, "Affiche Originale", "href=\"").or_else(|| itemprop_image_src(body))
}

/// Largest index ≤ `idx` that lies on a character boundary: fixed-offset windows ("+400", "+500")
/// could otherwise fall in the middle of a multibyte character (Japanese…) and panic when slicing.
/// Real regression: crash on Conan, catalogue responses in Japanese.
fn floor_char_boundary(text: &str, idx: usize) -> usize {
    let mut idx = idx.min(text.len());
    while idx > 0 && !text.is_char_boundary(idx) {
        idx -= 1;
    }
    idx
}

fn attribute_value(body: &str, anchor_text: &str, attribute_prefix: &str) -> Option<String> {
    let mark = body.find(anchor_text)?;
    let anchor_start = body[..mark].rfind("<a").unwrap_or(mark);
    let seg_end = floor_char_boundary(body, (mark + 400).min(body.len()));
    let segment = &body[anchor_start..seg_end];
    let start = segment.find(attribute_prefix)? + attribute_prefix.len();
    let end = segment[start..].find('"')? + start;
    Some(segment[start..end].to_owned())
}

fn itemprop_image_src(body: &str) -> Option<String> {
    let mark = body.find("itemprop=\"image\"")?;
    let mut start = mark.saturating_sub(300);
    while start > 0 && !body.is_char_boundary(start) {
        start += 1;
    }
    let mut end = (mark + 150).min(body.len());
    while end < body.len() && !body.is_char_boundary(end) {
        end += 1;
    }
    let window = &body[start..end];
    let src = "src=\"";
    let last_before = window[..mark - start].rfind(src);
    let first = window.find(src)?;
    let chosen = last_before.unwrap_or(first);
    let value_start = chosen + src.len();
    let value_end = window[value_start..].find('"')? + value_start;
    Some(window[value_start..value_end].to_owned())
}

/// Candidates `(id, title)` of a catalogue response (`searchElt.php`): the add links carry `id=N`
/// and the title in the `title=` attribute that follows (format of the old Teto).
fn parse_catalog_candidates(body: &str) -> Vec<(u32, String)> {
    const NEEDLE: &str = "collection_gestion_add.php?s=anime&id=";
    let mut out = Vec::new();
    let mut pos = 0;
    while let Some(found) = body[pos..].find(NEEDLE) {
        let digits_start = pos + found + NEEDLE.len();
        let id_text: String = body[digits_start..]
            .chars()
            .take_while(|ch| ch.is_ascii_digit())
            .collect();
        let Some(id) = id_text.parse::<u32>().ok() else {
            break;
        };
        let after_id = digits_start + id_text.len();
        let seg_end = floor_char_boundary(body, (after_id + 500).min(body.len()));
        if let Some(title_at) = body[after_id..seg_end].find("title=\"") {
            let title_start = after_id + title_at + "title=\"".len();
            if let Some(title_end) = body[title_start..seg_end].find('"') {
                let title = html_unescape(&body[title_start..title_start + title_end]);
                if !title.is_empty() {
                    out.push((id, title));
                }
            }
        }
        pos = after_id;
    }
    out
}

/// Finds the Nautiljon anime matching one of the proposed titles (resolved title first): session
/// restored or reconnected if credentials are provided, catalogue candidates scored by similarity,
/// then reading of the page (its own ID and poster). A page whose title does not resemble the
/// expected title is discarded: the poster must never designate an anime other than the one
/// detected.
pub fn lookup_anime(
    cookies_serialized: Option<&str>,
    username: &str,
    password: &str,
    terms: &[String],
) -> Result<AnimeLookup, NautiljonError> {
    use crate::domain::title::{normalize_title, normalized_similarity};

    // Optional diagnostic (no secret: neither cookies nor password): enable with
    // TETO_DEBUG_NAUTILJON=1 to see, request by request, what the catalogue and the pages answer
    // during a lookup.
    let debug = std::env::var_os("TETO_DEBUG_NAUTILJON").is_some();

    let mut jar: Jar = Vec::new();
    if !username.is_empty() && !password.is_empty() {
        let (_, serialized) = restore_or_login(cookies_serialized, username, password)?;
        jar = jar_parse(&serialized);
    } else if let Some(serialized) = cookies_serialized {
        jar = jar_parse(serialized);
    }

    // Catalogue candidates (session required), best similarity score against the proposed titles.
    let mut best: Option<(u32, String, f64)> = None;
    if !username.is_empty() {
        let referer = format!(
            "{BASE_URL}/membre/vu,{},anime.html",
            crate::services::mal::url_encode(username)
        );
        for term in terms {
            if term.len() < 3 {
                continue;
            }
            let url = format!(
                "{BASE_URL}/inc/ajax/searchElt.php?sdetails=col&s=anime&col=vu&kw={}",
                crate::services::mal::url_encode(term)
            );
            let Ok(page) = fetch(
                &mut jar,
                "GET",
                &url,
                &[("User-Agent", USER_AGENT), ("Referer", &referer)],
                None,
            ) else {
                if debug {
                    eprintln!("[naut] catalogue {term:?}: network failure");
                }
                continue;
            };
            if debug {
                eprintln!("[naut] catalogue {term:?}: HTTP {}", page.status);
            }
            if page.status != 200 {
                continue;
            }
            for (id, title) in parse_catalog_candidates(&page.body) {
                let score = terms
                    .iter()
                    .map(|term| {
                        normalized_similarity(&normalize_title(term), &normalize_title(&title))
                    })
                    .fold(0.0_f64, f64::max);
                if best
                    .as_ref()
                    .is_none_or(|(_, _, best_score)| score > *best_score)
                {
                    best = Some((id, title, score));
                }
            }
        }
    }

    if debug {
        eprintln!("[naut] best catalogue candidate: {best:?}");
    }
    let (mut id, mut title_out) = match &best {
        Some((candidate_id, candidate_title, score)) if *score >= 0.5 => {
            (Some(*candidate_id), Some(candidate_title.clone()))
        }
        _ => (None, None),
    };

    // Trying the slug variants (see [`slug_variants`]): sources are first the title of the retained
    // candidate, then all the titles known as fallback (a catalogue candidate may carry a title for
    // which no variant exists as a page, e.g. a French title, without having to give up the entry's
    // titles). The first page that parses and whose title resembles one of them wins: the slug is
    // then that page's, verified. If no variant verifies, the slug stays empty: never a slug simply
    // derived from the title, as it would pollute the corpus with plausible but false addresses.
    let mut slug_sources: Vec<String> = Vec::new();
    if let Some(candidate_title) = &title_out {
        slug_sources.push(candidate_title.clone());
    }
    for term in terms {
        if !slug_sources.contains(term) {
            slug_sources.push(term.clone());
        }
    }
    let mut slug = String::new();
    let mut image_url = None;
    'variants: for source_title in &slug_sources {
        for variant_slug in slug_variants(source_title) {
            let fiche_url = format!("{BASE_URL}/animes/{variant_slug}.html");
            let Ok(page) = fetch(
                &mut jar,
                "GET",
                &fiche_url,
                &[("User-Agent", USER_AGENT), ("Referer", HOME_URL)],
                None,
            ) else {
                if debug {
                    eprintln!("[naut] page {variant_slug}: network failure");
                }
                continue;
            };
            if debug {
                eprintln!("[naut] page {variant_slug}: HTTP {}", page.status);
            }
            if page.status != 200 {
                continue;
            }
            let (fiche_id, fiche_title, fiche_image) = parse_fiche(&page.body);
            if debug {
                eprintln!(
                    "[naut] page {variant_slug} read: id={fiche_id:?} title={fiche_title:?} image={}",
                    fiche_image.is_some()
                );
            }
            let matches = match &fiche_title {
                Some(fiche_title) => terms.iter().any(|term| {
                    normalized_similarity(&normalize_title(term), &normalize_title(fiche_title))
                        >= 0.5
                }),
                None => id.is_some() || fiche_id.is_some(),
            };
            if matches {
                slug = variant_slug;
                // The ID of the verified page takes precedence over that of the catalogue candidate
                // (which may be a bad duplicate).
                if fiche_id.is_some() {
                    id = fiche_id;
                }
                if fiche_title.is_some() {
                    title_out = fiche_title;
                }
                image_url = fiche_image;
                break 'variants;
            }
        }
    }

    Ok(AnimeLookup {
        id,
        slug,
        title: title_out,
        image_url,
        cookies: jar_serialize(&jar),
    })
}

/// The page of `work`, found by the site's quick search (see [`page::find`]), and its poster.
/// `series` is the name given by the source. An empty slug means the site answered and no page
/// suits; an error means it did not answer.
pub fn find_page(
    cookies_serialized: Option<&str>,
    username: &str,
    password: &str,
    work: &Work,
    series: &str,
) -> Result<AnimeLookup, NautiljonError> {
    // The search is only open to a logged-in account.
    let (_, serialized) = restore_or_login(cookies_serialized, username, password)?;
    let mut jar = jar_parse(&serialized);
    let found = page::find(work, series, |text| {
        let kw = crate::services::mal::url_encode(text);
        let url = format!("{BASE_URL}/inc/ajax/collection_ajout_rapide.php?s=anime&kw={kw}");
        let headers = [
            ("User-Agent", USER_AGENT),
            ("Referer", HOME_URL),
            ("X-Requested-With", "XMLHttpRequest"),
        ];
        let page = fetch(&mut jar, "GET", &url, &headers, None)?;
        if page.status != 200 {
            return Err(NautiljonError::Unavailable(format!(
                "the search answered HTTP {}",
                page.status
            )));
        }
        list::answer_in(&page.body).ok_or_else(|| {
            NautiljonError::Unavailable("the search gave an unexpected answer".into())
        })
    })?;
    match found {
        // The search gave the address: it is kept even when the page cannot be read.
        Some(row) => read_fiche(jar, &row.slug).map(|fiche| AnimeLookup {
            slug: row.slug,
            ..fiche
        }),
        None => Ok(AnimeLookup {
            id: None,
            slug: String::new(),
            title: None,
            image_url: None,
            cookies: jar_serialize(&jar),
        }),
    }
}

/// Reads the page of a given slug (correction typed by the user): page-own ID, title and poster.
/// Unlike [`lookup_anime`], the slug is not guessed, it is provided: nothing is verified against a
/// title. The slug of the result is filled in only if the page exists and can be read.
pub fn fiche_by_slug(
    cookies_serialized: Option<&str>,
    username: &str,
    password: &str,
    slug: &str,
) -> Result<AnimeLookup, NautiljonError> {
    let mut jar: Jar = Vec::new();
    if !username.is_empty() && !password.is_empty() {
        let (_, serialized) = restore_or_login(cookies_serialized, username, password)?;
        jar = jar_parse(&serialized);
    } else if let Some(serialized) = cookies_serialized {
        jar = jar_parse(serialized);
    }
    read_fiche(jar, slug)
}

/// The path of the `slug` page, which may contain non-ASCII letters.
fn fiche_path(slug: &str) -> String {
    let mut path = String::from("/animes/");
    for byte in slug.bytes() {
        match byte.is_ascii_graphic() {
            true => path.push(byte.into()),
            false => path.push_str(&format!("%{byte:02X}")),
        }
    }
    path + ".html"
}

fn read_fiche(mut jar: Jar, slug: &str) -> Result<AnimeLookup, NautiljonError> {
    let url = format!("{BASE_URL}{}", fiche_path(slug));
    let page = fetch(
        &mut jar,
        "GET",
        &url,
        &[("User-Agent", USER_AGENT), ("Referer", HOME_URL)],
        None,
    )?;
    let (id, title, image_url) = match page.status {
        200 => parse_fiche(&page.body),
        _ => (None, None, None),
    };
    let found = id.is_some() || title.is_some();
    Ok(AnimeLookup {
        id,
        slug: match found {
            true => slug.to_owned(),
            false => String::new(),
        },
        title,
        image_url,
        cookies: jar_serialize(&jar),
    })
}

/// Downloads the bytes of an image from the site (page poster), bounded. Via the system curl first
/// (same reason as `fetch`: Cloudflare), ureq fallback afterwards. `None` if unavailable.
pub fn download_image(url: &str) -> Option<Vec<u8>> {
    if !url.starts_with("https://") || REFUSED.load(Ordering::Relaxed) {
        return None;
    }
    LIMITER.wait();
    if let Ok(output) = curl_command()
        .args([
            "-sS",
            "--http1.1",
            "--max-time",
            "15",
            "-f",
            "-A",
            USER_AGENT,
        ])
        .arg(url)
        .output()
        && output.status.success()
        && !output.stdout.is_empty()
    {
        return Some(output.stdout);
    }
    let mut response = agent()
        .get(url)
        .header("User-Agent", USER_AGENT)
        .call()
        .ok()?;
    if response.status().as_u16() != 200 {
        return None;
    }
    response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()
}

/// Loads the home page with the current jar: logged in = HTTP 200 without the anonymous marker.
fn verify_home(jar: &mut Jar) -> Result<(), NautiljonError> {
    let home = fetch(jar, "GET", HOME_URL, &[("User-Agent", USER_AGENT)], None)?;
    if home.status != 200 {
        return Err(NautiljonError::Unavailable(format!(
            "the home page answered HTTP {}",
            home.status
        )));
    }
    if is_cloudflare(&home.body) {
        return Err(cloudflare_error());
    }
    if is_anonymous(&home.body) {
        return Err(NautiljonError::Invalid(
            "user name or password refused (the session is still anonymous). \
             Check the user name: it is not the e-mail address."
                .into(),
        ));
    }
    Ok(())
}

fn is_cloudflare(body: &str) -> bool {
    let lower = body.to_ascii_lowercase();
    lower.contains("just a moment")
        || lower.contains("cf-challenge")
        || lower.contains("attention required")
        || lower.contains("__cf_chl")
}

fn cloudflare_error() -> NautiljonError {
    NautiljonError::Unavailable("the site's anti-bot protection (Cloudflare) stepped in".into())
}

fn map_error(error: ureq::Error) -> NautiljonError {
    // Do not copy the `ureq` message (it may contain the URL): only the category, which contains no
    // secret.
    match error {
        ureq::Error::StatusCode(code) => {
            NautiljonError::Unavailable(format!("Nautiljon answered HTTP {code}"))
        }
        ureq::Error::Timeout(_) => NautiljonError::Unreachable { timed_out: true },
        error if tls::refused(&error) => {
            NautiljonError::Unavailable("Nautiljon TLS refused".into())
        }
        _ => NautiljonError::Unreachable { timed_out: false },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curl_sends_headers_cookies_and_body_as_they_are() {
        use std::io::{Read as _, Write as _};

        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listen");
        let url = format!(
            "http://{}/page?a=1&h=x",
            listener.local_addr().expect("address")
        );
        let serving = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accepted");
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut request = String::new();
            let mut part = [0u8; 4096];
            while !request.ends_with("[end]") {
                match stream.read(&mut part) {
                    Ok(0) | Err(_) => break,
                    Ok(count) => request.push_str(&String::from_utf8_lossy(&part[..count])),
                }
            }
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nX-Ajax-Message: 1\r\nCF-Mitigated: challenge\r\n\
                 Set-Cookie: b=2; path=/\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok"
            );
            request
        });
        let mut jar = jar_parse("a=1=\n");
        let body = r#"@c="x\y"&d=%C3%A9[end]"#;
        let headers = [("X-Requested-With", "XMLHttpRequest")];
        let page = fetch_via_curl(&mut jar, "POST", &url, &headers, Some(body)).expect("sent");
        let Some(page) = page else {
            // Without curl on the machine, ureq takes over.
            return;
        };
        let request = serving.join().expect("request");
        assert!(request.starts_with("POST /page?a=1&h=x "), "{request}");
        assert!(request.contains("\r\nX-Requested-With: XMLHttpRequest\r\n"));
        assert!(request.contains("\r\nCookie: a=1=\r\n"));
        assert!(request.ends_with(&format!("\r\n\r\n{body}")), "{request}");
        assert_eq!((page.status, page.body.as_str()), (200, "ok"));
        assert!(page.message && page.mitigated);
        assert_eq!(jar_serialize(&jar), "a=1=\nb=2\n");
    }

    #[test]
    fn jar_roundtrips_through_serialization() {
        // Values may contain "=" (token padding): the split is made at the first "=" only.
        let serialized = "PHPSESSID=abc=def=\npseudo=Alice\n";
        let jar = jar_parse(serialized);
        assert_eq!(jar.len(), 2);
        assert_eq!(jar_serialize(&jar), serialized);
        assert_eq!(
            jar_header(&jar).expect("a header"),
            "PHPSESSID=abc=def=; pseudo=Alice"
        );
    }

    #[test]
    fn empty_cookie_value_removes_it() {
        let mut jar = jar_parse("a=1\nb=2\n");
        jar_set(&mut jar, "a", "");
        assert_eq!(jar, vec![("b".to_owned(), "2".to_owned())]);
    }

    #[test]
    fn set_cookie_parses_value_and_expiry() {
        let (name, value, delete) =
            parse_set_cookie("PHPSESSID=xyz; Path=/; HttpOnly").expect("cookie read");
        assert_eq!(
            (name.as_str(), value.as_str(), delete),
            ("PHPSESSID", "xyz", false),
        );
        let (_, _, delete) =
            parse_set_cookie("old=; Expires=Thu, 01 Jan 1970 00:00:00 GMT").expect("cookie read");
        assert!(delete);
    }

    #[test]
    fn login_form_is_isolated_around_password_field() {
        let html = "<form action=\"recherche\"><input name=\"q\"></form>\
            <form action=\"login.php\"><input name=\"login\">\
            <input type=\"password\" name=\"pass\"></form><form></form>";
        let form = extract_login_form(html).expect("a form");
        assert!(form.contains("name=\"login\""));
        assert!(!form.contains("name=\"q\""));
    }

    #[test]
    fn inputs_parse_both_quote_styles() {
        let inputs = parse_inputs(
            "<input name=\"login_k\" value=\"tok123\"> \
             <input type='password' name='pass' value=''>",
        );
        assert_eq!(inputs[0], ("login_k".to_owned(), "tok123".to_owned()));
        assert_eq!(inputs[1].0, "pass");
    }

    #[test]
    fn login_body_carries_credentials_token_and_stay_logged_in() {
        let form = "<form><input type=\"hidden\" name=\"login_k\" value=\"tok\">\
            <input name=\"login\"><input type=\"password\" name=\"pass\">\
            <input type=\"checkbox\" name=\"lcookie\" value=\"\"></form>";
        let body = build_login_body(form, "Alice", "pass@word");
        assert!(body.contains("login=Alice"), "{body}");
        assert!(body.contains("pass=pass%40word"), "{body}");
        assert!(body.contains("login_k=tok"), "{body}");
        assert!(body.contains("lcookie=1"), "{body}");
    }

    #[test]
    fn error_block_yields_site_message() {
        let body = "<div id=\"errors\"><h2>1 erreur</h2>\
            <p><strong>Identifiant ou mot de passe incorrect</strong></p></div>";
        assert_eq!(
            extract_error_message(body).expect("message"),
            "Identifiant ou mot de passe incorrect"
        );
    }

    #[test]
    fn anonymous_marker_detects_logged_out_home() {
        assert!(is_anonymous(
            "<a id=\"btn_insc\" href=\"/inscription\">Connexion</a>"
        ));
        assert!(!is_anonymous("<a href=\"/membres/Alice\">Mon compte</a>"));
    }

    #[test]
    fn relative_redirects_resolve_against_base() {
        assert_eq!(
            resolve_redirect("/membre/accueil.php"),
            "https://www.nautiljon.com/membre/accueil.php"
        );
        assert_eq!(
            resolve_redirect("https://www.nautiljon.com/"),
            "https://www.nautiljon.com/"
        );
    }

    #[test]
    fn curl_header_dump_yields_cookies_and_location() {
        let dump = "HTTP/1.1 302 Found\r\nSet-Cookie: a=1; Path=/\r\n\
            set-cookie: b=2; HttpOnly\r\nLocation: /membre/\r\n\r\n";
        let (cookies, location) = parse_curl_headers(dump);
        assert_eq!(cookies.len(), 2);
        assert_eq!(location.as_deref(), Some("/membre/"));
    }

    #[test]
    fn status_marker_is_found_from_the_end() {
        let stdout = b"body\n__TETO_HTTP_STATUS__:200";
        let at = rfind_bytes(stdout, CURL_STATUS_MARKER).expect("marker");
        assert_eq!(&stdout[at + CURL_STATUS_MARKER.len()..], b"200");
        assert_eq!(&stdout[..at], b"body");
    }

    #[test]
    fn slug_variants_cover_separator_conventions() {
        assert_eq!(
            slug_variants("Nanatsu no Taizai: Funnu no Shinpan"),
            vec![
                "nanatsu+no+taizai:+funnu+no+shinpan".to_owned(),
                "nanatsu+no+taizai+-+funnu+no+shinpan".to_owned(),
                "nanatsu+no+taizai-+funnu+no+shinpan".to_owned(),
                "nanatsu+no+taizai+funnu+no+shinpan".to_owned(),
            ]
        );
        // No separator to vary: a single form.
        assert_eq!(slug_variants("Dr. STONE"), vec!["dr.+stone".to_owned()]);
        // The site's internal hyphens ("Jidai-hen" becomes "jidaihen").
        assert!(
            slug_variants("Berserk: Ougon Jidai-hen - Memorial Edition")
                .contains(&"berserk+ougon+jidaihen+memorial+edition".to_owned())
        );
        // Season split into parts on the site.
        assert!(
            slug_variants("Shingeki no Kyojin Season 3")
                .contains(&"shingeki+no+kyojin+season+3+part+1".to_owned())
        );
        // Final numbered season, bare.
        assert!(
            slug_variants("Tensei shitara Slime Datta Ken 4th Season")
                .contains(&"tensei+shitara+slime+datta+ken+4".to_owned())
        );
    }

    #[test]
    fn slugify_follows_site_convention() {
        assert_eq!(slugify("Dr. STONE"), "dr.+stone");
        assert_eq!(slugify("86 -Eighty Six-"), "86+-eighty+six-");
        // Accents are removed, not transliterated (as in the old Teto).
        assert_eq!(slugify("Pokémon"), "pokmon");
    }

    #[test]
    fn fiche_parsing_extracts_id_title_and_poster() {
        // Fragments taken from a real page dumped by the old Teto.
        let html = "<html><head><title>Dr. STONE - Anime</title></head><body>\
            <a href=\"/inc/ajax/x.php?s=anime&id=8290\">trailer</a>\
            <div class=\"image_fiche fleft\">\
            <a id=\"onglets_3_image\" class=\"cboxImage\" title=\"Affiche Originale\" \
            href=\"/images/anime/00/09/dr_stone_8290.webp?1752937597\">\
            <img src=\"/images/anime/00/09/mini/dr_stone_8290.webp\" itemprop=\"image\"></a>\
            </div></body></html>";
        let (id, title, image) = parse_fiche(html);
        assert_eq!(id, Some(8290));
        assert_eq!(title.as_deref(), Some("Dr. STONE"));
        assert_eq!(
            image.as_deref(),
            Some("https://www.nautiljon.com/images/anime/00/09/dr_stone_8290.webp?1752937597")
        );
    }

    #[test]
    fn catalog_parsing_survives_multibyte_text_at_window_edge() {
        // Crash regression (Conan episode): the +500 byte window fell in the middle of a 3-byte
        // Japanese character.
        let padding = "あ".repeat(150); // 450 bytes, boundary every 3
        let body =
            format!("collection_gestion_add.php?s=anime&id=123&col=vu{padding}title=\"Test Show\"");
        let candidates = parse_catalog_candidates(&body);
        assert_eq!(candidates, vec![(123, "Test Show".to_owned())]);
        // Same shape, text filling the whole window: no panic.
        let body = format!(
            "collection_gestion_add.php?s=anime&id=456{}",
            "あ".repeat(400)
        );
        assert!(parse_catalog_candidates(&body).is_empty());
    }

    #[test]
    fn catalog_candidates_extract_id_and_title() {
        let body = "<a onclick=\"x('collection_gestion_add.php?s=anime&id=8290&col=vu')\" \
            title=\"Dr. STONE\">…</a>\
            <a onclick=\"x('collection_gestion_add.php?s=anime&id=9531&col=vu')\" \
            title=\"Dr. STONE: NEW WORLD\">…</a>";
        let candidates = parse_catalog_candidates(body);
        assert_eq!(candidates.len(), 2);
        assert_eq!(candidates[0], (8290, "Dr. STONE".to_owned()));
        assert_eq!(candidates[1].0, 9531);
    }

    #[test]
    #[ignore = "asks Nautiljon's real public pages (GET of the home and sign-in pages, without credentials)"]
    fn probes_public_login_page() {
        let mut jar: Jar = Vec::new();
        let warm = fetch(
            &mut jar,
            "GET",
            HOME_URL,
            &[("User-Agent", USER_AGENT)],
            None,
        )
        .expect("the home page answers");
        println!("home -> HTTP {}, {} cookies", warm.status, jar.len());
        let page = fetch(
            &mut jar,
            "GET",
            LOGIN_URL,
            &[("User-Agent", USER_AGENT), ("Referer", HOME_URL)],
            None,
        )
        .expect("the sign-in page answers");
        println!("sign-in -> HTTP {}", page.status);
        let preview: String = page
            .body
            .chars()
            .take(240)
            .collect::<String>()
            .replace('\n', " ");
        println!("start of the page: {preview}");
        println!("cloudflare: {}", is_cloudflare(&page.body));
        let form = extract_login_form(&page.body).expect("a sign-in form");
        let inputs = parse_inputs(&form);
        println!(
            "fields of the form: {:?}",
            inputs.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>()
        );
        assert!(
            inputs.iter().any(|(name, _)| name == "login_k"),
            "a login_k token"
        );
    }
}
