//! The Offline service: the user's anime list, kept on this computer with no account and no
//! network.
//!
//! The list lives in a SQLite file of Teto's (`teto_core::data::watchlist`). This entity holds it
//! in memory for the views, does every read and write off the UI thread, one after another, and
//! follows `Teto`: an episode that counts as watched moves its anime forward.

mod automatic;
#[cfg(test)]
mod bench;
mod draft;
mod uploads;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex, Weak};

use gpui::{Context, Entity, EventEmitter, Task};
use teto_core::data::export::{ExportFormat, export};
use teto_core::data::import::{
    Fate, ImportError, ImportFormat, Planned, Refused, plan, read as read_file, replacing,
};
use teto_core::data::watchlist::{
    Queued, Recent as RecentRow, Removal, Watchlist as Database, WatchlistError, now,
};
use teto_core::domain::pace::Turns;
use teto_core::domain::upload::{ByHand, Pause, Problem, Service};
use teto_core::domain::watchlist::{AnimeIds, Entry, EntryError};

pub(crate) use self::draft::Recognizer;
pub use self::draft::{Added, EntryDraft};

use self::automatic::Automatic;
use self::draft::add;
use self::uploads::{Turn, take_turn};
use crate::sync::{Fetched, ServiceReport, SyncReport, Unread, pull};
use crate::teto::Teto;
use crate::upload::{Gate, Uploads, ahead, by_hand, queue, rated};
use crate::{DetectionSource, Outcome, Seen, Toast, Toasts};

/// Where the list stands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WatchlistState {
    Loading,
    Ready,
    /// The file cannot be read, with why. Nothing is written while it stands so.
    Failed(String),
}

/// Why an entry typed by the user was not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveRefusal {
    /// Its values contradict each other.
    Invalid(EntryError),
    /// This other anime of the list has one of its ids.
    Duplicate(String),
    /// Nothing says which anime it is: no title, id or page.
    Nameless,
    /// The ids name two different anime.
    TwoAnime,
    /// No title was given, and what was names no anime that is known.
    Untitled,
    Failed(String),
}

impl From<WatchlistError> for SaveRefusal {
    fn from(error: WatchlistError) -> Self {
        match error {
            WatchlistError::Invalid(error) => Self::Invalid(error),
            WatchlistError::Duplicate(title) => Self::Duplicate(title),
            error => Self::Failed(error.to_string()),
        }
    }
}

/// A file read and compared to the list, for the user to look at before anything is written.
#[derive(Clone, Debug)]
pub struct ImportPreview {
    pub format: ImportFormat,
    pub rows: Vec<Planned>,
    pub refused: Vec<Refused>,
    /// Held for as long as the user looks at it: no sync starts by itself meanwhile.
    _review: Arc<()>,
}

/// What an import did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub added: usize,
    pub replaced: usize,
    /// Left as they were: the same, kept over the file's, or repeated in it.
    pub skipped: usize,
    /// The titles that could not be written, with why. The lines of the file that could not be
    /// read are counted by the preview.
    pub failed: Vec<(String, String)>,
}

/// A sync has ended, and its report can be read.
pub struct Synced {
    /// Nobody asked for it.
    pub quiet: bool,
    /// It found something only the user can decide to send.
    pub asks: bool,
}

impl EventEmitter<Synced> for Watchlist {}

/// The database, opened once and then used by one task at a time.
type Shared = Arc<Mutex<Option<Database>>>;

/// What tells a watched episode from another, so each is recorded once per session.
type Episode = (Option<crate::SiteId>, String, u32, u32);

