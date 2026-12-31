//! AniList client (GraphQL). The only write is that of [`Writer`].
//!
//! The "API key" is the AniList personal access token, sent in the `Authorization: Bearer …`
//! header; never in the URL or the body of the request, and never logged. It is stored encrypted by
//! the platform vault (DPAPI), under the key [`ACCESS_TOKEN_SECRET`].
//!
//! Blocking functions: call them from the GPUI background executor.

use std::cell::Cell;
use std::fmt;
use std::time::Duration;

use jiff::civil::Date;
use serde_json::{Map, Value, json};

use crate::data::import::{Parsed, ani_entry, ani_list};
use crate::domain::cast::{Cast, VoiceActor};
use crate::domain::spoken::Language;
use crate::domain::upload::{Answer, Change, Found, Problem, There};
use crate::domain::watchlist::{AnimeIds, Status};
use crate::services::limit::Limiter;
use crate::services::tls;
use crate::services::upload::{Failure, Job, ListWriter, call};

/// Key of the secret vault that holds the AniList access token.
pub const ACCESS_TOKEN_SECRET: &str = "anilist.token";
/// Vault key that holds the Client ID of the AniList application.
pub const CLIENT_ID_SECRET: &str = "anilist.client_id";
/// Vault key that holds the Client Secret of the AniList application.
pub const CLIENT_SECRET_SECRET: &str = "anilist.client_secret";

/// OAuth redirect URI registered in the AniList application: the browser comes back to it with
/// `?code=…` after approval.
pub const REDIRECT_URI: &str = "http://localhost:42429/callback";

/// AniList OAuth authorization URL (code flow: the token is then exchanged with the Client Secret,
/// never exposed in the browser). Percent-encoded parameters, as in the old Teto.
pub fn authorize_url(client_id: &str, state: &str) -> String {
    format!(
        "https://anilist.co/api/v2/oauth/authorize?client_id={}&redirect_uri={}&response_type=code&state={}",
        crate::services::mal::url_encode(client_id),
        crate::services::mal::url_encode(REDIRECT_URI),
        crate::services::mal::url_encode(state),
    )
}

/// Exchanges an authorization code for an access token (`POST /api/v2/oauth/token`), with the
/// application's Client Secret.
pub fn exchange_code(
    client_id: &str,
    client_secret: &str,
    code: &str,
) -> Result<String, AniListError> {
    let body = json!({
        "grant_type": "authorization_code",
        "client_id": client_id,
        "client_secret": client_secret,
        "redirect_uri": REDIRECT_URI,
        "code": code,
    })
    .to_string();
    let mut response = agent()
        .post("https://anilist.co/api/v2/oauth/token")
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .send(body)
        .map_err(map_error)?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|_| AniListError::Unavailable("cannot read the answer".into()))?;
    parse_token(&bytes)
}

fn parse_token(bytes: &[u8]) -> Result<String, AniListError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| AniListError::Unavailable("unreadable AniList answer".into()))?;
    value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| AniListError::Unavailable("AniList answer without a token".into()))
}

/// AniList GraphQL endpoint.
const GRAPHQL_URL: &str = "https://graphql.anilist.co";
/// Maximum size accepted for JSON responses.
const MAX_BYTES: u64 = 1024 * 1024;

/// Maximum size of one piece of the list, and at most this many pieces.
const LIST_BYTES: u64 = 8 * 1024 * 1024;
const LIST_CHUNKS: u32 = 50;
/// An account's anime list, piece by piece, scores out of one hundred.
const LIST_QUERY: &str = "query ($user: Int, $chunk: Int) {
  MediaListCollection(userId: $user, type: ANIME, chunk: $chunk, perChunk: 500) {
    hasNextChunk
    lists { entries {
      mediaId status progress repeat notes updatedAt
      score(format: POINT_100)
      startedAt { year month day }
      completedAt { year month day }
      media { idMal episodes title { romaji english native } }
    } }
  }
}";

