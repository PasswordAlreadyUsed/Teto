//! What sending the local list to a service does, apart from the entity that runs it.
//!
//! An entry is queued in the list's database when an episode or the user changes it, and only
//! for the services the user allowed. It is sent as it stands when its turn comes: the service's
//! entry is read first, and `teto_core::domain::upload` decides what may be written over it.
//! Every function here blocks and takes the service as a `ListWriter`, so none knows the network.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui::Task;
use teto_core::data::detection_cases::parse_nautiljon_input;
use teto_core::data::watchlist::{
    Queued, Removal, Upload, Watchlist as Database, WatchlistError, Work, now,
};
use teto_core::domain::links::nautiljon_url;
use teto_core::domain::pace::Turns;
use teto_core::domain::sync::Field;
use teto_core::domain::upload::{ByHand, Found, Known, Pause, Problem, Service, There, plan};
use teto_core::domain::watchlist::{AnimeIds, Entry, Status};
use teto_core::services::upload::{
    ATTEMPTS, Failure, Job, ListWriter, Looked, Outcome, Removed, remove, retry_after, send,
};

use crate::sync::SyncChange;

/// The longest wait between two tries while the network is out, which costs no attempt.
const OFFLINE_REST: Duration = Duration::from_secs(15 * 60);

/// Where the uploads to one service stand, for its card.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UploadState {
    /// Whether the user allowed them.
    pub on: bool,
    /// The anime still to send.
    pub waiting: usize,
    /// The anime that could not be sent, and wait for the user.
    pub stopped: usize,
    /// The service no longer knows the account: everything waits for a new sign-in.
    pub signed_out: bool,
    /// Why nothing is sent until the user resumes, which a restart does not change.
    pub paused: Option<Pause>,
    /// The title of the anime being sent.
    pub sending: Option<String>,
    /// About how long the ones that wait still take. `None` while nothing goes.
    pub left: Option<Duration>,
    /// Why the next one does not leave now. `None` when it does, or when nothing goes.
    pub hold: Option<Hold>,
    /// The anime changed here that the service was not told of, or not wholly.
    pub aside: usize,
    /// How many of the ones that wait or were stopped are to be removed from there. The user
    /// asked for each, whether or not the switch is on.
    pub removals: usize,
}

impl UploadState {
    /// Whether anything goes to the service, or could.
    pub fn is_active(&self) -> bool {
        self.on || self.removals > 0
    }
}

/// What the next anime waits for, and about how long.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// A site without an API is left alone between two anime.
    Pace(Duration),
    /// As many anime as the user allows in an hour were done.
    Hourly(Duration),
    /// The service could not take the last one, with why when it is known.
    Retry(Duration, Option<Problem>),
    /// The offline database is not loaded, and it tells whether the ids of an entry go together.
    Base,
}

impl Hold {
    /// About how long it lasts, when that can be known.
    pub fn rest(&self) -> Option<Duration> {
        match self {
            Self::Pace(rest) | Self::Hourly(rest) | Self::Retry(rest, _) => Some(*rest),
            Self::Base => None,
        }
    }
}

/// Why a service was not told of what changed here, which waiting longer does not alter.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aside {
    /// It says these fields otherwise, and they stay as they are there.
    Kept(Vec<Field>),
    /// It only takes an anime from its first episode on.
    NoPlace,
    /// Nothing says which anime it is there.
    Unnamed,
}

/// The anime that stopped a service, and that the user may skip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Blocked {
    /// The entry whose upload failed.
    Upload(i64),
    /// The removal that failed.
    Removal(i64),
}

/// An anime the local list is ahead of a service on, which only the user can decide to send.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsent {
    pub entry_id: i64,
    /// Whether the anime is not on the service's list at all.
    pub added: bool,
    /// Whether it was on that list before: someone removed it there, which nothing undoes
    /// without the user.
    pub gone: bool,
    pub change: SyncChange,
}

/// How the anime the user agreed to send went, once the last one is settled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uploaded {
    pub sent: usize,
    pub stopped: usize,
}

/// The uploads as the watchlist entity follows them.
#[derive(Default)]
pub(crate) struct Uploads {
    /// The queue, as the database last had it.
    pub rows: Vec<Queued>,
    /// The anime to remove from a service, as the database last had them.
    pub removals: Vec<Removal>,
    /// The removal on its way to each service, and whether it is still wanted: the anime may be
    /// added back before the service is told to delete it.
    pub removing: HashMap<Service, (i64, Arc<AtomicBool>)>,
    /// Whether each service may be sent anything, asked again right before every request.
    pub gates: HashMap<Service, Arc<Gate>>,
    /// Why each service that is paused is, as the database last had it.
    pub pauses: HashMap<Service, Pause>,
    /// When the services without an API were last asked something.
    pub turns: HashMap<Service, Turns>,
    /// The loop of each service, which ends when nothing is left to send.
    pub tasks: HashMap<Service, Task<()>>,
    /// The services whose loop runs.
    pub running: HashSet<Service>,
    /// The title on its way to each service, whose loop must not be replaced meanwhile.
    pub sending: HashMap<Service, String>,
    /// When each service may be asked something again, in milliseconds since 1970.
    pub held: HashMap<Service, i64>,
    /// The token each service refused, by its mark: nothing is sent until it changes.
    pub refused: HashMap<Service, u64>,
    /// What was sent since the last sync began, the latest last.
    pub sent: Vec<(Service, SyncChange)>,
    /// How many times in a row each service could not take an upload, whichever it was.
    pub streak: HashMap<Service, u32>,
    /// The anime of a sync the user agreed to send.
    pub batch: Option<Batch>,
    /// What each service was not told of since the app started, by entry, with its title.
    pub aside: HashMap<(Service, i64), (String, Aside)>,
}