/// The local watchlist, as the views read it.
pub struct Watchlist {
    database: Shared,
    path: PathBuf,
    entries: Rc<Vec<Entry>>,
    /// When an episode of each entry was last watched, for those where it is known.
    viewings: HashMap<i64, i64>,
    recents: Rc<Vec<Recent>>,
    state: WatchlistState,
    /// Whether watched episodes move the list forward on their own.
    recording: bool,
    recorded: HashSet<Episode>,
    teto: Entity<Teto>,
    /// The service a sync is reading, while one runs.
    syncing: Option<&'static str>,
    /// How the last sync of the session went.
    synced: Option<SyncReport>,
    /// Whether nobody asked for the sync that runs.
    quiet: bool,
    automatic: Automatic,
    /// The list was gone when the app opened, and an empty one was made. No sync starts by
    /// itself on it.
    lost: bool,
    /// Alive while the user looks at what an import would change.
    review: Weak<()>,
    /// What is sent to the services the user allowed.
    uploads: Uploads,
    /// What time it is, in milliseconds since 1970. Tests move it with their timers.
    clock: Rc<dyn Fn(&gpui::App) -> i64>,
    _sync: Task<()>,
    /// The work asked for, in order: each waits for the one before it.
    _work: Task<()>,
}

impl Watchlist {
    pub fn new(teto: Entity<Teto>, cx: &mut Context<Self>) -> Self {
        cx.observe(&teto, |this, _, cx| {
            this.record_watched(cx);
            // The offline database was read, or an account signed in again.
            this.stir(cx);
            this.follow_accounts(cx);
        })
        .detach();
        let (path, recording, gates) = {
            let teto = teto.read(cx);
            let gates: HashMap<Service, Arc<Gate>> = Service::ALL
                .into_iter()
                .map(|service| (service, Arc::new(Gate::new(teto.uploads_to(service)))))
                .collect();
            (teto.watchlist_path(), teto.records_watched(), gates)
        };
        let mut list = Self {
            database: Shared::default(),
            path,
            entries: Rc::default(),
            viewings: HashMap::new(),
            recents: Rc::default(),
            state: WatchlistState::Loading,
            recording,
            recorded: HashSet::new(),
            teto,
            syncing: None,
            synced: None,
            quiet: false,
            automatic: Automatic::default(),
            lost: false,
            review: Weak::new(),
            uploads: Uploads {
                gates,
                ..Uploads::default()
            },
            clock: Rc::new(|_| now()),
            _sync: Task::ready(()),
            _work: Task::ready(()),
        };
        list.follow_accounts(cx);
        list.sync_soon(cx);
        list.reload(cx);
        list
    }

    pub fn state(&self) -> &WatchlistState {
        &self.state
    }

    /// Every anime of the list, by title.
    pub fn entries(&self) -> Rc<Vec<Entry>> {
        self.entries.clone()
    }

    /// When an episode of `entry` was last watched, in seconds since 1970. For an anime watched
    /// before that was kept, it is the day it was finished, or else its last change. `None` when
    /// nothing of it was watched.
    pub fn viewed_at(&self, entry: &Entry) -> Option<i64> {
        if !is_watched(entry) {
            return None;
        }
        let known = self.viewings.get(&entry.id).map(|at| at / 1000);
        let finished = || {
            let noon = entry.finished_on?.at(12, 0, 0, 0);
            let noon = jiff::tz::TimeZone::system().to_timestamp(noon).ok()?;
            Some(noon.as_second())
        };
        let changed = || Some(entry.updated_at / 1000).filter(|at| *at > 0);
        known.or_else(finished).or_else(changed)
    }

    /// The episodes watched, the latest first, kept from one session to the next until they are
    /// cleared.
    pub fn recents(&self) -> Rc<Vec<Recent>> {
        self.recents.clone()
    }

    /// Forgets which episodes were watched when. The list itself stays as it is.
    pub fn clear_recents(&mut self, cx: &mut Context<Self>) {
        self.run(
            cx,
            |database| opened(database)?.clear_recents(),
            |_, result, cx| {
                if let Err(error) = result {
                    failed(error.to_string(), cx);
                }
            },
        );
    }

    pub fn recording(&self) -> bool {
        self.recording
    }

    /// Chooses whether watched episodes move the list forward on their own.
    pub fn set_recording(&mut self, recording: bool, cx: &mut Context<Self>) {
        let saved = self
            .teto
            .update(cx, |teto, _| teto.set_records_watched(recording));
        match saved {
            Ok(()) => self.recording = recording,
            Err(error) => failed(error, cx),
        }
        self.record_watched(cx);
        cx.notify();
    }

