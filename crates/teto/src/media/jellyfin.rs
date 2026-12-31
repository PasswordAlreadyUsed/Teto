//! Jellyfin detection source.
//!
//! The server is queried via `GET /Sessions?activeWithinSeconds=90`, as in the old Teto. Only the
//! sessions in progress (`NowPlayingItem`) of type `Episode` or `Movie` are kept; paused sessions
//! and other users are ignored according to the settings.
//!
//! The API key is sent in the `MediaBrowser` authorization header (and `X-Emby-Token` for older
//! servers), never in the URL: a network error can therefore not copy it into a message.
//!
//! Since Jellyfin 12, the historical authentication (`X-Emby-Token` alone, `?api_key=`) is refused
//! when `EnableLegacyAuthorization` is disabled: the server then answers 401 even though the key is
//! valid. The header `Authorization: MediaBrowser Client=…, Token=…` remains accepted by all recent
//! versions and does not put the key in the URL.
//!
//! The optional `anime` filter first checks the tags of the item, then, as a fallback, the tags of
//! the series or the film via `/Users/{UserId}/Items/{Id}`.
//!
//! All functions of this module are blocking and must be called from the GPUI background executor.

use std::collections::HashMap;
use std::time::Duration;

use crate::domain::spoken::{Language, Spoken};
use crate::domain::title::clean_detected_title;
use crate::services::tls;
use serde::Deserialize;

/// Maximum size of the `/Sessions` response (a few tens of KB in practice, even on a shared
/// server).
const MAX_SESSIONS_BYTES: u64 = 4 * 1024 * 1024;
/// Maximum size of the fallback `/Items/{Id}` response.
const MAX_ITEM_BYTES: u64 = 1024 * 1024;
/// Redirects followed on the same server before giving up.
const MAX_REDIRECTS: usize = 3;
/// Maximum number of Jellyfin items remembered (tags and identifiers).
const MAX_ITEM_CACHE: usize = 512;

/// Teto is only for anime: the `anime` tag (or an AniList/AniDB identifier) is therefore **always**
/// required to keep a playback, and this setting is not exposed in the interface.
///
/// Forks: if you repurpose Teto to track something other than anime, this is where the default
/// value must be changed (and a switch must be exposed again in the settings, Jellyfin card). The
/// field stays in the configuration format for compatibility.
pub const REQUIRE_ANIME_TAG: bool = true;

/// Persisted settings of the Jellyfin source.
///
/// The API key is not part of this structure: it is stored separately, encrypted by the platform
/// vault.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct JellyfinSettings {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default)]
    pub server_url: String,
    /// Jellyfin user name to follow; empty = all users.
    #[serde(default)]
    pub user_filter: String,
    /// Require the `anime` tag to keep a playback. Fixed to [`REQUIRE_ANIME_TAG`] by the interface
    /// (see the constant).
    #[serde(default = "default_require_anime_tag")]
    pub require_anime_tag: bool,
    /// Server polling interval, in seconds
    /// ([`POLL_INTERVAL_MIN_SECS`]..=[`POLL_INTERVAL_MAX_SECS`]).
    #[serde(default = "default_poll_interval_secs")]
    pub poll_interval_secs: u32,
    /// Minimum percentage of the work to have watched to count it as seen; 0 = no threshold.
    #[serde(default)]
    pub min_progress_percent: u32,
    /// Alternative: minimum watched minutes; 0 = disabled.
    #[serde(default)]
    pub min_progress_minutes: u32,
}

fn default_require_anime_tag() -> bool {
    REQUIRE_ANIME_TAG
}

fn default_poll_interval_secs() -> u32 {
    DEFAULT_POLL_INTERVAL_SECS
}

/// Default polling interval, in seconds.
pub const DEFAULT_POLL_INTERVAL_SECS: u32 = 5;
/// Accepted bounds for the polling interval (seconds).
pub const POLL_INTERVAL_MIN_SECS: u32 = 2;
pub const POLL_INTERVAL_MAX_SECS: u32 = 60;
/// Bounds of the minimum watched percentage.
pub const MIN_PROGRESS_PERCENT_MAX: u32 = 100;
/// Bound of the minimum watched minutes.
pub const MIN_PROGRESS_MINUTES_MAX: u32 = 240;

impl Default for JellyfinSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            server_url: String::new(),
            user_filter: String::new(),
            require_anime_tag: REQUIRE_ANIME_TAG,
            poll_interval_secs: DEFAULT_POLL_INTERVAL_SECS,
            min_progress_percent: 0,
            min_progress_minutes: 0,
        }
    }
}

impl JellyfinSettings {
    /// Effective polling interval (bounds guaranteed).
    pub fn poll_interval(&self) -> Duration {
        Duration::from_secs(u64::from(
            self.poll_interval_secs
                .clamp(POLL_INTERVAL_MIN_SECS, POLL_INTERVAL_MAX_SECS),
        ))
    }

    /// True if the source is enabled and has a URL and a key.
    pub fn is_ready(&self, api_key: Option<&str>) -> bool {
        self.enabled
            && !self.server_url.trim().is_empty()
            && api_key.is_some_and(|key| !key.trim().is_empty())
    }
}

/// Type of detected media.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Episode,
    Movie,
}

impl MediaKind {
    pub fn label(self) -> &'static str {
        match self {
            MediaKind::Episode => "episode",
            MediaKind::Movie => "movie",
        }
    }
}

/// Playback in progress reported by Jellyfin, already validated and cleaned.
#[derive(Debug, Clone, PartialEq)]
pub struct JellyfinPlayback {
    pub kind: MediaKind,
    /// Series title for an episode, film title for a film. Common publication noise (`[..]`,
    /// `VOSTFR`, `(VF)`…) is removed.
    pub series: String,
    pub season: u32,
    pub episode: u32,
    /// Production year reported by Jellyfin, if provided. Used to tell apart the seasons of the
    /// same franchise in the ODB.
    pub year: Option<i32>,
    /// Exact AniList identifier of the work played (film or season).
    pub anilist_id: Option<u32>,
    /// Exact AniDB identifier of the work played (film or season). An episode AniDB identifier is
    /// never taken over: the ODB indexes works.
    pub anidb_id: Option<u32>,
    /// Actual progress in `[0, 1]`, if Jellyfin provides a duration.
    pub progress: Option<f64>,
    /// Total duration of the work in seconds, if Jellyfin provides it (used for the watched-minutes
    /// threshold).
    pub duration_secs: Option<f64>,
    /// Session currently paused. The information remains displayed for diagnostics, but must not
    /// count as an active playback.
    pub paused: bool,
    /// `anime` tag found on the item or its parent (series or season).
    pub anime_tag: bool,
    pub user_name: String,
    pub device_name: String,
    /// Episode title as named in Jellyfin (absent for a film). Used to tell specials apart within
    /// the same franchise, and possibly for the window title of browser detection.
    pub episode_title: Option<String>,
    /// Identifier of the Jellyfin item whose main image serves as poster: the series for an
    /// episode, the film itself for a film. Empty if the server did not provide it.
    pub poster_item_id: String,
    /// Playback position reported by Jellyfin.
    pub position: Duration,
    /// The Jellyfin session that a command is addressed to. It never leaves this computer.
    pub session_id: String,
    /// True if the player says it accepts remote commands.
    pub controllable: bool,
    /// True for an episode of season 0. The season read above is then 1: two people do not, for all
    /// that, watch the same episode.
    pub special: bool,
    /// The episode read, its series and the account that reads it, to find its neighbours. They do
    /// not leave this computer either.
    pub place: EpisodePlace,
    /// The voices heard: the language of the audio track read, otherwise what the titles say
    /// (`[VOSTFR]`). They are not told to anyone either.
    pub spoken: Option<Spoken>,
}

/// Where an episode is in the server's library. Empty for a film.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EpisodePlace {
    pub item_id: String,
    pub series_id: String,
    pub user_id: String,
}

/// The previous or the next episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Neighbour {
    Previous,
    Next,
}

/// The only orders the application knows how to give a player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaystateCommand {
    Pause,
    Unpause,
    Seek(Duration),
}