impl Uploads {
    /// The first anime that `service` could not take, removals first as they are done first, with
    /// its title. Those the user skipped are not among them.
    pub fn blocked(&self, service: Service) -> Option<(Blocked, &str)> {
        let removals = self.removals.iter();
        let removal = removals
            .filter(|row| row.service == service && row.next_at.is_none())
            .map(|row| (Blocked::Removal(row.id), row.title.as_str()));
        let uploads = self.rows.iter();
        let uploads = uploads
            .filter(|row| row.service == service && !row.waiting)
            .filter(|row| row.problem != Some(Problem::Skipped))
            .map(|row| (Blocked::Upload(row.entry_id), row.title.as_str()));
        removal.chain(uploads).next()
    }

    /// Takes the removals as the database has them now, and calls off the ones on their way that
    /// are no longer among them.
    pub fn take_removals(&mut self, removals: Vec<Removal>) {
        for (id, wanted) in self.removing.values() {
            if !removals.iter().any(|removal| removal.id == *id) {
                wanted.store(false, Ordering::Relaxed);
            }
        }
        self.removals = removals;
    }
}

/// What lets the uploads to one service through. The task that sends reads it too.
#[derive(Default)]
pub(crate) struct Gate {
    on: AtomicBool,
    paused: AtomicBool,
}

impl Gate {
    pub fn new(on: bool) -> Self {
        Self {
            on: on.into(),
            paused: false.into(),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Ordering::Relaxed)
    }

    /// Whether something may be sent right now.
    pub fn is_open(&self) -> bool {
        self.is_on() && !self.paused.load(Ordering::Relaxed)
    }

    /// Whether an anime may be removed from `service` right now. The user asked for it by name,
    /// so the switch of what is watched does not count, but on a site where it covers everything.
    pub fn lets_remove(&self, service: Service) -> bool {
        let paused = self.paused.load(Ordering::Relaxed);
        !paused && (self.is_on() || !service.is_unofficial())
    }