    /// Reads the list from its file again.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let path = self.path.clone();
        self.run(
            cx,
            move |database| {
                let new = database.is_none() && !path.exists();
                if database.is_none() {
                    *database = Some(Database::open(&path)?);
                }
                Ok(new)
            },
            |this, result, cx| {
                if matches!(result, Ok(true)) && this.teto.read(cx).had_list() {
                    this.lost = true;
                    this.warn_lost(cx);
                }
                this.state = match result {
                    Ok(_) => WatchlistState::Ready,
                    Err(error) => {
                        log::warn!("watchlist: cannot open the list ({error})");
                        WatchlistState::Failed(error.to_string())
                    }
                };
                this.record_watched(cx);
                this.stir(cx);
            },
        );
    }

    /// Saves `entry`, new or changed, as the user asked, and tells `done` how it went. What the
    /// services should know of it is sent to the ones the user allowed.
    pub fn save(
        &mut self,
        entry: Entry,
        done: impl FnOnce(Result<(), SaveRefusal>, &mut gpui::App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let services = self.uploads_to(cx);
        let complete = self.teto.read(cx).id_completion();
        self.run(
            cx,
            move |database| {
                let list = opened(database)?;
                let before = list
                    .entries()?
                    .into_iter()
                    .find(|known| known.id == entry.id);
                let entry = rated(before.as_ref(), entry).dated(before.as_ref(), today());
                let saved = list.save(entry)?;
                let Some(hand) = by_hand(before.as_ref(), &saved) else {
                    return Ok(None);
                };
                let aside = queue(list, &services, &saved, hand, &complete)?;
                Ok(Some((saved, aside)))
            },
            |this, result, cx| {
                let result = result.map(|changed| {
                    if let Some((entry, aside)) = changed {
                        this.set_aside(&entry, aside);
                    }
                });
                done(result.map_err(SaveRefusal::from), cx);
                this.hurry(cx);
            },
        );
    }

    /// Adds the anime the user describes, recognized as far as the offline database allows, and
    /// tells `done` how it went. One that is in the list already only takes what they typed or
    /// chose. No service is asked anything; what changed is sent as after [`Self::save`].
    pub fn add(
        &mut self,
        draft: EntryDraft,
        done: impl FnOnce(Result<Added, SaveRefusal>, &mut gpui::App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let services = self.uploads_to(cx);
        let teto = self.teto.read(cx);
        let (recognizer, complete) = (teto.recognizer(), teto.id_completion());
        self.run(
            cx,
            move |database| {
                let list = opened(database)?;
                let (added, changed) = match add(list, draft, &recognizer, &complete) {
                    Ok(added) => added,
                    Err(refusal) => return Ok(Err(refusal)),
                };
                let Some((saved, hand)) = changed else {
                    return Ok(Ok((added, None)));
                };
                let aside = queue(list, &services, &saved, hand, &complete)?;
                Ok(Ok((added, Some((saved, aside)))))
            },
            |this, result, cx| {
                let result = result.unwrap_or_else(|error| Err(error.into()));
                let result = result.map(|(added, changed)| {
                    if let Some((entry, aside)) = changed {
                        this.set_aside(&entry, aside);
                    }
                    added
                });
                done(result, cx);
                this.hurry(cx);
            },
        );
    }

    /// Takes `entry` off the list, and off the user's list on each service of `from`, which they
    /// chose for this anime. What a service cannot do now waits, and is said if it fails.
    pub fn remove(&mut self, entry: Entry, from: Vec<Service>, cx: &mut Context<Self>) {
        let ids = self.teto.read(cx).named_everywhere(&entry.ids);
        self.run(
            cx,
            move |database| opened(database)?.remove_from(entry.id, &ids, &from),
            |this, result, cx| {
                if let Err(error) = result {
                    failed(error.to_string(), cx);
                }
                this.hurry(cx);
            },
        );
    }

    /// Writes the whole list to `path` in `format`, replacing a file already there.
    pub fn export(&mut self, format: ExportFormat, path: PathBuf, cx: &mut Context<Self>) {
        self.run(
            cx,
            move |database| {
                let entries = opened(database)?.entries()?;
                export(&entries, format, &path).map_err(WatchlistError::Storage)?;
                Ok(entries.len())
            },
            |_, result, cx| match result {
                Ok(count) => {
                    Toasts::post(
                        Toast::new(Outcome::Done, "toast-watchlist-exported").count(count),
                        cx,
                    );
                }
                Err(error) => failed(error.to_string(), cx),
            },
        );
    }

    /// Reads the file at `path` and compares it to the list, changing nothing, and hands what it
    /// found to `done`.
    pub fn preview_import(
        &mut self,
        path: PathBuf,
        done: impl FnOnce(Result<ImportPreview, ImportError>, &mut gpui::App) + 'static,
        cx: &mut Context<Self>,
    ) {
        let complete = self.teto.read(cx).id_completion();
        let review = Arc::new(());
        self.review = Arc::downgrade(&review);
        self.run(
            cx,
            move |database| {
                let list = opened(database)?.entries()?;
                Ok(read_file(&path).map(|mut parsed| {
                    // The ids of the other services tell an anime apart from one filed under them.
                    for entry in &mut parsed.entries {
                        complete(&mut entry.ids);
                    }
                    ImportPreview {
                        format: parsed.format,
                        rows: plan(parsed.entries, &list),
                        refused: parsed.refused,
                        _review: review,
                    }
                }))
            },
            |_, result, cx| {
                let result =
                    result.unwrap_or_else(|error| Err(ImportError::File(error.to_string())));
                done(result, cx);
            },
        );
    }

    /// Writes what a preview showed: the new anime, and of the ones that differ only those whose
    /// place in `rows` is in `replace`. An entry changed since the preview is left alone.
    pub fn import(
        &mut self,
        rows: Vec<Planned>,
        replace: HashSet<usize>,
        done: impl FnOnce(Result<ImportReport, String>, &mut gpui::App) + 'static,
        cx: &mut Context<Self>,
    ) {
        self.run(
            cx,
            move |database| apply_import(opened(database)?, rows, &replace),
            |_, result, cx| done(result.map_err(|error| error.to_string()), cx),
        );
    }

    /// Whether nobody asked for the sync that runs.
    pub fn is_quiet(&self) -> bool {
        self.quiet
    }

    /// The service a sync is reading, or `None` when none runs.
    pub fn syncing(&self) -> Option<&'static str> {
        self.syncing
    }

    /// How the last sync of the session went.
    pub fn synced(&self) -> Option<&SyncReport> {
        self.synced.as_ref()
    }

    /// Reads the list of every connected service and merges it into the local one, one service
    /// after another. A service that fails does not stop the others. What the local list is then
    /// ahead on is found for the services the user allowed uploads to: in automatic mode it is
    /// sent, and by hand only reported, for [`Self::send_ahead`] to send it. A sync that runs is
    /// followed instead of starting another.
    pub fn sync(&mut self, cx: &mut Context<Self>) {
        if self.syncing.is_some() {
            // Now somebody waits for it.
            self.quiet = false;
            return cx.notify();
        }
        if let WatchlistState::Failed(error) = &self.state {
            return failed(error.clone(), cx);
        }
        // Syncing an empty list that was made anew is the user's answer to its loss.
        self.lost = false;
        self.start_sync(false, cx);
    }

    /// Starts a sync. A `quiet` one leaves out the accounts that are refused, and the sites that
    /// are rarely read, whose last report is kept.
    fn start_sync(&mut self, quiet: bool, cx: &mut Context<Self>) {
        if self.syncing.is_some() {
            return;
        }
        let mut services = self.teto.read(cx).list_services();
        if quiet {
            services.retain(|service| !self.is_refused(service.service, cx));
        }
        if services.is_empty() {
            if !quiet {
                Toasts::show(Outcome::Info, "toast-sync-nothing", cx);
            }
            return;
        }
        let services: Vec<_> = services
            .into_iter()
            .map(|service| (self.skipped(service.service, quiet, cx), service))
            .collect();
        if quiet && services.iter().all(|(skipped, _)| skipped.is_some()) {
            return;
        }
        let last = self.synced.clone().unwrap_or_default().services;
        self.quiet = quiet;
        self.syncing = services.first().map(|(_, first)| first.service.name());
        if !quiet {
            self.uploads.sent.clear();
        }
        self._sync = cx.spawn(async move |this, cx| {
            let mut report = SyncReport::default();
            let mut lists = Vec::new();
            for (skipped, service) in services {
                let (service, fetch) = (service.service, service.fetch);
                let name = service.name();
                if skipped.is_some() {
                    let known = last.iter().find(|last| last.service == Some(service));
                    let left = ServiceReport {
                        name,
                        service: Some(service),
                        skipped,
                        ..ServiceReport::default()
                    };
                    let kept = known.filter(|_| quiet).cloned();
                    report.services.push(kept.unwrap_or(left));
                    continue;
                }
                let started = this.update(cx, |this, cx| {
                    this.syncing = Some(name);
                    cx.notify();
                });
                if started.is_err() {
                    return;
                }
                if take_turn(&this, service, Turn::Read, cx).await.is_none() {
                    continue;
                }
                let answer = cx.background_executor().spawn(async move { fetch() }).await;
                if let Ok(fetched) = &answer
                    && let Some(parsed) = &fetched.parsed
                {
                    let airing = fetched.airing.clone();
                    lists.push((service, parsed.entries.clone(), airing));
                }
                let (sender, receiver) = futures::channel::oneshot::channel();
                let merging = this.update(cx, |this, cx| {
                    this.merge_service(service, answer, sender, cx);
                });
                if merging.is_err() {
                    return;
                }
                if let Ok(merged) = receiver.await {
                    report.services.push(ServiceReport {
                        service: Some(service),
                        ..merged
                    });
                }
            }
            let _ = this.update(cx, |this, cx| this.compare_lists(report, lists, cx));
        });
        cx.notify();
    }

    /// Finds what the local list has more than each list that was read, once all are merged,
    /// then ends the sync. Only the services the user allowed uploads to are looked at.
    fn compare_lists(
        &mut self,
        mut report: SyncReport,
        lists: Vec<(Service, Vec<Entry>, HashSet<String>)>,
        cx: &mut Context<Self>,
    ) {
        let allowed = self.uploads_to(cx);
        let read: Vec<Service> = lists.iter().map(|(service, ..)| *service).collect();
        let teto = self.teto.read(cx);
        let (complete, agree) = (teto.id_completion(), teto.id_agreement());
        self.run(
            cx,
            move |database| {
                for (service, remote, airing) in lists {
                    let found = report
                        .services
                        .iter_mut()
                        .find(|found| found.service == Some(service) && found.error.is_none());
                    let Some(found) = found.filter(|_| allowed.contains(&service)) else {
                        continue;
                    };
                    let compared = opened(database)
                        .and_then(|list| ahead(list, service, &remote, &airing, &complete, &agree));
                    match compared {
                        Ok(compared) => (found.ahead, found.unsendable) = compared,
                        // The lists were merged all the same, and that is still to be told.
                        Err(error) => {
                            log::warn!("watchlist: cannot compare with {} ({error})", found.name);
                        }
                    }
                }
                Ok(report)
            },
            move |this, result, cx| {
                let mut report = result.unwrap_or_default();
                let automatic = this.is_automatic(cx);
                let found = match automatic {
                    true => this.found_ahead(&mut report, cx),
                    false => Vec::new(),
                };
                let asks = report.services.iter().any(|part| {
                    let new = part.service.is_some_and(|service| read.contains(&service));
                    new && part.ahead.iter().any(|unsent| !unsent.gone || !automatic)
                });
                this.finish_sync(report, asks, cx);
                this.send_found(found, cx);
            },
        );
    }

    /// Merges what a service answered, in turn with every other change to the list.
    fn merge_service(
        &mut self,
        service: Service,
        answer: Result<Fetched, Unread>,
        done: futures::channel::oneshot::Sender<ServiceReport>,
        cx: &mut Context<Self>,
    ) {
        let name = service.name();
        let failure = move |error: String| ServiceReport {
            name,
            error: Some(error),
            ..ServiceReport::default()
        };
        let fetched = match answer {
            Ok(fetched) => fetched,
            Err(unread) => {
                log::warn!("watchlist: cannot read the list of {name} ({unread:?})");
                let report = match unread {
                    Unread::Said(error) => failure(error),
                    Unread::Problem(problem) => {
                        if service.stops_at(&problem) {
                            self.halt(service, problem.clone(), cx);
                        } else if problem == Problem::SignIn {
                            self.refuse(service, cx);
                        }
                        ServiceReport {
                            name,
                            problem: Some(problem),
                            ..ServiceReport::default()
                        }
                    }
                };
                let _ = done.send(report);
                return;
            }
        };
        let complete = self.teto.read(cx).id_completion();
        let at = (self.clock)(cx);
        self.run(
            cx,
            move |database| {
                let list = opened(database)?;
                list.pulled(service, at)?;
                pull(list, name, fetched, &complete)
            },
            move |_, result, _| {
                let report = result.unwrap_or_else(|error| failure(error.to_string()));
                let _ = done.send(report);
            },
        );
    }

    fn finish_sync(&mut self, report: SyncReport, asks: bool, cx: &mut Context<Self>) {
        self.syncing = None;
        self.synced_at(&report, cx);
        self.synced = Some(report);
        cx.emit(Synced {
            quiet: self.quiet,
            asks,
        });
        cx.notify();
    }

    /// Moves the list forward for every episode of the session that counts and was not taken
    /// yet. An anime the recognizer could not name is left out: there is nothing to file it by.
    fn record_watched(&mut self, cx: &mut Context<Self>) {
        if !self.recording || self.state != WatchlistState::Ready {
            return;
        }
        let watched: Vec<(Episode, Watched)> = {
            let teto = self.teto.read(cx);
            teto.history()
                .iter()
                .filter(|seen| seen.counted)
                .map(|seen| (episode_of(seen), seen))
                .filter(|(episode, _)| !self.recorded.contains(episode))
                .filter_map(|(episode, seen)| Some((episode, Watched::of(seen, teto)?)))
                .collect()
        };
        for (episode, watched) in watched {
            self.recorded.insert(episode);
            let services = self.uploads_to(cx);
            let complete = self.teto.read(cx).id_completion();
            self.run(
                cx,
                move |database| {
                    let list = opened(database)?;
                    let Some(moved) = record(list, watched)? else {
                        return Ok(None);
                    };
                    let aside = queue(list, &services, &moved, ByHand::default(), &complete)?;
                    Ok(Some((moved, aside)))
                },
                |this, result, cx| {
                    match result {
                        Ok(Some((entry, aside))) => this.set_aside(&entry, aside),
                        Ok(None) => {}
                        Err(error) => {
                            log::warn!("watchlist: cannot record a watched episode ({error})");
                        }
                    }
                    this.hurry(cx);
                },
            );
        }
    }

    /// Runs `work` on the database after everything asked before it, reads the list again and
    /// hands the result to `then`.
    fn run<T: Send + 'static>(
        &mut self,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Option<Database>) -> Result<T, WatchlistError> + Send + 'static,
        then: impl FnOnce(&mut Self, Result<T, WatchlistError>, &mut Context<Self>) + 'static,
    ) {
        let database = self.database.clone();
        let before = std::mem::replace(&mut self._work, Task::ready(()));
        self._work = cx.spawn(async move |this, cx| {
            before.await;
            let (result, now) = cx
                .background_executor()
                .spawn(async move {
                    let Ok(mut database) = database.lock() else {
                        let broken = "a previous write failed badly".to_owned();
                        return (Err(WatchlistError::Storage(broken)), None);
                    };
                    let result = work(&mut database);
                    let now = database.as_ref().and_then(|list| Held::read(list).ok());
                    (result, now)
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                if let Some(now) = now {
                    if !now.entries.is_empty() && !this.teto.read(cx).had_list() {
                        let noted = this.teto.update(cx, |teto, _| teto.note_list());
                        if let Err(error) = noted {
                            log::warn!("watchlist: cannot note that there is a list ({error})");
                        }
                    }
                    this.entries = Rc::new(now.entries);
                    this.viewings = now.viewings;
                    this.recents = recents(now.recents, &this.entries);
                    this.uploads.rows = now.uploads;
                    this.uploads.take_removals(now.removals);
                    this.uploads.turns = now.turns;
                    for (service, gate) in &this.uploads.gates {
                        gate.set_paused(now.pauses.contains_key(service));
                    }
                    this.uploads.pauses = now.pauses;
                }
                then(this, result, cx);
                this.end_batch(cx);
                cx.notify();
            });
        });
    }
}

