//! Anime detection from Jellyfin, the tracking sites and the media players, resolved against the
//! Anime Offline Database and anime-relations (the `teto` crate), surfaced to the UI as the
//! now-watching anime and its session history.
//!
//! The poll loop: each cycle snapshots the settings from this entity, polls Jellyfin on a
//! background thread, resolves the retained playback, then applies the result here. The Accounts
//! settings page wires the Jellyfin fields and the MAL/AniList/Nautiljon credentials through this
//! entity: `save_jellyfin` for the server (settings to the JSON file, the API key to the platform's
//! vault, never to that file) and `store_secret`/`secret` for each service credential.
//!
//! All of that lives under Teto's own folders.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use gpui::{Context, Task};
use teto_core::data::details;
use teto_core::data::detection_cases::{
    DetectionCase, DetectionCases, ExpectedIds, RetainedIds, VERDICT_WRONG, case_key, load_cases,
    save_cases,
};
use teto_core::data::import::{ImportFormat, Parsed};
use teto_core::data::jellyfin::{API_KEY_SECRET, load_settings, save_settings};
use teto_core::data::paths::AppPaths;
use teto_core::data::players::{PlayerSettings, load_players};
use teto_core::data::resume;
use teto_core::data::scan::{ScanSettings, load_scan, save_scan};
use teto_core::data::sites::{load_sites, save_sites};
use teto_core::data::upload::{UploadSettings, load_uploads, save_uploads};
use teto_core::data::watchlist::now;
use teto_core::domain::cast::Cast;
use teto_core::domain::crosswalk::Table;
use teto_core::domain::details::Details;
use teto_core::domain::odb::OfflineDb;
use teto_core::domain::pace::Pace;
use teto_core::domain::relations::RelationsDb;
use teto_core::domain::resume::{Left, Place};
use teto_core::domain::scan::{ScanOverrides, ScanValues};
use teto_core::domain::site::{CompiledSite, SiteError, SiteId, SiteRule, TrackingSite};
use teto_core::domain::spoken::Spoken;
use teto_core::domain::typed::are_halves;
use teto_core::domain::upload::{Problem, Service};
use teto_core::domain::watchlist::{AnimeIds, Entry};
use teto_core::domain::work::{Work, Works};
use teto_core::media::jellyfin::{
    JellyfinClient, JellyfinPlayback, JellyfinSettings, MediaKind, REQUIRE_ANIME_TAG,
};
use teto_core::platform::browsers::{BrowserScanner, Reach, SUPPORTED, ScanError};
use teto_core::platform::players::PlayerScanner;
use teto_core::platform::{open_url, secret_store};
use teto_core::services::anilist::AniListError;
use teto_core::services::crosswalk;
use teto_core::services::nautiljon::list::{Account as NautiljonAccount, Clue, Gap, Listed};
use teto_core::services::odb as odb_service;
use teto_core::services::upload::{Failure, ListWriter};
use teto_core::services::{anilist, mal, nautiljon, oauth, relations as relations_service, voices};

use crate::accounts::{self, Account, Refused, sign_in_kind};
use crate::detection::{
    AnimeChoice, Detection, LinkTarget, NautiljonLink, NautiljonTarget, Pages, Poster, corrected,
    entry_of, find_anime, retained_ids, search_anime, verdict_of,
};
use crate::elsewhere;
use crate::pages::{OwnPages, PageMemory};
use crate::players::{MpvOffer, RunningPlayer};
use crate::sources::{
    DetectionSource, Known, MpvRules, PlayState, Reading, Seen, Viewings, compiled, read_site,
};
use crate::sync::{Fetched, Unread};
use crate::together::{OwnJellyfin, OwnPlayer};
use crate::upload::Agreement;
use crate::watchlist::Recognizer;
use crate::{Io, Outcome, Toast, Toasts};

/// What the services are called in the settings, the account menu and the reports.
pub(crate) const JELLYFIN: &str = "jellyfin";
pub(crate) const MAL: &str = "mal";
pub(crate) const ANILIST: &str = "anilist";
pub(crate) const NAUTILJON: &str = "nautiljon";
/// How many browser scans in a row may fail before what they last saw is dropped.
const SCAN_MISSES: u32 = 3;
/// How many days before its end the user is told of a token, and a day in milliseconds.
const TOKEN_NOTICE: u32 = 14;
const DAY: i64 = 24 * 60 * 60 * 1000;
/// How often the offline databases ask whether it is time to look for a newer version.
const BASES_EVERY: Duration = Duration::from_secs(60 * 60);

/// What was found of the offline database and of the relations.
type Bases = (
    Option<odb_service::OdbLoad>,
    Option<relations_service::RelationsLoad>,
);

/// The browser sign-in being waited on.
struct SignIn {
    service: Service,
    cancel: Arc<AtomicBool>,
}

/// One detected viewing, resolved as far as the local bases allow.
#[derive(Clone, Debug, PartialEq)]
pub struct TetoNow {
    /// Series title for an episode, film title for a movie.
    pub series: String,
    /// Jellyfin's episode title, when it named one.
    pub episode_title: Option<String>,
    pub season: u32,
    pub episode: u32,
    pub is_movie: bool,
    /// Real Jellyfin progress in `[0, 1]`, when reported.
    pub progress: Option<f64>,
    pub paused: bool,
    pub user_name: String,
    pub device_name: String,
    /// Hybrid ids retained by resolution (chosen work, completed
    /// from the franchise anchor when the work lacked its own).
    pub mal_id: Option<u32>,
    pub anilist_id: Option<u32>,
    pub anidb_id: Option<u32>,
    /// Resolved ODB entry title, when resolution matched.
    pub resolved_title: Option<String>,
    /// Episode number inside the resolved part, when it differs.
    pub local_episode: Option<u32>,
    /// AniList cover URL, when the work has one.
    pub poster_url: Option<String>,
    /// Total duration in seconds, when Jellyfin reported one.
    pub duration_secs: Option<f64>,
    /// Production year Jellyfin gave for the item.
    pub year: Option<i32>,
    /// The ids Jellyfin itself holds for the item, before any resolution.
    pub jellyfin_anilist_id: Option<u32>,
    pub jellyfin_anidb_id: Option<u32>,
}

impl TetoNow {
    /// The ids the viewing was resolved to.
    pub fn ids(&self) -> AnimeIds {
        AnimeIds {
            mal: self.mal_id,
            anilist: self.anilist_id,
            anidb: self.anidb_id,
            nautiljon: None,
        }
    }
}

/// A tracking site as the prompt hands it over: a new one, or the new shape of a known one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteDraft {
    pub id: Option<SiteId>,
    pub name: String,
    pub address: String,
    pub rules: Vec<SiteRule>,
}

/// Why a tracking site was not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SiteFailure {
    /// What was typed cannot be used.
    Draft(SiteError),
    /// The file could not be written.
    Storage(String),
}

/// What reading the browsers was last able to see, for Settings to explain it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SiteSight {
    /// No scan has answered yet, or no site is enabled.
    #[default]
    Unknown,
    Sees(Reach),
    Fails(ScanError),
}

/// A connected service and the call that reads its list, which blocks.
pub(crate) struct ListService {
    pub service: Service,
    pub fetch: Box<dyn FnOnce() -> Result<Fetched, Unread> + Send>,
}

/// Reads what the offline database says of some anime, in their order. It blocks.
pub(crate) type DetailsReader = Box<dyn FnOnce(Vec<AnimeIds>) -> Vec<Option<Details>> + Send>;

/// Whose scan settings are read or changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScanScope {
    /// The values every source inherits.
    Global,
    Jellyfin,
    /// The media players of this computer.
    Players,
    Site(SiteId),
}

pub(crate) struct Snapshot {
    settings: JellyfinSettings,
    /// How long Jellyfin rests between two polls.
    interval: Duration,
    api_key: Option<String>,
    pub(crate) revision: u64,
    pub(crate) odb: Option<Arc<OfflineDb>>,
    pub(crate) relations: Option<Arc<RelationsDb>>,
    pub(crate) cases: Arc<DetectionCases>,
    pub(crate) known: Known,
    pub(crate) mpv_rules: MpvRules,
}

#[cfg(test)]
impl Snapshot {
    /// The databases alone, for a source that is not Jellyfin.
    pub(crate) fn of(odb: OfflineDb, relations: RelationsDb) -> Self {
        Self {
            settings: JellyfinSettings::default(),
            interval: Duration::ZERO,
            api_key: None,
            revision: 0,
            odb: Some(Arc::new(odb)),
            relations: Some(Arc::new(relations)),
            cases: Arc::default(),
            known: Known::default(),
            mpv_rules: Arc::default(),
        }
    }
}

/// Teto detection state: Jellyfin settings, the recognition bases,
/// what is being watched now and the session's history.
pub struct Teto {
    pub(crate) paths: AppPaths,
    settings: JellyfinSettings,
    api_key: Option<String>,
    client: Arc<Mutex<JellyfinClient>>,
    odb: Option<Arc<OfflineDb>>,
    relations: Option<Arc<RelationsDb>>,
    /// What was recognized last, for every source and for watching together.
    known: Known,
    odb_summary: String,
    relations_summary: String,
    viewings: Viewings,
    /// The user's tracking sites, in the order they were added.
    sites: Vec<TrackingSite>,
    /// Reads the browsers for the tracking sites. None until a site is enabled, so nothing looks
    /// at the desktop before the user asks for it.
    scanner: Option<Arc<BrowserScanner>>,
    /// The sites that are enabled, ready to read a page.
    watched_sites: Vec<Arc<CompiledSite>>,
    /// What is remembered of the pages of those sites, and how many episodes were opened there.
    pages: PageMemory,
    sight: SiteSight,
    /// What the user chose about the media players of this computer.
    pub(crate) players: PlayerSettings,
    pub(crate) mpv_rules: MpvRules,
    /// Reads and controls them. `None` while they are turned off.
    pub(crate) player_scanner: Option<Arc<PlayerScanner>>,
    /// The ones that run.
    pub(crate) running: Vec<RunningPlayer>,
    /// The line mpv lacks to be controlled, while the user is asked about it.
    pub(crate) mpv_offer: Option<MpvOffer>,
    /// Whether the user was asked since the launch, so that no answer is asked for twice.
    pub(crate) mpv_answered: bool,
    pub(crate) _players: Option<Task<()>>,
    /// How often each source is read and what counts as watched, by source.
    scan: ScanSettings,
    /// The services the user allowed to be sent what they watch.
    uploads: UploadSettings,
    /// When Jellyfin last answered, for how long a viewing has been watched since.
    polled_at: Option<Instant>,
    /// What the user said about detections, saved beside the settings and reused to correct the
    /// next detection of the same anime.
    cases: Arc<DetectionCases>,
    /// The pages each detection is linked to, filled in by the lookups below.
    links: HashMap<LinkTarget, Pages>,
    link_tasks: HashMap<LinkTarget, Task<()>>,
    /// The other sites whose pages Home links to, in the order it shows them.
    places: Vec<Service>,
    /// The pages of each anime there, as far as they were looked up.
    elsewhere: HashMap<AnimeIds, elsewhere::Found>,
    _elsewhere: Option<Task<()>>,
    /// The poster the offline database's local copy gives each anime seen so far, `None` for one
    /// it has no poster of. An episode of a season already seen has its poster at once.
    pictures: HashMap<AnimeIds, Option<String>>,
    _pictures: Option<Task<()>>,
    pub(crate) revision: u64,
    sign_in: Option<SignIn>,
    _sign_in: Option<Task<()>>,
    _poll: Option<Task<()>>,
    /// The wait for the key of the vault.
    #[cfg(not(windows))]
    _unlock: Option<Task<()>>,
    _tokens: Option<Task<()>>,
    _bases: Option<Task<()>>,
    /// The loop that reads the browsers, while at least one site is enabled.
    _sites: Option<Task<()>>,
    _io: Io,
    /// Whether Nautiljon was signed in to again since the launch, or since the user last resumed
    /// it: an expired session is opened again once, not over and over.
    signed_again: Arc<AtomicBool>,
    /// What stands in for the services an upload goes to.
    #[cfg(test)]
    pub(crate) stand_in: Option<StandIn>,
    /// What stands in for the lists a sync reads.
    #[cfg(test)]
    pub(crate) lists: Option<Lists>,
}

#[cfg(test)]
pub(crate) type StandIn = Arc<dyn Fn(Service) -> Box<dyn ListWriter> + Send + Sync>;

