//! App state as the views read it: the settings, the anime list, what is being watched, and every
//! service behind them. The views never call a service themselves.

mod accounts;
mod catalog;
mod detection;
mod discord;
mod elsewhere;
mod finder;
mod logging;
mod pages;
mod panels;
mod players;
mod redact;
mod resume;
mod roots;
mod settings;
mod sources;
mod sync;
mod teto;
#[cfg(not(windows))]
mod teto_key;
mod toast;
mod together;
mod updates;
mod upload;
mod voices;
mod watchlist;
mod window_shape;

pub use accounts::{SignInKind, sign_in_address, sign_in_kind, sign_in_page};
pub use catalog::{Anime, Catalog};
pub use detection::{
    AnimeChoice, Detection, NautiljonLink, Pages, Poster, Site, Verdict, ids_page, open_page,
};
pub use discord::{
    ApplicationId, Discord, IdProblem, Presence, PresenceButton, Reach as DiscordReach,
};
pub use elsewhere::Elsewhere;
pub use finder::{Finder, Found};
pub use logging::log_file;
pub use panels::{Item, Panels, Slot, Variant};
pub use players::{MpvOffer, RunningPlayer};
pub use redact::redact;
pub use resume::Resumes;
pub use roots::test_profile;
pub use settings::{
    AppSettings, Closing, FilterValue, PageWidth, PlayerBarIsland, PlayerBarLayout, Reloaded,
    SYSTEM_FONT, SideTab, ThemeFamily, ThemeVariant, remember_window, window_placement,
};
pub use sources::{DetectionSource, PlayState, RuleTrial, Seen, try_mpv_rules, try_rules};
pub use sync::{ServiceReport, Skipped, SyncChange, SyncRefusal, SyncReport};
pub use teto::{ScanScope, SiteDraft, SiteFailure, SiteSight, Teto, TetoNow};
pub use teto_core::data::examples;
pub use teto_core::data::export::ExportFormat;
pub use teto_core::data::import::{Fate, ImportError, ImportFormat, LineError, Planned, Refused};
pub use teto_core::data::watchlist::Queued;
pub use teto_core::data::watchlist::Removal;
pub use teto_core::domain::cast::VoiceActor;
pub use teto_core::domain::details::Group;
pub use teto_core::domain::links::{read_anilist_id, read_mal_id};
pub use teto_core::domain::pace::Pace;
pub use teto_core::domain::resume::Support;
pub use teto_core::domain::scan::{MINUTES_MAX, PERCENT_MAX, POLL_SECS, ScanOverrides, ScanValues};
pub use teto_core::domain::site::{
    Extracted, RuleError, RuleTarget, SiteError, SiteId, SiteRule, TrackingSite,
};
pub use teto_core::domain::spoken::Language as VoiceLanguage;
pub use teto_core::domain::sync::Field as SyncField;
pub use teto_core::domain::upload::{
    Pause as UploadPause, Problem as UploadProblem, Service as ListService,
};
pub use teto_core::domain::watchlist::{AnimeIds, Entry, EntryError, SCORE, Status};
pub use teto_core::platform::browsers::{Reach, ScanError};
pub use teto_core::platform::firewall::PORTS as SESSION_PORTS;
pub use teto_core::platform::players::Channel;
pub use teto_core::together::{
    Beyond, Control as TogetherControl, Episode as SharedEpisode, GuestId, Link as TogetherLink,
    LinkError, Name as PersonName, Network as PrivateNetwork, NetworkKind, PEOPLE, Person, Place,
    PrivateAddr, PublicAddr, RouterError, Standing, USUAL_PEOPLE, Visit, Way, Wish, WishId,
};
pub use toast::{Outcome, Target, Toast, ToastAction, Toasts};
pub use together::{
    Doorway, Internet, Obstacle, Opening, Party, Shown, Together, TogetherDialog, Watching,
    WishKind,
};
pub use updates::{REPOSITORY, Release, UpdateState, Updates, version};
pub use upload::{
    Aside, Hold, Unsent, UploadState, Uploaded, nautiljon_address, nautiljon_page, nautiljon_slug,
    problem_key,
};
pub use voices::{Cast, Casting, Voices, VoicesState};
pub use watchlist::{
    Added, EntryDraft, ImportPreview, ImportReport, Recent, SaveRefusal, Synced, Watchlist,
    WatchlistState, today,
};
pub use window_shape::{apply_window_rounding, install_rounded_window_hook};

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use gpui::{App, AppContext as _, Context, Entity, Global, Task};
use tokio::runtime::Runtime;
use tokio::task::JoinHandle;