/// The answer to the request for neighbouring episodes.
#[derive(Deserialize)]
struct Adjacent {
    #[serde(rename = "Items", default)]
    items: Vec<AdjacentItem>,
}

#[derive(Deserialize)]
struct AdjacentItem {
    #[serde(rename = "Id", default)]
    id: String,
}

/// Reusable Jellyfin client between two polls.
///
/// It keeps the cache of `anime` tags to avoid a `/Items` call at every cycle. The cache is bounded
/// and can be emptied after a settings change.
pub struct JellyfinClient {
    agent: ureq::Agent,
    /// Metadata of the series, seasons and films already consulted: `anime` tags and AniList/AniDB
    /// identifiers. The bounded cache avoids a `/Items` call at every cycle.
    item_cache: HashMap<String, CachedItem>,
}

impl Default for JellyfinClient {
    fn default() -> Self {
        Self::new()
    }
}

impl JellyfinClient {
    pub fn new() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            // Followed by hand, in `request`: `ureq` would send the API key to the destination
            // host, whatever it is.
            .max_redirects(0)
            .tls_config(tls::config())
            .build()
            .into();
        Self {
            agent,
            item_cache: HashMap::new(),
        }
    }

    /// Forgets the remembered metadata (after a server change).
    pub fn clear_cache(&mut self) {
        self.item_cache.clear();
    }

    /// Queries the server and returns the kept playbacks.
    ///
    /// An empty list means "Connected, but nothing playing". An error means that the server could
    /// not be queried or that the response is invalid.
    pub fn poll(
        &mut self,
        settings: &JellyfinSettings,
        api_key: &str,
    ) -> Result<Vec<JellyfinPlayback>, JellyfinError> {
        if !settings.enabled {
            return Ok(Vec::new());
        }
        if api_key.trim().is_empty() {
            return Err(JellyfinError::Invalid("no API key"));
        }
        let base = normalize_base(&settings.server_url)?;

        let url = format!("{base}/Sessions?activeWithinSeconds=90");
        let bytes = self.fetch(&url, api_key, MAX_SESSIONS_BYTES)?;
        let sessions: Vec<Session> = serde_json::from_slice(&bytes)
            .map_err(|error| JellyfinError::Json(json_error(&error)))?;

        let mut playbacks = Vec::new();
        let mut candidates = select_sessions(sessions, settings);
        // An active session comes before a paused one: after a player change, the interface keeps
        // the most relevant episode.
        candidates.sort_by_key(|candidate| candidate.playback.paused);
        for mut candidate in candidates {
            // The network fallback only makes sense if the anime filter is active: otherwise we
            // make do with the tags already present in `/Sessions`.
            let tagged = if settings.require_anime_tag {
                self.has_anime_tag(&candidate.item, &base, api_key, &candidate.user_id)
            } else {
                item_has_anime_tag(&candidate.item)
            };
            let (anilist_id, anidb_id) =
                self.provider_ids_for_playback(&candidate.item, &base, api_key, &candidate.user_id);
            // An AniList/AniDB identifier is proof of anime just like the tag: some plugins do not
            // put the tag on the series. The episode AniDB only serves as proof, never for
            // resolution.
            let identified = anilist_id.is_some()
                || anidb_id.is_some()
                || candidate.item.provider_ids.anilist().is_some()
                || candidate.item.provider_ids.anidb().is_some();
            if settings.require_anime_tag && !tagged && !identified {
                log::debug!("jellyfin: viewing ignored, with neither an anime tag nor an id");
                continue;
            }
            candidate.playback.anime_tag = tagged;
            candidate.playback.anilist_id = anilist_id;
            candidate.playback.anidb_id = anidb_id;
            playbacks.push(candidate.playback);
        }
        Ok(playbacks)
    }

    /// Downloads the main image (poster) of an item, for display on the home page. Capped at 4 MB,
    /// with the same authorization headers as the rest.
    pub fn download_primary_image(
        &self,
        settings: &JellyfinSettings,
        api_key: &str,
        item_id: &str,
    ) -> Result<Vec<u8>, JellyfinError> {
        if item_id.trim().is_empty() {
            return Err(JellyfinError::Invalid("no picture id"));
        }
        let base = normalize_base(&settings.server_url)?;
        let url = format!("{base}/Items/{item_id}/Images/Primary?maxWidth=600");
        self.fetch(&url, api_key, 4 * 1024 * 1024)
    }

    /// Sends an order to the player of `session_id` (`POST /Sessions/{id}/Playing/{order}`). The
    /// caller has made sure that this session is the user's own.
    pub fn command(
        &self,
        settings: &JellyfinSettings,
        api_key: &str,
        session_id: &str,
        command: PlaystateCommand,
    ) -> Result<(), JellyfinError> {
        if session_id.trim().is_empty() {
            return Err(JellyfinError::Invalid("no session"));
        }
        let base = normalize_base(&settings.server_url)?;
        let order = match command {
            PlaystateCommand::Pause => "Pause".to_owned(),
            PlaystateCommand::Unpause => "Unpause".to_owned(),
            PlaystateCommand::Seek(position) => {
                format!("Seek?seekPositionTicks={}", position.as_nanos() / 100)
            }
        };
        let url = format!("{base}/Sessions/{}/Playing/{order}", url_encode(session_id));
        self.request(Verb::Post, &url, api_key).map(|_| ())
    }

    /// Makes the player of `session_id` go to the neighbouring episode of `place`, from its start.
    /// False if the series has none in the library.
    ///
    /// Jellyfin's "next track" order does not suit: it does nothing when the player's queue only
    /// contains the episode being played. The neighbour is therefore searched for in the series,
    /// then played (`POST /Sessions/{id}/Playing?playCommand=PlayNow`).
    pub fn skip(
        &self,
        settings: &JellyfinSettings,
        api_key: &str,
        session_id: &str,
        place: &EpisodePlace,
        to: Neighbour,
    ) -> Result<bool, JellyfinError> {
        let blank = |id: &str| id.trim().is_empty();
        if blank(session_id) {
            return Err(JellyfinError::Invalid("no session"));
        }
        if blank(&place.item_id) || blank(&place.series_id) || blank(&place.user_id) {
            return Ok(false);
        }
        let base = normalize_base(&settings.server_url)?;
        let url = format!(
            "{base}/Shows/{}/Episodes?userId={}&adjacentTo={}",
            url_encode(&place.series_id),
            url_encode(&place.user_id),
            url_encode(&place.item_id)
        );
        let bytes = self.fetch(&url, api_key, MAX_SESSIONS_BYTES)?;
        let near: Adjacent = serde_json::from_slice(&bytes)
            .map_err(|error| JellyfinError::Json(json_error(&error)))?;
        // The server returns the episode among its neighbours, in the order of the series.
        let here = near.items.iter().position(|item| item.id == place.item_id);
        let found = here
            .and_then(|here| match to {
                Neighbour::Previous => here.checked_sub(1),
                Neighbour::Next => Some(here + 1),
            })
            .and_then(|at| near.items.get(at))
            .filter(|item| !blank(&item.id));
        let Some(found) = found else {
            return Ok(false);
        };
        let url = format!(
            "{base}/Sessions/{}/Playing?playCommand=PlayNow&itemIds={}",
            url_encode(session_id),
            url_encode(&found.id)
        );
        self.request(Verb::Post, &url, api_key).map(|_| true)
    }

    /// The episode that comes `by` episodes after `place` in its series, itself for zero. `None` if
    /// the library does not have it, or no longer. A film has only itself.
    pub fn episode_after(
        &self,
        settings: &JellyfinSettings,
        api_key: &str,
        place: &EpisodePlace,
        by: i64,
    ) -> Result<Option<String>, JellyfinError> {
        let blank = |id: &str| id.trim().is_empty();
        if blank(&place.item_id) || blank(&place.user_id) || (blank(&place.series_id) && by != 0) {
            return Ok(None);
        }
        let base = normalize_base(&settings.server_url)?;
        let (item, user) = (url_encode(&place.item_id), url_encode(&place.user_id));
        let url = match (by, blank(&place.series_id)) {
            (0, _) | (_, true) => format!("{base}/Users/{user}/Items?ids={item}"),
            (-1 | 1, _) => format!(
                "{base}/Shows/{}/Episodes?userId={user}&adjacentTo={item}",
                url_encode(&place.series_id)
            ),
            _ => format!(
                "{base}/Shows/{}/Episodes?userId={user}",
                url_encode(&place.series_id)
            ),
        };
        let bytes = self.fetch(&url, api_key, MAX_SESSIONS_BYTES)?;
        let near: Adjacent = serde_json::from_slice(&bytes)
            .map_err(|error| JellyfinError::Json(json_error(&error)))?;
        let here = near.items.iter().position(|item| item.id == place.item_id);
        let found = here
            .and_then(|here| i64::try_from(here).ok()?.checked_add(by))
            .and_then(|at| near.items.get(usize::try_from(at).ok()?))
            .filter(|item| !blank(&item.id));
        Ok(found.map(|item| item.id.clone()))
    }

    /// Plays `item` at this position on the user's `device`, if it is there and accepts commands.
    /// False otherwise.
    pub fn play_on(
        &self,
        settings: &JellyfinSettings,
        api_key: &str,
        device: &str,
        item: &str,
        position: Duration,
    ) -> Result<bool, JellyfinError> {
        let base = normalize_base(&settings.server_url)?;
        let url = format!("{base}/Sessions?activeWithinSeconds=90");
        let bytes = self.fetch(&url, api_key, MAX_SESSIONS_BYTES)?;
        let sessions: Vec<Session> = serde_json::from_slice(&bytes)
            .map_err(|error| JellyfinError::Json(json_error(&error)))?;
        let user = settings.user_filter.trim();
        let mut own = sessions.iter().filter(|session| {
            session.supports_remote_control
                && !session.id.trim().is_empty()
                && session.device_name == device
                && !user.is_empty()
                && same_user(&session.user_name, user)
        });
        let Some(session) = own.next() else {
            return Ok(false);
        };
        let url = format!(
            "{base}/Sessions/{}/Playing?playCommand=PlayNow&itemIds={}&startPositionTicks={}",
            url_encode(&session.id),
            url_encode(item),
            position.as_nanos() / 100
        );
        self.request(Verb::Post, &url, api_key).map(|_| true)
    }

    /// The page of an item on the server's site.
    pub fn web_page(settings: &JellyfinSettings, item: &str) -> Option<String> {
        let base = normalize_base(&settings.server_url).ok()?;
        Some(format!("{base}/web/#/details?id={}", url_encode(item)))
    }

    /// Sends a request with the API key. A redirect is only followed on the same server, and never
    /// from HTTPS to HTTP: the key would otherwise go to a stranger. The method stays the same,
    /// otherwise an order would turn into a simple read and would pass for obeyed.
    fn request(
        &self,
        verb: Verb,
        url: &str,
        api_key: &str,
    ) -> Result<ureq::http::Response<ureq::Body>, JellyfinError> {
        let mut url = url.to_owned();
        for _ in 0..=MAX_REDIRECTS {
            // `Authorization` is the modern scheme, always accepted (Jellyfin 10 and 12+); the
            // other header serves the servers that only read the old one.
            let authorization = authorization_header(api_key);
            let response = match verb {
                Verb::Get => self
                    .agent
                    .get(&url)
                    .header("Authorization", authorization)
                    .header("X-Emby-Token", api_key)
                    .header("User-Agent", "teto")
                    .call(),
                Verb::Post => self
                    .agent
                    .post(&url)
                    .header("Authorization", authorization)
                    .header("X-Emby-Token", api_key)
                    .header("User-Agent", "teto")
                    .send_empty(),
            }
            .map_err(map_ureq_error)?;
            if !response.status().is_redirection() {
                return Ok(response);
            }
            url = response
                .headers()
                .get("location")
                .and_then(|to| to.to_str().ok())
                .and_then(|to| same_server(&url, to))
                .ok_or(JellyfinError::Invalid(
                    "the server redirects to another address: give that one instead",
                ))?;
        }
        Err(JellyfinError::Invalid("too many redirects"))
    }

    fn fetch(&self, url: &str, api_key: &str, limit: u64) -> Result<Vec<u8>, JellyfinError> {
        let mut response = self.request(Verb::Get, url, api_key)?;
        response
            .body_mut()
            .with_config()
            .limit(limit)
            .read_to_vec()
            .map_err(|_| JellyfinError::Network("cannot read the answer".into()))
    }

    /// True if the item carries the `anime` tag, directly or on its parent.
    ///
    /// For an episode, the tags are often set on the season or the series, not on the episode
    /// returned by `/Sessions`.
    fn has_anime_tag(&mut self, item: &Item, base: &str, api_key: &str, user_id: &str) -> bool {
        if item_has_anime_tag(item) {
            return true;
        }

        if item.item_type == "Episode" {
            if self
                .fetch_cached_item(&item.season_id, base, api_key, user_id)
                .is_some_and(|cached| cached.anime_tag)
            {
                return true;
            }
            return self
                .fetch_cached_item(&item.series_id, base, api_key, user_id)
                .is_some_and(|cached| cached.anime_tag);
        }

        // For a film, the item itself is authoritative.
        self.fetch_cached_item(&item.id, base, api_key, user_id)
            .is_some_and(|cached| cached.anime_tag)
    }

    /// Exact AniList/AniDB identifiers of the work played.
    ///
    /// A film carries its own identifiers. For an episode, the season is consulted first: it is the
    /// one that matches the ODB entry for this season. The series identifiers describe the first
    /// season and are only used for a season 1 playback. The AniDB of an episode is deliberately
    /// ignored: it identifies the episode, not the work.
    fn provider_ids_for_playback(
        &mut self,
        item: &Item,
        base: &str,
        api_key: &str,
        user_id: &str,
    ) -> (Option<u32>, Option<u32>) {
        match item.item_type.as_str() {
            "Movie" => {
                let ids = item.provider_ids.anime_ids();
                if ids != (None, None) {
                    return ids;
                }
                // `/Sessions` sometimes omits `ProviderIds`: the item is read again.
                self.fetch_cached_item(&item.id, base, api_key, user_id)
                    .map(|cached| cached.provider_ids.anime_ids())
                    .unwrap_or((None, None))
            }
            "Episode" => {
                let mut anilist_id = item.provider_ids.anilist();
                let mut anidb_id = None;

                if let Some(season) =
                    self.fetch_cached_item(&item.season_id, base, api_key, user_id)
                {
                    anilist_id = anilist_id.or_else(|| season.provider_ids.anilist());
                    anidb_id = season.provider_ids.anidb();
                }

                // The series describes the first season. Its AniDB is therefore a reliable source
                // for season 1, even when the season already carries an AniList: AniDB takes
                // precedence.
                if item.parent_index_number.unwrap_or(1) <= 1
                    && anidb_id.is_none()
                    && let Some(series) =
                        self.fetch_cached_item(&item.series_id, base, api_key, user_id)
                {
                    anidb_id = series.provider_ids.anidb();
                    if anilist_id.is_none() {
                        anilist_id = series.provider_ids.anilist();
                    }
                }

                (anilist_id, anidb_id)
            }
            _ => (None, None),
        }
    }

    /// Reads a Jellyfin item and remembers its `anime` tag and its identifiers.
    fn fetch_cached_item(
        &mut self,
        id: &str,
        base: &str,
        api_key: &str,
        user_id: &str,
    ) -> Option<CachedItem> {
        let id = id.trim();
        if id.is_empty() || user_id.trim().is_empty() {
            return None;
        }
        if let Some(cached) = self.item_cache.get(id) {
            return Some(cached.clone());
        }

        let url = format!(
            "{base}/Users/{}/Items/{}",
            url_encode(user_id),
            url_encode(id)
        );
        let item = self
            .fetch(&url, api_key, MAX_ITEM_BYTES)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Item>(&bytes).ok())?;
        let cached = CachedItem {
            anime_tag: item_has_anime_tag(&item),
            provider_ids: item.provider_ids,
        };

        if self.item_cache.len() >= MAX_ITEM_CACHE
            && let Some(key) = self.item_cache.keys().next().cloned()
        {
            self.item_cache.remove(&key);
        }
        self.item_cache.insert(id.to_string(), cached.clone());
        Some(cached)
    }
}