#[cfg(test)]
pub(crate) type Lists = Arc<dyn Fn(Service) -> Result<Fetched, Unread> + Send + Sync>;

/// The folders of the tracker.
///
/// The config root sits beside Teto's settings, the data and
/// cache roots beside its local data, and the app folder is `teto`,
/// so Jellyfin settings, vault secrets, service sessions, caches and
/// logs stay apart from the settings of the app.
pub(crate) fn app_paths() -> AppPaths {
    let roots = match (
        crate::roots::config_root(),
        crate::roots::data_root(),
        crate::roots::cache_root(),
    ) {
        (Some(config), Some(data), Some(cache)) => teto_core::platform::dirs::PlatformDirs {
            config_root: config.join("teto"),
            data_root: data.join("teto"),
            cache_root: cache.join("teto"),
        },
        _ => {
            let fallback = std::env::temp_dir().join("teto");
            teto_core::platform::dirs::PlatformDirs {
                config_root: fallback.clone(),
                data_root: fallback.clone(),
                cache_root: fallback,
            }
        }
    };
    AppPaths::from_roots_named(roots, "teto")
}

pub(crate) fn load_secret(paths: &AppPaths, key: &str) -> Option<String> {
    secret_store(&paths.secrets_dir())
        .load(key)
        .ok()
        .flatten()
        .filter(|bytes| !bytes.is_empty())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

impl Teto {
    pub fn new(io: Io, cx: &mut Context<Self>) -> Self {
        let mut teto = Self::still(app_paths(), io);
        teto.watch_bases(cx);
        #[cfg(windows)]
        teto.accounts_changed(cx);
        #[cfg(windows)]
        teto.watch_tokens(cx);
        #[cfg(windows)]
        teto.spawn_poll_loop(cx);
        #[cfg(not(windows))]
        teto.unlock_secrets(cx);
        teto.restart_site_loop(cx);
        teto.restart_player_loop(cx);
        teto
    }

    /// Opens the vault, whose key the desktop's keychain gives, then starts what needs a secret.
    /// A vault that stays locked is said: nothing could sign in, and nobody would know why.
    #[cfg(not(windows))]
    fn unlock_secrets(&mut self, cx: &mut Context<Self>) {
        let places = crate::teto_key::Places {
            key_file: self.paths.config_dir().join("secrets.key"),
            secrets: self.paths.secrets_dir(),
            keychain: !crate::roots::is_test(),
        };
        self._unlock = Some(cx.spawn(async move |this, cx| {
            let opened = crate::teto_key::open(places, cx).await;
            let _ = this.update(cx, |this, cx| {
                if let Err(error) = opened {
                    log::warn!("teto: the secrets stay locked ({error:#})");
                    Toasts::post(
                        Toast::new(Outcome::Warning, "toast-secrets-locked").lasting(),
                        cx,
                    );
                }
                this.api_key = load_secret(&this.paths, API_KEY_SECRET);
                this.spawn_poll_loop(cx);
                this.accounts_changed(cx);
                this.watch_tokens(cx);
            });
        }));
    }

    /// What is kept under `paths`, with nothing read from the network or the desktop yet.
    pub(crate) fn still(paths: AppPaths, io: Io) -> Self {
        if let Err(error) = paths.ensure_layout() {
            log::warn!("teto: cannot create data folders: {error}");
        }
        let settings = load_settings(&paths);
        let api_key = load_secret(&paths, API_KEY_SECRET);
        let scan = load_scan(&paths, &settings);
        let uploads = load_uploads(&paths);
        let cases = Arc::new(load_cases(&paths));
        let sites = load_sites(&paths).unwrap_or_else(|error| {
            // Kept aside, so the next save does not destroy what may be repaired by hand.
            let file = paths.sites_config();
            let aside = file.with_extension("json.unreadable");
            log::warn!("teto: cannot read the tracking sites ({error}), kept aside");
            if let Err(error) = std::fs::rename(&file, &aside) {
                log::warn!("teto: cannot set the tracking sites aside ({error})");
            }
            Vec::new()
        });
        let players = load_players(&paths);
        // Only a file changed by hand can hold a rule that was not checked.
        let mpv_rules = compiled(&players.mpv_rules).unwrap_or_else(|error| {
            log::warn!("teto: a rule for mpv cannot be used, none is ({error:?})");
            Arc::default()
        });
        Self {
            paths,
            settings,
            api_key,
            client: Arc::new(Mutex::new(JellyfinClient::new())),
            odb: None,
            relations: None,
            known: Known::default(),
            odb_summary: "Loading…".to_owned(),
            relations_summary: "Loading…".to_owned(),
            viewings: Viewings::default(),
            sites,
            scanner: None,
            watched_sites: Vec::new(),
            pages: PageMemory::default(),
            sight: SiteSight::Unknown,
            players,
            mpv_rules,
            player_scanner: None,
            running: Vec::new(),
            mpv_offer: None,
            mpv_answered: false,
            _players: None,
            scan,
            uploads,
            polled_at: None,
            cases,
            links: HashMap::new(),
            link_tasks: HashMap::new(),
            places: Vec::new(),
            elsewhere: HashMap::new(),
            _elsewhere: None,
            pictures: HashMap::new(),
            _pictures: None,
            revision: 0,
            sign_in: None,
            _sign_in: None,
            _poll: None,
            #[cfg(not(windows))]
            _unlock: None,
            _tokens: None,
            _bases: None,
            _sites: None,
            _io: io,
            signed_again: Arc::default(),
            #[cfg(test)]
            stand_in: None,
            #[cfg(test)]
            lists: None,
        }
    }

    /// Takes `odb` as the offline database, as if it had been read.
    #[cfg(test)]
    pub(crate) fn take_odb(&mut self, odb: OfflineDb) {
        self.odb = Some(Arc::new(odb));
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        Snapshot {
            settings: self.settings.clone(),
            interval: self.scan_values(ScanScope::Jellyfin).interval(),
            api_key: self.api_key.clone(),
            revision: self.revision,
            odb: self.odb.clone(),
            relations: self.relations.clone(),
            cases: self.cases.clone(),
            known: self.known.clone(),
            mpv_rules: self.mpv_rules.clone(),
        }
    }

    /// Loads both databases without the network, then replaces each when a newer one is out.
    /// Asked every hour, `update` looks once a day, and again an hour later when offline.
    fn watch_bases(&mut self, cx: &mut Context<Self>) {
        let paths = self.paths.clone();
        self._bases = Some(cx.spawn(async move |this, cx| {
            let local = paths.clone();
            let load = cx.background_executor().spawn(async move {
                let relations = relations_service::load(&local);
                (Some(odb_service::load(&local)), Some(relations))
            });
            let found = load.await;
            if this
                .update(cx, |this, cx| this.show_bases(found, cx))
                .is_err()
            {
                return;
            }
            loop {
                let paths = paths.clone();
                let update = cx.background_executor().spawn(async move {
                    let relations = relations_service::update(&paths);
                    (odb_service::update(&paths), relations)
                });
                let found = update.await;
                if this
                    .update(cx, |this, cx| this.show_bases(found, cx))
                    .is_err()
                {
                    return;
                }
                cx.background_executor().timer(BASES_EVERY).await;
            }
        }));
    }

    /// Takes what was found of each database; `None` leaves the one in use.
    fn show_bases(&mut self, (odb, relations): Bases, cx: &mut Context<Self>) {
        if let Some(load) = relations {
            self.show_relations(load, cx);
        }
        if let Some(load) = odb {
            self.show_odb(load, cx);
        }
    }

    fn show_odb(&mut self, load: odb_service::OdbLoad, cx: &mut Context<Self>) {
        self.odb = load.db;
        // What was recognized holds the database it came from.
        self.known = Known::default();
        self.pictures.clear();
        self.dress(cx);
        self.odb_summary = match load.status {
            odb_service::OdbStatus::Ready {
                entries,
                dataset_version,
                published_at,
            } => format!(
                "{entries} entries · version {} · published on {}",
                dataset_version.as_deref().unwrap_or("?"),
                published_at.as_deref().unwrap_or("?")
            ),
            odb_service::OdbStatus::Absent => "No offline database".to_owned(),
            odb_service::OdbStatus::Error { message } => {
                format!("Offline database unavailable ({message})")
            }
        };
        cx.notify();
    }

    fn show_relations(&mut self, load: relations_service::RelationsLoad, cx: &mut Context<Self>) {
        self.relations = load.db;
        self.relations_summary = match load.status {
            relations_service::RelationsStatus::Ready {
                rules,
                version,
                last_modified,
            } => format!(
                "{rules} rules · version {} · changed on {}",
                version.as_deref().unwrap_or("?"),
                last_modified.as_deref().unwrap_or("?")
            ),
            relations_service::RelationsStatus::Absent => "No relations".to_owned(),
            relations_service::RelationsStatus::Error { message } => {
                format!("Relations unavailable ({message})")
            }
        };
        cx.notify();
    }

    fn spawn_poll_loop(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self._poll = Some(cx.spawn(async move |this, cx| {
            let mut last_revision: Option<u64> = None;
            loop {
                let snapshot = match this.update(cx, |this, _cx| this.snapshot()) {
                    Ok(snapshot) => snapshot,
                    Err(_) => break,
                };
                let revision_changed = last_revision != Some(snapshot.revision);
                last_revision = Some(snapshot.revision);
                let outcome = poll_once(&client, &snapshot, revision_changed, cx).await;
                let revision = snapshot.revision;
                let applied = this.update(cx, |this, cx| {
                    this.apply_poll(outcome, revision, cx);
                    cx.notify();
                });
                if applied.is_err() {
                    break;
                }
                cx.background_executor().timer(snapshot.interval).await;
            }
        }));
    }

    fn apply_poll(&mut self, outcome: Option<Polled>, revision: u64, cx: &mut Context<Self>) {
        if revision != self.revision {
            return;
        }
        let found = outcome.map(|Polled { now, spoken, place }| {
            let state = match now.paused {
                true => PlayState::Paused,
                false => PlayState::Playing,
            };
            Seen::new(now, DetectionSource::Jellyfin, state)
                .spoken(spoken)
                .placed(place)
        });
        let since = self.polled_at.replace(Instant::now());
        self.file(
            |source| *source == DetectionSource::Jellyfin,
            found.into_iter().collect(),
            since,
        );
        self.look_up_links(cx);
    }

    /// Files what the sources `covers` answers for show now. `since` is when they were read last.
    pub(crate) fn file(
        &mut self,
        covers: impl Fn(&DetectionSource) -> bool,
        found: Vec<Seen>,
        since: Option<Instant>,
    ) {
        let scan = &self.scan;
        self.viewings.replace(
            covers,
            found,
            |source| values_of(scan, source),
            since.map_or(Duration::ZERO, |at| at.elapsed()),
        );
    }

    /// The values a scope uses: its own, completed by the global ones.
    pub fn scan_values(&self, scope: ScanScope) -> ScanValues {
        let defaults = match scope {
            ScanScope::Global | ScanScope::Jellyfin | ScanScope::Players => self.scan.defaults,
            ScanScope::Site(_) => self.scan.defaults.for_sites(),
        };
        self.scan_overrides(scope).over(defaults)
    }

    /// What a scope sets for itself. The global scope inherits from nothing, so it sets nothing.
    pub fn scan_overrides(&self, scope: ScanScope) -> ScanOverrides {
        match scope {
            ScanScope::Global => ScanOverrides::default(),
            ScanScope::Jellyfin => self.scan.jellyfin,
            ScanScope::Players => self.scan.players,
            ScanScope::Site(id) => self.scan.sites.get(&id).copied().unwrap_or_default(),
        }
    }

    /// Saves the values every source inherits.
    pub fn set_scan_defaults(
        &mut self,
        values: ScanValues,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut scan = self.scan.clone();
        scan.defaults = values.bounded();
        self.store_scan(scan, cx)
    }

    /// Saves what one source sets for itself; a `None` goes back to the global value.
    pub fn set_scan_overrides(
        &mut self,
        scope: ScanScope,
        overrides: ScanOverrides,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let mut scan = self.scan.clone();
        match scope {
            ScanScope::Global => return Ok(()),
            ScanScope::Jellyfin => scan.jellyfin = overrides,
            ScanScope::Players => scan.players = overrides,
            ScanScope::Site(id) if overrides.is_empty() => {
                scan.sites.remove(&id);
            }
            ScanScope::Site(id) => {
                scan.sites.insert(id, overrides);
            }
        }
        self.store_scan(scan, cx)
    }

    /// Where the local watchlist's database is.
    pub(crate) fn watchlist_path(&self) -> std::path::PathBuf {
        self.paths.watchlist_db()
    }

    /// What reads the poster, the studios and the tags of the anime with these ids in the
    /// offline database's local copy, off the UI thread, and which reading of that database it
    /// is from. `None` until there is one.
    pub(crate) fn details_reader(&self) -> Option<(usize, DetailsReader)> {
        let odb = self.odb.as_ref()?;
        let paths = self.paths.clone();
        let read = move |wanted: Vec<AnimeIds>| {
            details::load(&paths, &wanted).unwrap_or_else(|error| {
                log::warn!("teto: cannot read the details of the anime ({error})");
                vec![None; wanted.len()]
            })
        };
        Some((Arc::as_ptr(odb) as usize, Box::new(read)))
    }

    /// Every viewing that goes on now.
    pub(crate) fn all_live(&self) -> &[Seen] {
        self.viewings.all_live()
    }

    /// Where the anime were left, from the vault. Blocking, but short.
    pub(crate) fn load_left(&self) -> Vec<Left> {
        resume::load(&self.paths)
    }

    /// What keeps where the anime were left, off the UI thread.
    pub(crate) fn left_keeper(&self) -> impl Fn(&[Left]) + Send + 'static {
        let paths = self.paths.clone();
        move |left| {
            if let Err(error) = resume::save(&paths, left) {
                log::warn!("teto: where the anime were left cannot be kept ({error})");
            }
        }
    }

    /// What finds the voice actors of an anime by its ids, off the UI thread.
    pub(crate) fn cast_reader(
        &self,
    ) -> impl Fn(&AnimeIds) -> Result<Cast, AniListError> + Send + 'static {
        let (paths, odb) = (self.paths.clone(), self.odb.clone());
        move |ids| voices::cast_of(&paths, odb.as_deref(), ids)
    }

    /// Whether watched episodes move the local watchlist forward on their own.
    pub(crate) fn records_watched(&self) -> bool {
        !self.scan.list_by_hand
    }

    pub(crate) fn set_records_watched(&mut self, records: bool) -> Result<(), String> {
        let mut scan = self.scan.clone();
        scan.list_by_hand = !records;
        save_scan(&self.paths, &scan).map_err(|error| error.to_string())?;
        self.scan = scan;
        Ok(())
    }

    /// Completes the ids of an anime from the offline database, for the ones known by one
    /// service only. It reads the database as it is now, off the entity.
    pub(crate) fn id_completion(&self) -> impl Fn(&mut AnimeIds) + Send + 'static {
        let odb = self.odb.clone();
        move |ids| {
            let found = odb
                .as_deref()
                .and_then(|odb| entry_of(odb, ids.mal, ids.anilist, ids.anidb));
            if let Some(found) = found {
                ids.mal = ids.mal.or(found.mal_id);
                ids.anilist = ids.anilist.or(found.anilist_id);
                ids.anidb = ids.anidb.or(found.anidb_id);
            }
        }
    }

    /// What recognizes an anime the user types, from the databases as they are now.
    pub(crate) fn recognizer(&self) -> Recognizer {
        Recognizer {
            odb: self.odb.clone(),
            cases: self.cases.clone(),
        }
    }

    /// `ids` with every other one that is known for sure to be of the same anime: the ones of
    /// the offline database, and the Nautiljon page the user gave or confirmed for it.
    pub(crate) fn named_everywhere(&self, ids: &AnimeIds) -> AnimeIds {
        let mut ids = ids.clone();
        self.id_completion()(&mut ids);
        if ids.nautiljon.is_none() {
            ids.nautiljon = clue(&self.cases, None, &ids).slug;
        }
        ids
    }

    /// Whether the user allowed what they watch to be sent to `service`.
    pub(crate) fn uploads_to(&self, service: Service) -> bool {
        self.uploads.sends_to(service)
    }

    /// Whether the lists are kept in sync without being asked.
    pub(crate) fn is_automatic(&self) -> bool {
        !self.uploads.manual
    }

    pub(crate) fn set_automatic(&mut self, automatic: bool) -> Result<(), String> {
        self.change_uploads(|uploads| uploads.manual = !automatic)
    }

    /// Whether the local list ever held an anime: an empty one is then not a new one.
    pub(crate) fn had_list(&self) -> bool {
        self.uploads.had_list
    }

    pub(crate) fn note_list(&mut self) -> Result<(), String> {
        self.change_uploads(|uploads| uploads.had_list = true)
    }

    /// Whether the user agreed once to have many anime added to the list on `service`.
    pub(crate) fn copies_to(&self, service: Service) -> bool {
        self.uploads.copied.contains(&service)
    }

    pub(crate) fn note_copies(&mut self, services: Vec<Service>) -> Result<(), String> {
        self.change_uploads(|uploads| uploads.copied.extend(services))
    }

    /// Forgets that `service` was allowed, for its account was signed out of.
    pub(crate) fn forget_uploads_to(&mut self, service: Service) -> Result<(), String> {
        self.change_uploads(|uploads| {
            uploads.send_to.remove(&service);
            uploads.copied.remove(&service);
        })
    }

    fn change_uploads(&mut self, change: impl FnOnce(&mut UploadSettings)) -> Result<(), String> {
        let mut uploads = self.uploads.clone();
        change(&mut uploads);
        if uploads != self.uploads {
            save_uploads(&self.paths, &uploads).map_err(|error| error.to_string())?;
            self.uploads = uploads;
        }
        Ok(())
    }

    pub(crate) fn set_uploads_to(&mut self, service: Service, on: bool) -> Result<(), String> {
        self.change_uploads(|uploads| uploads.decide(service, on))
    }

    /// A mark of the token `service` signed in with, which changes with it and does not tell it.
    /// `None` while no account is signed in.
    pub(crate) fn token_mark(&self, service: Service) -> Option<u64> {
        let mut mark = DefaultHasher::new();
        for key in sign_in_keys(service) {
            self.secret(key)?.hash(&mut mark);
        }
        Some(mark.finish())
    }

    /// How fast a site without an API is asked for things.
    pub(crate) fn pace(&self) -> Pace {
        self.uploads.pace.bounded()
    }

    pub(crate) fn set_pace(&mut self, pace: Pace) -> Result<(), String> {
        self.change_uploads(|uploads| uploads.choose_pace(pace))
    }

    /// Lets Nautiljon be asked again after it refused something, for the user decided so.
    pub(crate) fn resume_nautiljon(&self) {
        nautiljon::resume();
        self.signed_again.store(false, Ordering::Relaxed);
    }

    /// The Nautiljon account, read from the vault. Blocking.
    fn nautiljon_account(&self) -> impl FnOnce() -> Option<NautiljonAccount> + Send + 'static {
        let (paths, signed_again) = (self.paths.clone(), self.signed_again.clone());
        move || {
            Some(NautiljonAccount {
                user: load_secret(&paths, nautiljon::USERNAME_SECRET)?,
                password: load_secret(&paths, nautiljon::PASSWORD_SECRET)?,
                cookies: load_secret(&paths, nautiljon::COOKIES_SECRET),
                keep: Box::new(move |cookies| {
                    let kept = secret_store(&paths.secrets_dir())
                        .store(nautiljon::COOKIES_SECRET, cookies.as_bytes());
                    if kept.is_err() {
                        log::warn!("teto: cannot keep the Nautiljon session");
                    }
                }),
                signed_again,
            })
        }
    }

    /// What writes in the account's list on `service`, for `entry`. The call reads the vault: run
    /// it off the UI thread.
    pub(crate) fn list_writer(
        &self,
        service: Service,
        entry: &Entry,
    ) -> impl FnOnce() -> Result<Box<dyn ListWriter>, Failure> + Send + 'static {
        let paths = self.paths.clone();
        let (account, gap) = (
            self.nautiljon_account(),
            Gap(self.pace().between_requests()),
        );
        let (cases, odb, ids) = (self.cases.clone(), self.odb.clone(), entry.ids.clone());
        #[cfg(test)]
        let stand_in = self.stand_in.clone();
        move || {
            #[cfg(test)]
            if let Some(stand_in) = stand_in {
                return Ok(stand_in(service));
            }
            let token = |key: &str| load_secret(&paths, key).ok_or(Problem::SignIn);
            Ok(match service {
                Service::Nautiljon => {
                    let account = account().ok_or(Problem::SignIn)?;
                    let clue = clue(&cases, odb.as_deref(), &ids);
                    Box::new(nautiljon::list::Writer::new(account, gap, clue))
                }
                Service::AniList => {
                    Box::new(anilist::Writer::new(token(anilist::ACCESS_TOKEN_SECRET)?))
                }
                Service::AniSearch
                | Service::Shikimori
                | Service::Annict
                | Service::Hikka
                | Service::Bangumi => Account::open(&paths, service)
                    .ok_or(Problem::SignIn)??
                    .writer(),
                Service::MyAnimeList => {
                    let token = token(mal::ACCESS_TOKEN_SECRET)?;
                    let renew = move |stale: &str| {
                        renewed_mal_token(&paths, stale, mal::refresh_tokens).map_err(|error| {
                            Failure::from(match error {
                                mal::MalError::Invalid(_) => Problem::SignIn,
                                mal::MalError::Unavailable(_) => Problem::Offline,
                            })
                        })
                    };
                    Box::new(mal::Writer::new(token, Box::new(renew)))
                }
            })
        }
    }

    /// Whether the ids of an entry name one anime, as far as the offline database knows. The
    /// recognizer may give a part of a show the MyAnimeList id of the whole one, whose episodes
    /// are not numbered the same. AniList says itself which MyAnimeList id its anime has.
    pub(crate) fn id_agreement(&self) -> impl Fn(Service, &AnimeIds) -> Agreement + Send + 'static {
        let (odb, paths) = (self.odb.clone(), self.paths.clone());
        move |service, ids| {
            let table = match service {
                Service::Annict => Some(Table::Annict),
                Service::Bangumi => Some(Table::Bangumi),
                _ => None,
            };
            let known = table.and_then(|table| crosswalk::known(&paths, table));
            let named = |ids: &AnimeIds| {
                let known = known.as_ref().zip(ids.mal);
                known.is_some_and(|(known, mal)| known.contains_key(&mal))
            };
            match agreement(odb.as_deref(), service, ids) {
                Agreement::Agree if known.is_some() && !named(ids) => Agreement::Unmatched,
                agreement => agreement,
            }
        }
    }

    /// The connected services whose list can be read, each with a blocking call that reads the
    /// whole of it. Nautiljon has no API for it: it is left out until the user turns on its
    /// switch, which covers reading as well as sending.
    pub(crate) fn list_services(&self) -> Vec<ListService> {
        let mut services = Vec::new();
        if self.anilist_configured() {
            let paths = self.paths.clone();
            services.push(ListService {
                service: Service::AniList,
                fetch: Box::new(move || {
                    let token = load_secret(&paths, anilist::ACCESS_TOKEN_SECRET)
                        .ok_or(Unread::Problem(Problem::SignIn))?;
                    anilist::anime_list(&token)
                        .map(Fetched::from)
                        .map_err(|error| match error {
                            anilist::AniListError::Invalid(_) => Unread::Problem(Problem::SignIn),
                            error => Unread::Said(error.to_string()),
                        })
                }),
            });
        }
        if self.mal_configured() {
            let paths = self.paths.clone();
            services.push(ListService {
                service: Service::MyAnimeList,
                fetch: Box::new(move || {
                    with_mal_token(&paths, mal::anime_list)
                        .map(Fetched::from)
                        .map_err(|error| match error {
                            mal::MalError::Invalid(_) => Unread::Problem(Problem::SignIn),
                            error => Unread::Said(error.to_string()),
                        })
                }),
            });
        }
        if self.nautiljon_configured() && self.uploads_to(Service::Nautiljon) {
            let (account, gap) = (
                self.nautiljon_account(),
                Gap(self.pace().between_requests()),
            );
            let (cases, odb) = (self.cases.clone(), self.odb.clone());
            services.push(ListService {
                service: Service::Nautiljon,
                fetch: Box::new(move || {
                    let account = account().ok_or(Unread::Problem(Problem::SignIn))?;
                    let listed = nautiljon::list::read(account, gap)
                        .map_err(|failure| Unread::Problem(failure.problem))?;
                    Ok(fetched(listed, &cases, odb.as_deref()))
                }),
            });
        }
        for service in Service::ALL {
            if sign_in_kind(service).is_none() || !self.configured(service) {
                continue;
            }
            let (paths, odb) = (self.paths.clone(), self.odb.clone());
            services.push(ListService {
                service,
                fetch: Box::new(move || {
                    Account::open(&paths, service)
                        .unwrap_or(Err(Problem::SignIn.into()))
                        .and_then(|account| account.list(odb.as_deref()))
                        .map(Fetched::from)
                        .map_err(|failure| Unread::Problem(failure.problem))
                }),
            });
        }
        #[cfg(test)]
        if let Some(lists) = &self.lists {
            for service in &mut services {
                let (lists, name) = (lists.clone(), service.service);
                service.fetch = Box::new(move || lists(name));
            }
        }
        services
    }

    /// The user's own playback, to read and control for a session watched together: the media
    /// players of this computer, the pages of the tracking sites, and Jellyfin once it is
    /// connected *and* its user is named.
    /// Without a name, someone else's playback on the same server could be taken for theirs.
    /// `None` when there is neither.
    pub(crate) fn own_player(&self) -> Option<OwnPlayer> {
        let api_key = self.api_key.clone();
        let jellyfin = api_key
            .filter(|_| self.jellyfin_ready() && self.jellyfin_user_named())
            .map(|api_key| OwnJellyfin {
                client: self.client.clone(),
                settings: self.settings.clone(),
                api_key,
            });
        let players = self.own_players();
        let pages = self.scanner.clone().map(|scanner| OwnPages {
            browsers: scanner,
            sites: self.watched_sites.clone(),
            memory: self.pages.clone(),
        });
        (jellyfin.is_some() || players.is_some() || pages.is_some()).then(|| OwnPlayer {
            jellyfin,
            players,
            mpv_rules: self.mpv_rules.clone(),
            pages,
            odb: self.odb.clone(),
            relations: self.relations.clone(),
            cases: self.cases.clone(),
            known: self.known.clone(),
        })
    }

    /// Whether the settings name the one Jellyfin user to follow.
    pub fn jellyfin_user_named(&self) -> bool {
        !self.settings.user_filter.trim().is_empty()
    }

    /// How many episodes the offline database gives the anime `now` was resolved to.
    pub(crate) fn episodes_of(&self, now: &TetoNow) -> Option<u32> {
        let odb = self.odb.as_deref()?;
        entry_of(odb, now.mal_id, now.anilist_id, now.anidb_id)?
            .episodes
            .filter(|count| *count > 0)
    }

    /// Writes the scan settings, and only then reads the sources by them.
    fn store_scan(&mut self, scan: ScanSettings, cx: &mut Context<Self>) -> Result<(), String> {
        if scan == self.scan {
            return Ok(());
        }
        save_scan(&self.paths, &scan).map_err(|error| error.to_string())?;
        self.scan = scan;
        // Both loops start over at their new rate instead of ending the rest of the old one.
        self.spawn_poll_loop(cx);
        self.restart_site_loop(cx);
        self.restart_player_loop(cx);
        cx.notify();
        Ok(())
    }

    /// Starts reading the browsers over for the sites enabled now, or stops when none is.
    fn restart_site_loop(&mut self, cx: &mut Context<Self>) {
        let sites: Vec<Arc<CompiledSite>> = self
            .sites
            .iter()
            .filter(|site| site.enabled)
            .filter_map(|site| {
                CompiledSite::new(site.clone())
                    .inspect_err(|_| log::warn!("teto: a tracking site has an unusable rule"))
                    .ok()
            })
            .map(Arc::new)
            .collect();
        self.watched_sites.clone_from(&sites);
        // A site that was removed or turned off stops being live at once.
        let watched: Vec<SiteId> = sites.iter().map(|site| site.site.id).collect();
        self.file(
            |source| matches!(source, DetectionSource::Site { id, .. } if !watched.contains(id)),
            Vec::new(),
            None,
        );
        if sites.is_empty() {
            self._sites = None;
            self.scanner = None;
            self.sight = SiteSight::Unknown;
            return;
        }
        if !SUPPORTED {
            self.sight = SiteSight::Fails(ScanError::Unsupported);
            return;
        }
        let scanner = self
            .scanner
            .get_or_insert_with(|| Arc::new(BrowserScanner::new()))
            .clone();
        let mut sites: Vec<Watched> = sites
            .into_iter()
            .map(|site| Watched {
                interval: self.scan_values(ScanScope::Site(site.site.id)).interval(),
                site,
                read_at: None,
            })
            .collect();
        self._sites = Some(cx.spawn(async move |this, cx| {
            let mut misses = 0;
            loop {
                // One scan serves every site whose turn has come.
                let due: Vec<Arc<CompiledSite>> = sites
                    .iter()
                    .filter(|watched| watched.rest().is_zero())
                    .map(|watched| watched.site.clone())
                    .collect();
                let turn: Vec<SiteId> = due.iter().map(|site| site.site.id).collect();
                let Ok(snapshot) = this.update(cx, |this, _| this.snapshot()) else {
                    break;
                };
                let revision = snapshot.revision;
                let scanner = scanner.clone();
                let answer = cx
                    .background_executor()
                    .spawn(async move { scan_sites(&scanner, &due, &snapshot) })
                    .await;
                misses = match answer.is_err() {
                    true => misses + 1,
                    false => 0,
                };
                let read = sites
                    .iter_mut()
                    .filter(|site| turn.contains(&site.site.site.id));
                let since = read
                    .map(|site| (site.site.site.id, site.read_at.replace(Instant::now())))
                    .collect();
                let applied = this.update(cx, |this, cx| {
                    if revision == this.revision {
                        this.apply_scan(answer, since, misses, cx);
                    }
                });
                if applied.is_err() {
                    break;
                }
                let rest = sites.iter().map(Watched::rest).min().unwrap_or_default();
                cx.background_executor().timer(rest).await;
            }
        }));
    }

    /// Takes what a browser scan found for the sites in `since`, each with when it was read
    /// before. One late answer says nothing about what is watched;
    /// several in a row mean the browsers are lost, and Settings says why.
    fn apply_scan(
        &mut self,
        answer: Result<(Reach, Vec<Seen>), ScanError>,
        since: Vec<(SiteId, Option<Instant>)>,
        misses: u32,
        cx: &mut Context<Self>,
    ) {
        match answer {
            Ok((reach, found)) => {
                self.sight = SiteSight::Sees(reach);
                for (site, read_at) in since {
                    let on_site = |source: &DetectionSource| source.site() == Some(site);
                    let found = found.iter().filter(|seen| on_site(&seen.source));
                    let found = found.cloned().collect();
                    self.file(on_site, found, read_at);
                }
            }
            Err(error) if misses >= SCAN_MISSES => {
                if misses == SCAN_MISSES {
                    log::warn!("teto: tracking sites are not read ({error})");
                }
                self.sight = SiteSight::Fails(error);
                self.file(|source| source.site().is_some(), Vec::new(), None);
            }
            Err(_) => return,
        }
        self.look_up_links(cx);
        cx.notify();
    }

    /// The user's tracking sites, in the order they were added.
    pub fn sites(&self) -> &[TrackingSite] {
        &self.sites
    }

    /// What reading the browsers can see on this desktop, as far as is known.
    pub fn site_sight(&self) -> SiteSight {
        match SUPPORTED {
            true => self.sight,
            false => SiteSight::Fails(ScanError::Unsupported),
        }
    }

    /// Checks `draft` and saves it as a new site, or over the one it names. Nothing changes when
    /// it is refused.
    pub fn save_site(
        &mut self,
        draft: SiteDraft,
        cx: &mut Context<Self>,
    ) -> Result<(), SiteFailure> {
        let place = draft
            .id
            .and_then(|id| self.sites.iter().position(|site| site.id == id));
        let site = TrackingSite {
            id: draft.id.unwrap_or_else(|| self.new_site_id()),
            name: draft.name.trim().to_owned(),
            address: draft.address.trim().to_owned(),
            enabled: place.is_none_or(|at| self.sites[at].enabled),
            rules: draft.rules,
        };
        let site = CompiledSite::new(site).map_err(SiteFailure::Draft)?.site;
        let mut sites = self.sites.clone();
        match place {
            Some(at) => sites[at] = site,
            None => sites.push(site),
        }
        self.store_sites(sites, cx)
    }

    /// Turns a site's detection on or off, keeping its rules.
    pub fn set_site_enabled(
        &mut self,
        id: SiteId,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> Result<(), SiteFailure> {
        let mut sites = self.sites.clone();
        for site in sites.iter_mut().filter(|site| site.id == id) {
            site.enabled = enabled;
        }
        self.store_sites(sites, cx)
    }

    /// Forgets a site and its rules. What it detected stays in the session's history.
    pub fn remove_site(&mut self, id: SiteId, cx: &mut Context<Self>) -> Result<(), SiteFailure> {
        let mut sites = self.sites.clone();
        sites.retain(|site| site.id != id);
        self.store_sites(sites, cx)?;
        self.set_scan_overrides(ScanScope::Site(id), ScanOverrides::default(), cx)
            .map_err(SiteFailure::Storage)
    }

    /// Writes the sites, and only then takes them as the ones in use.
    fn store_sites(
        &mut self,
        sites: Vec<TrackingSite>,
        cx: &mut Context<Self>,
    ) -> Result<(), SiteFailure> {
        save_sites(&self.paths, &sites).map_err(|error| SiteFailure::Storage(error.to_string()))?;
        self.sites = sites;
        // A scan on its way read the sites as they were: it is dropped.
        self.revision += 1;
        self.restart_site_loop(cx);
        cx.notify();
        Ok(())
    }

    /// An id no site has, taken from the clock so a removed site's is not given again.
    fn new_site_id(&self) -> SiteId {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |elapsed| elapsed.as_millis() as u64);
        let last = self.sites.iter().map(|site| site.id.0).max().unwrap_or(0);
        SiteId(now.max(last + 1))
    }

    /// Saves Jellyfin settings; `api_key` replaces the stored secret
    /// when `Some` (empty clears it). The anime tag is always required.
    pub fn save_jellyfin(
        &mut self,
        mut settings: JellyfinSettings,
        api_key: Option<&str>,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        settings.require_anime_tag = REQUIRE_ANIME_TAG;
        save_settings(&self.paths, &settings).map_err(|error| error.to_string())?;
        let store = secret_store(&self.paths.secrets_dir());
        match api_key {
            Some(key) if !key.trim().is_empty() => store
                .store(API_KEY_SECRET, key.as_bytes())
                .map_err(|error| error.to_string())?,
            Some(_) => {
                let _ = store.remove(API_KEY_SECRET);
            }
            None => {}
        }
        if let Ok(mut client) = self.client.lock() {
            client.clear_cache();
        }
        self.api_key = load_secret(&self.paths, API_KEY_SECRET);
        self.settings = settings;
        self.revision += 1;
        cx.notify();
        Ok(())
    }

    /// Reads a secret from the vault by its Teto key (service client
    /// ids, tokens, Nautiljon credentials…), if one is stored.
    pub fn secret(&self, key: &str) -> Option<String> {
        load_secret(&self.paths, key)
    }

    /// Stores a secret in the vault; an empty value removes it.
    pub fn store_secret(&self, key: &str, value: &str) -> Result<(), String> {
        let store = secret_store(&self.paths.secrets_dir());
        if value.is_empty() {
            let _ = store.remove(key);
            return Ok(());
        }
        store
            .store(key, value.as_bytes())
            .map_err(|error| error.to_string())
    }

    /// Signs in to `service` in the browser, with the client id (and secret)
    /// kept in the vault. Returns at once; the outcome arrives as a toast. A
    /// sign-in already waiting is cancelled.
    pub fn sign_in(&mut self, service: Service, cx: &mut Context<Self>) {
        self.cancel_sign_in(cx);
        let cancel = Arc::new(AtomicBool::new(false));
        self.sign_in = Some(SignIn {
            service,
            cancel: cancel.clone(),
        });
        let paths = self.paths.clone();
        self._sign_in = Some(cx.spawn(async move |this, cx| {
            let flag = cancel.clone();
            let outcome = cx
                .background_executor()
                .spawn(async move {
                    match sign_in_kind(service) {
                        Some(_) => accounts::browser_sign_in(&paths, service, &flag),
                        None => browser_sign_in(&paths, service, &flag).map_err(Refused::Said),
                    }
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                this.sign_in = None;
                match outcome {
                    Ok(name) => {
                        Toasts::post(
                            Toast::new(Outcome::Done, "toast-teto-validate-ok").name(name),
                            cx,
                        );
                    }
                    Err(refused) => {
                        let toast = Toast::new(Outcome::Failed, "toast-teto-signin-failed");
                        let toast = match refused {
                            Refused::Said(error) => {
                                log::warn!("teto: sign-in failed ({error})");
                                toast.detail(error)
                            }
                            Refused::Key(key) => {
                                log::warn!("teto: sign-in failed ({key})");
                                toast.note(key)
                            }
                        };
                        Toasts::post(toast, cx);
                    }
                }
                this.accounts_changed(cx);
            });
        }));
        cx.notify();
    }

    /// Stops waiting for the browser; nothing is stored after this.
    pub fn cancel_sign_in(&mut self, cx: &mut Context<Self>) {
        if let Some(pending) = self.sign_in.take() {
            pending.cancel.store(true, Ordering::Relaxed);
            cx.notify();
        }
    }

    /// The service whose sign-in is waiting on the browser.
    pub fn signing_in(&self) -> Option<Service> {
        self.sign_in.as_ref().map(|pending| pending.service)
    }

    /// A blocking check of the stored MyAnimeList token, refreshing it once if
    /// MyAnimeList refuses it. Yields the account name; run it off the UI thread.
    pub fn mal_validation(&self) -> impl FnOnce() -> Result<String, String> + Send + 'static {
        let paths = self.paths.clone();
        move || validate_mal(&paths)
    }

    pub fn mal_configured(&self) -> bool {
        self.secret(mal::ACCESS_TOKEN_SECRET).is_some()
    }

    pub fn anilist_configured(&self) -> bool {
        self.secret(teto_core::services::anilist::ACCESS_TOKEN_SECRET)
            .is_some()
    }

    pub fn nautiljon_configured(&self) -> bool {
        self.secret(teto_core::services::nautiljon::USERNAME_SECRET)
            .is_some()
            && self
                .secret(teto_core::services::nautiljon::PASSWORD_SECRET)
                .is_some()
    }

    /// Whether an account of `service` is signed in to.
    pub fn configured(&self, service: Service) -> bool {
        self.token_mark(service).is_some()
    }

    /// The client id saved for `service`, one of those with a [`sign_in_kind`].
    pub fn account_client(&self, service: Service) -> Option<String> {
        self.secret(accounts::keys(service)?.client)
    }

    /// Keeps what was typed to sign in to `service`, one of those with a [`sign_in_kind`]. An
    /// empty value leaves the saved one. Tells whether there was any.
    pub fn save_account(
        &mut self,
        service: Service,
        client: &str,
        secret: &str,
        token: &str,
        cx: &mut Context<Self>,
    ) -> Result<bool, String> {
        let Some(keys) = accounts::keys(service) else {
            return Ok(false);
        };
        let typed = [
            (keys.client, client),
            (keys.secret, secret),
            (keys.access, token),
        ];
        let mut any = false;
        for (key, value) in typed {
            if !value.trim().is_empty() {
                self.store_secret(key, value.trim())?;
                any = true;
            }
        }
        if service.token_days().is_some() && !token.trim().is_empty() {
            self.change_uploads(|uploads| {
                uploads.token_since.insert(service, now());
            })?;
        }
        self.accounts_changed(cx);
        Ok(any)
    }

    /// How many days the token of `service` still has at most, once there are few of them left.
    pub fn token_ends_in(&self, service: Service) -> Option<u32> {
        let since = self.uploads.token_since.get(&service)?;
        let left = service.token_days()? - (now() - since) / DAY;
        u32::try_from(left.max(0))
            .ok()
            .filter(|left| *left <= TOKEN_NOTICE)
    }

    /// Tells the user once a day which token is about to end. One saved before its date was kept
    /// counts from the first time it is seen.
    fn watch_tokens(&mut self, cx: &mut Context<Self>) {
        self._tokens = Some(cx.spawn(async move |this, cx| {
            while this.update(cx, |this, cx| this.check_tokens(cx)).is_ok() {
                cx.background_executor()
                    .timer(Duration::from_millis(DAY.unsigned_abs()))
                    .await;
            }
        }));
    }

    fn check_tokens(&mut self, cx: &mut Context<Self>) {
        for service in Service::ALL {
            if service.token_days().is_none() || !self.configured(service) {
                continue;
            }
            if !self.uploads.token_since.contains_key(&service) {
                let noted = self.change_uploads(|uploads| {
                    uploads.token_since.insert(service, now());
                });
                if let Err(error) = noted {
                    log::warn!("teto: cannot note the date of a token ({error})");
                }
            }
            if self.token_ends_in(service).is_some() {
                let toast = Toast::new(Outcome::Warning, "toast-token-ends").name(service.name());
                Toasts::post(toast.lasting(), cx);
            }
        }
        cx.notify();
    }

    /// Forgets everything kept to sign in to `service`, one of those with a [`sign_in_kind`].
    pub fn forget_account(&mut self, service: Service, cx: &mut Context<Self>) {
        if let Some(keys) = accounts::keys(service) {
            for key in [keys.client, keys.secret, keys.access, keys.refresh] {
                let _ = self.store_secret(key, "");
            }
        }
        let _ = self.change_uploads(|uploads| {
            uploads.token_since.remove(&service);
        });
        self.accounts_changed(cx);
    }

    /// A blocking check of the account of `service`, which yields its name; run it off the UI
    /// thread. An `Err` is the Fluent key that says why.
    pub fn account_check(
        &self,
        service: Service,
    ) -> impl FnOnce() -> Result<String, &'static str> + Send + 'static {
        let paths = self.paths.clone();
        move || {
            accounts::validate(&paths, service).map_err(|refused| match refused {
                Refused::Key(key) => key,
                Refused::Said(_) => "upload-problem-down",
            })
        }
    }

    /// Reads which services Home links to again, for an account changed.
    fn accounts_changed(&mut self, cx: &mut Context<Self>) {
        let places: Vec<Service> = Service::ALL
            .into_iter()
            .filter(|service| sign_in_kind(*service).is_some() && self.configured(*service))
            .collect();
        if places != self.places {
            self.places = places;
            self.elsewhere.clear();
            self._elsewhere = None;
            self.look_up_elsewhere(cx);
        }
        cx.notify();
    }

    /// Looks the shown detection up on the services signed in to, once per anime. One that did not
    /// answer is asked again much later.
    fn look_up_elsewhere(&mut self, cx: &mut Context<Self>) {
        if self.places.is_empty() || self._elsewhere.is_some() {
            return;
        }
        let Some((seen, _)) = self.viewings.shown() else {
            return;
        };
        let ids = seen.now.ids();
        let due = match self.elsewhere.get(&ids) {
            None => true,
            Some(found) => found.again.is_some_and(|at| Instant::now() >= at),
        };
        if !due {
            return;
        }
        let known = self
            .odb
            .as_deref()
            .and_then(|odb| entry_of(odb, ids.mal, ids.anilist, ids.anidb));
        let Some(mal) = ids.mal.or_else(|| known?.mal_id) else {
            return;
        };
        let (paths, places) = (self.paths.clone(), self.places.clone());
        self._elsewhere = Some(cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { elsewhere::look_up(&paths, &places, mal) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.elsewhere.insert(ids, found);
                this._elsewhere = None;
                // Another anime may have taken its place meanwhile.
                this.look_up_elsewhere(cx);
                cx.notify();
            });
        }));
    }

    /// The services holding credentials, by slug, and the name of the account in use: the
    /// Jellyfin user being watched, as the filter names one or as the last playback showed.
    pub fn connections(&self) -> (Vec<&'static str>, Option<String>) {
        let connected = [
            (JELLYFIN, self.jellyfin_ready()),
            (MAL, self.mal_configured()),
            (ANILIST, self.anilist_configured()),
            (NAUTILJON, self.nautiljon_configured()),
        ]
        .into_iter()
        .chain(
            Service::ALL
                .into_iter()
                .filter(|service| sign_in_kind(*service).is_some())
                .map(|service| (service.id(), self.configured(service))),
        )
        .filter_map(|(slug, configured)| configured.then_some(slug))
        .collect();
        let account = self
            .jellyfin_ready()
            .then(|| {
                let user = self.settings.user_filter.trim();
                match user.is_empty() {
                    true => self
                        .viewings
                        .history()
                        .iter()
                        .find(|seen| seen.source == DetectionSource::Jellyfin)
                        .map(|seen| seen.now.user_name.trim().to_owned()),
                    false => Some(user.to_owned()),
                }
            })
            .flatten()
            .filter(|name| !name.is_empty());
        (connected, account)
    }

    pub fn jellyfin_settings(&self) -> &JellyfinSettings {
        &self.settings
    }

    pub fn jellyfin_ready(&self) -> bool {
        self.settings.enabled
            && !self.settings.server_url.trim().is_empty()
            && self
                .api_key
                .as_deref()
                .is_some_and(|key| !key.trim().is_empty())
    }

    pub fn odb_summary(&self) -> &str {
        &self.odb_summary
    }

    pub fn relations_summary(&self) -> &str {
        &self.relations_summary
    }

    pub fn odb_ready(&self) -> bool {
        self.odb.is_some()
    }

    /// What is being watched now, whichever source detected it.
    pub fn now_watching(&self) -> Option<&Seen> {
        self.viewings.live()
    }

    /// What the session saw, the latest started first.
    pub fn history(&self) -> &[Seen] {
        self.viewings.history()
    }

    /// The viewing `detection` describes, with the source it came from.
    pub fn shown(&self) -> Option<&Seen> {
        self.viewings.shown().map(|(seen, _)| seen)
    }

    /// What is watched now, or `None` once nothing is.
    pub fn watched(&self) -> Option<&Seen> {
        let (seen, current) = self.viewings.shown()?;
        current.then_some(seen)
    }

    /// The detection Home shows, one anime at a time: what is watched now, or the latest one of
    /// the session once nothing is playing. A new detection takes the place of the one shown;
    /// the session history keeps the earlier ones. It carries the pages it is linked to so far
    /// and what the user said about it.
    pub fn detection(&self) -> Option<Detection> {
        let (seen, current) = self.viewings.shown()?;
        Some(self.detection_of(seen, current))
    }

    /// One viewing of the session with the pages it is linked to so far and what the user said
    /// about it. `current` tells whether it is what is being watched.
    pub fn detection_of(&self, seen: &Seen, current: bool) -> Detection {
        let now = &seen.now;
        let links = self
            .links
            .get(&self.target_of(now))
            .cloned()
            .unwrap_or_default();
        let retained = retained_ids(now, &links, &self.cases);
        Detection {
            verdict: verdict_of(now, &retained, &self.cases),
            now: now.clone(),
            current,
            links,
            elsewhere: self
                .elsewhere
                .get(&now.ids())
                .map(|found| found.pages.clone())
                .unwrap_or_default(),
        }
    }

    /// Saves the anime this detection really is. It is applied at once to the detection and to
    /// the others of the same anime, and again to every later one.
    pub fn correct(&mut self, now: &TetoNow, expected: ExpectedIds, cx: &mut Context<Self>) {
        let retained = self.retained_of(now);
        self.label(now, VERDICT_WRONG, retained, expected, cx);
    }

    /// A blocking search of the offline database for the anime closest to a typed title, for the
    /// correction prompt to offer; run it off the UI thread.
    pub fn anime_search(&self, query: &str) -> impl FnOnce() -> Vec<AnimeChoice> + Send + 'static {
        let odb = self.odb.clone();
        let query = query.to_owned();
        move || {
            odb.map(|odb| search_anime(&odb, &query))
                .unwrap_or_default()
        }
    }

    /// A blocking search of the offline database for a title being typed, each anime with its
    /// poster; run it off the UI thread. `None` until there is a database.
    pub(crate) fn anime_finder(
        &self,
        query: &str,
    ) -> Option<impl FnOnce() -> Vec<(AnimeChoice, Option<String>)> + Send + 'static> {
        let odb = self.odb.clone()?;
        let (_, read) = self.details_reader()?;
        let query = query.to_owned();
        Some(move || {
            let found = find_anime(&odb, &query);
            let details = read(found.iter().map(AnimeChoice::ids).collect());
            let posters = details.into_iter().map(|known| known?.picture);
            found.into_iter().zip(posters).collect()
        })
    }

    fn retained_of(&self, now: &TetoNow) -> RetainedIds {
        let links = self
            .links
            .get(&self.target_of(now))
            .cloned()
            .unwrap_or_default();
        retained_ids(now, &links, &self.cases)
    }

    /// Records the verdict, saves the cases and re-reads every detection through them.
    fn label(
        &mut self,
        now: &TetoNow,
        verdict: &str,
        retained: RetainedIds,
        expected: ExpectedIds,
        cx: &mut Context<Self>,
    ) {
        let labeled_at_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_secs());
        let case = DetectionCase {
            key: case_key(&now.series, now.season, now.episode, now.is_movie),
            series: now.series.clone(),
            season: now.season,
            episode: now.episode,
            kind: match now.is_movie {
                true => "movie",
                false => "episode",
            }
            .to_owned(),
            year: now.year,
            episode_title: now.episode_title.clone(),
            jellyfin_anilist_id: now.jellyfin_anilist_id,
            jellyfin_anidb_id: now.jellyfin_anidb_id,
            retained,
            verdict: verdict.to_owned(),
            expected,
            labeled_at_unix,
        };
        Arc::make_mut(&mut self.cases).record(case);
        if let Err(error) = save_cases(&self.paths, &self.cases) {
            log::warn!("teto: cannot save the detection cases ({error})");
            Toasts::show(Outcome::Failed, "toast-detection-save-failed", cx);
        }
        let (odb, cases) = (self.odb.clone(), self.cases.clone());
        for seen in self.viewings.each_mut() {
            seen.now = corrected(seen.now.clone(), &cases, odb.as_deref());
        }
        // A poll already on its way answered before the correction: it is dropped.
        self.revision += 1;
        self.look_up_links(cx);
        cx.notify();
    }

    /// What a detection is looked up by on the three sites.
    fn target_of(&self, now: &TetoNow) -> LinkTarget {
        let expected = self
            .cases
            .correction_for(&now.series, now.season, now.episode, now.is_movie)
            .map(|case| &case.expected);
        let nautiljon = match expected {
            Some(expected) if expected.nautiljon_slug.is_some() => {
                NautiljonTarget::Slug(expected.nautiljon_slug.clone().unwrap_or_default())
            }
            Some(expected) if expected.nautiljon_id.is_some() => {
                NautiljonTarget::Id(expected.nautiljon_id.unwrap_or_default())
            }
            _ => {
                let entry = self
                    .odb
                    .as_deref()
                    .and_then(|odb| entry_of(odb, now.mal_id, now.anilist_id, now.anidb_id));
                match entry {
                    Some(entry) => NautiljonTarget::Search {
                        work: Work::of(entry),
                        series: now.series.clone(),
                    },
                    // Without its year and format, a page would only be a guess.
                    None => NautiljonTarget::None,
                }
            }
        };
        LinkTarget {
            mal_id: now.mal_id,
            anilist_id: now.anilist_id,
            nautiljon,
        }
    }

    /// Starts the lookups the shown detection is missing: one task per distinct target, whose
    /// posters land one site at a time. A failed lookup is tried again after a pause.
    pub(crate) fn look_up_links(&mut self, cx: &mut Context<Self>) {
        self.dress(cx);
        self.look_up_elsewhere(cx);
        let wanted: Vec<LinkTarget> = self
            .detection()
            .iter()
            .map(|detection| self.target_of(&detection.now))
            .collect();
        for target in wanted {
            let pending = self.link_tasks.contains_key(&target);
            let wants = self
                .links
                .get(&target)
                .is_none_or(|links| links.wants_lookup(&target));
            if pending || !wants {
                continue;
            }
            let links = self.links.entry(target.clone()).or_default();
            let known = links.nautiljon.answered;
            let paths = self.paths.clone();
            let lookup = target.clone();
            let task = cx.spawn(async move |this, cx| {
                let job = lookup.clone();
                let (sender, receiver) = futures::channel::mpsc::unbounded();
                let work = cx.background_executor().spawn(async move {
                    fetch_links(&paths, &job, known, |step| {
                        let _ = sender.unbounded_send(step);
                    });
                });
                use futures::StreamExt as _;
                let mut steps = receiver;
                while let Some(step) = steps.next().await {
                    let applied = this.update(cx, |this, cx| {
                        if let Some(links) = this.links.get_mut(&lookup) {
                            step.apply(links);
                        }
                        this.fill_posters();
                        cx.notify();
                    });
                    if applied.is_err() {
                        return;
                    }
                }
                work.await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(links) = this.links.get_mut(&lookup) {
                        links.settled_at = Some(Instant::now());
                    }
                    this.link_tasks.remove(&lookup);
                    cx.notify();
                });
            });
            self.link_tasks.insert(target, task);
        }
    }

    /// Gives every viewing without a poster the one that is known, then reads in the offline
    /// database's local copy the posters nobody looked for yet.
    fn dress(&mut self, cx: &mut Context<Self>) {
        self.fill_posters();
        let mut wanted: Vec<AnimeIds> = Vec::new();
        for seen in self.viewings.history() {
            let ids = seen.now.ids();
            if !ids.is_empty() && !self.pictures.contains_key(&ids) && !wanted.contains(&ids) {
                wanted.push(ids);
            }
        }
        if wanted.is_empty() || self._pictures.is_some() {
            return;
        }
        let Some((_, reader)) = self.details_reader() else {
            return;
        };
        self._pictures = Some(cx.spawn(async move |this, cx| {
            let asked = wanted.clone();
            let found = cx
                .background_executor()
                .spawn(async move { reader(asked) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let pictures = found.into_iter().map(|details| details?.picture);
                this.pictures.extend(wanted.into_iter().zip(pictures));
                this._pictures = None;
                // What was seen while this was read has its turn.
                this.dress(cx);
                cx.notify();
            });
        }));
    }

    /// Gives the viewings that came without a poster the one of the offline database, or the one
    /// their AniList page answered with.
    fn fill_posters(&mut self) {
        let covers: HashMap<u32, String> = self
            .links
            .iter()
            .filter_map(|(target, links)| Some((target.anilist_id?, links.anilist.url.clone()?)))
            .collect();
        for seen in self.viewings.each_mut() {
            if seen.now.poster_url.is_some() {
                continue;
            }
            let listed = self.pictures.get(&seen.now.ids()).cloned().flatten();
            let cover = || covers.get(&seen.now.anilist_id?).cloned();
            seen.now.poster_url = listed.or_else(cover);
        }
    }
}

