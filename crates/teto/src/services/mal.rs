//! MyAnimeList client. The only write is that of [`Writer`].
//!
//! The "API key" is the MAL Client ID, sent in the `X-MAL-CLIENT-ID` header, never in the URL,
//! never logged. It is stored encrypted by the platform vault (DPAPI), under the key
//! [`CLIENT_ID_SECRET`].
//!
//! Blocking functions: to be called from the GPUI background executor.

use std::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::Deserialize;
use serde_json::{Value, json};

use crate::data::import::{ImportFormat, LineError, Parsed, gathered, rounded};
pub use crate::domain::links::url_encode;
use crate::domain::sync::Field;
use crate::domain::upload::{Answer, Change, Found, Problem, There};
use crate::domain::watchlist::{AnimeIds, Entry, Status};
use crate::services::limit::Limiter;
use crate::services::tls;
use crate::services::upload::{Failure, Job, ListWriter, Reply, call};

/// Secret vault key that holds the MAL Client ID.
pub const CLIENT_ID_SECRET: &str = "mal.client_id";
/// Vault key that holds the MAL Client Secret, if any (confidential applications; empty for "other
/// application" types).
pub const CLIENT_SECRET_SECRET: &str = "mal.client_secret";
/// Vault key that holds the MAL OAuth access token.
pub const ACCESS_TOKEN_SECRET: &str = "mal.access_token";
/// Vault key that holds the MAL OAuth refresh token.
pub const REFRESH_TOKEN_SECRET: &str = "mal.refresh_token";
/// Vault key that holds the MAL token expiry (Unix seconds).
pub const EXPIRES_AT_SECRET: &str = "mal.expires_at";

/// OAuth redirect URI registered in the MAL application (the same as in the old Teto): the browser
/// returns to it with `?code=…`.
pub const REDIRECT_URI: &str = "http://localhost:42429/callback";

/// MAL OAuth authorization URL, PKCE "plain" (challenge = verifier), as in the old Teto: its S256
/// path had proved unreliable.
pub fn authorize_url(client_id: &str, challenge: &str, state: &str) -> String {
    format!(
        "https://myanimelist.net/v1/oauth2/authorize?response_type=code&client_id={}&code_challenge={}&code_challenge_method=plain&redirect_uri={}&state={}",
        url_encode(client_id),
        url_encode(challenge),
        url_encode(REDIRECT_URI),
        url_encode(state),
    )
}

/// Tokens returned by the code exchange or by a refresh.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MalTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: Option<u64>,
}

/// Exchanges an authorization code for tokens (`POST /v1/oauth2/token`, form, as in the old Teto).
pub fn exchange_code(
    client_id: &str,
    client_secret: Option<&str>,
    code: &str,
    verifier: &str,
) -> Result<MalTokens, MalError> {
    let mut body = format!(
        "client_id={}&grant_type=authorization_code&code={}&code_verifier={}&redirect_uri={}",
        url_encode(client_id),
        url_encode(code),
        url_encode(verifier),
        url_encode(REDIRECT_URI),
    );
    if let Some(secret) = client_secret.filter(|s| !s.is_empty()) {
        body.push_str(&format!("&client_secret={}", url_encode(secret)));
    }
    let bytes = post_form("https://myanimelist.net/v1/oauth2/token", &body)?;
    parse_tokens(&bytes)
}

/// Refreshes a MAL token (`grant_type=refresh_token`, form).
pub fn refresh_tokens(
    client_id: &str,
    client_secret: Option<&str>,
    refresh_token: &str,
) -> Result<MalTokens, MalError> {
    let mut body = format!(
        "grant_type=refresh_token&client_id={}&refresh_token={}",
        url_encode(client_id),
        url_encode(refresh_token),
    );
    if let Some(secret) = client_secret.filter(|s| !s.is_empty()) {
        body.push_str(&format!("&client_secret={}", url_encode(secret)));
    }
    let bytes = post_form("https://myanimelist.net/v1/oauth2/token", &body)?;
    parse_tokens(&bytes)
}