/// An episode watched, or several marked at once, with its anime as the list has it now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recent {
    pub id: i64,
    pub entry: Entry,
    pub first: u32,
    pub last: u32,
    /// In seconds since 1970.
    pub at: i64,
}

fn recents(rows: Vec<RecentRow>, entries: &[Entry]) -> Rc<Vec<Recent>> {
    let known: HashMap<i64, &Entry> = entries.iter().map(|entry| (entry.id, entry)).collect();
    let rows = rows.into_iter().filter_map(|row| {
        Some(Recent {
            id: row.id,
            entry: (*known.get(&row.entry_id)?).clone(),
            first: row.first,
            last: row.last,
            at: row.at / 1000,
        })
    });
    Rc::new(rows.collect())
}

/// What the database holds, read again after every change.
struct Held {
    entries: Vec<Entry>,
    viewings: HashMap<i64, i64>,
    recents: Vec<RecentRow>,
    uploads: Vec<Queued>,
    removals: Vec<Removal>,
    pauses: HashMap<Service, Pause>,
    turns: HashMap<Service, Turns>,
}

impl Held {
    fn read(list: &Database) -> Result<Self, WatchlistError> {
        let turns = Service::ALL
            .into_iter()
            .map(|service| Ok((service, list.turns(service)?)))
            .collect::<Result<_, WatchlistError>>()?;
        Ok(Self {
            entries: list.entries()?,
            viewings: list.viewings()?,
            recents: list.recents()?,
            uploads: list.uploads()?,
            removals: list.removals()?,
            pauses: list.pauses()?,
            turns,
        })
    }
}