/// One site's answer to a lookup.
enum Found {
    Mal(Option<String>),
    AniList(Option<String>),
    Nautiljon(NautiljonLink),
}

impl Found {
    fn apply(self, links: &mut Pages) {
        match self {
            Self::Mal(url) => links.mal = Poster::found(url),
            Self::AniList(url) => links.anilist = Poster::found(url),
            Self::Nautiljon(page) => links.nautiljon = page,
        }
    }
}

/// The three lookups of one detection, in the order they are quickest, each reported as it ends.
/// Nautiljon is left alone when it has already answered (`known`).
/// Blocking: run it off the UI thread.
fn fetch_links(paths: &AppPaths, target: &LinkTarget, known: bool, mut report: impl FnMut(Found)) {
    match target.anilist_id {
        Some(id) => report(Found::AniList(anilist::cover_url(id).ok().flatten())),
        None => report(Found::AniList(None)),
    }
    report(Found::Mal(
        target.mal_id.and_then(|id| mal_poster(paths, id)),
    ));
    if known {
        return;
    }

    let username = load_secret(paths, nautiljon::USERNAME_SECRET).unwrap_or_default();
    let password = load_secret(paths, nautiljon::PASSWORD_SECRET).unwrap_or_default();
    let cookies = load_secret(paths, nautiljon::COOKIES_SECRET);
    let page = |lookup: Result<nautiljon::AnimeLookup, nautiljon::NautiljonError>| match lookup {
        Ok(found) => {
            if !found.cookies.is_empty() {
                let _ = secret_store(&paths.secrets_dir())
                    .store(nautiljon::COOKIES_SECRET, found.cookies.as_bytes());
            }
            NautiljonLink {
                id: found.id,
                slug: Some(found.slug).filter(|slug| !slug.is_empty()),
                poster: Poster::found(found.image_url),
                answered: true,
            }
        }
        Err(error) => {
            log::warn!("teto: Nautiljon lookup failed ({error})");
            NautiljonLink {
                poster: Poster::found(None),
                ..NautiljonLink::default()
            }
        }
    };
    let connected = !username.is_empty() && !password.is_empty();
    let link = match &target.nautiljon {
        NautiljonTarget::Search { work, series } if connected => page(nautiljon::find_page(
            cookies.as_deref(),
            &username,
            &password,
            work,
            series,
        )),
        NautiljonTarget::Slug(slug) if connected => page(nautiljon::fiche_by_slug(
            cookies.as_deref(),
            &username,
            &password,
            slug,
        )),
        NautiljonTarget::Id(id) => NautiljonLink {
            id: Some(*id),
            slug: None,
            poster: Poster::found(None),
            answered: true,
        },
        _ => NautiljonLink {
            poster: Poster::found(None),
            ..NautiljonLink::default()
        },
    };
    report(Found::Nautiljon(link));
}