/// Session kept before the `anime` filter.
struct Candidate {
    playback: JellyfinPlayback,
    item: Item,
    user_id: String,
}

/// Durable subset of a Jellyfin item, cached.
#[derive(Debug, Clone, Default)]
struct CachedItem {
    anime_tag: bool,
    provider_ids: ProviderIds,
}

fn select_sessions(sessions: Vec<Session>, settings: &JellyfinSettings) -> Vec<Candidate> {
    let user_filter = settings.user_filter.trim();
    let mut out = Vec::new();

    for session in sessions {
        let Some(item) = session.now_playing else {
            continue;
        };

        let kind = match item.item_type.as_str() {
            "Episode" => MediaKind::Episode,
            "Movie" => MediaKind::Movie,
            _ => continue,
        };

        if !user_filter.is_empty() && !same_user(&session.user_name, user_filter) {
            continue;
        }

        let play_state = session.play_state.unwrap_or_default();

        let (raw_series, season, episode) = match kind {
            MediaKind::Movie => (item.name.clone(), 1, 1),
            MediaKind::Episode => {
                let season = item
                    .parent_index_number
                    .filter(|number| *number > 0)
                    .unwrap_or(1);
                let episode = item.index_number.unwrap_or(0);
                (item.series_name.clone(), season, episode)
            }
        };

        let series = clean_detected_title(&raw_series);
        if series.is_empty() {
            continue;
        }

        let progress = item.run_time_ticks.filter(|ticks| *ticks > 0.0).map(|run| {
            let ratio = play_state.position_ticks / run;
            ratio.clamp(0.0, 1.0)
        });
        let duration_secs = item
            .run_time_ticks
            .filter(|ticks| *ticks > 0.0)
            .map(|ticks| ticks / 10_000_000.0);
        let year = item
            .production_year
            .filter(|year| *year > 0)
            .or_else(|| year_from_date(&item.premiere_date));
        // Poster: the main image of the series for an episode (the one displayed in Jellyfin), of
        // the film itself for a film.
        let poster_item_id = match kind {
            MediaKind::Episode if !item.series_id.is_empty() => item.series_id.clone(),
            _ => item.id.clone(),
        };
        // Episode name (`Name` field of the item), distinct from the series title: this is what
        // tells a special apart from the main series.
        let episode_title = match kind {
            MediaKind::Episode => {
                let title = clean_detected_title(&item.name);
                (!title.is_empty() && title != series).then_some(title)
            }
            MediaKind::Movie => None,
        };

        let spoken = heard(&item, &play_state).map(Spoken::In).or_else(|| {
            [&raw_series, &item.name]
                .into_iter()
                .find_map(|name| Spoken::of_text(name, &clean_detected_title(name), &[]))
        });

        out.push(Candidate {
            playback: JellyfinPlayback {
                spoken,
                kind,
                series,
                season,
                episode,
                year,
                anilist_id: None,
                anidb_id: None,
                progress,
                duration_secs,
                paused: play_state.is_paused,
                anime_tag: item_has_anime_tag(&item),
                user_name: session.user_name,
                device_name: session.device_name,
                episode_title,
                poster_item_id,
                position: position_of(play_state.position_ticks),
                session_id: session.id,
                controllable: session.supports_remote_control,
                special: kind == MediaKind::Episode && item.parent_index_number == Some(0),
                place: match kind {
                    MediaKind::Episode => EpisodePlace {
                        item_id: item.id.clone(),
                        series_id: item.series_id.clone(),
                        user_id: session.user_id.clone(),
                    },
                    MediaKind::Movie => EpisodePlace::default(),
                },
            },
            item,
            user_id: session.user_id,
        });
    }

    out
}