/// An anime and its place in the account's list. `Viewer` is requested with it: a token that is no
/// longer recognized gives an error, not a missing entry.
const ENTRY_QUERY: &str = "query ($id: Int) {
  Viewer { id }
  Media(id: $id, type: ANIME) {
    id idMal episodes
    mediaListEntry { id ";
/// Removes an entry from the account's list, by its own number.
const REMOVAL: &str = "mutation ($id: Int) { DeleteMediaListEntry(id: $id) { deleted } }";
/// The fields of an entry, read before a write and returned by it.
const ENTRY_FIELDS: &str = "mediaId status progress repeat updatedAt \
     score(format: POINT_100) \
     startedAt { year month day } completedAt { year month day }";

/// AniList announces 30 requests per minute (90 normally) and blocks for a while anyone who exceeds
/// them: some remain for a browser open on the site.
static LIMITER: Limiter = Limiter::new(Duration::from_millis(250), Some(24));

/// AniList client errors. No message contains a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AniListError {
    /// The token was refused by AniList (HTTP code of the refusal).
    Invalid(u16),
    /// The server could not be reached, or the response is unusable.
    Unavailable(String),
}

impl fmt::Display for AniListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(code) => write!(f, "AniList token refused (HTTP {code})"),
            Self::Unavailable(message) => write!(f, "cannot reach AniList: {message}"),
        }
    }
}

impl std::error::Error for AniListError {}

fn agent() -> ureq::Agent {
    // Native TLS verified by the platform's store. With ureq's default root (the WebPKI bundle
    // imposed on native-tls), the certificate chain of graphql.anilist.co and of the posters' CDN
    // is refused ("unable to find any user-specified roots in the final cert chain"): neither the
    // AniList API nor its posters were responding.
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .tls_config(tls::system_roots())
        .build()
        .into()
}

/// Validates a token by requesting the profile of the current account (`Viewer`) and returns its
/// AniList name.
pub fn validate(token: &str) -> Result<String, AniListError> {
    let data = graphql(Some(token), "query { Viewer { id name } }", json!({}))?;
    let name = data
        .get("Viewer")
        .and_then(|viewer| viewer.get("name"))
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
        .ok_or_else(|| AniListError::Unavailable("incomplete AniList answer".into()))?;
    Ok(name.to_owned())
}

/// The whole anime list of the connected account.
pub fn anime_list(token: &str) -> Result<Parsed, AniListError> {
    let viewer = graphql(Some(token), "query { Viewer { id } }", json!({}))?;
    let user = viewer["Viewer"]["id"]
        .as_u64()
        .ok_or_else(|| AniListError::Unavailable("incomplete AniList answer".into()))?;
    let mut lists = Vec::new();
    for chunk in 1..=LIST_CHUNKS {
        let mut data = graphql_within(
            Some(token),
            LIST_QUERY,
            json!({ "user": user, "chunk": chunk }),
            LIST_BYTES,
        )?;
        let collection = &mut data["MediaListCollection"];
        let Value::Array(part) = collection["lists"].take() else {
            return Err(AniListError::Unavailable(
                "incomplete AniList answer".into(),
            ));
        };
        lists.extend(part);
        if collection["hasNextChunk"].as_bool() != Some(true) {
            // The request asks for scores out of one hundred, whatever the account's scale.
            let scale = json!({ "user": { "mediaListOptions": { "scoreFormat": "POINT_100" } } });
            return Ok(ani_list(&scale, &lists));
        }
    }
    // An incomplete list would make the rest look like it does not exist.
    Err(AniListError::Unavailable("AniList list too long".into()))
}