/// The address of an anime's poster on MyAnimeList, which the offline database's local copy
/// holds: MyAnimeList itself is not asked. It blocks.
fn mal_poster(paths: &AppPaths, id: u32) -> Option<String> {
    let wanted = AnimeIds {
        mal: Some(id),
        ..AnimeIds::default()
    };
    let found = details::load(paths, &[wanted]).inspect_err(|error| {
        log::warn!("teto: cannot read a poster in the offline database ({error})");
    });
    found.ok()?.pop()??.picture
}

/// The whole browser sign-in to MyAnimeList or AniList, blocking: waits for the code, trades it for
/// tokens, stores them and returns the account name.
fn browser_sign_in(
    paths: &AppPaths,
    service: Service,
    cancel: &AtomicBool,
) -> Result<String, String> {
    let need = |key: &str| {
        load_secret(paths, key).ok_or_else(|| match service {
            Service::MyAnimeList => "no MyAnimeList client ID".to_owned(),
            _ => "no AniList client ID or client secret".to_owned(),
        })
    };
    let (client_id, client_secret) = match service {
        Service::MyAnimeList => (
            need(mal::CLIENT_ID_SECRET)?,
            load_secret(paths, mal::CLIENT_SECRET_SECRET),
        ),
        _ => (
            need(anilist::CLIENT_ID_SECRET)?,
            Some(need(anilist::CLIENT_SECRET_SECRET)?),
        ),
    };
    let listener = oauth::bind(oauth::CALLBACK_ADDRESS, cancel).map_err(|e| e.to_string())?;
    let state = oauth::random_token(32);
    let verifier = oauth::random_token(64);
    let url = match service {
        Service::MyAnimeList => mal::authorize_url(&client_id, &verifier, &state),
        _ => anilist::authorize_url(&client_id, &state),
    };
    open_url(&url).map_err(|error| format!("cannot open the browser ({error})"))?;
    let code = oauth::wait_for_code(&listener, &state, cancel, oauth::CALLBACK_WAIT)
        .map_err(|e| e.to_string())?;
    drop(listener);
    let unless_cancelled = || match cancel.load(Ordering::Relaxed) {
        true => Err(oauth::CallbackError::Cancelled.to_string()),
        false => Ok(()),
    };
    match service {
        Service::MyAnimeList => {
            let tokens = mal::exchange_code(&client_id, client_secret.as_deref(), &code, &verifier)
                .map_err(|e| e.to_string())?;
            unless_cancelled()?;
            store_mal_tokens(paths, &tokens)?;
            mal::validate_with_token(&tokens.access_token, Some(&client_id))
                .map_err(|e| e.to_string())
        }
        _ => {
            let token = anilist::exchange_code(
                &client_id,
                client_secret.as_deref().unwrap_or_default(),
                &code,
            )
            .map_err(|e| e.to_string())?;
            unless_cancelled()?;
            secret_store(&paths.secrets_dir())
                .store(anilist::ACCESS_TOKEN_SECRET, token.as_bytes())
                .map_err(|e| e.to_string())?;
            anilist::validate(&token).map_err(|e| e.to_string())
        }
    }
}