/// The language of the audio track read, or of the only one there is.
fn heard(item: &Item, play_state: &PlayState) -> Option<Language> {
    let tracks = item.streams.iter().flatten();
    let mut tracks = tracks.filter(|stream| stream.kind == "Audio");
    let playing = match play_state.audio.filter(|index| *index >= 0) {
        Some(index) => tracks.find(|track| track.index == Some(index)),
        None => tracks.next().filter(|_| tracks.next().is_none()),
    };
    playing?.language.as_deref().and_then(Language::read)
}

/// A position in 100 ns ticks. An absurd value is zero.
fn position_of(ticks: f64) -> Duration {
    Duration::try_from_secs_f64(ticks / 10_000_000.0).unwrap_or_default()
}

fn same_user(left: &str, right: &str) -> bool {
    left.trim().to_lowercase() == right.trim().to_lowercase()
}

/// Extracts the year from a Jellyfin ISO date (`2021-01-13T00:00:00Z`).
///
/// Sentinel dates (`0001-01-01…`) and null years are ignored.
fn year_from_date(value: &str) -> Option<i32> {
    let year: i32 = value.trim().get(..4)?.parse().ok()?;
    (year > 1).then_some(year)
}

fn item_has_anime_tag(item: &Item) -> bool {
    item.tags
        .iter()
        .any(|tag| tag.eq_ignore_ascii_case("anime"))
        || item
            .tag_items
            .iter()
            .any(|tag| tag.name.eq_ignore_ascii_case("anime"))
        // The AniDB/Jellyfin plugin often files "Anime" under genres, not under tags (real case:
        // Link Click, genre Anime, Tags without "anime"). Both fields are therefore read.
        || item
            .genres
            .iter()
            .any(|genre| genre.eq_ignore_ascii_case("anime"))
}

/// Builds the modern Jellyfin authorization header.
///
/// Jellyfin parses this value as `key=value` pairs separated by commas, then decodes each value as
/// a percentage. The API key is therefore encoded so that it never breaks the syntax, and it stays
/// out of the URL.
fn authorization_header(api_key: &str) -> String {
    format!(
        "MediaBrowser Client=\"Teto\", Device=\"Teto\", DeviceId=\"teto\", Version=\"{}\", Token=\"{}\"",
        env!("CARGO_PKG_VERSION"),
        url_encode(api_key)
    )
}

fn normalize_base(input: &str) -> Result<String, JellyfinError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(JellyfinError::Invalid("no server address"));
    }
    if trimmed.contains(char::is_whitespace) {
        return Err(JellyfinError::Invalid("the server address holds a space"));
    }
    let mut base = trimmed.trim_end_matches('/').to_string();
    if base.is_empty() {
        return Err(JellyfinError::Invalid("invalid server address"));
    }
    if !base.contains("://") {
        base = format!("http://{base}");
    }
    Ok(base)
}

#[derive(Clone, Copy)]
enum Verb {
    Get,
    Post,
}

/// The address that a redirect from `from` leads to, if it is the same server: a path, the same
/// origin, or the same host over HTTPS rather than HTTP.
fn same_server(from: &str, to: &str) -> Option<String> {
    let from: ureq::http::Uri = from.parse().ok()?;
    let (scheme, authority) = (from.scheme_str()?, from.authority()?);
    if to.starts_with('/') && !to.starts_with("//") && !to.contains('\\') {
        return Some(format!("{scheme}://{authority}{to}"));
    }
    let next: ureq::http::Uri = to.parse().ok()?;
    let safer = scheme == "http" && next.scheme_str() == Some("https");
    let same = next.scheme_str() == Some(scheme) && next.port_u16() == from.port_u16();
    let host = next.host()?.eq_ignore_ascii_case(from.host()?);
    (host && (safer || same)).then(|| to.to_owned())
}

/// Where and why a response is unreadable, without quoting anything it contains: the `serde_json`
/// message copies the faulty value, a file name for example, and would go into the log.
fn json_error(error: &serde_json::Error) -> String {
    let (kind, line, column) = (error.classify(), error.line(), error.column());
    format!("{kind:?}, line {line}, column {column}")
}