/// Fetches the poster URL (large cover image) of an AniList anime, without authentication (public
/// data).
pub fn cover_url(anilist_id: u32) -> Result<Option<String>, AniListError> {
    let data = graphql(
        None,
        "query ($id: Int) { Media(id: $id, type: ANIME) { coverImage { extraLarge } } }",
        json!({ "id": anilist_id }),
    )?;
    let url = data
        .get("Media")
        .and_then(|media| media.get("coverImage"))
        .and_then(|cover| cover.get("extraLarge"))
        .and_then(Value::as_str);
    Ok(url.filter(|url| !url.is_empty()).map(str::to_owned))
}

/// AniList gives at most 25 characters per page. Beyond four pages, they are extras.
const CAST_PAGES: u32 = 4;
/// `voiceActors(language: …)` cannot request Chinese voices, which `languageV2` names: so all
/// languages come together, and changing them no longer requires anything.
const CAST_QUERY: &str = "query ($id: Int, $mal: Int, $page: Int) {
  Media(id: $id, idMal: $mal, type: ANIME) {
    countryOfOrigin
    characters(sort: [ROLE, RELEVANCE, ID], page: $page, perPage: 25) {
      pageInfo { hasNextPage }
      edges {
        node { name { full alternative } }
        voiceActors(sort: [RELEVANCE, ID]) {
          id languageV2 name { full } image { medium }
        }
      }
    }
  }
}";

/// The voice actors of an anime, without authentication (public data). The AniList identifier is
/// used first, then the MyAnimeList one. An empty list means none is known.
pub fn voice_actors(anilist_id: Option<u32>, mal_id: Option<u32>) -> Result<Cast, AniListError> {
    // Almost all anime are Japanese, and AniList states the country of the others.
    let mut found = Cast {
        original: Language::Japanese,
        actors: Vec::new(),
        characters: Vec::new(),
        dubs_page: None,
    };
    for page in 1..=CAST_PAGES {
        // A missing identifier is omitted: `null` would find nothing.
        let variables = match (anilist_id, mal_id) {
            (Some(id), _) => json!({ "id": id, "page": page }),
            (None, Some(id)) => json!({ "mal": id, "page": page }),
            (None, None) => return Ok(found),
        };
        let data = match graphql(None, CAST_QUERY, variables) {
            Err(AniListError::Invalid(404)) => return Ok(found),
            answer => answer?,
        };
        if let Some(language) = original_language(&data["Media"]) {
            found.original = language;
        }
        let cast = &data["Media"]["characters"];
        add_cast(&mut found.actors, cast);
        found.characters.extend(names_of(cast));
        if cast["pageInfo"]["hasNextPage"].as_bool() != Some(true) {
            break;
        }
    }
    Ok(found)
}

/// The original language of a work, by the country where it was made.
fn original_language(media: &Value) -> Option<Language> {
    media["countryOfOrigin"]
        .as_str()
        .and_then(Language::of_country)
}

/// All the names of each character on a page, in its order.
fn names_of(cast: &Value) -> impl Iterator<Item = Vec<String>> {
    cast["edges"].as_array().into_iter().flatten().map(|edge| {
        let name = &edge["node"]["name"];
        let others = name["alternative"].as_array().into_iter().flatten();
        std::iter::once(&name["full"])
            .chain(others)
            .filter_map(Value::as_str)
            .filter(|name| !name.trim().is_empty())
            .map(str::to_owned)
            .collect()
    })
}

/// Adds a page of characters. A voice actor of several characters is only listed once.
fn add_cast(actors: &mut Vec<VoiceActor>, cast: &Value) {
    let text = |value: &Value| {
        let text = value.as_str().map(str::trim).unwrap_or_default();
        (!text.is_empty()).then(|| text.to_owned())
    };
    for edge in cast["edges"].as_array().into_iter().flatten() {
        let character = text(&edge["node"]["name"]["full"]);
        for voice in edge["voiceActors"].as_array().into_iter().flatten() {
            let id = voice["id"].as_u64().and_then(|id| u32::try_from(id).ok());
            let (Some(id), Some(name)) = (id, text(&voice["name"]["full"])) else {
                continue;
            };
            let place = match actors.iter().position(|actor| actor.id == id) {
                Some(place) => place,
                None => {
                    actors.push(VoiceActor {
                        id,
                        name,
                        language: voice["languageV2"].as_str().and_then(Language::read),
                        portrait: text(&voice["image"]["medium"])
                            .filter(|url| url.starts_with("https://")),
                        characters: Vec::new(),
                        page: staff_page(id),
                    });
                    actors.len() - 1
                }
            };
            let characters = &mut actors[place].characters;
            if let Some(character) = character.clone().filter(|name| !characters.contains(name)) {
                characters.push(character);
            }
        }
    }
}