/// Keeps a fresh set of MyAnimeList tokens, dropping what the previous set left.
fn store_mal_tokens(paths: &AppPaths, tokens: &mal::MalTokens) -> Result<(), String> {
    let store = secret_store(&paths.secrets_dir());
    store
        .store(mal::ACCESS_TOKEN_SECRET, tokens.access_token.as_bytes())
        .map_err(|error| error.to_string())?;
    let expires_at = tokens.expires_in.and_then(|seconds| {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
        Some((now.as_secs() + seconds).to_string())
    });
    for (key, value) in [
        (mal::REFRESH_TOKEN_SECRET, tokens.refresh_token.as_deref()),
        (mal::EXPIRES_AT_SECRET, expires_at.as_deref()),
    ] {
        match value {
            Some(value) => store
                .store(key, value.as_bytes())
                .map_err(|error| error.to_string())?,
            None => {
                let _ = store.remove(key);
            }
        }
    }
    Ok(())
}

/// Runs `call` with the stored MyAnimeList token, and once more with a fresh one when
/// MyAnimeList refuses it. Blocking.
fn with_mal_token<T>(
    paths: &AppPaths,
    call: impl Fn(&str, Option<&str>) -> Result<T, mal::MalError>,
) -> Result<T, mal::MalError> {
    let token = load_secret(paths, mal::ACCESS_TOKEN_SECRET).ok_or(mal::MalError::Invalid(401))?;
    let client_id = load_secret(paths, mal::CLIENT_ID_SECRET);
    match call(&token, client_id.as_deref()) {
        Err(mal::MalError::Invalid(401)) => {}
        other => return other,
    }
    let fresh = renewed_mal_token(paths, &token, mal::refresh_tokens)?;
    call(&fresh, client_id.as_deref())
}