/// Encodes a URL path value (user or item identifier).
///
/// The API key never goes through this function: it travels in a header.
fn url_encode(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn map_ureq_error(error: ureq::Error) -> JellyfinError {
    match error {
        ureq::Error::StatusCode(code) => JellyfinError::Http(code),
        // Do not copy the `ureq` message: it may contain the URL of the request. No secret is
        // placed in the URL, but the rule stays.
        _ => JellyfinError::Network("cannot connect to the server".into()),
    }
}

/// Errors of the Jellyfin source. No message contains a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JellyfinError {
    Invalid(&'static str),
    Network(String),
    Http(u16),
    Json(String),
}

impl std::fmt::Display for JellyfinError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(message) => {
                write!(formatter, "invalid Jellyfin settings: {message}")
            }
            Self::Network(message) => write!(formatter, "Jellyfin network: {message}"),
            Self::Http(status) => write!(formatter, "the Jellyfin server answered HTTP {status}"),
            Self::Json(message) => write!(formatter, "unreadable Jellyfin answer: {message}"),
        }
    }
}

impl std::error::Error for JellyfinError {}

#[derive(Debug, Deserialize)]
struct Session {
    #[serde(rename = "NowPlayingItem", default)]
    now_playing: Option<Item>,
    #[serde(rename = "PlayState", default)]
    play_state: Option<PlayState>,
    #[serde(rename = "UserId", default)]
    user_id: String,
    #[serde(rename = "UserName", default)]
    user_name: String,
    #[serde(rename = "DeviceName", default)]
    device_name: String,
    #[serde(rename = "Id", default)]
    id: String,
    #[serde(rename = "SupportsRemoteControl", default)]
    supports_remote_control: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct PlayState {
    #[serde(rename = "PositionTicks", default)]
    position_ticks: f64,
    #[serde(rename = "IsPaused", default)]
    is_paused: bool,
    #[serde(rename = "AudioStreamIndex", default)]
    audio: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Item {
    #[serde(rename = "Type", default)]
    item_type: String,
    #[serde(rename = "SeriesName", default)]
    series_name: String,
    #[serde(rename = "Name", default)]
    name: String,
    #[serde(rename = "IndexNumber", default)]
    index_number: Option<u32>,
    #[serde(rename = "ParentIndexNumber", default)]
    parent_index_number: Option<u32>,
    #[serde(rename = "RunTimeTicks", default)]
    run_time_ticks: Option<f64>,
    #[serde(rename = "ProductionYear", default)]
    production_year: Option<i32>,
    #[serde(rename = "PremiereDate", default)]
    premiere_date: String,
    #[serde(rename = "SeriesId", default)]
    series_id: String,
    #[serde(rename = "SeasonId", default)]
    season_id: String,
    #[serde(rename = "ProviderIds", default)]
    provider_ids: ProviderIds,
    #[serde(rename = "Id", default)]
    id: String,
    #[serde(rename = "Tags", default)]
    tags: Vec<String>,
    #[serde(rename = "TagItems", default)]
    tag_items: Vec<TagItem>,
    #[serde(rename = "Genres", default)]
    genres: Vec<String>,
    #[serde(rename = "MediaStreams", default)]
    streams: Option<Vec<MediaStream>>,
}

/// A track of the file read: image, audio or subtitles.
#[derive(Debug, Clone, Default, Deserialize)]
struct MediaStream {
    #[serde(rename = "Type", default)]
    kind: String,
    #[serde(rename = "Index", default)]
    index: Option<i64>,
    #[serde(rename = "Language", default)]
    language: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct TagItem {
    #[serde(rename = "Name", default)]
    name: String,
}

/// External identifiers provided by Jellyfin (`ProviderIds`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
struct ProviderIds {
    #[serde(rename = "AniList", default)]
    anilist: Option<String>,
    #[serde(rename = "AniDB", default)]
    anidb: Option<String>,
}

impl ProviderIds {
    fn anilist(&self) -> Option<u32> {
        self.anilist
            .as_deref()
            .and_then(|id| id.trim().parse().ok())
    }

    fn anidb(&self) -> Option<u32> {
        self.anidb.as_deref().and_then(|id| id.trim().parse().ok())
    }

    /// Pair (AniList, AniDB), both optional.
    fn anime_ids(&self) -> (Option<u32>, Option<u32>) {
        (self.anilist(), self.anidb())
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::{Mutex, mpsc};
    use std::time::{Duration, Instant};

    use super::*;

    /// Local test servers share the ephemeral port space. Serializing them prevents a client still
    /// in flight from reaching another test's server after the port is reassigned.
    static LOCAL_SERVER_LOCK: Mutex<()> = Mutex::new(());

    fn local_server_guard() -> std::sync::MutexGuard<'static, ()> {
        LOCAL_SERVER_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    const SESSIONS_BODY: &str = r#"[
        {
            "UserId": "u1",
            "UserName": "Alice",
            "DeviceName": "Salon",
            "PlayState": { "PositionTicks": 600000000.0, "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Episode",
                "SeriesName": "Sousou no Frieren [VOSTFR]",
                "IndexNumber": 5,
                "ParentIndexNumber": 1,
                "RunTimeTicks": 14400000000.0
            }
        }
    ]"#;

    fn settings() -> JellyfinSettings {
        JellyfinSettings {
            enabled: true,
            server_url: "http://192.168.1.10:8096".into(),
            user_filter: String::new(),
            require_anime_tag: false,
            ..JellyfinSettings::default()
        }
    }

    fn sessions(body: &str) -> Vec<Session> {
        serde_json::from_str(body).expect("test JSON")
    }

    #[test]
    fn episode_metadata_is_extracted_and_title_is_cleaned() {
        let body = r#"[
            {
                "UserId": "u1",
                "UserName": "Alice",
                "DeviceName": "Salon",
                "PlayState": { "PositionTicks": 600000000.0, "IsPaused": false },
                "NowPlayingItem": {
                    "Type": "Episode",
                    "SeriesName": "Sousou no Frieren [VOSTFR]",
                    "IndexNumber": 5,
                    "ParentIndexNumber": 1,
                    "ProductionYear": 2023,
                    "RunTimeTicks": 14400000000.0
                }
            }
        ]"#;
        let selected = select_sessions(sessions(body), &settings());
        assert_eq!(selected.len(), 1);
        let playback = &selected[0].playback;
        assert_eq!(playback.kind, MediaKind::Episode);
        assert_eq!(playback.series, "Sousou no Frieren");
        assert_eq!(playback.season, 1);
        assert_eq!(playback.episode, 5);
        assert_eq!(playback.year, Some(2023));
        assert_eq!(playback.user_name, "Alice");
        assert_eq!(playback.device_name, "Salon");
        let progress = playback.progress.expect("progress");
        assert!((progress - 0.041_666_7).abs() < 1e-6, "{progress}");
    }

    #[test]
    fn the_voices_are_those_of_the_track_that_plays() {
        let spoken = |play_state: &str, streams: &str| {
            let body = format!(
                r#"[{{ "PlayState": {{ "PositionTicks": 0 {play_state} }}, "NowPlayingItem": {{
                    "Type": "Episode", "SeriesName": "Some Show [VOSTFR]", "IndexNumber": 5
                    {streams} }} }}]"#
            );
            select_sessions(sessions(&body), &settings())[0]
                .playback
                .spoken
        };
        let two = r#", "MediaStreams": [
            { "Type": "Video", "Index": 0, "Language": null },
            { "Type": "Audio", "Index": 1, "Language": "jpn" },
            { "Type": "Audio", "Index": 2, "Language": "fre" },
            { "Type": "Subtitle", "Index": 3, "Language": "eng" } ]"#;
        let track = |index| spoken(&format!(r#", "AudioStreamIndex": {index}"#), two);
        assert_eq!(track("2"), Some(Spoken::In(Language::French)));
        assert_eq!(track("1"), Some(Spoken::In(Language::Japanese)));
        // Nothing says which of the two plays: the title does.
        assert_eq!(track("null"), Some(Spoken::Original));
        let one = r#", "MediaStreams": [{ "Type": "Audio", "Index": 1, "Language": "kor" }]"#;
        assert_eq!(spoken("", one), Some(Spoken::In(Language::Korean)));
        assert_eq!(
            spoken("", r#", "MediaStreams": null"#),
            Some(Spoken::Original)
        );
    }

    #[test]
    fn movie_is_reported_as_first_episode() {
        let body = r#"[{
            "UserName": "Alice",
            "PlayState": { "PositionTicks": 0, "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Movie",
                "Name": "Demon Slayer: Kimetsu no Yaiba - Le film",
                "PremiereDate": "2020-10-16T00:00:00.0000000Z",
                "RunTimeTicks": 72000000000.0
            }
        }]"#;
        let selected = select_sessions(sessions(body), &settings());
        assert_eq!(selected.len(), 1);
        let playback = &selected[0].playback;
        assert_eq!(playback.kind, MediaKind::Movie);
        assert_eq!(playback.season, 1);
        assert_eq!(playback.episode, 1);
        assert_eq!(playback.year, Some(2020));
        assert_eq!(playback.progress, Some(0.0));
    }

    #[test]
    fn movie_provider_ids_are_used_as_anime_ids() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Movie",
                "Name": "Le film",
                "Id": "movie-1",
                "ProviderIds": { "AniDB": "15459", "AniList": "116752" }
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(listener, 1, body, "{}");

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));
        let _ = requests.recv_timeout(Duration::from_secs(5));

        assert_eq!(playbacks.len(), 1);
        assert_eq!(playbacks[0].anilist_id, Some(116752));
        assert_eq!(playbacks[0].anidb_id, Some(15459));
    }

    #[test]
    fn movie_provider_ids_are_fetched_when_absent_from_the_session() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Movie",
                "Name": "Le film",
                "Id": "movie-2"
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(
            listener,
            2,
            body,
            r#"{"ProviderIds":{"AniDB":"15459","AniList":"116752"}}"#,
        );

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));
        let requests = requests
            .recv_timeout(Duration::from_secs(5))
            .expect("the requests received");

        assert_eq!(playbacks.len(), 1);
        assert_eq!(playbacks[0].anilist_id, Some(116752));
        assert_eq!(playbacks[0].anidb_id, Some(15459));
        assert!(
            requests.contains("GET /Users/u1/Items/movie-2 HTTP/1.1"),
            "the movie has to be read again: {requests}"
        );
    }

    #[test]
    fn season_provider_ids_are_used_for_an_episode() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Episode",
                "SeriesName": "The Seven Deadly Sins",
                "SeriesId": "series-1",
                "SeasonId": "season-4",
                "Id": "episode-1",
                "ParentIndexNumber": 4,
                "IndexNumber": 1
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(
            listener,
            2,
            body,
            r#"{"ProviderIds":{"AniDB":"15459","AniList":"116752"}}"#,
        );

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));
        let requests = requests
            .recv_timeout(Duration::from_secs(5))
            .expect("the requests received");

        assert_eq!(playbacks.len(), 1);
        assert_eq!(playbacks[0].anilist_id, Some(116752));
        assert_eq!(playbacks[0].anidb_id, Some(15459));
        assert!(
            requests.contains("GET /Users/u1/Items/season-4 HTTP/1.1"),
            "the season has to be asked for: {requests}"
        );
    }

    #[test]
    fn series_provider_ids_are_only_used_for_the_first_season() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Episode",
                "SeriesName": "The Seven Deadly Sins",
                "SeriesId": "series-1",
                "Id": "episode-1",
                "ParentIndexNumber": 1,
                "IndexNumber": 3
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(
            listener,
            2,
            body,
            r#"{"ProviderIds":{"AniDB":"10596","AniList":"20789"}}"#,
        );

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));
        let requests = requests
            .recv_timeout(Duration::from_secs(5))
            .expect("the requests received");

        assert_eq!(playbacks[0].anilist_id, Some(20789));
        assert_eq!(playbacks[0].anidb_id, Some(10596));
        assert!(
            requests.contains("GET /Users/u1/Items/series-1 HTTP/1.1"),
            "the series has to be asked for: {requests}"
        );
    }

    #[test]
    fn episode_level_anidb_is_not_mistaken_for_an_anime_id() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Episode",
                "SeriesName": "Frieren",
                "Id": "episode-1",
                "ParentIndexNumber": 1,
                "IndexNumber": 2,
                "ProviderIds": { "AniDB": "128597", "Tvdb": "3989271" }
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(listener, 1, body, "{}");

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        settings.require_anime_tag = true;
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));
        let _ = requests.recv_timeout(Duration::from_secs(5));

        assert_eq!(playbacks.len(), 1);
        assert!(!playbacks[0].anime_tag);
        assert_eq!(playbacks[0].anidb_id, None);
        assert_eq!(playbacks[0].anilist_id, None);
    }

    #[test]
    fn paused_sessions_are_kept_but_other_users_and_audio_are_ignored() {
        let body = r#"[
            {
                "UserName": "Bob",
                "PlayState": { "IsPaused": false },
                "NowPlayingItem": {
                    "Type": "Episode", "SeriesName": "Autre", "IndexNumber": 1
                }
            },
            {
                "UserName": "Alice",
                "PlayState": { "IsPaused": true },
                "NowPlayingItem": {
                    "Type": "Episode", "SeriesName": "En pause", "IndexNumber": 1
                }
            },
            {
                "UserName": "Alice",
                "PlayState": { "IsPaused": false },
                "NowPlayingItem": { "Type": "Audio", "Name": "Musique" }
            },
            {
                "UserName": "ALICE",
                "PlayState": { "IsPaused": false },
                "NowPlayingItem": {
                    "Type": "Episode", "SeriesName": "Retenue", "IndexNumber": 2
                }
            }
        ]"#;
        let mut settings = settings();
        settings.user_filter = " alice ".into();
        let selected = select_sessions(sessions(body), &settings);
        assert_eq!(selected.len(), 2);
        assert_eq!(selected[0].playback.series, "En pause");
        assert!(selected[0].playback.paused);
        assert_eq!(selected[1].playback.series, "Retenue");
        assert!(!selected[1].playback.paused);
        assert_eq!(selected[1].playback.episode, 2);
    }

    #[test]
    fn provider_ids_are_fetched_for_untagged_anime() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Episode",
                "SeriesName": "Link Click",
                "SeriesId": "series-1",
                "SeasonId": "season-3",
                "Id": "episode-1",
                "ParentIndexNumber": 3,
                "IndexNumber": 1
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(
            listener,
            3,
            body,
            r#"{"ProviderIds":{"AniDB":"19078","AniList":"170166"}}"#,
        );

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        settings.require_anime_tag = true;
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));
        let _ = requests.recv_timeout(Duration::from_secs(5));

        assert_eq!(playbacks.len(), 1);
        assert!(!playbacks[0].anime_tag);
        assert_eq!(playbacks[0].anidb_id, Some(19078));
        assert_eq!(playbacks[0].anilist_id, Some(170166));
    }

    #[test]
    fn untagged_playback_without_ids_is_ignored() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Episode",
                "SeriesName": "Pas un anime",
                "SeriesId": "series-1",
                "SeasonId": "season-1",
                "Id": "episode-1",
                "IndexNumber": 1
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(listener, 3, body, "{}");

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        settings.require_anime_tag = true;
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));
        let _ = requests.recv_timeout(Duration::from_secs(5));

        assert!(playbacks.is_empty());
    }

    #[test]
    fn missing_runtime_leaves_progress_unknown() {
        let body = r#"[{
            "UserName": "Alice",
            "NowPlayingItem": {
                "Type": "Episode", "SeriesName": "Sans durée", "IndexNumber": 3
            }
        }]"#;
        let selected = select_sessions(sessions(body), &settings());
        assert_eq!(selected[0].playback.progress, None);
        assert_eq!(selected[0].playback.season, 1);
    }

    #[test]
    fn anime_tag_is_read_from_tags_tag_items_and_genres() {
        let item = Item {
            tags: vec!["Anime".into()],
            ..Item::default()
        };
        assert!(item_has_anime_tag(&item));

        let item = Item {
            tag_items: vec![TagItem {
                name: "anime".into(),
            }],
            ..Item::default()
        };
        assert!(item_has_anime_tag(&item));

        // Real case Link Click: "Anime" is a genre, not a tag.
        let item = Item {
            tags: vec!["donghua".into(), "original net animation (ona)".into()],
            genres: vec!["Action".into(), "Anime".into(), "Fantasy".into()],
            ..Item::default()
        };
        assert!(item_has_anime_tag(&item));

        let item = Item::default();
        assert!(!item_has_anime_tag(&item));
    }

    #[test]
    fn server_url_is_normalized() {
        assert_eq!(
            normalize_base(" 192.168.1.10:8096/ ").expect("URL"),
            "http://192.168.1.10:8096"
        );
        assert_eq!(
            normalize_base("https://jellyfin.example/").expect("URL"),
            "https://jellyfin.example"
        );
        assert!(normalize_base("   ").is_err());
        assert!(normalize_base("http://example with space").is_err());
    }

    #[test]
    fn url_values_are_percent_encoded() {
        assert_eq!(url_encode("abc-123_x.y~z"), "abc-123_x.y~z");
        assert_eq!(url_encode("a b/c"), "a%20b%2Fc");
    }

    #[test]
    fn authorization_header_uses_the_modern_scheme_and_encodes_the_token() {
        let header = authorization_header("abc-123_x.y~z");
        assert!(header.starts_with("MediaBrowser "), "{header}");
        assert!(header.contains("Client=\"Teto\""), "{header}");
        assert!(header.contains("Token=\"abc-123_x.y~z\""), "{header}");

        // A key containing reserved characters must not break the `key=value` syntax nor leave a
        // raw quote.
        let header = authorization_header("a b+c/d\"e");
        assert!(header.contains("Token=\"a%20b%2Bc%2Fd%22e\""), "{header}");
        assert_eq!(header.matches('"').count(), 10, "{header}");
    }

    /// Answers the first `count` requests on `listener`: the `sessions_body` body for `/Sessions`,
    /// `item_body` otherwise. Returns the raw text of the requests received (never blocking for
    /// more than five seconds).
    fn serve(
        listener: TcpListener,
        count: usize,
        sessions_body: &str,
        item_body: &str,
    ) -> mpsc::Receiver<String> {
        let (sender, receiver) = mpsc::channel();
        let sessions_body = sessions_body.to_owned();
        let item_body = item_body.to_owned();
        std::thread::spawn(move || {
            listener
                .set_nonblocking(true)
                .expect("the test server does not block");
            let mut requests = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut last_request = Instant::now();
            let mut sent_at = None;

            // The listener stays open after sending: without this, the ephemeral port may be
            // reassigned to another test while the current client still has a request in flight,
            // and the two servers get mixed up. The expected number serves as a threshold, not a
            // hard limit.
            while Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let request = read_request(&mut stream);
                        let body = if request.starts_with("GET /Sessions") {
                            &sessions_body
                        } else {
                            &item_body
                        };
                        write_response(&mut stream, body);
                        requests.push(request);
                        last_request = Instant::now();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        if sent_at.is_none()
                            && requests.len() >= count
                            && last_request.elapsed() > Duration::from_millis(300)
                        {
                            let _ = sender.send(requests.join("\n---\n"));
                            sent_at = Some(Instant::now());
                        }
                        if sent_at.is_some_and(|at| at.elapsed() > Duration::from_secs(2)) {
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
            if sent_at.is_none() {
                let _ = sender.send(requests.join("\n---\n"));
            }
        });
        receiver
    }

    fn read_request(stream: &mut TcpStream) -> String {
        // On Windows, it inherits the listener's mode: a request still in progress would be read as
        // empty.
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut bytes = Vec::new();
        let mut buffer = [0u8; 1024];
        while !bytes.windows(4).any(|window| window == b"\r\n\r\n") {
            match stream.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => bytes.extend_from_slice(&buffer[..read]),
            }
        }
        String::from_utf8_lossy(&bytes).into_owned()
    }

    fn write_response(stream: &mut TcpStream, body: &str) {
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();
    }

    #[test]
    fn local_server_receives_the_modern_authorization_header() {
        let _local = local_server_guard();
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(listener, 1, SESSIONS_BODY, "{}");

        let mut settings = settings();
        settings.server_url = format!("http://{address}/");
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));

        let requests = requests
            .recv_timeout(Duration::from_secs(5))
            .expect("a request received");
        assert_eq!(playbacks.len(), 1);
        assert_eq!(playbacks[0].series, "Sousou no Frieren");
        assert_eq!(playbacks[0].episode, 5);

        let request_line = requests.lines().next().unwrap_or_default();
        assert_eq!(
            request_line,
            "GET /Sessions?activeWithinSeconds=90 HTTP/1.1"
        );
        assert!(
            !request_line.contains("secret-token-123"),
            "the key must never show in the URL"
        );
        let lowercase = requests.to_ascii_lowercase();
        assert!(
            lowercase.contains("authorization: mediabrowser "),
            "the modern Authorization header is expected: {requests}"
        );
        assert!(
            lowercase.contains("token=\"secret-token-123\""),
            "the key has to travel in Authorization: {requests}"
        );
        assert!(
            lowercase.contains("x-emby-token: secret-token-123"),
            "the old header is still sent for compatibility: {requests}"
        );
    }

    #[test]
    fn a_command_goes_to_its_session_with_the_key_in_the_header_only() {
        let _local = local_server_guard();
        for (command, expected) in [
            (
                PlaystateCommand::Pause,
                "POST /Sessions/a%2Fb/Playing/Pause HTTP/1.1",
            ),
            (
                PlaystateCommand::Unpause,
                "POST /Sessions/a%2Fb/Playing/Unpause HTTP/1.1",
            ),
            (
                PlaystateCommand::Seek(Duration::from_millis(61_500)),
                "POST /Sessions/a%2Fb/Playing/Seek?seekPositionTicks=615000000 HTTP/1.1",
            ),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
            let address = listener.local_addr().expect("a local address");
            let requests = serve(listener, 1, "[]", "{}");
            let mut settings = settings();
            settings.server_url = format!("http://{address}");
            JellyfinClient::new()
                .command(&settings, "secret-token-123", "a/b", command)
                .unwrap_or_else(|error| panic!("order: {error:?}"));
            let requests = requests
                .recv_timeout(Duration::from_secs(5))
                .expect("a request received");
            let line = requests.lines().next().unwrap_or_default();
            assert_eq!(line, expected);
            assert!(requests.contains("Token=\"secret-token-123\""));
        }
        let nobody = JellyfinClient::new().command(
            &settings(),
            "secret-token-123",
            " ",
            PlaystateCommand::Pause,
        );
        assert!(matches!(nobody, Err(JellyfinError::Invalid(_))));
    }

    #[test]
    fn a_skip_plays_the_neighbour_the_series_has_and_nothing_past_its_ends() {
        let _local = local_server_guard();
        let place = EpisodePlace {
            item_id: "ep2".into(),
            series_id: "show".into(),
            user_id: "u1".into(),
        };
        let both = r#"{"Items": [{"Id": "ep1"}, {"Id": "ep2"}, {"Id": "ep3"}]}"#;
        let last = r#"{"Items": [{"Id": "ep1"}, {"Id": "ep2"}]}"#;
        for (near, to, played) in [
            (both, Neighbour::Next, Some("ep3")),
            (both, Neighbour::Previous, Some("ep1")),
            (last, Neighbour::Next, None),
            (r#"{"Items": []}"#, Neighbour::Previous, None),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
            let address = listener.local_addr().expect("a local address");
            let requests = serve(listener, 1 + usize::from(played.is_some()), "[]", near);
            let mut settings = settings();
            settings.server_url = format!("http://{address}");
            let went = JellyfinClient::new()
                .skip(&settings, "secret-token-123", "s1", &place, to)
                .expect("order");
            assert_eq!(went, played.is_some());
            let requests = requests
                .recv_timeout(Duration::from_secs(5))
                .expect("a request received");
            assert!(requests.starts_with("GET /Shows/show/Episodes?userId=u1&adjacentTo=ep2 "));
            let order = played
                .map(|id| format!("POST /Sessions/s1/Playing?playCommand=PlayNow&itemIds={id} "));
            assert_eq!(requests.contains("POST "), order.is_some());
            assert!(order.is_none_or(|order| requests.contains(&order)));
        }
    }

    #[test]
    fn an_episode_is_found_again_and_played_on_the_device_it_was_left_on() {
        let _local = local_server_guard();
        let place = EpisodePlace {
            item_id: "ep2".into(),
            series_id: "show".into(),
            user_id: "u1".into(),
        };
        let film = EpisodePlace {
            series_id: String::new(),
            ..place.clone()
        };
        let items = r#"{"Items": [{"Id": "ep1"}, {"Id": "ep2"}, {"Id": "ep3"}, {"Id": "ep4"}]}"#;
        let sessions = r#"[
            {"Id": "s1", "UserName": "Other", "DeviceName": "Sofa", "SupportsRemoteControl": true},
            {"Id": "s2", "UserName": "ann", "DeviceName": "Desk", "SupportsRemoteControl": true},
            {"Id": "s3", "UserName": "ann", "DeviceName": "Phone"},
            {"Id": "s4", "UserName": "ann", "DeviceName": "Sofa", "SupportsRemoteControl": true}
        ]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let requests = serve(listener, 8, sessions, items);
        let settings = JellyfinSettings {
            server_url: format!("http://{address}"),
            user_filter: "Ann".into(),
            ..settings()
        };
        let (client, key) = (JellyfinClient::new(), "secret-token-123");
        let after = |place, by| {
            let found = client.episode_after(&settings, key, place, by);
            found.expect("an answer")
        };
        assert_eq!(after(&place, 0).as_deref(), Some("ep2"));
        assert_eq!(after(&place, 1).as_deref(), Some("ep3"));
        assert_eq!(after(&place, 2).as_deref(), Some("ep4"));
        assert_eq!(after(&place, 3), None);
        assert_eq!(after(&film, 0).as_deref(), Some("ep2"));
        assert_eq!(after(&film, 1), None);

        let play = |device| {
            let position = Duration::from_secs(300);
            let played = client.play_on(&settings, key, device, "ep3", position);
            played.expect("order")
        };
        assert!(play("Sofa"));
        assert!(!play("Phone"), "it takes no command");
        let requests = requests
            .recv_timeout(Duration::from_secs(5))
            .expect("the requests received");
        assert!(requests.contains(
            "POST /Sessions/s4/Playing?playCommand=PlayNow&itemIds=ep3&startPositionTicks=3000000000 "
        ));
        assert_eq!(requests.matches("POST ").count(), 1);
        assert!(
            !requests
                .lines()
                .any(|line| line.contains(" /") && line.contains(key))
        );
    }

    #[test]
    fn the_key_never_follows_a_redirection_to_another_server() {
        let from = "http://jelly.local:8096/Sessions";
        for (to, allowed) in [
            (
                "/base/Sessions",
                Some("http://jelly.local:8096/base/Sessions"),
            ),
            ("https://JELLY.local/x", Some("https://JELLY.local/x")),
            (
                "http://jelly.local:8096/x",
                Some("http://jelly.local:8096/x"),
            ),
            ("http://jelly.local:9000/x", None),
            ("//evil.example/x", None),
            ("/\\evil.example/x", None),
            ("http://evil.example/x", None),
            ("https://jelly.local@evil.example/x", None),
            ("https://jelly.local.evil.example/x", None),
            ("ftp://jelly.local/x", None),
            ("x", None),
        ] {
            assert_eq!(same_server(from, to).as_deref(), allowed, "{to}");
        }
        // Once in HTTPS, one does not go back down.
        assert_eq!(same_server("https://a.local/x", "http://a.local/x"), None);

        let _local = local_server_guard();
        let other = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        other.set_nonblocking(true).expect("non-blocking");
        let elsewhere = other.local_addr().expect("a local address");
        for (to, reached) in [
            (format!("http://{elsewhere}/taken"), false),
            ("/moved/Pause".to_owned(), true),
        ] {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
            let address = listener.local_addr().expect("a local address");
            let server = std::thread::spawn(move || {
                let mut lines = Vec::new();
                for _ in 0..1 + usize::from(reached) {
                    let (mut stream, _) = listener.accept().expect("a request");
                    let request = read_request(&mut stream);
                    let answer = match request.contains("/moved/") {
                        true => "HTTP/1.1 204 No Content\r\n".to_owned(),
                        false => format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\n"),
                    };
                    let answer = format!("{answer}Content-Length: 0\r\nConnection: close\r\n\r\n");
                    let _ = std::io::Write::write_all(&mut stream, answer.as_bytes());
                    lines.push(request.lines().next().unwrap_or_default().to_owned());
                }
                lines
            });
            let mut settings = settings();
            settings.server_url = format!("http://{address}");
            let sent = JellyfinClient::new().command(
                &settings,
                "secret-token-123",
                "s",
                PlaystateCommand::Pause,
            );
            let lines = server.join().expect("the server");
            assert_eq!(sent.is_ok(), reached, "{sent:?}");
            // An order stays an order: it does not become a playback.
            assert!(
                lines.iter().all(|line| line.starts_with("POST ")),
                "{lines:?}"
            );
        }
        assert!(other.accept().is_err(), "the other server received nothing");
    }

    #[test]
    fn an_unreadable_answer_is_not_quoted_in_the_error() {
        let answer = r#"[{"UserName": {"D:/Private/file.mkv": 1}}]"#;
        let error = serde_json::from_str::<Vec<Session>>(answer).expect_err("unreadable");
        let shown = JellyfinError::Json(json_error(&error)).to_string();
        assert!(!shown.contains("Private"), "{shown}");
        let error = serde_json::from_str::<u32>("\"D:/Private\"").expect_err("unreadable");
        assert!(!json_error(&error).contains("Private"));
    }

    /// Manual check against a real Jellyfin server.
    ///
    /// Ignored by default: set `TETO_JELLYFIN_URL` and `TETO_JELLYFIN_API_KEY`, then run `cargo
    /// test polls_a_real_server -- --ignored`. The key is never displayed; only the outcome (number
    /// of playbacks or error) is reported.
    #[test]
    #[ignore]
    fn polls_a_real_server_when_environment_is_configured() {
        let (Ok(url), Ok(api_key)) = (
            std::env::var("TETO_JELLYFIN_URL"),
            std::env::var("TETO_JELLYFIN_API_KEY"),
        ) else {
            println!("real Jellyfin: no variables, test skipped");
            return;
        };
        if url.trim().is_empty() || api_key.trim().is_empty() {
            println!("real Jellyfin: empty variables, test skipped");
            return;
        }

        let settings = JellyfinSettings {
            enabled: true,
            server_url: url,
            user_filter: String::new(),
            require_anime_tag: false,
            ..JellyfinSettings::default()
        };
        let mut client = JellyfinClient::new();
        match client.poll(&settings, api_key.trim()) {
            Ok(playbacks) => println!("real Jellyfin: {} viewing(s) now", playbacks.len()),
            Err(error) => panic!("real Jellyfin: {error}"),
        }
    }

    #[test]
    fn anime_tag_fallback_requests_the_series_for_the_session_user() {
        let _local = local_server_guard();
        let body = r#"[{
            "UserId": "u1",
            "UserName": "Alice",
            "PlayState": { "IsPaused": false },
            "NowPlayingItem": {
                "Type": "Episode",
                "SeriesName": "Frieren",
                "SeriesId": "series-1",
                "Id": "episode-1",
                "IndexNumber": 2
            }
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        // Genre "Anime" and not tag: real form returned by Jellyfin.
        let requests = serve(
            listener,
            2,
            body,
            r#"{"Tags":["donghua"],"Genres":["Anime"]}"#,
        );

        let mut settings = settings();
        settings.server_url = format!("http://{address}");
        settings.require_anime_tag = true;
        let mut client = JellyfinClient::new();
        let playbacks = client
            .poll(&settings, "secret-token-123")
            .unwrap_or_else(|error| panic!("poll: {error:?}"));

        let requests = requests
            .recv_timeout(Duration::from_secs(5))
            .expect("the requests received");
        assert_eq!(playbacks.len(), 1);
        assert!(playbacks[0].anime_tag);
        assert_eq!(playbacks[0].series, "Frieren");
        assert!(
            requests.contains("GET /Users/u1/Items/series-1 HTTP/1.1"),
            "expected to fall back to the series: {requests}"
        );
        assert!(!requests.contains("secret-token-123 HTTP/1.1"));
    }
}