/// The address of a voice actor's page.
fn staff_page(id: u32) -> String {
    format!("https://anilist.co/staff/{id}")
}

/// Downloads the bytes of an HTTPS image (bounded), for displaying the poster.
pub fn download_image(url: &str) -> Result<Vec<u8>, AniListError> {
    if !url.starts_with("https://") {
        return Err(AniListError::Unavailable("URL d'image non HTTPS".into()));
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
        .map_err(|_| AniListError::Unavailable("cannot read the picture".into()))
}

fn graphql(token: Option<&str>, query: &str, variables: Value) -> Result<Value, AniListError> {
    graphql_within(token, query, variables, MAX_BYTES)
}

fn graphql_within(
    token: Option<&str>,
    query: &str,
    variables: Value,
    limit: u64,
) -> Result<Value, AniListError> {
    let body = json!({ "query": query, "variables": variables }).to_string();
    let mut request = agent()
        .post(GRAPHQL_URL)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json");
    if let Some(token) = token {
        request = request.header("Authorization", format!("Bearer {token}"));
    }
    LIMITER.wait();
    let mut response = request.send(body).map_err(map_error)?;
    let bytes = response
        .body_mut()
        .with_config()
        .limit(limit)
        .read_to_vec()
        .map_err(|_| AniListError::Unavailable("cannot read the answer".into()))?;
    parse_graphql(&bytes)
}

fn parse_graphql(bytes: &[u8]) -> Result<Value, AniListError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| AniListError::Unavailable("unreadable AniList answer".into()))?;
    if let Some(errors) = value.get("errors").and_then(Value::as_array)
        && let Some(first) = errors.first()
    {
        let message = first
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("AniList error");
        return Err(AniListError::Unavailable(message.to_owned()));
    }
    value
        .get("data")
        .cloned()
        .ok_or_else(|| AniListError::Unavailable("incomplete AniList answer".into()))
}

/// Writes to the connected account's list.
pub struct Writer {
    url: String,
    token: String,
    limiter: &'static Limiter,
    /// The number of the entry that `find` has just seen, which is not the anime's number.
    entry: Cell<Option<u64>>,
}

impl Writer {
    pub fn new(token: String) -> Self {
        Self::at(GRAPHQL_URL, token, &LIMITER)
    }

    /// The same, toward another address: that of a fake service, for tests.
    pub(crate) fn at(url: &str, token: String, limiter: &'static Limiter) -> Self {
        Self {
            url: url.to_owned(),
            token,
            limiter,
            entry: Cell::new(None),
        }
    }

    /// The data of a response. AniList writes its errors in the response, sometimes with code 200,
    /// and a refused token with code 400.
    fn ask(&self, calls: usize, query: &str, variables: Value) -> Result<Value, Failure> {
        // Like `agent`, but error codes are responses to read, and a write follows no redirect.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .max_redirects(0)
            .tls_config(tls::system_roots())
            .build()
            .into();
        let body = json!({ "query": query, "variables": variables }).to_string();
        let reply = call(self.limiter, calls, || {
            agent
                .post(&self.url)
                .header("Content-Type", "application/json")
                .header("Accept", "application/json")
                .header("Authorization", format!("Bearer {}", self.token))
                .send(body.as_str())
        })?;
        let answer = serde_json::from_slice::<Value>(&reply.body).unwrap_or_default();
        if let Some(error) = answer["errors"].get(0) {
            let message = error["message"].as_str().unwrap_or_default();
            if message.eq_ignore_ascii_case("invalid token") {
                return Err(Problem::SignIn.into());
            }
            let status = error["status"]
                .as_u64()
                .and_then(|status| u16::try_from(status).ok())
                .filter(|status| *status >= 400)
                .unwrap_or_else(|| reply.status.max(400));
            return Err(reply
                .failure(status)
                .unwrap_or_else(|| Problem::Garbled.into()));
        }
        if let Some(failure) = reply.failure(reply.status) {
            return Err(failure);
        }
        match &answer["data"] {
            Value::Object(_) => Ok(answer["data"].clone()),
            _ => Err(Problem::Garbled.into()),
        }
    }
}