/// The shared runtime for the frontend's own background work.
#[derive(Clone)]
pub struct Io {
    runtime: Arc<Runtime>,
}

impl Global for Io {}

/// Worker threads for the tokio runtime.
const WORKERS: usize = 4;
/// The ceiling on blocking threads.
const BLOCKING: usize = 8;
/// How long an idle blocking thread lingers before it exits.
const LINGER: Duration = Duration::from_secs(2);

impl Io {
    pub fn new() -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(WORKERS)
            .max_blocking_threads(BLOCKING)
            .thread_keep_alive(LINGER)
            .thread_name("teto-io")
            .enable_all()
            .build()?;
        Ok(Self {
            runtime: Arc::new(runtime),
        })
    }

    pub fn global(cx: &App) -> Self {
        cx.global::<Self>().clone()
    }

    pub fn handle(&self) -> tokio::runtime::Handle {
        self.runtime.handle().clone()
    }

    pub fn spawn<F>(&self, future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.runtime.spawn(future)
    }

    /// Loads on tokio and applies the result on the entity's thread. The caller retains the task.
    pub fn load<E: 'static, T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T>> + Send + 'static,
        apply: impl FnOnce(&mut E, Result<T>, &mut Context<E>) + 'static,
        cx: &mut Context<E>,
    ) -> Task<()> {
        let io = self.clone();
        cx.spawn(async move |this, cx| {
            let loaded = join(io.spawn(work)).await;
            this.update(cx, |this, cx| apply(this, loaded, cx)).ok();
        })
    }

    pub fn spawn_blocking<F, R>(&self, func: F) -> JoinHandle<R>
    where
        F: FnOnce() -> R + Send + 'static,
        R: Send + 'static,
    {
        self.runtime.spawn_blocking(func)
    }
}

pub(crate) async fn join<T>(handle: JoinHandle<Result<T>>) -> Result<T> {
    handle.await?
}

pub struct Hub {
    pub settings: Entity<AppSettings>,
    /// The status of what is watched on the user's Discord profile.
    pub discord: Entity<Discord>,
    /// Anime detection and the services the user connected.
    pub teto: Entity<Teto>,
    /// Where the anime of the list were left, to go on with them.
    pub resumes: Entity<Resumes>,
    /// Watching together with friends, each on their own Jellyfin.
    pub together: Entity<Together>,
    /// The anime of that list with their posters, studios and tags, for the pages that browse it.
    pub catalog: Entity<Catalog>,
    /// The voice actors of the anime on show, for the right panel.
    pub voices: Entity<Voices>,
    /// The Offline service: the anime list kept on this computer.
    pub watchlist: Entity<Watchlist>,
    pub updates: Entity<Updates>,
}

impl Global for Hub {}

impl Hub {
    pub fn global(cx: &App) -> &Self {
        cx.global()
    }
}

/// Creates every entity the views read.
pub fn init(cx: &mut App, io: Io) {
    cx.set_global(io.clone());
    let settings = cx.new(|cx| {
        let mut settings = AppSettings::load();
        settings.watch_files(cx);
        settings.report_broken(cx);
        settings.save_on_quit(cx);
        settings
    });
    let teto = cx.new(|cx| Teto::new(io.clone(), cx));
    let watchlist = cx.new(|cx| Watchlist::new(teto.clone(), cx));
    let catalog = cx.new(|cx| Catalog::new(watchlist.clone(), teto.clone(), cx));
    let voices = cx.new(|cx| Voices::new(teto.clone(), cx));
    let resumes = cx.new(|cx| Resumes::new(teto.clone(), watchlist.clone(), cx));
    let together = cx.new(|cx| Together::new(teto.clone(), io.clone(), cx));
    let updates = cx.new(|cx| Updates::new(settings.clone(), io.clone(), cx));
    let discord =
        cx.new(|cx| Discord::new(teto.clone(), catalog.clone(), settings.clone(), &io, cx));

    cx.set_global(Hub {
        settings,
        discord,
        teto,
        resumes,
        together,
        catalog,
        voices,
        watchlist,
        updates,
    });
}