/// A new MyAnimeList token in the place of `stale`, which MyAnimeList refused. Renewing spends
/// the refresh token, so only one task does it at a time, and the ones that were refused
/// meanwhile take the token it got. Blocking.
fn renewed_mal_token(
    paths: &AppPaths,
    stale: &str,
    refresh: impl Fn(&str, Option<&str>, &str) -> Result<mal::MalTokens, mal::MalError>,
) -> Result<String, mal::MalError> {
    static RENEWING: Mutex<()> = Mutex::new(());
    let _one = RENEWING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(token) = load_secret(paths, mal::ACCESS_TOKEN_SECRET).filter(|now| now != stale) {
        return Ok(token);
    }
    let (Some(client_id), Some(refresh_token)) = (
        load_secret(paths, mal::CLIENT_ID_SECRET),
        load_secret(paths, mal::REFRESH_TOKEN_SECRET),
    ) else {
        return Err(mal::MalError::Invalid(401));
    };
    let secret = load_secret(paths, mal::CLIENT_SECRET_SECRET);
    let tokens = refresh(&client_id, secret.as_deref(), &refresh_token)?;
    store_mal_tokens(paths, &tokens).map_err(mal::MalError::Unavailable)?;
    Ok(tokens.access_token)
}

/// The vault keys of what a service is signed in to with.
fn sign_in_keys(service: Service) -> &'static [&'static str] {
    match service {
        Service::MyAnimeList => &[mal::ACCESS_TOKEN_SECRET],
        Service::AniList => &[anilist::ACCESS_TOKEN_SECRET],
        Service::Nautiljon => &[nautiljon::USERNAME_SECRET, nautiljon::PASSWORD_SECRET],
        _ => accounts::token_key(service),
    }
}