impl ListWriter for Writer {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let anime = job.entry.ids.anilist.ok_or(Problem::Unknown)?;
        let query = format!("{ENTRY_QUERY}{ENTRY_FIELDS} }} }} }}");
        let data = self.ask(2, &query, json!({ "id": anime }))?;
        if data["Viewer"]["id"].as_u64().is_none() {
            return Err(Problem::SignIn.into());
        }
        let media = &data["Media"];
        let number = |value: &Value| value.as_u64().and_then(|n| u32::try_from(n).ok());
        let id = number(&media["id"]).ok_or(Problem::Garbled)?;
        self.entry.set(media["mediaListEntry"]["id"].as_u64());
        let there = match media.get("mediaListEntry") {
            // Without the requested field, the response does not say that the entry is missing.
            None => return Err(Problem::Garbled.into()),
            Some(Value::Null) => None,
            Some(entry) => Some(there(entry)?),
        };
        Ok(Found {
            ids: AnimeIds {
                anilist: Some(id),
                mal: number(&media["idMal"]),
                ..AnimeIds::default()
            },
            total: number(&media["episodes"]).filter(|total| *total > 0),
            airing: false,
            there,
        })
    }

    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let anime = job.entry.ids.anilist.ok_or(Problem::Unknown)?;
        let (query, variables) = mutation(anime, change);
        let data = self.ask(1, &query, variables)?;
        Ok(Answer {
            entry: there(&data["SaveMediaListEntry"])?.entry,
            silent: Vec::new(),
            expected: None,
            page: None,
        })
    }

    fn remove(&self, _: &Job) -> Result<(), Failure> {
        let entry = self.entry.take().ok_or(Problem::Garbled)?;
        let data = self.ask(1, REMOVAL, json!({ "id": entry }))?;
        match data["DeleteMediaListEntry"]["deleted"].as_bool() {
            Some(true) => Ok(()),
            _ => Err(Problem::Garbled.into()),
        }
    }
}

fn there(entry: &Value) -> Result<There, Failure> {
    let dated = |name: &str| entry[name]["year"].is_number();
    Ok(There {
        started: dated("startedAt"),
        finished: dated("completedAt"),
        counted: true,
        // Scores are requested out of one hundred, whatever the account's scale.
        entry: ani_entry(entry, 1.).1.map_err(|_| Problem::Garbled)?,
    })
}