/// An episode that counts, with what is needed to file it.
struct Watched {
    title: String,
    ids: AnimeIds,
    total: Option<u32>,
    episode: u32,
}

impl Watched {
    fn of(seen: &Seen, teto: &Teto) -> Option<Self> {
        let now = &seen.now;
        let ids = AnimeIds {
            mal: now.mal_id,
            anilist: now.anilist_id,
            anidb: now.anidb_id,
            nautiljon: None,
        };
        if ids.mal.is_none() && ids.anilist.is_none() {
            return None;
        }
        Some(Self {
            title: now
                .resolved_title
                .clone()
                .unwrap_or_else(|| now.series.clone()),
            ids,
            total: teto.episodes_of(now),
            // The number inside the part the anime was resolved to, as the lists count it.
            episode: match now.is_movie {
                true => 1,
                false => now.local_episode.unwrap_or(now.episode),
            },
        })
    }
}

fn episode_of(seen: &Seen) -> Episode {
    let site = match &seen.source {
        DetectionSource::Jellyfin | DetectionSource::Player { .. } => None,
        DetectionSource::Site { id, .. } => Some(*id),
    };
    (
        site,
        seen.now.series.clone(),
        seen.now.season,
        seen.now.episode,
    )
}

/// Files one watched episode: on the anime's entry, or on a new one. Answers the entry when it
/// moved.
fn record(list: &mut Database, watched: Watched) -> Result<Option<Entry>, WatchlistError> {
    let known = list
        .entries()?
        .into_iter()
        .find(|entry| entry.ids.same_anime(&watched.ids));
    let mut entry = known.unwrap_or_else(|| Entry {
        title: watched.title,
        ..Entry::default()
    });
    entry.ids.completed_by(&watched.ids);
    entry.total = entry.total.or(watched.total);
    match entry.watched(watched.episode, today()) {
        Some(moved) => list.save(moved).map(Some),
        None => Ok(None),
    }
}