/// Whether the ids of a labelled detection are those of `ids`: at least one is the same, and none
/// is another.
fn labels(case: &DetectionCase, ids: &AnimeIds) -> bool {
    let known = AnimeIds {
        mal: case.expected.mal_id,
        anilist: case.expected.anilist_id,
        ..AnimeIds::default()
    };
    known.same_anime(&AnimeIds {
        nautiljon: None,
        anidb: None,
        ..ids.clone()
    })
}

/// What helps to find the page of an anime on Nautiljon: the one the user gave or confirmed for
/// it, the latest if they did so more than once, and what the offline database says of it.
fn clue(cases: &DetectionCases, odb: Option<&OfflineDb>, ids: &AnimeIds) -> Clue {
    let given = cases
        .cases
        .iter()
        .filter(|case| {
            case.expected.nautiljon_slug.is_some() || case.expected.nautiljon_id.is_some()
        })
        .filter(|case| labels(case, ids))
        .max_by_key(|case| case.labeled_at_unix);
    Clue {
        slug: given.and_then(|case| case.expected.nautiljon_slug.clone()),
        id: given.and_then(|case| case.expected.nautiljon_id),
        work: odb
            .and_then(|odb| entry_of(odb, ids.mal, ids.anilist, ids.anidb))
            .map(Work::of),
    }
}

/// The list Nautiljon gave, with the ids of the anime whose page the user gave or confirmed, or
/// that are one anime of the offline database for sure. Blocking.
fn fetched(listed: Vec<Listed>, cases: &DetectionCases, odb: Option<&OfflineDb>) -> Fetched {
    let works = odb.map(Works::new);
    let mut labelled: Vec<&DetectionCase> = cases.cases.iter().collect();
    labelled.sort_by_key(|case| case.labeled_at_unix);
    let given: HashMap<&str, AnimeIds> = labelled
        .into_iter()
        .filter_map(|case| {
            let ids = AnimeIds {
                mal: case.expected.mal_id,
                anilist: case.expected.anilist_id,
                ..AnimeIds::default()
            };
            let page = case.expected.nautiljon_slug.as_deref()?;
            (ids.mal.is_some() || ids.anilist.is_some()).then_some((page, ids))
        })
        .collect();
    let mut found = Fetched::default();
    let mut entries = Vec::with_capacity(listed.len());
    for Listed {
        entry,
        work,
        airing,
    } in listed
    {
        let Some(page) = entry.ids.nautiljon.clone() else {
            continue;
        };
        let sure = || works.as_ref()?.find(&work);
        let ids = given.get(page.as_str()).cloned().or_else(|| {
            sure().map(|known| AnimeIds {
                mal: known.mal_id,
                anilist: known.anilist_id,
                anidb: known.anidb_id,
                nautiljon: None,
            })
        });
        if let Some(ids) = ids {
            found.named.insert(page.clone(), ids);
        }
        if airing {
            found.airing.insert(page);
        }
        entries.push(entry);
    }
    found.parsed = Some(Parsed {
        format: ImportFormat::Nautiljon,
        entries,
        refused: Vec::new(),
    });
    found
}

fn agreement(odb: Option<&OfflineDb>, service: Service, ids: &AnimeIds) -> Agreement {
    let filed = odb.and_then(|odb| {
        let by_mal = ids.mal.and_then(|id| odb.by_mal_id(id))?;
        let by_anilist = ids.anilist.and_then(|id| odb.by_anilist_id(id))?;
        Some((by_mal, by_anilist))
    });
    match (service, filed) {
        (service, Some((a, b)))
            if service.is_named_by_mal() && !std::ptr::eq(a, b) && !are_halves(a, b) =>
        {
            Agreement::Differ
        }
        _ => Agreement::Agree,
    }
}

fn validate_mal(paths: &AppPaths) -> Result<String, String> {
    if load_secret(paths, mal::ACCESS_TOKEN_SECRET).is_none() {
        return Err("no MyAnimeList token: sign in first".to_owned());
    }
    with_mal_token(paths, mal::validate_with_token).map_err(|error| error.to_string())
}

/// What the user watches on Jellyfin now, before anything is recognized. Blocking: run it off
/// the UI thread.
fn poll_reading(
    client: &mut JellyfinClient,
    settings: &JellyfinSettings,
    api_key: &str,
) -> Option<Reading> {
    let playbacks = match client.poll(settings, api_key) {
        Ok(playbacks) => playbacks,
        Err(error) => {
            log::warn!("teto: cannot poll Jellyfin ({error})");
            return None;
        }
    };
    Some(reading_of(preferred(playbacks)?))
}

/// One poll-and-resolve cycle, synchronous so tests can drive it
/// against a mock Jellyfin server without a gpui executor.
#[allow(clippy::too_many_arguments)]
#[cfg(test)]
fn poll_and_resolve(
    client: &mut JellyfinClient,
    settings: &JellyfinSettings,
    api_key: &str,
    odb: Option<&OfflineDb>,
    relations: Option<&RelationsDb>,
    cases: &DetectionCases,
    fetch_poster: bool,
) -> Option<TetoNow> {
    let reading = poll_reading(client, settings, api_key)?;
    let mut now = crate::sources::resolve_reading(reading, odb, relations, cases);
    now.poster_url = match (fetch_poster, now.anilist_id) {
        (true, Some(id)) => anilist::cover_url(id).ok().flatten(),
        _ => None,
    };
    Some(now)
}

/// What Jellyfin says of a playback, for the recognizer.
pub(crate) fn reading_of(playback: JellyfinPlayback) -> Reading {
    let movie = playback.kind == MediaKind::Movie;
    let item = match movie {
        // The picture of a film is its own item's.
        true => playback.poster_item_id.clone(),
        false => playback.place.item_id.clone(),
    };
    let place = (!item.is_empty()).then(|| Place::Jellyfin {
        item,
        series: playback.place.series_id.clone(),
        user: playback.place.user_id.clone(),
        device: playback.device_name.clone(),
    });
    Reading {
        series: playback.series,
        episode_title: playback.episode_title,
        season: Some(playback.season),
        episode: playback.episode,
        is_movie: playback.kind == MediaKind::Movie,
        progress: playback.progress,
        duration_secs: playback.duration_secs,
        paused: playback.paused,
        user_name: playback.user_name,
        device_name: playback.device_name,
        year: playback.year,
        anilist_id: playback.anilist_id,
        anidb_id: playback.anidb_id,
        any_video: false,
        spoken: playback.spoken,
        place,
    }
}

/// What a poll of Jellyfin found.
struct Polled {
    now: TetoNow,
    spoken: Option<Spoken>,
    place: Option<Place>,
}

async fn poll_once(
    client: &Arc<Mutex<JellyfinClient>>,
    snapshot: &Snapshot,
    revision_changed: bool,
    cx: &mut gpui::AsyncApp,
) -> Option<Polled> {
    let settings = snapshot.settings.clone();
    let api_key = snapshot.api_key.clone().unwrap_or_default();
    let odb = snapshot.odb.clone();
    let relations = snapshot.relations.clone();
    let cases = snapshot.cases.clone();
    let known = snapshot.known.clone();
    let client = client.clone();
    cx.background_executor()
        .spawn(async move {
            let mut guard = client.lock().ok()?;
            if revision_changed {
                guard.clear_cache();
            }
            let reading = poll_reading(&mut guard, &settings, &api_key)?;
            drop(guard);
            // The cover comes with the page lookups: asking for it at every poll would spend the
            // few requests AniList allows a minute.
            let (spoken, place) = (reading.spoken, reading.place.clone());
            let now = known.recognize(reading, &odb, &relations, &cases);
            Some(Polled { now, spoken, place })
        })
        .await
}

/// A site the scan loop reads, at its own rate.
struct Watched {
    site: Arc<CompiledSite>,
    interval: Duration,
    read_at: Option<Instant>,
}

impl Watched {
    /// How long until its turn comes; nothing for one never read.
    fn rest(&self) -> Duration {
        self.read_at.map_or(Duration::ZERO, |at| {
            self.interval.saturating_sub(at.elapsed())
        })
    }
}

/// The scan settings a source is read by.
fn values_of(scan: &ScanSettings, source: &DetectionSource) -> ScanValues {
    match source {
        DetectionSource::Jellyfin => scan.jellyfin.over(scan.defaults),
        DetectionSource::Player { .. } => scan.players.over(scan.defaults),
        DetectionSource::Site { id, .. } => {
            let own = scan.sites.get(id).copied().unwrap_or_default();
            own.over(scan.defaults.for_sites())
        }
    }
}