fn parse_tokens(bytes: &[u8]) -> Result<MalTokens, MalError> {
    #[derive(Deserialize)]
    struct RawTokens {
        access_token: Option<String>,
        refresh_token: Option<String>,
        expires_in: Option<u64>,
    }
    let raw: RawTokens = serde_json::from_slice(bytes)
        .map_err(|_| MalError::Unavailable("unreadable MAL answer".into()))?;
    let access_token = raw
        .access_token
        .filter(|token| !token.is_empty())
        .ok_or_else(|| MalError::Unavailable("MAL answer without a token".into()))?;
    Ok(MalTokens {
        access_token,
        refresh_token: raw.refresh_token.filter(|token| !token.is_empty()),
        expires_in: raw.expires_in,
    })
}

/// Validates a MAL access token by requesting the current profile (`GET /users/@me` with
/// `Authorization: Bearer`, plus the Client ID in a header when it is known, as in the old Teto).
pub fn validate_with_token(
    access_token: &str,
    client_id: Option<&str>,
) -> Result<String, MalError> {
    let mut request = agent()
        .get(format!("{API_BASE}/users/@me"))
        .header("Authorization", format!("Bearer {access_token}"))
        .header("User-Agent", "teto");
    if let Some(client_id) = client_id.filter(|id| !id.is_empty()) {
        request = request.header("X-MAL-Client-ID", client_id);
    }
    LIMITER.wait();
    let mut response = request.call().map_err(map_error)?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|_| MalError::Unavailable("cannot read the answer".into()))?;
    parse_user(&bytes)
}

fn post_form(url: &str, body: &str) -> Result<Vec<u8>, MalError> {
    let mut response = agent()
        .post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("User-Agent", "teto")
        .send(body)
        .map_err(map_error)?;
    response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|_| MalError::Unavailable("cannot read the answer".into()))
}

/// MAL API v2.
const API_BASE: &str = "https://api.myanimelist.net/v2";
/// Maximum size accepted for validation JSON responses.
const MAX_BYTES: u64 = 64 * 1024;

/// Maximum size of a list page, and maximum number of pages requested.
const LIST_BYTES: u64 = 8 * 1024 * 1024;
const LIST_PAGES: usize = 50;
/// Fields requested for each anime in the list.
const LIST_FIELDS: &str =
    "num_episodes,list_status{start_date,finish_date,num_times_rewatched,comments}";

/// Fields requested for a single anime, before writing to it.
const ENTRY_FIELDS: &str =
    "num_episodes,my_list_status{start_date,finish_date,num_times_rewatched}";

/// MyAnimeList announces no limit: one request per second at most.
static LIMITER: Limiter = Limiter::new(Duration::from_secs(1), None);

/// MAL client errors. No message contains a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MalError {
    /// The key was refused by MAL (HTTP code of the refusal).
    Invalid(u16),
    /// The server could not be reached, or the response is unusable.
    Unavailable(String),
}

impl fmt::Display for MalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(code) => write!(f, "MAL API key refused (HTTP {code})"),
            Self::Unavailable(message) => write!(f, "cannot reach MyAnimeList: {message}"),
        }
    }
}

impl std::error::Error for MalError {}

fn agent() -> ureq::Agent {
    // Rustls + WebPKI roots, as for AniList: the native store of the GNU toolchain does not verify
    // every chain it encounters.
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .tls_config(tls::config())
        .build()
        .into()
}

/// An agent that returns error codes as responses, so as to read the wait they ask for, and that
/// follows no redirect: a write goes nowhere other than where it is addressed.
fn answering(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .max_redirects(0)
        .tls_config(tls::config())
        .build()
        .into()
}

#[derive(Deserialize)]
struct MalUser {
    name: String,
}