/// Whether an episode of the anime was watched.
pub fn is_watched(entry: &Entry) -> bool {
    entry.progress > 0 || entry.status.is_seen()
}

/// The day it is here.
pub fn today() -> jiff::civil::Date {
    jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::system())
        .date()
}

/// Writes the rows of a preview the user agreed to.
fn apply_import(
    list: &mut Database,
    rows: Vec<Planned>,
    replace: &HashSet<usize>,
) -> Result<ImportReport, WatchlistError> {
    let now = list.entries()?;
    let mut report = ImportReport::default();
    let mut writes = Vec::new();
    for (place, row) in rows.into_iter().enumerate() {
        match row.fate {
            Fate::New => writes.push(row.entry),
            Fate::Conflict(known) if replace.contains(&place) && now.contains(&known) => {
                writes.push(replacing(&known, &row.entry));
            }
            Fate::Conflict(_) | Fate::Same | Fate::Repeated => report.skipped += 1,
        }
    }
    let added: Vec<bool> = writes.iter().map(|entry| entry.id == 0).collect();
    for ((title, written), new) in list.import(writes)?.into_iter().zip(added) {
        match (written, new) {
            (Ok(()), true) => report.added += 1,
            (Ok(()), false) => report.replaced += 1,
            (Err(error), _) => report.failed.push((title, error.to_string())),
        }
    }
    Ok(report)
}