/// The mutation that writes `change`, and its variables. Only the arguments that change are named
/// here: a `null` argument could empty what the service has.
fn mutation(anime: u32, change: &Change) -> (String, Value) {
    let day = |day: Date| json!({ "year": day.year(), "month": day.month(), "day": day.day() });
    let status = change.status.map(|status| {
        json!(match status {
            Status::Watching => "CURRENT",
            Status::Rewatching => "REPEATING",
            Status::Completed => "COMPLETED",
            Status::OnHold => "PAUSED",
            Status::Dropped => "DROPPED",
            Status::Planned => "PLANNING",
        })
    });
    let arguments = [
        ("mediaId", "Int", Some(json!(anime))),
        ("status", "MediaListStatus", status),
        ("progress", "Int", change.progress.map(|seen| json!(seen))),
        ("scoreRaw", "Int", change.score.map(|score| json!(score))),
        ("repeat", "Int", change.rewatches.map(|count| json!(count))),
        ("startedAt", "FuzzyDateInput", change.started_on.map(day)),
        ("completedAt", "FuzzyDateInput", change.finished_on.map(day)),
    ];
    let mut variables = Map::new();
    let (mut declared, mut passed) = (Vec::new(), Vec::new());
    for (name, kind, value) in arguments {
        if let Some(value) = value {
            declared.push(format!("${name}: {kind}"));
            passed.push(format!("{name}: ${name}"));
            variables.insert(name.to_owned(), value);
        }
    }
    let query = format!(
        "mutation ({}) {{ SaveMediaListEntry({}) {{ {ENTRY_FIELDS} }} }}",
        declared.join(", "),
        passed.join(", ")
    );
    (query, Value::Object(variables))
}