    pub fn set_on(&self, on: bool) {
        self.on.store(on, Ordering::Relaxed);
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused.store(paused, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub(crate) struct Batch {
    /// Nobody asked for it: only what could not be sent is worth a message.
    pub quiet: bool,
    pub left: HashSet<(Service, i64)>,
    pub sent: usize,
    pub stopped: usize,
}

impl Batch {
    /// Takes out what is no longer waiting in `rows`. True once nothing is left.
    pub fn settle(&mut self, rows: &[Queued]) -> bool {
        let waiting: HashSet<(Service, i64)> = rows
            .iter()
            .filter(|row| row.waiting)
            .map(|row| (row.service, row.entry_id))
            .collect();
        self.left.retain(|key| waiting.contains(key));
        self.left.is_empty()
    }
}

/// Whether the ids of an entry are known to name one anime.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Agreement {
    Agree,
    /// The offline database files them under two different anime.
    Differ,
    /// No public table says which anime it is on this service.
    Unmatched,
}

impl Agreement {
    /// Why nothing may be sent about these ids, when nothing may.
    fn problem(self) -> Option<Problem> {
        match self {
            Self::Agree => None,
            Self::Differ => Some(Problem::OtherAnime),
            Self::Unmatched => Some(Problem::Unmatched),
        }
    }
}

/// What `after` changes that a service may want to know, or `None` when nothing does. One more
/// episode is an episode wherever it was counted from: it decides nothing about the rest.
pub(crate) fn by_hand(before: Option<&Entry>, after: &Entry) -> Option<ByHand> {
    let Some(before) = before else {
        return Some(ByHand { status: true });
    };
    let ids = |entry: &Entry| {
        let AnimeIds {
            mal,
            anilist,
            nautiljon,
            ..
        } = entry.ids.clone();
        (mal, anilist, nautiljon)
    };
    let dates = |entry: &Entry| (entry.started_on, entry.finished_on);
    let hand = ByHand {
        status: before.status != after.status,
    };
    let same = hand == ByHand::default()
        && dates(before) == dates(after)
        && before.progress == after.progress
        && before.total == after.total
        && before.score == after.score
        && before.rewatches == after.rewatches
        && ids(before) == ids(after);
    if same {
        return None;
    }
    let episode = before.watched(after.progress, crate::today());
    let watched = episode.is_some_and(|episode| {
        episode
            == Entry {
                updated_at: before.updated_at,
                ..after.clone()
            }
    });
    Some(match watched {
        true => ByHand::default(),
        false => hand,
    })
}

/// `entry` as the user saves it, its score dated when it is not the one it had.
pub(crate) fn rated(before: Option<&Entry>, entry: Entry) -> Entry {
    match before.and_then(|before| before.score) == entry.score {
        true => entry,
        false => Entry {
            scored_at: now(),
            ..entry
        },
    }
}

/// Queues a changed entry for each of `services` that has a place for it, and answers why the
/// others are not told of it. Blocking.
pub(crate) fn queue(
    list: &mut Database,
    services: &[Service],
    entry: &Entry,
    hand: ByHand,
    complete: &impl Fn(&mut AnimeIds),
) -> Result<Vec<(Service, Aside)>, WatchlistError> {
    let mut aside = Vec::new();
    if services.is_empty() {
        return Ok(aside);
    }
    let mut ids = entry.ids.clone();
    complete(&mut ids);
    for service in services {
        match (service.takes(entry), service.can_find(&ids)) {
            (false, _) => aside.push((*service, Aside::NoPlace)),
            (true, false) => aside.push((*service, Aside::Unnamed)),
            (true, true) => list.queue_upload(*service, entry.id, hand)?,
        }
    }
    Ok(aside)
}

/// Sends one queued entry as it stands now. Blocking.
pub(crate) fn deliver(
    upload: &Upload,
    writer: &dyn ListWriter,
    complete: &impl Fn(&mut AnimeIds),
    agree: &impl Fn(Service, &AnimeIds) -> Agreement,
    allowed: &dyn Fn() -> bool,
) -> Result<Outcome, Failure> {
    let mut entry = upload.entry.clone();
    complete(&mut entry.ids);
    if let Some(problem) = agree(upload.service, &entry.ids).problem() {
        return Err(problem.into());
    }
    let job = Job {
        service: upload.service,
        entry,
        hand: upload.hand,
        known: upload.known,
    };
    send(&job, writer, allowed)
}

/// Removes an anime from the list of a service, where the user no longer wants it. Blocking.
pub(crate) fn erase(
    removal: &Removal,
    writer: &dyn ListWriter,
    agree: &impl Fn(Service, &AnimeIds) -> Agreement,
    allowed: &dyn Fn() -> bool,
) -> Result<Removed, Failure> {
    if let Some(problem) = agree(removal.service, &removal.ids).problem() {
        return Err(problem.into());
    }
    let job = Job {
        service: removal.service,
        entry: removed_entry(removal),
        hand: ByHand::default(),
        known: Known::default(),
    };
    remove(&job, writer, allowed)
}

/// What is left of an entry that is to be removed from a service.
pub(crate) fn removed_entry(removal: &Removal) -> Entry {
    Entry {
        title: removal.title.clone(),
        ids: removal.ids.clone(),
        ..Entry::default()
    }
}

/// What becomes of an upload once it was tried.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Settled {
    /// It left the queue, having changed this on the service, or nothing.
    Done(Option<SyncChange>),
    /// The anime is no longer on the service's list.
    Removed,
    /// It is tried again later, and the service is asked nothing else until then.
    Later(i64),
    /// The account has to sign in again. The upload waits as it was.
    SignIn,
    /// It waits for the user. The service may want to be left alone until then.
    Stopped(Problem, Option<i64>),
    /// The whole service is asked nothing more until the user resumes.
    Paused(Problem),
}

/// Writes in the queue how an upload went, at `now`. `streak` is how many uploads in a row the
/// service could not take before this one: the wait grows with it, so a long queue does not ask
/// a service that is down once per anime. `chance`, from 0 to 1, spreads the retries. Blocking.
pub(crate) fn settle(
    list: &mut Database,
    upload: &Upload,
    result: Result<Outcome, Failure>,
    now: i64,
    streak: u32,
    chance: f64,
) -> Result<Settled, WatchlistError> {
    let failure = match result {
        Ok(Outcome::Stopped) => return Ok(Settled::Done(None)),
        Ok(Outcome::Same(looked)) => {
            list.upload_done(upload, None)?;
            learn(list, upload, looked)?;
            return Ok(Settled::Done(None));
        }
        Ok(Outcome::Sent(sent)) => {
            list.upload_done(upload, sent.seen_at)?;
            learn(list, upload, sent.looked)?;
            return Ok(Settled::Done(Some(SyncChange {
                title: upload.entry.title.clone(),
                fields: sent.fields,
                from: sent.from.unwrap_or((Status::Planned, 0)),
                to: sent.to,
            })));
        }
        Err(failure) => failure,
    };
    let work = Work::Send(Box::new(upload.clone()));
    set_back(list, &work, failure, now, streak, chance)
}

/// The same for a removal. Blocking.
pub(crate) fn settle_removal(
    list: &mut Database,
    removal: &Removal,
    result: Result<Removed, Failure>,
    now: i64,
    streak: u32,
    chance: f64,
) -> Result<Settled, WatchlistError> {
    match result {
        // It waits for the user, or is tried again once the service may be asked.
        Ok(Removed::Stopped) => Ok(Settled::Done(None)),
        Ok(Removed::Absent | Removed::Done) => {
            list.removal_done(removal)?;
            Ok(Settled::Removed)
        }
        Err(failure) => {
            let work = Work::Remove(removal.clone());
            set_back(list, &work, failure, now, streak, chance)
        }
    }
}

/// Writes in the queue that `work` failed, and when it is tried again, if it is.
fn set_back(
    list: &mut Database,
    work: &Work,
    failure: Failure,
    now: i64,
    streak: u32,
    chance: f64,
) -> Result<Settled, WatchlistError> {
    let later = |rest: Duration| now.saturating_add(rest.as_millis() as i64);
    let service = work.service();
    let Failure { problem, after } = failure;
    if service.stops_at(&problem) {
        // An answer that is about this anime alone would come again: the others go first once
        // the user resumes, and this one waits to be tried again.
        let its_own = matches!(problem, Problem::Garbled | Problem::Differs(_));
        let next_at = (!its_own).then_some(work.next_at());
        list.work_failed(work, &problem, next_at, false)?;
        list.pause(service, Some(&Pause::Problem(problem.clone())))?;
        return Ok(Settled::Paused(problem));
    }
    if problem == Problem::SignIn {
        list.work_failed(work, &problem, Some(work.next_at()), false)?;
        return Ok(Settled::SignIn);
    }
    // Being offline says nothing about the upload: it is never given up for that.
    let counted = problem != Problem::Offline;
    let tried = work.attempts() + 1;
    if problem.passing() && (!counted || tried < ATTEMPTS) {
        let rest = retry_after(tried.max(streak + 1), after, chance);
        let at = later(match counted {
            true => rest,
            false => rest.min(OFFLINE_REST),
        });
        list.work_failed(work, &problem, Some(at), counted)?;
        return Ok(Settled::Later(at));
    }
    list.work_failed(work, &problem, None, true)?;
    Ok(Settled::Stopped(problem, after.map(later)))
}

/// Keeps what was learnt of the service on the way. Blocking.
fn learn(list: &mut Database, upload: &Upload, looked: Looked) -> Result<(), WatchlistError> {
    if let Some(score) = looked.score {
        list.see_scores(upload.service, &[(upload.entry.id, score)])?;
    }
    if let Some(page) = looked.page {
        list.set_page(upload.entry.id, &page)?;
    }
    Ok(())
}

/// What could be sent, and the titles that cannot be, with why.
pub(crate) type Compared = (Vec<Unsent>, Vec<(String, Problem)>);

/// What the local list has and `remote`, the whole list of `service` as it was just read, does
/// not. Nothing is queued: this is what the user is asked about. What waits in the queue already
/// is left out, and what cannot be sent comes with why. `airing` names the anime the service does
/// not let end yet.
pub(crate) fn ahead(
    list: &Database,
    service: Service,
    remote: &[Entry],
    airing: &HashSet<String>,
    complete: &impl Fn(&mut AnimeIds),
    agree: &impl Fn(Service, &AnimeIds) -> Agreement,
) -> Result<Compared, WatchlistError> {
    let there: HashMap<String, &Entry> = remote
        .iter()
        .filter_map(|entry| Some((service.key(&entry.ids)?, entry)))
        .collect();
    let rows = list.uploads()?.into_iter();
    let (left, stopped): (Vec<_>, Vec<_>) = rows
        .filter(|row| row.service == service)
        .partition(|row| row.waiting || row.problem == Some(Problem::Skipped));
    let ids =
        |rows: Vec<Queued>| -> HashSet<i64> { rows.into_iter().map(|row| row.entry_id).collect() };
    // What the user skipped waits for its next change, and what stopped is told of already.
    let (left, stopped) = (ids(left), ids(stopped));
    let sent = list.known(service)?;
    let (mut ahead, mut refused) = (Vec::new(), Vec::new());
    for mut entry in list.entries()? {
        complete(&mut entry.ids);
        if !service.can_find(&entry.ids) || left.contains(&entry.id) {
            continue;
        }
        let key = service.key(&entry.ids);
        let known = key.as_ref().and_then(|key| there.get(key)).copied();
        let found = Found {
            ids: known.map(|known| known.ids.clone()).unwrap_or_default(),
            total: known.and_then(|known| known.total),
            airing: key.is_some_and(|key| airing.contains(&key)),
            // The page of a site without an API does not count the viewings.
            there: known.cloned().map(|known| There {
                counted: !service.is_unofficial(),
                ..There::of(known)
            }),
        };
        let seen = sent.get(&entry.id).copied().unwrap_or_default();
        let planned = plan(service, &entry, &found, ByHand::default(), seen);
        let planned = planned.and_then(|planned| match planned.change.is_empty() {
            true => Ok(None),
            false => match agree(service, &entry.ids).problem() {
                Some(problem) => Err(problem),
                None => Ok(Some(planned.change)),
            },
        });
        let change = match planned {
            Ok(None) => continue,
            Ok(Some(change)) => change,
            Err(problem) => {
                if !stopped.contains(&entry.id) {
                    refused.push((entry.title, problem));
                }
                continue;
            }
        };
        // A site without an API leaves no other trace of what it had than the page.
        let had = match service.is_unofficial() {
            true => service.key(&entry.ids).is_some(),
            false => sent.contains_key(&entry.id),
        };
        let before = known.cloned().unwrap_or_default();
        let after = change.over(&before);
        ahead.push(Unsent {
            entry_id: entry.id,
            added: known.is_none(),
            gone: known.is_none() && had,
            change: SyncChange {
                title: entry.title,
                fields: change.fields(),
                from: (before.status, before.progress),
                to: (after.status, after.progress),
            },
        });
    }
    Ok((ahead, refused))
}

/// What names the anime of a pasted Nautiljon address, or `None` for anything else: a title is not
/// enough to know which anime it is.
pub fn nautiljon_page(address: &str) -> Option<String> {
    let page = address.contains("nautiljon.com/animes/");
    page.then(|| parse_nautiljon_input(address).1).flatten()
}

/// What names an anime on Nautiljon, from the address of its page or from the end of that address
/// as the site writes it. A title is refused, and so is a number.
pub fn nautiljon_slug(text: &str) -> Option<String> {
    let text = text.trim();
    let slug = || {
        let written = text.strip_suffix(".html").unwrap_or(text);
        let plain = !written.contains(|c: char| c.is_whitespace() || "/:?#&".contains(c));
        let named = written.chars().any(char::is_alphabetic);
        (plain && named).then(|| parse_nautiljon_input(written).1)?
    };
    nautiljon_page(text).or_else(slug)
}

/// The address of an anime on Nautiljon.
pub fn nautiljon_address(page: &str) -> String {
    nautiljon_url(page)
}

/// The Fluent key saying why an anime was not sent.
pub fn problem_key(problem: &Problem) -> &'static str {
    match problem {
        Problem::SignIn => "upload-problem-sign-in",
        Problem::Refused(_) => "upload-problem-refused",
        Problem::Unknown => "upload-problem-unknown",
        Problem::Busy => "upload-problem-busy",
        Problem::Down(_) | Problem::Timeout | Problem::Garbled => "upload-problem-down",
        Problem::Offline => "upload-problem-offline",
        Problem::Length { .. } => "upload-problem-length",
        Problem::OtherAnime => "upload-problem-other-anime",
        Problem::Differs(_) => "upload-problem-differs",
        Problem::Challenge => "upload-problem-challenge",
        Problem::Unidentified => "upload-problem-unidentified",
        Problem::Unmatched => "upload-problem-unmatched",
        Problem::Partial => "upload-problem-partial",
        Problem::Stale => "upload-problem-stale",
        Problem::Elsewhere => "upload-problem-elsewhere",
        Problem::Skipped => "upload-problem-skipped",
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;
    use teto_core::domain::upload::{Answer, Change};

    /// A service in memory. It keeps one account's list and counts what it is asked.
    #[derive(Default)]
    struct Account {
        list: RefCell<HashMap<u32, Entry>>,
        /// How many episodes each anime has there.
        total: Option<u32>,
        clock: Cell<i64>,
        asked: Cell<usize>,
        written: Cell<usize>,
        /// What the next requests answer instead.
        failing: RefCell<Vec<Failure>>,
    }

    impl Account {
        fn of(total: u32) -> Self {
            Self {
                total: Some(total),
                ..Self::default()
            }
        }

        fn stands(&self, anime: u32) -> (Status, u32, u32) {
            let list = self.list.borrow();
            let entry = list.get(&anime).expect("listed");
            (entry.status, entry.progress, entry.rewatches)
        }

        /// The whole list, as the service gives it.
        fn whole(&self) -> Vec<Entry> {
            let list = self.list.borrow();
            list.iter()
                .map(|(id, entry)| Entry {
                    title: format!("Show {id}"),
                    ids: AnimeIds {
                        mal: Some(*id),
                        ..AnimeIds::default()
                    },
                    total: self.total,
                    ..entry.clone()
                })
                .collect()
        }

        fn fail(&self, problems: impl IntoIterator<Item = Problem>) {
            self.failing
                .borrow_mut()
                .extend(problems.into_iter().map(Failure::from));
        }

        fn answers(&self) -> Result<(), Failure> {
            self.asked.set(self.asked.get() + 1);
            match self.failing.borrow_mut().pop() {
                Some(failure) => Err(failure),
                None => Ok(()),
            }
        }
    }

    impl ListWriter for Account {
        fn find(&self, job: &Job) -> Result<Found, Failure> {
            let anime = job.entry.ids.mal.expect("a MyAnimeList id");
            self.answers()?;
            Ok(Found {
                ids: AnimeIds {
                    mal: Some(anime),
                    ..AnimeIds::default()
                },
                total: self.total,
                airing: false,
                there: self.list.borrow().get(&anime).cloned().map(There::of),
            })
        }

        fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
            let anime = job.entry.ids.mal.expect("a MyAnimeList id");
            self.answers()?;
            self.written.set(self.written.get() + 1);
            // The service's clock runs ahead of this computer's.
            self.clock
                .set((teto_core::data::watchlist::now() + 5_000).max(self.clock.get() + 1));
            let mut list = self.list.borrow_mut();
            let entry = list.entry(anime).or_default();
            *entry = Entry {
                updated_at: self.clock.get(),
                ..change.over(entry)
            };
            Ok(Answer {
                entry: entry.clone(),
                silent: Vec::new(),
                expected: None,
                page: None,
            })
        }

        fn remove(&self, job: &Job) -> Result<(), Failure> {
            let anime = job.entry.ids.mal.expect("a MyAnimeList id");
            self.answers()?;
            let gone = self.list.borrow_mut().remove(&anime);
            gone.map(|_| ()).ok_or_else(|| Problem::Unknown.into())
        }
    }