/// Validates a Client ID by requesting the profile of the current user (`GET /users/@me`) and
/// returns their MAL username.
pub fn validate(client_id: &str) -> Result<String, MalError> {
    let bytes = get(&format!("{API_BASE}/users/@me"), client_id, MAX_BYTES)?;
    parse_user(&bytes)
}

/// Downloads the bytes of an HTTPS image (bounded), for displaying the poster.
pub fn download_image(url: &str) -> Result<Vec<u8>, MalError> {
    if !url.starts_with("https://") {
        return Err(MalError::Unavailable("URL d'image non HTTPS".into()));
    }
    let mut response = agent()
        .get(url)
        .header("User-Agent", "teto")
        .call()
        .map_err(map_error)?;
    response
        .body_mut()
        .with_config()
        .limit(4 * 1024 * 1024)
        .read_to_vec()
        .map_err(|_| MalError::Unavailable("cannot read the picture".into()))
}

/// The whole anime list of the connected account, page by page.
pub fn anime_list(access_token: &str, client_id: Option<&str>) -> Result<Parsed, MalError> {
    let mut items = Vec::new();
    let mut next = Some(format!(
        "{API_BASE}/users/@me/animelist?fields={LIST_FIELDS}&limit=1000&nsfw=true"
    ));
    for _ in 0..LIST_PAGES {
        let Some(url) = next.take() else {
            break;
        };
        let mut request = agent()
            .get(&url)
            .header("Authorization", format!("Bearer {access_token}"))
            .header("User-Agent", "teto");
        if let Some(client_id) = client_id.filter(|id| !id.is_empty()) {
            request = request.header("X-MAL-Client-ID", client_id);
        }
        LIMITER.wait();
        let mut response = request.call().map_err(map_error)?;
        let bytes = response
            .body_mut()
            .with_config()
            .limit(LIST_BYTES)
            .read_to_vec()
            .map_err(|_| MalError::Unavailable("cannot read the answer".into()))?;
        let page = parse_list(&bytes)?;
        items.extend(page.0);
        next = page.1;
    }
    match next {
        // An incomplete list would make the rest look like it does not exist.
        Some(_) => Err(MalError::Unavailable("MAL list too long".into())),
        None => Ok(gathered(
            ImportFormat::MyAnimeList,
            items.iter().map(listed),
        )),
    }
}

/// A list page: its items and the address of the next one.
fn parse_list(bytes: &[u8]) -> Result<(Vec<Value>, Option<String>), MalError> {
    let mut page: Value = serde_json::from_slice(bytes)
        .map_err(|_| MalError::Unavailable("unreadable MAL answer".into()))?;
    let Value::Array(items) = page["data"].take() else {
        return Err(MalError::Unavailable("incomplete MAL answer".into()));
    };
    let next = match page["paging"]["next"].as_str() {
        // The token goes with this address: it must remain the API's own.
        Some(url) if url.starts_with(&format!("{API_BASE}/")) => Some(url.to_owned()),
        Some(_) => return Err(MalError::Unavailable("unexpected next page".into())),
        None => None,
    };
    Ok((items, next))
}

/// An anime from the list, as the API describes it.
fn listed(item: &Value) -> (String, Result<Entry, LineError>) {
    let (node, list) = (&item["node"], &item["list_status"]);
    let title = node["title"].as_str().unwrap_or_default().to_owned();
    let again = list["is_rewatching"].as_bool().unwrap_or(false);
    let status = match list["status"].as_str().unwrap_or_default() {
        _ if again => Ok(Status::Rewatching),
        "watching" => Ok(Status::Watching),
        "completed" => Ok(Status::Completed),
        "on_hold" => Ok(Status::OnHold),
        "dropped" => Ok(Status::Dropped),
        "plan_to_watch" => Ok(Status::Planned),
        other => Err(LineError::Status(other.to_owned())),
    };
    // A partial date (`2020-01`) does not designate a day: it is ignored.
    let day = |name: &str| list[name].as_str().and_then(|day| day.parse().ok());
    let entry = status.map(|status| Entry {
        title: title.clone(),
        ids: AnimeIds {
            mal: number(&node["id"]),
            ..AnimeIds::default()
        },
        status,
        progress: number(&list["num_episodes_watched"]).unwrap_or(0),
        total: number(&node["num_episodes"]).filter(|total| *total > 0),
        score: rounded(list["score"].as_f64().unwrap_or(0.) * 10.),
        started_on: day("start_date"),
        finished_on: day("finish_date"),
        rewatches: number(&list["num_times_rewatched"]).unwrap_or(0),
        notes: list["comments"].as_str().unwrap_or_default().to_owned(),
        updated_at: list["updated_at"]
            .as_str()
            .and_then(|at| at.parse::<jiff::Timestamp>().ok())
            .map_or(0, |at| at.as_millisecond()),
        ..Entry::default()
    });
    (title, entry.map(Entry::reconciled))
}