/// Reads the browsers once and resolves what is watched on each of `sites`. Blocking: run it off
/// the UI thread.
fn scan_sites(
    scanner: &BrowserScanner,
    sites: &[Arc<CompiledSite>],
    snapshot: &Snapshot,
) -> Result<(Reach, Vec<Seen>), ScanError> {
    let scan = scanner.scan()?;
    let found = sites.iter().filter_map(|site| {
        let (reading, state) = read_site(site, &scan)?;
        let (spoken, place) = (reading.spoken, reading.place.clone());
        let now =
            snapshot
                .known
                .recognize(reading, &snapshot.odb, &snapshot.relations, &snapshot.cases);
        let source = DetectionSource::Site {
            id: site.site.id,
            name: site.site.name.clone(),
        };
        Some(Seen::new(now, source, state).spoken(spoken).placed(place))
    });
    Ok((scan.reach, found.collect()))
}

/// An active playback wins over a paused one; otherwise the first.
fn preferred(mut playbacks: Vec<JellyfinPlayback>) -> Option<JellyfinPlayback> {
    match playbacks.iter().position(|playback| !playback.paused) {
        Some(at) => Some(playbacks.swap_remove(at)),
        None => playbacks.into_iter().next(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use teto_core::data::detection_cases::VERDICT_RIGHT;
    use teto_core::domain::odb::OdbEntry;

    /// Serves `sessions_body` for `/Sessions` and `item_body` otherwise, until the deadline, like
    /// the Jellyfin tests of the `teto` crate.
    fn serve(
        listener: TcpListener,
        sessions_body: String,
        item_body: String,
    ) -> std::thread::JoinHandle<()> {
        std::thread::spawn(move || {
            let _ = listener.set_nonblocking(true);
            let deadline = std::time::Instant::now() + Duration::from_secs(5);
            while std::time::Instant::now() < deadline {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        // Windows gives it the mode of the listener: a request still on its way
                        // would read as none.
                        let _ = stream.set_nonblocking(false);
                        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                        let mut request = Vec::new();
                        let mut buf = [0u8; 1024];
                        while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                            match stream.read(&mut buf) {
                                Ok(0) | Err(_) => break,
                                Ok(n) => request.extend_from_slice(&buf[..n]),
                            }
                        }
                        let text = String::from_utf8_lossy(&request).into_owned();
                        let body = if text.starts_with("GET /Sessions") {
                            &sessions_body
                        } else {
                            &item_body
                        };
                        let response = format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        );
                        let _ = stream.write_all(response.as_bytes());
                        let _ = stream.flush();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        })
    }

    #[test]
    fn mock_jellyfin_poll_resolves_and_surfaces_on_home() {
        let body = r#"[{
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
        }]"#;
        let listener = TcpListener::bind("127.0.0.1:0").expect("a local listener");
        let address = listener.local_addr().expect("a local address");
        let server = serve(listener, body.to_owned(), "{}".to_owned());

        let mut settings = JellyfinSettings {
            enabled: true,
            server_url: format!("http://{address}"),
            user_filter: String::new(),
            require_anime_tag: false,
            ..JellyfinSettings::default()
        };
        settings.server_url = format!("http://{address}");

        let odb = OfflineDb::from_entries(vec![OdbEntry {
            mal_id: Some(52991),
            anilist_id: Some(154587),
            anidb_id: None,
            title: "Frieren: Beyond Journey's End".to_owned(),
            synonyms: vec!["Sousou no Frieren".to_owned()],
            kind: "TV".to_owned(),
            episodes: Some(28),
            year: Some(2023),
            season: Some("FALL".to_owned()),
            related: Vec::new(),
        }]);
        let relations = RelationsDb::parse("");

        // Saved-settings path, as the Accounts page drives it through
        // `save_jellyfin`: settings to their JSON file, the API key to
        // the vault, then both read back for the poll.
        let root = std::env::temp_dir().join(format!(
            "host-teto-test-{}-{}",
            std::process::id(),
            address.port()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::from_roots(teto_core::platform::dirs::PlatformDirs {
            config_root: root.join("config"),
            data_root: root.join("data"),
            cache_root: root.join("cache"),
        });
        save_settings(&paths, &settings).expect("settings saved");
        secret_store(&paths.secrets_dir())
            .store(API_KEY_SECRET, b"secret-token-123")
            .expect("api key vaulted");
        let raw = std::fs::read_to_string(paths.jellyfin_config()).expect("config file");
        assert!(!raw.contains("secret-token-123"), "no secret in the JSON");
        assert!(!raw.contains(API_KEY_SECRET), "no secret key in the JSON");
        let settings = load_settings(&paths);
        assert_eq!(settings.server_url, format!("http://{address}"));
        assert!(settings.enabled);
        let api_key = load_secret(&paths, API_KEY_SECRET).expect("vaulted api key");
        assert_eq!(api_key, "secret-token-123");

        let mut client = JellyfinClient::new();
        let now = poll_and_resolve(
            &mut client,
            &settings,
            &api_key,
            Some(&odb),
            Some(&relations),
            &DetectionCases::default(),
            false,
        )
        .expect("a resolved viewing");
        let _ = std::fs::remove_dir_all(&root);

        assert_eq!(now.series, "Sousou no Frieren");
        assert_eq!(now.season, 1);
        assert_eq!(now.episode, 5);
        assert_eq!(
            now.resolved_title.as_deref(),
            Some("Frieren: Beyond Journey's End")
        );
        assert_eq!(now.local_episode, Some(5));
        assert_eq!(now.mal_id, Some(52991));
        assert_eq!(now.anilist_id, Some(154587));

        server.join().expect("the test server");
    }

    #[test]
    fn a_refused_token_is_renewed_once_for_everyone_who_was_refused() {
        let root = std::env::temp_dir().join(format!("host-teto-renew-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::from_roots(teto_core::platform::dirs::PlatformDirs {
            config_root: root.join("config"),
            data_root: root.join("data"),
            cache_root: root.join("cache"),
        });
        let vault = secret_store(&paths.secrets_dir());
        let put = |key: &str, value: &str| vault.store(key, value.as_bytes()).expect("stored");
        put(mal::ACCESS_TOKEN_SECRET, "old");
        let never = |_: &str, _: Option<&str>, _: &str| -> Result<mal::MalTokens, mal::MalError> {
            panic!("the service is not asked")
        };
        // A pasted token has nothing to be renewed with.
        assert_eq!(
            renewed_mal_token(&paths, "old", never),
            Err(mal::MalError::Invalid(401))
        );
        put(mal::CLIENT_ID_SECRET, "client");
        put(mal::REFRESH_TOKEN_SECRET, "refresh");
        let renew = |client: &str, _: Option<&str>, refresh: &str| {
            assert_eq!((client, refresh), ("client", "refresh"));
            Ok(mal::MalTokens {
                access_token: "new".to_owned(),
                refresh_token: Some("next".to_owned()),
                expires_in: None,
            })
        };
        assert_eq!(
            renewed_mal_token(&paths, "old", renew),
            Ok("new".to_owned())
        );
        // Someone else refused with the old one finds the new one there.
        assert_eq!(
            renewed_mal_token(&paths, "old", never),
            Ok("new".to_owned())
        );
        let refresh = load_secret(&paths, mal::REFRESH_TOKEN_SECRET);
        assert_eq!(refresh.as_deref(), Some("next"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_ids_of_a_part_and_of_a_whole_show_do_not_agree() {
        let part = |mal_id, anilist_id| OdbEntry {
            mal_id,
            anilist_id,
            anidb_id: None,
            title: format!("Part {anilist_id:?}"),
            synonyms: Vec::new(),
            kind: "TV".to_owned(),
            episodes: Some(12),
            year: None,
            season: None,
            related: Vec::new(),
        };
        let odb = OfflineDb::from_entries(vec![part(Some(1), Some(11)), part(None, Some(12))]);
        let of = |service, mal, anilist| {
            let ids = AnimeIds {
                mal,
                anilist,
                ..AnimeIds::default()
            };
            agreement(Some(&odb), service, &ids)
        };
        let mal = Service::MyAnimeList;
        assert_eq!(of(mal, Some(1), Some(11)), Agreement::Agree);
        assert_eq!(of(mal, Some(1), Some(12)), Agreement::Differ);
        assert_eq!(of(Service::AniList, Some(1), Some(12)), Agreement::Agree);
        // The services that go by the id of MyAnimeList are as careful with it.
        assert_eq!(of(Service::Hikka, Some(1), Some(12)), Agreement::Differ);
        // One id, or one the database does not know, contradicts nothing.
        assert_eq!(of(mal, Some(1), None), Agreement::Agree);
        assert_eq!(of(mal, Some(1), Some(99)), Agreement::Agree);
    }

    #[test]
    fn the_two_halves_of_an_anime_the_database_did_not_join_go_together() {
        let half = |mal, anilist, title: &str, year| OdbEntry {
            mal_id: mal,
            anilist_id: anilist,
            anidb_id: None,
            title: title.to_owned(),
            synonyms: vec!["Umi no Tabi: Hajimari".to_owned()],
            kind: "TV".to_owned(),
            // Only one of them knows how many there are.
            episodes: mal.map(|_| 12),
            year: Some(year),
            season: Some("FALL".to_owned()),
            related: Vec::new(),
        };
        let of = |year| {
            let odb = OfflineDb::from_entries(vec![
                half(Some(1), None, "Umi no Tabi", 2026),
                half(None, Some(12), "Uminotabi", year),
            ]);
            let ids = AnimeIds {
                mal: Some(1),
                anilist: Some(12),
                ..AnimeIds::default()
            };
            agreement(Some(&odb), Service::MyAnimeList, &ids)
        };
        assert_eq!(of(2026), Agreement::Agree);
        assert_eq!(of(2020), Agreement::Differ, "another one of that name");
    }

    #[test]
    fn a_page_on_nautiljon_comes_from_what_the_user_said_of_the_same_anime() {
        let case = |mal, anilist, page: &str, at| DetectionCase {
            key: format!("Some Show|1|{at}|Episode"),
            series: "Some Show".into(),
            season: 1,
            episode: 1,
            kind: "episode".into(),
            year: None,
            episode_title: None,
            jellyfin_anilist_id: None,
            jellyfin_anidb_id: None,
            retained: RetainedIds::default(),
            verdict: VERDICT_RIGHT.into(),
            expected: ExpectedIds {
                mal_id: mal,
                anilist_id: anilist,
                nautiljon_slug: Some(page.to_owned()),
                ..ExpectedIds::default()
            },
            labeled_at_unix: at,
        };
        let cases = DetectionCases {
            cases: vec![
                case(Some(1), Some(11), "new", 9),
                case(Some(1), None, "old", 3),
                // Another part of the show, which MyAnimeList files under one id.
                case(Some(1), Some(12), "second+part", 20),
                // The same title and nothing else in common.
                case(None, None, "same+title", 30),
            ],
        };
        let ids = |mal, anilist| AnimeIds {
            mal,
            anilist,
            ..AnimeIds::default()
        };
        let page = |ids: &AnimeIds| clue(&cases, None, ids).slug;
        assert_eq!(page(&ids(Some(1), Some(11))).as_deref(), Some("new"));
        assert_eq!(page(&ids(None, Some(12))).as_deref(), Some("second+part"));
        assert_eq!(page(&ids(Some(2), Some(11))), None);
        assert_eq!(page(&ids(Some(3), None)), None);
    }

    #[test]
    fn the_folders_stay_apart_from_the_standalone_ones() {
        let paths = app_paths();
        let (Some(config), Some(data), Some(cache)) = (
            dirs::config_dir(),
            dirs::data_local_dir(),
            dirs::cache_dir(),
        ) else {
            return;
        };
        let config_teto = config.join("teto").join("teto");
        let data_teto = data.join("teto").join("teto");

        assert_eq!(paths.config_dir(), config_teto.join("config"));
        assert_eq!(
            paths.secrets_dir(),
            config_teto.join("config").join("secrets")
        );
        assert_eq!(
            paths.jellyfin_config(),
            config_teto.join("config").join("jellyfin.json")
        );
        assert_eq!(paths.logs_dir(), data_teto.join("logs"));
        assert_eq!(paths.log_file(), data_teto.join("logs").join("teto.log"));
        assert_eq!(
            paths.cache_dir(),
            cache.join("teto").join("teto").join("cache")
        );
        assert_ne!(paths.config_dir(), config.join("Teto").join("config"));
        assert_ne!(paths.config_dir(), config.join("teto").join("config"));
        assert_ne!(
            paths.secrets_dir(),
            config.join("Teto").join("config").join("secrets")
        );
        assert_ne!(
            paths.secrets_dir(),
            config
                .join("teto")
                .join("host-teto")
                .join("config")
                .join("secrets")
        );
    }
}