fn map_error(error: ureq::Error) -> AniListError {
    match error {
        ureq::Error::StatusCode(429) => {
            LIMITER.block(Duration::from_secs(60));
            AniListError::Unavailable("too many requests, try again in a minute".into())
        }
        ureq::Error::StatusCode(code) if code >= 500 => {
            AniListError::Unavailable(format!("the service answers HTTP {code}"))
        }
        ureq::Error::StatusCode(code) => AniListError::Invalid(code),
        // Do not copy the `ureq` message (it may contain the URL): only the category, which
        // contains no secret.
        ureq::Error::Timeout(_) => {
            AniListError::Unavailable("AniList took too long to answer".into())
        }
        ureq::Error::Io(error) => {
            AniListError::Unavailable(format!("AniList network error ({:?})", error.kind()))
        }
        error if tls::refused(&error) => AniListError::Unavailable("AniList TLS refused".into()),
        _ => AniListError::Unavailable("cannot connect to AniList".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_actor_is_listed_once_with_every_character() {
        let voice = |id: u32, name: &str| {
            json!({
                "id": id,
                "name": { "full": name },
                "image": { "medium": "https://pictures.example/a.jpg" },
            })
        };
        let edge = |character: &str, voices: Vec<Value>| json!({ "node": { "name": { "full": character } }, "voiceActors": voices });
        let mut actors = Vec::new();
        for page in [
            json!({ "edges": [edge("Lead", vec![voice(1, "Ann")]), edge("Friend", vec![])] }),
            json!({ "edges": [
                edge("Rival", vec![voice(2, "Bo"), voice(1, "Ann")]),
                edge("Nameless", vec![voice(3, "")]),
            ] }),
            Value::Null,
        ] {
            add_cast(&mut actors, &page);
        }
        let read: Vec<_> = actors
            .iter()
            .map(|actor| (actor.name.as_str(), actor.characters.join(", ")))
            .collect();
        assert_eq!(
            read,
            [
                ("Ann", "Lead, Rival".to_owned()),
                ("Bo", "Rival".to_owned())
            ]
        );
    }

    /// The voice actors request, on a public anime and without an account.
    #[test]
    #[ignore = "asks the real AniList API"]
    fn the_cast_query_is_accepted_by_the_service() {
        let by_id = voice_actors(Some(1), None).expect("voice actors");
        println!(
            "{} voice actors, {:?} among them",
            by_id.actors.len(),
            by_id.actors.first()
        );
        assert_eq!(by_id.original, Language::Japanese);
        assert!(by_id.of(Language::Japanese).next().is_some());
        assert_eq!(voice_actors(None, Some(1)).expect("voice actors"), by_id);
    }

    #[test]
    fn a_chinese_anime_has_chinese_voices_though_no_filter_names_them() {
        let voice = |id: u32, language: &str| json!({ "id": id, "languageV2": language, "name": { "full": format!("V{id}") } });
        let media = json!({
            "countryOfOrigin": "CN",
            "characters": { "edges": [{
                "node": { "name": { "full": "Lead" } },
                "voiceActors": [voice(1, "Japanese"), voice(2, "Chinese"), voice(3, "Klingon")],
            }] },
        });
        let mut cast = Cast {
            original: original_language(&media).expect("a country"),
            actors: Vec::new(),
            characters: Vec::new(),
            dubs_page: None,
        };
        add_cast(&mut cast.actors, &media["characters"]);
        let of = |language| cast.of(language).map(|actor| actor.id).collect::<Vec<_>>();
        assert_eq!(cast.original, Language::Chinese);
        assert_eq!(of(Language::Chinese), [2]);
        assert_eq!(of(Language::Japanese), [1]);
        assert!(of(Language::French).is_empty());
    }

    /// The list request, on a public profile and without an account.
    #[test]
    #[ignore = "asks the real AniList API"]
    fn the_list_query_is_accepted_by_the_service() {
        let reviews = graphql(
            None,
            "query { Page(perPage: 10) { reviews(mediaType: ANIME, sort: ID) { userId } } }",
            json!({}),
        )
        .expect("critical");
        let data = reviews["Page"]["reviews"]
            .as_array()
            .expect("critical")
            .iter()
            .map(|review| json!({ "user": review["userId"], "chunk": 1 }))
            .find_map(|user| graphql_within(None, LIST_QUERY, user, LIST_BYTES).ok())
            .expect("a public profile");
        let collection = &data["MediaListCollection"];
        assert!(collection["hasNextChunk"].is_boolean());
        let lists = collection["lists"].as_array().expect("lists");
        let scale = json!({ "user": { "mediaListOptions": { "scoreFormat": "POINT_100" } } });
        let parsed = ani_list(&scale, lists);
        println!(
            "{} read, {} refused, {} scored",
            parsed.entries.len(),
            parsed.refused.len(),
            parsed.entries.iter().filter(|e| e.score.is_some()).count()
        );
        assert!(!parsed.entries.is_empty());
        assert!(parsed.entries.iter().all(|e| e.ids.anilist.is_some()));
    }

    #[test]
    fn viewer_response_parses_name() {
        let data = parse_graphql(br#"{"data":{"Viewer":{"id":7,"name":"Alice"}}}"#)
            .expect("a valid answer");
        let name = data
            .get("Viewer")
            .and_then(|viewer| viewer.get("name"))
            .and_then(Value::as_str)
            .expect("a name");
        assert_eq!(name, "Alice");
    }

    #[test]
    fn graphql_errors_become_unavailable() {
        let error =
            parse_graphql(br#"{"errors":[{"message":"Invalid token"}]}"#).expect_err("an error");
        assert_eq!(error, AniListError::Unavailable("Invalid token".into()));
    }

    #[test]
    fn token_response_parses_access_token() {
        let token =
            parse_token(br#"{"access_token":"a-token","token_type":"Bearer"}"#).expect("a token");
        assert_eq!(token, "a-token");
    }

    #[test]
    fn authorize_url_carries_client_redirect_and_state() {
        let url = authorize_url("mon-client", "a-state");
        assert!(url.starts_with("https://anilist.co/api/v2/oauth/authorize?"));
        assert!(url.contains("client_id=mon-client"));
        assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A42429%2Fcallback"));
        assert!(url.contains("response_type=code"));
        assert!(url.contains("state=a-state"));
    }

    #[test]
    fn cover_response_parses_extra_large() {
        let data = parse_graphql(
            br#"{"data":{"Media":{"coverImage":{"extraLarge":"https://s4.anilist.co/file/anilistcdn/media/anime/cover/large/bx41491.jpg"}}}}"#,
        )
        .expect("a valid answer");
        let url = data
            .get("Media")
            .and_then(|media| media.get("coverImage"))
            .and_then(|cover| cover.get("extraLarge"))
            .and_then(Value::as_str)
            .expect("a poster");
        assert!(url.starts_with("https://"));
    }
}