/// Gives a new token in place of the one MyAnimeList has just refused, or says why there is none.
pub type Renew = Box<dyn Fn(&str) -> Result<String, Failure> + Send>;

/// Writes to the list of the connected account.
///
/// The public documentation of `PUT /anime/{id}/my_list_status` names neither `start_date` nor
/// `finish_date`, but other applications send them. What the response does not say about them is
/// therefore not taken as an error.
pub struct Writer {
    base: String,
    token: Mutex<String>,
    renew: Renew,
    limiter: &'static Limiter,
    timeout: Duration,
}

impl Writer {
    pub fn new(token: String, renew: Renew) -> Self {
        Self::at(API_BASE, token, renew, &LIMITER)
    }

    /// The same, to another address: that of a fake service, for tests.
    pub(crate) fn at(base: &str, token: String, renew: Renew, limiter: &'static Limiter) -> Self {
        Self {
            base: base.to_owned(),
            token: Mutex::new(token),
            renew,
            limiter,
            timeout: Duration::from_secs(20),
        }
    }

    #[cfg(test)]
    pub(crate) fn within(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Makes the request with the token, and a second time with a new one if MyAnimeList refuses
    /// it. The Client ID is not attached: with it, a refused token could pass for an anonymous
    /// visit, where no entry is visible.
    fn ask(
        &self,
        calls: usize,
        request: impl Fn(&ureq::Agent, String) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Value, Failure> {
        let reply = self.reply(calls, request)?;
        serde_json::from_slice(&reply.body).map_err(|_| Problem::Garbled.into())
    }

    /// What [`Self::ask`] reads: a response that MyAnimeList does not refuse.
    fn reply(
        &self,
        calls: usize,
        request: impl Fn(&ureq::Agent, String) -> Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    ) -> Result<Reply, Failure> {
        let agent = answering(self.timeout);
        let token = || {
            let token = self.token.lock().unwrap_or_else(PoisonError::into_inner);
            token.clone()
        };
        let attempt = |token: &str| -> Result<Reply, Failure> {
            let reply = call(self.limiter, calls, || {
                request(&agent, format!("Bearer {token}"))
            })?;
            match reply.failure(reply.status) {
                Some(failure) => Err(failure),
                None => Ok(reply),
            }
        };
        let used = token();
        match attempt(&used) {
            Err(Failure {
                problem: Problem::SignIn,
                ..
            }) => {
                let fresh = (self.renew)(&used)?;
                self.token
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone_from(&fresh);
                attempt(&fresh)
            }
            other => other,
        }
    }
}

impl ListWriter for Writer {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let anime = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let url = format!("{}/anime/{anime}?fields={ENTRY_FIELDS}", self.base);
        let found = self.ask(2, |agent, bearer| {
            agent
                .get(&url)
                .header("Authorization", bearer)
                .header("User-Agent", "teto")
                .call()
        })?;
        let id = number(&found["id"]).ok_or(Problem::Garbled)?;
        let there = match &found["my_list_status"] {
            Value::Null => None,
            list => Some(there(list)?),
        };
        Ok(Found {
            ids: AnimeIds {
                mal: Some(id),
                ..AnimeIds::default()
            },
            total: number(&found["num_episodes"]).filter(|total| *total > 0),
            airing: false,
            there,
        })
    }

    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let anime = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let url = format!("{}/anime/{anime}/my_list_status", self.base);
        let form = form(change);
        let answer = self.ask(1, |agent, bearer| {
            agent
                .put(&url)
                .header("Authorization", bearer)
                .header("Content-Type", "application/x-www-form-urlencoded")
                .header("User-Agent", "teto")
                .send(form.as_str())
        })?;
        let told = |name: &str| !answer[name].is_null();
        let mut silent = Vec::new();
        if !told("start_date") || !told("finish_date") {
            silent.push(Field::Dates);
        }
        if !told("num_times_rewatched") {
            silent.push(Field::Rewatches);
        }
        Ok(Answer {
            entry: there(&answer)?.entry,
            silent,
            expected: None,
            page: None,
        })
    }