    struct Folder(std::path::PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("teto-uploading-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            Self(path)
        }

        fn open(&self) -> Database {
            Database::open(&self.0.join("list.db")).expect("database")
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const MAL: Service = Service::MyAnimeList;

    fn anime(mal: u32, status: Status, progress: u32) -> Entry {
        Entry {
            title: format!("Show {mal}"),
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            status,
            progress,
            total: Some(12),
            ..Entry::default()
        }
    }

    fn agree(_: Service, _: &AnimeIds) -> Agreement {
        Agreement::Agree
    }

    /// Tries the next upload to MyAnimeList, whenever it is due.
    fn step(list: &mut Database, account: &Account, now: i64) -> Option<Settled> {
        let upload = list.next_upload(MAL).expect("queue")?;
        let result = deliver(&upload, account, &|_| {}, &agree, &|| true);
        Some(settle(list, &upload, result, now, 0, 0.5).expect("settled"))
    }

    /// Saves `entry` as the user does, and queues it for MyAnimeList.
    fn edit(list: &mut Database, entry: Entry) -> Entry {
        let before = list
            .entries()
            .expect("entries")
            .into_iter()
            .find(|known| known.id == entry.id);
        let saved = list.save(entry).expect("saved");
        if let Some(hand) = by_hand(before.as_ref(), &saved) {
            queue(list, &[MAL], &saved, hand, &|_| {}).expect("queued");
        }
        saved
    }

    #[test]
    fn a_whole_viewing_then_a_rewatch_reach_the_service_step_by_step() {
        let folder = Folder::new("viewing");
        let mut list = folder.open();
        let account = Account::of(3);
        let mut entry = edit(
            &mut list,
            Entry {
                total: Some(3),
                ..anime(1, Status::Planned, 0)
            },
        );
        assert!(matches!(
            step(&mut list, &account, 0),
            Some(Settled::Done(Some(_)))
        ));
        assert_eq!(account.stands(1), (Status::Planned, 0, 0));

        let watch = |list: &mut Database, entry: Entry, episode| {
            edit(
                list,
                entry.watched(episode, crate::today()).expect("advance"),
            )
        };
        for (episode, stands) in [
            (1, (Status::Watching, 1, 0)),
            (2, (Status::Watching, 2, 0)),
            (3, (Status::Completed, 3, 0)),
        ] {
            entry = watch(&mut list, entry, episode);
            step(&mut list, &account, 0);
            assert_eq!(account.stands(1), stands);
        }
        let dates = |account: &Account| {
            let list = account.list.borrow();
            (list[&1].started_on, list[&1].finished_on)
        };
        let first = dates(&account);
        assert_eq!(first, (Some(crate::today()), Some(crate::today())));

        // The service's clock is ahead of this one all along: its last change is known to be
        // ours, so what is decided here at once still counts.
        entry = edit(
            &mut list,
            Entry {
                status: Status::Rewatching,
                progress: 0,
                ..entry
            },
        );
        step(&mut list, &account, 0);
        assert_eq!(account.stands(1), (Status::Rewatching, 0, 0));
        for (episode, stands) in [
            (1, (Status::Rewatching, 1, 0)),
            (3, (Status::Completed, 3, 1)),
        ] {
            entry = watch(&mut list, entry, episode);
            step(&mut list, &account, 0);
            assert_eq!(account.stands(1), stands);
        }
        assert_eq!(dates(&account), first);
        assert!(list.uploads().expect("queue").is_empty());

        // Someone else's change there is seen for what it is.
        let there = |account: &Account, change: fn(&mut Entry)| {
            let mut list = account.list.borrow_mut();
            let entry = list.get_mut(&1).expect("listed");
            entry.updated_at += 60_000;
            change(entry);
        };
        there(&account, |_| {});
        edit(
            &mut list,
            Entry {
                status: Status::Rewatching,
                progress: 0,
                ..entry
            },
        );
        step(&mut list, &account, 0);
        assert_eq!(account.stands(1), (Status::Completed, 3, 1));
    }

    #[test]
    fn nothing_is_queued_or_asked_for_a_service_the_user_did_not_allow() {
        let folder = Folder::new("off");
        let mut list = folder.open();
        let saved = list.save(anime(1, Status::Watching, 3)).expect("saved");
        queue(&mut list, &[], &saved, ByHand::default(), &|_| {}).expect("queued");
        assert!(list.uploads().expect("queue").is_empty());
        // An anime the service cannot name is not queued either.
        let aside = queue(
            &mut list,
            &[Service::AniList],
            &saved,
            ByHand::default(),
            &|_| {},
        )
        .expect("queued");
        assert_eq!(aside, [(Service::AniList, Aside::Unnamed)]);
        assert!(list.uploads().expect("queue").is_empty());
        // Nor is one a site has no place for yet, and both are said.
        let site = [Service::Nautiljon];
        let planned = Entry {
            status: Status::Planned,
            progress: 0,
            ..saved.clone()
        };
        let aside = queue(&mut list, &site, &planned, ByHand::default(), &|_| {}).expect("queued");
        assert_eq!(aside, [(Service::Nautiljon, Aside::NoPlace)]);
        assert!(list.uploads().expect("queue").is_empty());

        // Turned off while an upload waits: the service hears nothing.
        queue(&mut list, &[MAL], &saved, ByHand::default(), &|_| {}).expect("queued");
        let upload = list.next_upload(MAL).expect("queue").expect("queued");
        let account = Account::of(12);
        let result = deliver(&upload, &account, &|_| {}, &agree, &|| false);
        assert_eq!(result, Ok(Outcome::Stopped));
        assert_eq!(account.asked.get(), 0);
    }

    #[test]
    fn a_sync_only_says_what_could_be_sent_however_little_or_much_it_is() {
        for count in [1, 5, 6, 300] {
            let folder = Folder::new(&format!("ahead-{count}"));
            let mut list = folder.open();
            let entries: Vec<Entry> = (1..=count)
                .map(|mal| anime(mal, Status::Completed, 12))
                .collect();
            // Brought by another service or a file, as `import` files them.
            list.import(entries).expect("import");
            let remote = [anime(1, Status::Watching, 5)];
            let (found, refused) =
                ahead(&list, MAL, &remote, &HashSet::new(), &|_| {}, &agree).expect("compared");
            assert_eq!(found.len(), count as usize);
            assert!(refused.is_empty());
            let known: Vec<_> = found.iter().filter(|ahead| !ahead.added).collect();
            assert_eq!(known.len(), 1);
            assert_eq!(known[0].change.from, (Status::Watching, 5));
            assert_eq!(known[0].change.to, (Status::Completed, 12));
            // Asking about it put nothing in the queue.
            assert!(list.uploads().expect("queue").is_empty());

            // Once agreed to, it is not asked about again.
            for ahead in &found {
                list.queue_upload(MAL, ahead.entry_id, ByHand::default())
                    .expect("queued");
            }
            let (left, _) =
                ahead(&list, MAL, &remote, &HashSet::new(), &|_| {}, &agree).expect("compared");
            assert!(left.is_empty());
        }
    }

    #[test]
    fn a_sync_leaves_out_what_the_service_already_has_or_has_further() {
        let folder = Folder::new("behind");
        let mut list = folder.open();
        list.import(vec![
            anime(1, Status::Watching, 3),
            anime(2, Status::Completed, 12),
            anime(3, Status::Watching, 3),
            Entry {
                total: Some(24),
                ..anime(4, Status::Completed, 24)
            },
        ])
        .expect("import");
        let remote = [
            anime(1, Status::Watching, 3),
            anime(2, Status::Completed, 12),
            anime(3, Status::Completed, 12),
            anime(4, Status::Watching, 3),
        ];
        let (found, refused) =
            ahead(&list, MAL, &remote, &HashSet::new(), &|_| {}, &agree).expect("compared");
        assert!(found.is_empty());
        let length = Problem::Length {
            here: 24,
            there: 12,
        };
        assert_eq!(refused, [("Show 4".to_owned(), length)]);
    }

    #[test]
    fn a_failure_waits_longer_each_time_then_stops_for_the_user() {
        let folder = Folder::new("retry");
        let mut list = folder.open();
        let account = Account::of(12);
        edit(&mut list, anime(1, Status::Watching, 3));
        account.fail(vec![Problem::Down(503); ATTEMPTS as usize]);
        let (mut now, mut waits) = (1_000, Vec::new());
        for _ in 1..ATTEMPTS {
            let Some(Settled::Later(at)) = step(&mut list, &account, now) else {
                panic!("tried again later");
            };
            waits.push(at - now);
            now = at;
        }
        assert!(waits.windows(2).all(|pair| pair[0] < pair[1]), "{waits:?}");
        let last = step(&mut list, &account, now);
        assert_eq!(last, Some(Settled::Stopped(Problem::Down(503), None)));
        assert_eq!(step(&mut list, &account, now), None);
        assert!(!list.uploads().expect("queue")[0].waiting);
        // The user asks again.
        list.retry_uploads(MAL).expect("retried");
        assert!(matches!(
            step(&mut list, &account, now),
            Some(Settled::Done(Some(_)))
        ));
        assert_eq!(account.stands(1), (Status::Watching, 3, 0));
    }

    #[test]
    fn a_long_queue_waits_longer_and_longer_for_a_service_that_is_down() {
        let folder = Folder::new("streak");
        let mut list = folder.open();
        let account = Account::of(12);
        let mut waits = Vec::new();
        for streak in 0..4 {
            edit(&mut list, anime(streak + 1, Status::Watching, 3));
            account.fail([Problem::Down(503)]);
            let upload = list.next_upload(MAL).expect("queue").expect("queued");
            // Each is on its first try.
            assert_eq!(upload.attempts, 0);
            let result = deliver(&upload, &account, &|_| {}, &agree, &|| true);
            let far = i64::MAX / 2;
            match settle(&mut list, &upload, result, far, streak, 0.5) {
                Ok(Settled::Later(at)) => waits.push((at - far) / 1000),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(waits, [30, 60, 120, 240]);
    }

    #[test]
    fn being_offline_is_never_a_reason_to_give_up() {
        let folder = Folder::new("offline");
        let mut list = folder.open();
        let account = Account::of(12);
        let entry = edit(&mut list, anime(1, Status::Watching, 3));
        account.fail(vec![Problem::Offline; 50]);
        let mut now = 0;
        for _ in 0..50 {
            let Some(Settled::Later(at)) = step(&mut list, &account, now) else {
                panic!("tried again later");
            };
            assert!(at - now <= OFFLINE_REST.as_millis() as i64);
            now = at;
        }
        // Closed, opened again, and watched further before the network came back.
        drop(list);
        let mut list = folder.open();
        edit(
            &mut list,
            entry.watched(5, crate::today()).expect("advance"),
        );
        step(&mut list, &account, now);
        assert_eq!(account.stands(1), (Status::Watching, 5, 0));
        assert_eq!(account.written.get(), 1);
    }

    #[test]
    fn a_refused_account_keeps_the_queue_and_a_refused_upload_does_not_try_again() {
        let folder = Folder::new("refused");
        let mut list = folder.open();
        let account = Account::of(12);
        edit(&mut list, anime(1, Status::Watching, 3));
        account.fail([Problem::SignIn]);
        assert_eq!(step(&mut list, &account, 0), Some(Settled::SignIn));
        let row = list.next_upload(MAL).expect("queue").expect("kept");
        assert_eq!(row.attempts, 0);

        account.fail([Problem::Refused(400)]);
        let refused = step(&mut list, &account, 0);
        assert_eq!(refused, Some(Settled::Stopped(Problem::Refused(400), None)));
        assert_eq!(step(&mut list, &account, 0), None);
        assert_eq!(account.written.get(), 0);
    }

    #[test]
    fn ids_that_name_two_anime_are_sent_nowhere() {
        let folder = Folder::new("ids");
        let mut list = folder.open();
        let account = Account::of(12);
        edit(&mut list, anime(1, Status::Watching, 3));
        let upload = list.next_upload(MAL).expect("queue").expect("queued");
        let differ = |_: Service, _: &AnimeIds| Agreement::Differ;
        let result = deliver(&upload, &account, &|_| {}, &differ, &|| true);
        assert_eq!(result, Err(Problem::OtherAnime.into()));
        assert_eq!(account.asked.get(), 0);
        let (found, refused) =
            ahead(&list, MAL, &[], &HashSet::new(), &|_| {}, &differ).expect("compared");
        // It waits in the queue, so the sync does not speak of it.
        assert!(found.is_empty() && refused.is_empty());
        list.drop_uploads(MAL).expect("dropped");
        let (found, refused) =
            ahead(&list, MAL, &[], &HashSet::new(), &|_| {}, &differ).expect("compared");
        assert_eq!((found.len(), refused.len()), (0, 1));
        // Nor is anything asked about one that no table matches there.
        let unmatched = |_: Service, _: &AnimeIds| Agreement::Unmatched;
        let result = deliver(&upload, &account, &|_| {}, &unmatched, &|| true);
        assert_eq!(result, Err(Problem::Unmatched.into()));
        assert_eq!(account.asked.get(), 0);
    }

    #[test]
    fn only_the_address_of_an_anime_gives_its_page() {
        let page = nautiljon_page(" https://www.nautiljon.com/animes/some+show.html?x=1 ");
        assert_eq!(page.as_deref(), Some("some+show"));
        assert_eq!(nautiljon_page(&nautiljon_address("some+show")), page);
        for wrong in [
            "Some Show",
            "some+show",
            "41",
            "https://www.nautiljon.com/mangas/some+show.html",
            "https://www.nautiljon.com/animes/",
        ] {
            assert_eq!(nautiljon_page(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn a_page_is_named_by_its_address_or_its_slug_and_not_by_a_title() {
        for given in [
            "https://www.nautiljon.com/animes/some+show.html",
            " some+show ",
            "Some+Show.html",
        ] {
            assert_eq!(nautiljon_slug(given).as_deref(), Some("some+show"));
        }
        for wrong in ["Some Show", "41", "", "https://example.org/some+show", "/x"] {
            assert_eq!(nautiljon_slug(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_what_the_user_changed_counts_as_decided_by_hand() {
        let before = Entry {
            id: 1,
            score: Some(80),
            ..anime(1, Status::Watching, 3)
        };
        let of = |change: fn(&mut Entry)| {
            let mut after = Entry {
                updated_at: 9,
                ..before.clone()
            };
            change(&mut after);
            by_hand(Some(&before), &after)
        };
        assert_eq!(of(|_| {}), None);
        assert_eq!(of(|entry| entry.notes = "private".into()), None);
        assert_eq!(of(|entry| entry.title = "Another".into()), None);
        assert_eq!(of(|entry| entry.progress = 7), Some(ByHand::default()));
        assert_eq!(of(|entry| entry.score = Some(90)), Some(ByHand::default()));
        let held = of(|entry| entry.status = Status::OnHold).expect("changed");
        assert!(held.status);
        let dated = of(|entry| entry.started_on = Some(crate::today()));
        assert_eq!(dated, Some(ByHand::default()));
        // The page of the anime on Nautiljon was given: it can be sent there now.
        let paged = of(|entry| entry.ids.nautiljon = Some("show".into()));
        assert_eq!(paged, Some(ByHand::default()));
        // One more episode from the menu, the last one included, is only an episode.
        let done = before.watched(12, crate::today()).expect("last");
        assert_eq!(by_hand(Some(&before), &done), Some(ByHand::default()));
        assert!(by_hand(None, &before).is_some_and(|hand| hand.status));

        // The score is dated when the user changes it, and by nothing else.
        assert_eq!(rated(Some(&before), before.clone()).scored_at, 0);
        assert_eq!(rated(Some(&before), done).scored_at, 0);
        let cleared = Entry {
            score: None,
            ..before.clone()
        };
        assert!(rated(Some(&before), cleared).scored_at > 0);
        assert!(rated(None, before).scored_at > 0);
        assert_eq!(rated(None, anime(1, Status::Planned, 0)).scored_at, 0);
    }

    /// Reads the whole list of `account` into the local one, as a sync does.
    fn read(list: &mut Database, account: &Account) -> crate::ServiceReport {
        let parsed = teto_core::data::import::Parsed {
            format: teto_core::data::import::ImportFormat::MyAnimeList,
            entries: account.whole(),
            refused: Vec::new(),
        };
        crate::sync::pull(list, "Service", parsed.into(), &|_| {}).expect("pulled")
    }

    #[test]
    fn a_score_changed_on_either_side_reaches_the_other_and_nothing_is_left_to_do() {
        // Whether the list is read or written first, and whoever rated last.
        for (pull_first, here) in [(true, true), (true, false), (false, true), (false, false)] {
            let folder = Folder::new(&format!("score-{pull_first}-{here}"));
            let mut list = folder.open();
            let account = Account::of(12);
            let rate = |list: &mut Database, score| {
                let before = list.entries().expect("entries").remove(0);
                let entry = Entry {
                    score: Some(score),
                    ..before.clone()
                };
                edit(list, rated(Some(&before), entry));
            };
            let done = Entry {
                score: Some(85),
                ..anime(1, Status::Completed, 12)
            };
            edit(&mut list, rated(None, done));
            step(&mut list, &account, 0);
            assert_eq!(account.list.borrow()[&1].score, Some(90));
            std::thread::sleep(Duration::from_millis(3));

            // Rated again on one side only. On the service an episode's date comes with it, and
            // its clock runs ahead of this computer's all along.
            let last = match here {
                true => {
                    rate(&mut list, 40);
                    40
                }
                false => {
                    let mut there = account.list.borrow_mut();
                    let entry = there.get_mut(&1).expect("listed");
                    entry.score = Some(60);
                    entry.updated_at += 9_000;
                    60
                }
            };
            for turn in 0..2 {
                if pull_first == (turn == 0) {
                    read(&mut list, &account);
                } else {
                    let id = list.entries().expect("entries")[0].id;
                    list.queue_upload(MAL, id, ByHand::default())
                        .expect("queued");
                    step(&mut list, &account, 0);
                }
            }
            let mine = list.entries().expect("entries").remove(0);
            let case = format!("read first: {pull_first}, rated here: {here}");
            assert_eq!(mine.score, Some(last), "{case}");
            assert_eq!(account.list.borrow()[&1].score, Some(last), "{case}");
            assert_eq!(account.stands(1), (Status::Completed, 12, 0));

            // Read and compared once more: there is nothing to take, to send or to report.
            let report = read(&mut list, &account);
            assert!(
                report.updated.is_empty() && report.kept.is_empty(),
                "{case}"
            );
            let remote: Vec<Entry> = account.whole();
            let (left, refused) =
                ahead(&list, MAL, &remote, &HashSet::new(), &|_| {}, &agree).expect("compared");
            assert!(left.is_empty() && refused.is_empty(), "{case}: {left:?}");
        }
    }

    #[test]
    fn a_score_changed_while_nothing_could_be_sent_is_offered_later() {
        let folder = Folder::new("score-later");
        let mut list = folder.open();
        let account = Account::of(12);
        let scored = |score| Entry {
            score,
            ..anime(1, Status::Completed, 12)
        };
        let saved = edit(&mut list, rated(None, scored(Some(50))));
        step(&mut list, &account, 0);
        std::thread::sleep(Duration::from_millis(3));
        // The switch is off: the entry is saved and nothing is queued.
        let entry = Entry {
            score: Some(90),
            ..saved.clone()
        };
        list.save(rated(Some(&saved), entry)).expect("saved");
        // Then an episode is counted there, whose date is the newest.
        let there = |change: fn(&mut Entry)| {
            let mut all = account.list.borrow_mut();
            change(all.get_mut(&1).expect("listed"));
        };
        there(|entry| entry.updated_at += 60_000);
        let report = read(&mut list, &account);
        assert_eq!(report.kept.len(), 1);
        let offered = |list: &Database| {
            let remote: Vec<Entry> = account.whole();
            let (found, _) =
                ahead(list, MAL, &remote, &HashSet::new(), &|_| {}, &agree).expect("compared");
            found
                .into_iter()
                .map(|found| found.change.fields)
                .collect::<Vec<_>>()
        };
        assert_eq!(offered(&list), [vec![Field::Score]]);
        // Rated there too, later: that one is the most recent.
        there(|entry| {
            entry.score = Some(30);
            entry.updated_at += 60_000;
        });
        assert!(offered(&list).is_empty());
        read(&mut list, &account);
        assert_eq!(list.entries().expect("entries")[0].score, Some(30));
    }

    #[test]
    fn a_batch_ends_when_nothing_of_it_waits() {
        let row = |entry_id, waiting| Queued {
            service: MAL,
            entry_id,
            title: String::new(),
            waiting,
            next_at: waiting.then_some(0),
            problem: None,
        };
        let mut batch = Batch {
            left: HashSet::from([(MAL, 1), (MAL, 2), (MAL, 3)]),
            ..Batch::default()
        };
        // The first is sent, the second stopped, the third still waits.
        assert!(!batch.settle(&[row(2, false), row(3, true), row(9, true)]));
        assert_eq!(batch.left, HashSet::from([(MAL, 3)]));
        assert!(batch.settle(&[row(9, true)]));
    }
}