fn opened(database: &mut Option<Database>) -> Result<&mut Database, WatchlistError> {
    database
        .as_mut()
        .ok_or_else(|| WatchlistError::Storage("the list is not open".to_owned()))
}

fn failed(error: String, cx: &mut gpui::App) {
    Toasts::post(
        Toast::new(Outcome::Failed, "toast-watchlist-failed").detail(error),
        cx,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use teto_core::domain::watchlist::Status;

    fn watched(mal: u32, anilist: Option<u32>, episode: u32) -> Watched {
        Watched {
            title: "Some Show".to_owned(),
            ids: AnimeIds {
                mal: Some(mal),
                anilist,
                ..AnimeIds::default()
            },
            total: Some(12),
            episode,
        }
    }

    #[test]
    fn an_import_replaces_only_what_was_agreed_to_and_not_what_changed_since() {
        let folder =
            std::env::temp_dir().join(format!("teto-watchlist-import-{}", std::process::id()));
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        let anime = |mal: u32, progress: u32| Entry {
            title: format!("Show {mal}"),
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            progress,
            ..Entry::default()
        };
        for mal in 1..=3 {
            list.save(anime(mal, 1)).expect("saved");
        }
        let file = vec![anime(1, 5), anime(2, 5), anime(3, 5), anime(4, 5)];
        let rows = plan(file, &list.entries().expect("entries"));
        // The third is watched further while the preview is open.
        let third = list.entries().expect("entries")[2].clone();
        list.save(Entry {
            progress: 9,
            ..third
        })
        .expect("saved");

        let agreed = HashSet::from([0, 2]);
        let report = apply_import(&mut list, rows, &agreed).expect("import");
        assert_eq!((report.added, report.replaced, report.skipped), (1, 1, 2));
        let progress: Vec<u32> = list
            .entries()
            .expect("entries")
            .iter()
            .map(|entry| entry.progress)
            .collect();
        assert_eq!(progress, [5, 1, 9, 5]);
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_watched_episode_creates_then_follows_one_entry() {
        let folder = std::env::temp_dir().join(format!("teto-watchlist-{}", std::process::id()));
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        record(&mut list, watched(1, None, 3)).expect("recorded");
        // A later detection knows one more id, and an earlier episode changes nothing.
        record(&mut list, watched(1, Some(2), 4)).expect("recorded");
        record(&mut list, watched(1, Some(2), 2)).expect("recorded");
        let entries = list.entries().expect("entries");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].progress, 4);
        assert_eq!(entries[0].status, Status::Watching);
        assert_eq!(entries[0].ids.anilist, Some(2));

        record(&mut list, watched(9, None, 1)).expect("recorded");
        assert_eq!(list.entries().expect("entries").len(), 2);
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