    /// The response has nothing to read: its code says everything.
    fn remove(&self, job: &Job) -> Result<(), Failure> {
        let anime = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let url = format!("{}/anime/{anime}/my_list_status", self.base);
        self.reply(1, |agent, bearer| {
            agent
                .delete(&url)
                .header("Authorization", bearer)
                .header("User-Agent", "teto")
                .call()
        })
        .map(|_| ())
    }
}

/// The list entry, as `my_list_status` describes it.
fn there(list: &Value) -> Result<There, Failure> {
    let (_, entry) = listed(&json!({ "node": {}, "list_status": list }));
    Ok(There {
        entry: entry.map_err(|_| Problem::Garbled)?,
        started: list["start_date"].is_string(),
        finished: list["finish_date"].is_string(),
        counted: true,
    })
}

/// The form of a change. A rewatch is a completed entry that carries `is_rewatching`, as the site
/// writes it: it never stops being completed.
fn form(change: &Change) -> String {
    let mut fields: Vec<(&str, String)> = Vec::new();
    if let Some(status) = change.status {
        let name = match status {
            Status::Watching => "watching",
            Status::Completed | Status::Rewatching => "completed",
            Status::OnHold => "on_hold",
            Status::Dropped => "dropped",
            Status::Planned => "plan_to_watch",
        };
        let again = status == Status::Rewatching;
        fields.push(("status", name.to_owned()));
        fields.push(("is_rewatching", again.to_string()));
    }
    let numbers = [
        ("score", change.score.map(|score| u32::from(score / 10))),
        ("num_watched_episodes", change.progress),
        ("num_times_rewatched", change.rewatches),
    ];
    fields.extend(
        numbers
            .into_iter()
            .filter_map(|(name, value)| Some((name, value?.to_string()))),
    );
    let days = [
        ("start_date", change.started_on),
        ("finish_date", change.finished_on),
    ];
    fields.extend(
        days.into_iter()
            .filter_map(|(name, day)| Some((name, day?.to_string()))),
    );
    fields
        .iter()
        .map(|(name, value)| format!("{name}={}", url_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn number(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn get(url: &str, client_id: &str, limit: u64) -> Result<Vec<u8>, MalError> {
    LIMITER.wait();
    let mut response = agent()
        .get(url)
        .header("X-MAL-CLIENT-ID", client_id)
        .header("User-Agent", "teto")
        .call()
        .map_err(map_error)?;
    response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| MalError::Unavailable("cannot read the answer".into()))
}

fn parse_user(bytes: &[u8]) -> Result<String, MalError> {
    let user: MalUser = serde_json::from_slice(bytes)
        .map_err(|_| MalError::Unavailable("unreadable MAL answer".into()))?;
    Ok(user.name)
}

fn map_error(error: ureq::Error) -> MalError {
    match error {
        ureq::Error::StatusCode(429) => {
            LIMITER.block(Duration::from_secs(60));
            MalError::Unavailable("too many requests, try again in a few minutes".into())
        }
        ureq::Error::StatusCode(code) if code >= 500 => {
            MalError::Unavailable(format!("the service answers HTTP {code}"))
        }
        ureq::Error::StatusCode(code) => MalError::Invalid(code),
        // Do not copy the message of `ureq` (it may contain the URL): only the category, which
        // contains no secret.
        ureq::Error::Timeout(_) => {
            MalError::Unavailable("MyAnimeList took too long to answer".into())
        }
        ureq::Error::Io(error) => {
            MalError::Unavailable(format!("MyAnimeList network error ({:?})", error.kind()))
        }
        error if tls::refused(&error) => MalError::Unavailable("MyAnimeList TLS refused".into()),
        _ => MalError::Unavailable("cannot connect to MyAnimeList".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_the_list_gives_its_anime_and_the_next_page() {
        let (items, next) = parse_list(
            br#"{"data":[
                {"node":{"id":5,"title":"Some Show","num_episodes":12},
                 "list_status":{"status":"completed","score":8,"num_episodes_watched":12,
                  "is_rewatching":false,"updated_at":"2026-01-02T03:04:05+00:00",
                  "start_date":"2025-12-01","finish_date":"2026-01","num_times_rewatched":1}},
                {"node":{"id":6,"title":"Odd"},"list_status":{"status":"new_kind"}}],
              "paging":{"next":"https://api.myanimelist.net/v2/users/@me/animelist?offset=2"}}"#,
        )
        .expect("page");
        assert!(next.is_some_and(|url| url.ends_with("offset=2")));
        let (_, entry) = listed(&items[0]);
        let entry = entry.expect("entry");
        assert_eq!((entry.ids.mal, entry.status), (Some(5), Status::Completed));
        assert_eq!((entry.progress, entry.score), (12, Some(80)));
        assert_eq!(entry.started_on, "2025-12-01".parse().ok());
        assert_eq!((entry.finished_on, entry.rewatches), (None, 1));
        assert_eq!(entry.updated_at, 1_767_323_045_000);
        assert!(listed(&items[1]).1.is_err());
    }

    #[test]
    fn the_token_never_follows_a_next_page_elsewhere() {
        let page = br#"{"data":[],"paging":{"next":"https://api.myanimelist.net.evil.net/v2/x"}}"#;
        assert!(parse_list(page).is_err());
        assert!(parse_list(b"{}").is_err());
    }

    #[test]
    fn user_response_parses_username() {
        let parsed =
            parse_user(br#"{"id":123,"name":"Alice","picture":"x"}"#).expect("a valid profile");
        assert_eq!(parsed, "Alice");
    }

    #[test]
    fn tokens_response_parses_access_and_refresh() {
        let parsed = parse_tokens(
            br#"{"access_token":"a-token","refresh_token":"r-token","expires_in":2678400,"token_type":"Bearer"}"#,
        )
        .expect("tokens");
        assert_eq!(parsed.access_token, "a-token");
        assert_eq!(parsed.refresh_token.as_deref(), Some("r-token"));
        assert_eq!(parsed.expires_in, Some(2678400));
    }

    #[test]
    fn authorize_url_carries_pkce_plain_challenge() {
        let url = authorize_url("mon-client", "the-verifier", "a-state");
        assert!(url.starts_with("https://myanimelist.net/v1/oauth2/authorize?"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("client_id=mon-client"));
        assert!(url.contains("code_challenge=the-verifier"));
        assert!(url.contains("code_challenge_method=plain"));
        assert!(url.contains("state=a-state"));
        assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A42429%2Fcallback"));
    }

    #[test]
    fn url_encode_escapes_reserved_bytes() {
        assert_eq!(url_encode("a b:c/d"), "a%20b%3Ac%2Fd");
        assert_eq!(url_encode("abc-DEF_123.~"), "abc-DEF_123.~");
    }
}
