//! The uploads of the local list to the services the user allowed: when each one leaves, and what
//! the user hears of it. What an upload does is in [`crate::upload`].

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::channel::oneshot;
use gpui::{AsyncApp, Context, EventEmitter, WeakEntity};
use teto_core::data::watchlist::{Queued, Removal, WatchlistError, Work};
use teto_core::domain::pace::Pace;
use teto_core::domain::upload::{ByHand, Pause, Problem, Service};
use teto_core::domain::watchlist::Entry;
use teto_core::services::upload::{Failure, Outcome as Went, Removed, Sent, chance};

use super::automatic::RARELY;
use super::{Watchlist, WatchlistState, failed, opened};
use crate::sync::{Skipped, SyncChange};
use crate::upload::{
    Agreement, Aside, Batch, Blocked, Hold, Settled, UploadState, Uploaded, deliver, erase,
    problem_key, removed_entry, settle, settle_removal,
};
use crate::{Outcome, Target, Toast, Toasts};

/// The longest a loop sleeps before it looks at the clock again, since the computer may sleep
/// too. How long is left is shown in minutes, and is drawn again each time.
const NAP: Duration = Duration::from_secs(60);
/// How long a service is left alone when what became of an upload could not be written here.
const UNFILED: Duration = Duration::from_secs(10 * 60);
/// How long the list of a site without an API is not read again, whoever asks.
const READ_REST: Duration = Duration::from_secs(15 * 60);
/// How long the list of an account is left alone once read, where few requests are allowed.
const LIST_REST: Duration = Duration::from_secs(2 * 60);
/// About how long one anime takes on a service that has an API: a read and a write.
const OFFICIAL_TIME: Duration = Duration::from_secs(4);

impl EventEmitter<Uploaded> for Watchlist {}

/// What a site without an API is asked for, one at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Turn {
    /// To give the whole list. No anime is touched: what it lacks may follow at once.
    Read,
    /// To take one anime, after which it is left alone for minutes.
    Send,
}

impl Watchlist {
    /// Where the uploads to `service` stand.
    pub fn upload_state(&self, service: Service, cx: &gpui::App) -> UploadState {
        let rows = || {
            self.uploads
                .rows
                .iter()
                .filter(|row| row.service == service)
        };
        let removals = || {
            let removals = self.uploads.removals.iter();
            removals.filter(|removal| removal.service == service)
        };
        let leaving = removals().filter(|removal| removal.next_at.is_some());
        let leaving = leaving.count();
        let state = UploadState {
            on: self.allows(service),
            waiting: rows().filter(|row| row.waiting).count() + leaving,
            stopped: rows()
                .filter(|row| !row.waiting && !is_skipped(row))
                .count()
                + removals().count()
                - leaving,
            signed_out: self.uploads.refused.contains_key(&service),
            paused: self.uploads.pauses.get(&service).cloned(),
            sending: self.uploads.sending.get(&service).cloned(),
            left: None,
            hold: None,
            aside: self.aside(service).len(),
            removals: removals().count(),
        };
        let goes =
            state.is_active() && !state.signed_out && state.paused.is_none() && state.waiting > 0;
        if !goes {
            return state;
        }
        let hold = self.hold(service, cx).filter(|_| state.sending.is_none());
        let first = hold.as_ref().and_then(Hold::rest).unwrap_or_default();
        UploadState {
            left: Some(first + self.takes(service, state.waiting, cx)),
            hold,
            ..state
        }
    }

    /// What was changed here and `service` was not told of, or not wholly: the titles in
    /// order, with why.
    pub fn aside(&self, service: Service) -> Vec<(&str, &Aside)> {
        let known = self.uploads.aside.iter();
        let mut aside: Vec<_> = known
            .filter(|((to, _), _)| *to == service && self.allows(service))
            .map(|(_, (title, why))| (title.as_str(), why))
            .collect();
        aside.sort_unstable_by_key(|(title, _)| *title);
        aside
    }

    /// Notes which services are not told of `entry` as it is now, in the place of what was noted
    /// for it before.
    pub(super) fn set_aside(&mut self, entry: &Entry, aside: Vec<(Service, Aside)>) {
        self.uploads.aside.retain(|(_, id), _| *id != entry.id);
        for (service, why) in aside {
            let noted = (entry.title.clone(), why);
            self.uploads.aside.insert((service, entry.id), noted);
        }
    }

    /// Why the next anime does not leave for `service` now, and for how long.
    fn hold(&self, service: Service, cx: &gpui::App) -> Option<Hold> {
        if !self.teto.read(cx).odb_ready() {
            return Some(Hold::Base);
        }
        let now = (self.clock)(cx);
        let rows = self.uploads.rows.iter();
        let rows = rows
            .filter(|row| row.service == service)
            .filter_map(|row| Some((row.next_at?, &row.problem)));
        let removals = self.uploads.removals.iter();
        let removals = removals
            .filter(|removal| removal.service == service)
            .filter_map(|removal| Some((removal.next_at?, &removal.problem)));
        let (due, problem) = removals.chain(rows).min_by_key(|(at, _)| *at)?;
        let held = self.uploads.held.get(&service).copied().unwrap_or(now);
        let retried = due.max(held);
        let opens = self.opens_at(service, now, cx);
        let rest = |at: i64| Duration::from_millis(u64::try_from(at - now).unwrap_or(0));
        if retried.max(opens) <= now {
            return None;
        }
        if retried > opens {
            return Some(Hold::Retry(rest(retried), problem.clone()));
        }
        let turns = self.uploads.turns.get(&service);
        let full = turns.is_some_and(|turns| self.pace(cx).is_full(turns, now));
        Some(match full {
            true => Hold::Hourly(rest(opens)),
            false => Hold::Pace(rest(opens)),
        })
    }

    /// About how long `waiting` anime take once the first may leave.
    fn takes(&self, service: Service, waiting: usize, cx: &gpui::App) -> Duration {
        match service.is_unofficial() {
            true => self.pace(cx).takes(waiting.saturating_sub(1)),
            false => OFFICIAL_TIME * u32::try_from(waiting).unwrap_or(u32::MAX),
        }
    }

    /// When `service` may be asked for the next anime. A site without an API is left alone for
    /// minutes between two.
    fn opens_at(&self, service: Service, now: i64, cx: &gpui::App) -> i64 {
        let turns = self.uploads.turns.get(&service);
        turns.map_or(now, |turns| self.pace(cx).opens_at(turns, now))
    }

    /// How fast a site without an API is asked for things.
    pub fn pace(&self, cx: &gpui::App) -> Pace {
        self.teto.read(cx).pace()
    }

    /// Changes how fast a site without an API is asked for things, within the safe bounds. A
    /// wait that has begun is not made shorter.
    pub fn set_pace(&mut self, pace: Pace, cx: &mut Context<Self>) {
        if let Err(error) = self.teto.update(cx, |teto, _| teto.set_pace(pace)) {
            failed(error, cx);
        }
        cx.notify();
    }

    /// Why a sync may not read the list of `service` now. A `quiet` one, which nobody asked for,
    /// waits much longer.
    pub(super) fn skipped(&self, service: Service, quiet: bool, cx: &gpui::App) -> Option<Skipped> {
        let rest = match (service, quiet) {
            // Theirs is one request or two, among the many they allow.
            (Service::MyAnimeList | Service::AniList, _) => return None,
            (service, true) if service.is_unofficial() => RARELY,
            (service, false) if service.is_unofficial() => READ_REST,
            _ => LIST_REST,
        };
        if service.is_unofficial() && self.uploads.pauses.contains_key(&service) {
            return Some(Skipped::Paused);
        }
        let now = (self.clock)(cx);
        let read = self.uploads.turns.get(&service)?.pulled_at?;
        let recent = read <= now && later(read, rest) > now;
        recent.then_some(Skipped::Recent)
    }

    /// Stops the uploads to `service` until the user resumes them, a restart included. The anime
    /// being written is finished, so nothing is left half done there.
    pub fn pause_uploads(&mut self, service: Service, cx: &mut Context<Self>) {
        self.set_pause(service, Some(Pause::User), cx);
    }

    /// Sends to `service` again, after the user or a refusal paused it.
    pub fn resume_uploads(&mut self, service: Service, cx: &mut Context<Self>) {
        if service == Service::Nautiljon {
            self.teto.read(cx).resume_nautiljon();
        }
        self.uploads.refused.remove(&service);
        self.set_pause(service, None, cx);
    }

    fn set_pause(&mut self, service: Service, pause: Option<Pause>, cx: &mut Context<Self>) {
        // Stopped at once, whatever happens to the file.
        if let (Some(gate), Some(_)) = (self.uploads.gates.get(&service), &pause) {
            gate.set_paused(true);
        }
        self.run(
            cx,
            move |database| opened(database)?.pause(service, pause.as_ref()),
            move |this, result, cx| {
                if let Err(error) = result {
                    failed(error.to_string(), cx);
                }
                this.wake(service, cx);
            },
        );
        cx.notify();
    }

    /// Forgets what waits to be sent to `service`, and what could not be. What is already there
    /// stays, and the next change is sent as before.
    pub fn clear_uploads(&mut self, service: Service, cx: &mut Context<Self>) {
        self.forget_batch(service);
        self.run(
            cx,
            move |database| opened(database)?.clear_uploads(service),
            |_, result, cx| {
                if let Err(error) = result {
                    failed(error.to_string(), cx);
                }
            },
        );
    }

    /// The title of the anime that `service` could not take, which [`Self::skip_blocked`] skips.
    pub fn blocked(&self, service: Service) -> Option<&str> {
        self.uploads.blocked(service).map(|(_, title)| title)
    }

    /// Leaves out the one anime that `service` could not take, and goes on with the others. An
    /// upload waits for the next change of its entry; a removal is given up.
    pub fn skip_blocked(&mut self, service: Service, cx: &mut Context<Self>) {
        let Some((blocked, _)) = self.uploads.blocked(service) else {
            return;
        };
        // Only the pause this anime caused ends with it: the one of the user, or of a site that
        // refuses everything, stays.
        let its_own = matches!(
            self.uploads.pauses.get(&service),
            Some(Pause::Problem(Problem::Garbled | Problem::Differs(_)))
        );
        let mut removals = self.uploads.removals.iter();
        let removal = removals.find(|row| blocked == Blocked::Removal(row.id));
        let removal = removal.cloned();
        self.run(
            cx,
            move |database| {
                let list = opened(database)?;
                match (blocked, removal) {
                    (Blocked::Upload(entry), _) => list.skip_upload(service, entry),
                    (Blocked::Removal(_), Some(removal)) => list.removal_done(&removal),
                    (Blocked::Removal(_), None) => Ok(()),
                }
            },
            move |this, result, cx| match result {
                Err(error) => failed(error.to_string(), cx),
                Ok(()) if its_own => this.resume_uploads(service, cx),
                Ok(()) => this.wake(service, cx),
            },
        );
    }

    /// Gives up what was agreed to for `service`, which is not worth a message of its own.
    fn forget_batch(&mut self, service: Service) {
        if let Some(batch) = &mut self.uploads.batch {
            batch.left.retain(|(to, _)| *to != service);
            if batch.left.is_empty() {
                self.uploads.batch = None;
            }
        }
    }

    /// Stops everything for `service`, which answered in a way that asking more could make
    /// worse, and tells the user once.
    pub(super) fn halt(&mut self, service: Service, problem: Problem, cx: &mut Context<Self>) {
        self.warn_paused(service, &problem, cx);
        self.set_pause(service, Some(Pause::Problem(problem)), cx);
    }

    fn warn_paused(&self, service: Service, problem: &Problem, cx: &mut Context<Self>) {
        log::warn!("watchlist: {} is paused ({problem:?})", service.name());
        Toasts::post(
            Toast::new(Outcome::Warning, "toast-upload-paused")
                .name(service.name())
                .note(problem_key(problem))
                .open("toast-upload-accounts", Target::ProviderSettings)
                .lasting(),
            cx,
        );
    }

    /// The services `entry` can be removed from, for the user to choose: a connected account,
    /// where the anime has an id of its own that no other contradicts. A site without an API has
    /// to be turned on too. It reads the vault, so it is asked once and not at every frame.
    pub fn removable_from(&self, entry: &Entry, cx: &gpui::App) -> Vec<Service> {
        let teto = self.teto.read(cx);
        let ids = teto.named_everywhere(&entry.ids);
        let agree = teto.id_agreement();
        Service::ALL
            .into_iter()
            .filter(|service| service.can_remove())
            .filter(|service| self.allows(*service) || !service.is_unofficial())
            .filter(|service| service.key(&ids).is_some())
            .filter(|service| agree(*service, &ids) == Agreement::Agree)
            .filter(|service| teto.token_mark(*service).is_some())
            .collect()
    }

    /// Every anime that is still to be removed from a service, or could not be.
    pub fn removals(&self) -> &[Removal] {
        &self.uploads.removals
    }

    /// Every anime that waits to be sent, or could not be.
    pub fn queued(&self) -> &[Queued] {
        &self.uploads.rows
    }

    /// What was sent since the last sync began, or since the app started.
    pub fn sent(&self) -> &[(Service, SyncChange)] {
        &self.uploads.sent
    }

    /// Allows or stops the uploads to `service`, for good: the user decided. Allowing them sends
    /// nothing by itself: what is watched or changed from now on is sent, and the next sync finds
    /// the rest. Stopping them forgets what was waiting.
    pub fn set_upload(&mut self, service: Service, on: bool, cx: &mut Context<Self>) {
        // Stopped at once, whatever happens to the file.
        if !on && let Some(gate) = self.uploads.gates.get(&service) {
            gate.set_on(false);
        }
        let saved = self
            .teto
            .update(cx, |teto, _| teto.set_uploads_to(service, on));
        match saved {
            Ok(()) => {
                if let Some(gate) = self.uploads.gates.get(&service) {
                    gate.set_on(on);
                }
            }
            Err(error) => failed(error, cx),
        }
        match on {
            true => self.sync_soon(cx),
            false => self.forget_uploads(service, cx),
        }
        cx.notify();
    }

    /// Forgets everything about the account of `service`, for it was signed out of: the next one
    /// may be someone else's. A switch the user turned off stays so.
    pub fn sign_out(&mut self, service: Service, cx: &mut Context<Self>) {
        let saved = self
            .teto
            .update(cx, |teto, _| teto.forget_uploads_to(service));
        if let Err(error) = saved {
            failed(error, cx);
        }
        let on = self.teto.read(cx).uploads_to(service);
        if let Some(gate) = self.uploads.gates.get(&service) {
            gate.set_on(on);
        }
        self.forget_uploads(service, cx);
        self.run(
            cx,
            move |database| opened(database)?.drop_removals(service),
            |_, result, cx| {
                if let Err(error) = result {
                    failed(error.to_string(), cx);
                }
            },
        );
        cx.notify();
    }

    /// Forgets what waited for `service`, what is known of it, and what a sync found for it. What
    /// the user asked to remove there still goes, unless its switch covers that as well.
    pub(super) fn forget_uploads(&mut self, service: Service, cx: &mut Context<Self>) {
        self.uploads.refused.remove(&service);
        self.uploads.aside.retain(|(to, _), _| *to != service);
        if !service.is_unofficial() {
            self.uploads.held.remove(&service);
        }
        self.forget_batch(service);
        if let Some(report) = &mut self.synced {
            report.forget_ahead(service);
        }
        self.run(
            cx,
            move |database| {
                let list = opened(database)?;
                if service.is_unofficial() {
                    list.drop_removals(service)?;
                }
                list.drop_uploads(service)
            },
            |_, result, cx| {
                if let Err(error) = result {
                    failed(error.to_string(), cx);
                }
            },
        );
    }

    /// Notes that `service` refused the account while its list was read, and says so unless that
    /// is known already.
    pub(super) fn refuse(&mut self, service: Service, cx: &mut Context<Self>) {
        let mark = self.teto.read(cx).token_mark(service);
        if let Some(mark) = mark
            && self.uploads.refused.insert(service, mark) != Some(mark)
        {
            ask_to_sign_in(service, cx);
        }
    }

    /// Whether `service` refused the account that is signed in now.
    pub(super) fn is_refused(&self, service: Service, cx: &gpui::App) -> bool {
        let refused = self.uploads.refused.get(&service);
        refused.is_some() && refused.copied() == self.teto.read(cx).token_mark(service)
    }

    /// Tries again what could not be sent to `service`. The user hears once how it all went.
    pub fn retry_uploads(&mut self, service: Service, cx: &mut Context<Self>) {
        let stopped = |row: &&Queued| row.service == service && !row.waiting && !is_skipped(row);
        let again: Vec<(Service, i64)> = self
            .uploads
            .rows
            .iter()
            .filter(stopped)
            .map(|row| (service, row.entry_id))
            .collect();
        self.run(
            cx,
            move |database| opened(database)?.retry_uploads(service),
            move |this, result, cx| {
                match result {
                    Ok(()) if again.is_empty() => {}
                    Ok(()) => {
                        let batch = this.uploads.batch.get_or_insert_default();
                        batch.quiet = false;
                        batch.left.extend(again);
                    }
                    Err(error) => failed(error.to_string(), cx),
                }
                this.wake(service, cx);
            },
        );
    }

    /// Sends what the last sync found the local list ahead on, which the user agreed to: to
    /// `only` this service, or to all of them.
    pub fn send_ahead(&mut self, only: Option<Service>, cx: &mut Context<Self>) {
        let Some(report) = &mut self.synced else {
            return;
        };
        let agreed: Vec<(Service, i64)> = report
            .take_ahead(only)
            .into_iter()
            .filter(|(service, _)| self.allows(*service))
            .collect();
        if agreed.is_empty() {
            return cx.notify();
        }
        // One yes is enough: from now on what is missing there is added without asking.
        let services = agreed.iter().map(|(service, _)| *service).collect();
        let noted = self.teto.update(cx, |teto, _| teto.note_copies(services));
        if let Err(error) = noted {
            log::warn!("watchlist: cannot note what was agreed to ({error})");
        }
        self.run(
            cx,
            move |database| {
                let list = opened(database)?;
                for (service, entry) in &agreed {
                    list.queue_upload(*service, *entry, ByHand::default())?;
                }
                Ok(agreed)
            },
            |this, result, cx| {
                match result {
                    Ok(agreed) => {
                        let batch = this.uploads.batch.get_or_insert_default();
                        batch.quiet = false;
                        batch.left.extend(agreed);
                    }
                    Err(error) => failed(error.to_string(), cx),
                }
                this.stir(cx);
            },
        );
        cx.notify();
    }

    /// The services that are sent what changes: the ones that are allowed and signed in.
    pub(super) fn uploads_to(&self, cx: &gpui::App) -> Vec<Service> {
        let teto = self.teto.read(cx);
        Service::ALL
            .into_iter()
            .filter(|service| self.allows(*service) && teto.token_mark(*service).is_some())
            .collect()
    }

    fn allows(&self, service: Service) -> bool {
        let gate = self.uploads.gates.get(&service);
        gate.is_some_and(|gate| gate.is_on())
    }

    /// Ends what the user agreed to send once nothing of it waits in the queue.
    pub(super) fn end_batch(&mut self, cx: &mut Context<Self>) {
        let rows = &self.uploads.rows;
        let batch = self.uploads.batch.as_mut();
        if batch.is_some_and(|batch| batch.settle(rows))
            && let Some(batch) = self.uploads.batch.take()
            && !(batch.quiet && batch.stopped == 0)
        {
            cx.emit(Uploaded {
                sent: batch.sent,
                stopped: batch.stopped,
            });
        }
    }

    /// Starts the loop of every service that has something to send and none running.
    pub(super) fn stir(&mut self, cx: &mut Context<Self>) {
        for service in Service::ALL {
            let sends = |row: &Queued| row.service == service && row.waiting;
            let removes = |row: &Removal| row.service == service && row.next_at.is_some();
            let waits =
                self.uploads.rows.iter().any(sends) || self.uploads.removals.iter().any(removes);
            if !self.uploads.running.contains(&service) && waits {
                self.wake(service, cx);
            }
        }
    }

    /// Has every service look at the queue now, for something was just put in it. A loop that
    /// waits for a later turn starts over; a service that asked to be left alone still is.
    pub(super) fn hurry(&mut self, cx: &mut Context<Self>) {
        self.uploads
            .running
            .retain(|service| self.uploads.sending.contains_key(service));
        self.stir(cx);
    }

    /// Whether `service` may be asked for something now: it is not paused, its account is signed
    /// in, and the offline database can tell whether the ids of an anime go together. What is
    /// watched is only sent with [`Self::allows`] as well.
    fn can_ask(&mut self, service: Service, cx: &mut Context<Self>) -> bool {
        let paused = self.uploads.pauses.contains_key(&service);
        let covered = self.allows(service) || !service.is_unofficial();
        if self.state != WatchlistState::Ready || !covered || paused {
            return false;
        }
        let teto = self.teto.read(cx);
        let Some(mark) = teto.token_mark(service).filter(|_| teto.odb_ready()) else {
            return false;
        };
        if self.uploads.refused.get(&service) == Some(&mark) {
            return false;
        }
        self.uploads.refused.remove(&service);
        true
    }

    /// Has the loop of `service` look at the queue now. One that is sending looks by itself once
    /// it is done.
    pub(super) fn wake(&mut self, service: Service, cx: &mut Context<Self>) {
        if self.uploads.sending.contains_key(&service) {
            return;
        }
        if !self.can_ask(service, cx) {
            self.uploads.running.remove(&service);
            self.uploads.tasks.remove(&service);
            return;
        }
        self.uploads.running.insert(service);
        let task = cx.spawn(async move |this, cx| {
            while let Some(work) = next(&this, service, cx).await {
                if do_one(&this, service, work, cx).await.is_none() {
                    break;
                }
            }
            let _ = this.update(cx, |this, cx| {
                this.uploads.running.remove(&service);
                cx.notify();
            });
        });
        self.uploads.tasks.insert(service, task);
    }

    /// Tells the user what they have to act on, and keeps the rest for the report.
    fn settled(&mut self, service: Service, work: &Work, settled: Settled, cx: &mut Context<Self>) {
        let title = work.title();
        let agreed = |batch: &&mut Batch| match work {
            Work::Send(upload) => batch.left.contains(&(service, upload.entry.id)),
            Work::Remove(_) => false,
        };
        match settled {
            Settled::Removed => {
                self.uploads.streak.remove(&service);
                let toast = Toast::new(Outcome::Done, "toast-removal-done")
                    .name(format!("{title} ({})", service.name()));
                Toasts::post(toast, cx);
            }
            Settled::Done(change) => {
                self.uploads.streak.remove(&service);
                if let Some(batch) = self.uploads.batch.as_mut().filter(agreed) {
                    batch.sent += usize::from(change.is_some());
                }
                if let Some(change) = change {
                    log::debug!("watchlist: sent {title} to {}", service.name());
                    self.uploads.sent.push((service, change));
                }
            }
            Settled::Later(at) => {
                self.uploads.held.insert(service, at);
                *self.uploads.streak.entry(service).or_default() += 1;
            }
            Settled::SignIn => {
                log::warn!("watchlist: {} no longer knows the account", service.name());
                if let Some(mark) = self.teto.read(cx).token_mark(service) {
                    self.uploads.refused.insert(service, mark);
                }
                ask_to_sign_in(service, cx);
            }
            Settled::Paused(problem) => self.warn_paused(service, &problem, cx),
            Settled::Stopped(problem, held) => {
                log::warn!("watchlist: cannot send to {} ({problem:?})", service.name());
                log::debug!("watchlist: {title} was not sent");
                if let Some(held) = held {
                    self.uploads.held.insert(service, held);
                }
                match self.uploads.batch.as_mut().filter(agreed) {
                    // The end of the batch says how many were stopped, once.
                    Some(batch) => batch.stopped += 1,
                    None => self.stopped(work, &problem, cx),
                }
            }
        }
    }

    fn stopped(&mut self, work: &Work, problem: &Problem, cx: &mut Context<Self>) {
        let service = work.service();
        let list = cx.entity().downgrade();
        let key = match work {
            Work::Send(_) => "toast-upload-stopped",
            Work::Remove(_) => "toast-removal-stopped",
        };
        let toast = Toast::new(Outcome::Failed, key)
            .name(format!("{} ({})", work.title(), service.name()))
            .note(problem_key(problem))
            .action("trouble-retry", move |cx| {
                let _ = list.update(cx, |list, cx| list.retry_uploads(service, cx));
            })
            .lasting();
        Toasts::post(toast, cx);
    }
}

fn ask_to_sign_in(service: Service, cx: &mut gpui::App) {
    Toasts::post(
        Toast::new(Outcome::Warning, "toast-upload-sign-in")
            .name(service.name())
            .open("toast-upload-accounts", Target::ProviderSettings)
            .lasting(),
        cx,
    );
}

/// Whether the user skipped that anime, which is then no failure.
pub fn is_skipped(row: &Queued) -> bool {
    row.problem == Some(Problem::Skipped)
}

/// Waits for the next upload to `service`, or the next removal from it, to be due. `None` when
/// nothing is left to do, or nothing may be.
async fn next(this: &WeakEntity<Watchlist>, service: Service, cx: &mut AsyncApp) -> Option<Work> {
    loop {
        let (sender, receiver) = oneshot::channel();
        this.update(cx, |this, cx| {
            if this.can_ask(service, cx) {
                let sends = this.allows(service);
                this.run(
                    cx,
                    move |database| opened(database)?.next_work(service, sends),
                    move |_, result, _| {
                        let _ = sender.send(result);
                    },
                );
            }
        })
        .ok()?;
        let work = receiver.await.ok()?.ok()??;
        let rest = this
            .update(cx, |this, cx| {
                let now = (this.clock)(cx);
                let held = this.uploads.held.get(&service).copied().unwrap_or(0);
                let open = this.opens_at(service, now, cx);
                work.next_at().max(held).max(open) - now
            })
            .ok()?;
        if rest <= 0 {
            return Some(work);
        }
        let rest = Duration::from_millis(rest.unsigned_abs()).min(NAP);
        cx.background_executor().timer(rest).await;
    }
}

/// Counts one more visit to a site without an API, before it is made, and leaves the site alone
/// after it for as long as `turn` asks. `None` when that could not be written, and then nothing
/// may be asked: the next launch would not know of it. That is also what keeps an app opened over
/// and over from asking more.
pub(super) async fn take_turn(
    this: &WeakEntity<Watchlist>,
    service: Service,
    turn: Turn,
    cx: &mut AsyncApp,
) -> Option<()> {
    if !service.is_unofficial() {
        return Some(());
    }
    let (sender, receiver) = oneshot::channel();
    this.update(cx, |this, cx| {
        let now = (this.clock)(cx);
        let pace = this.pace(cx);
        let rest = match turn {
            Turn::Read => *pace.between_requests().end(),
            Turn::Send => pace.rest(chance()),
        };
        // The list may be read during the wait after an anime, which it does not end.
        let next = later(now, rest).max(this.opens_at(service, now, cx));
        this.run(
            cx,
            move |database| opened(database)?.take_turn(service, now, next),
            move |_, result, _| {
                if let Err(error) = &result {
                    log::warn!("watchlist: cannot count a visit ({error})");
                }
                let _ = sender.send(result.is_ok());
            },
        );
    })
    .ok()?;
    receiver.await.ok()?.then_some(())
}

/// `rest` after `now`, in milliseconds since 1970.
pub(super) fn later(now: i64, rest: Duration) -> i64 {
    now.saturating_add(i64::try_from(rest.as_millis()).unwrap_or(i64::MAX))
}

/// How a try went on the service.
enum Tried {
    Sent(Result<Went, Failure>),
    Removed(Result<Removed, Failure>),
}

/// Sends one upload, or removes one anime, and files how it went. `None` ends the loop.
async fn do_one(
    this: &WeakEntity<Watchlist>,
    service: Service,
    work: Work,
    cx: &mut AsyncApp,
) -> Option<()> {
    take_turn(this, service, Turn::Send, cx).await?;
    let sending = this
        .update(cx, |this, cx| {
            let may = match &work {
                Work::Send(_) => this.allows(service),
                // The anime may have been added back since.
                Work::Remove(removal) => {
                    let mut waiting = this.uploads.removals.iter();
                    waiting.any(|known| known.id == removal.id)
                }
            };
            if !this.can_ask(service, cx) || !may {
                return None;
            }
            let wanted = Arc::new(AtomicBool::new(true));
            if let Work::Remove(removal) = &work {
                let leaving = (removal.id, wanted.clone());
                this.uploads.removing.insert(service, leaving);
            }
            this.uploads.held.remove(&service);
            let gate = this.uploads.gates.get(&service)?.clone();
            let teto = this.teto.read(cx);
            let entry = match &work {
                Work::Send(upload) => upload.entry.clone(),
                Work::Remove(removal) => removed_entry(removal),
            };
            let (writer, complete, agree) = (
                teto.list_writer(service, &entry),
                teto.id_completion(),
                teto.id_agreement(),
            );
            let work = work.clone();
            this.uploads.sending.insert(service, entry.title);
            cx.notify();
            Some(cx.background_executor().spawn(async move {
                let writer = writer();
                match work {
                    Work::Send(upload) => Tried::Sent(writer.and_then(|writer| {
                        deliver(&upload, writer.as_ref(), &complete, &agree, &|| {
                            gate.is_open()
                        })
                    })),
                    Work::Remove(removal) => Tried::Removed(writer.and_then(|writer| {
                        erase(&removal, writer.as_ref(), &agree, &|| {
                            gate.lets_remove(service) && wanted.load(Ordering::Relaxed)
                        })
                    })),
                }
            }))
        })
        .ok()??;
    let tried = sending.await;

    let kept = match &tried {
        Tried::Sent(Ok(Went::Same(looked) | Went::Sent(Sent { looked, .. }))) => {
            looked.kept.clone()
        }
        _ => Vec::new(),
    };
    let done = work.clone();
    let (sender, receiver) = oneshot::channel();
    this.update(cx, |this, cx| {
        let streak = this.uploads.streak.get(&service).copied().unwrap_or(0);
        let now = (this.clock)(cx);
        let next = later(now, this.pace(cx).rest(chance()));
        this.run(
            cx,
            move |database| {
                let list = opened(database)?;
                if service.is_unofficial() {
                    // The wait counts from the end of an anime, which takes a while by itself.
                    list.rest_until(service, next)?;
                }
                match (&work, tried) {
                    (Work::Send(upload), Tried::Sent(went)) => {
                        settle(list, upload, went, now, streak, chance())
                    }
                    (Work::Remove(removal), Tried::Removed(went)) => {
                        settle_removal(list, removal, went, now, streak, chance())
                    }
                    // Each kind of work is tried its own way.
                    _ => Ok(Settled::Done(None)),
                }
            },
            move |this, result: Result<Settled, WatchlistError>, cx| {
                this.uploads.sending.remove(&service);
                this.uploads.removing.remove(&service);
                let ends = match result {
                    Ok(settled) => {
                        let ends = matches!(settled, Settled::SignIn | Settled::Paused(_));
                        if let Work::Send(upload) = &done
                            && !kept.is_empty()
                        {
                            let noted = (upload.entry.title.clone(), Aside::Kept(kept));
                            this.uploads.aside.insert((service, upload.entry.id), noted);
                        }
                        this.settled(service, &done, settled, cx);
                        ends
                    }
                    Err(error) => {
                        // Going on would ask the service about the same entry again and again.
                        log::warn!("watchlist: cannot file an upload ({error})");
                        let until = later((this.clock)(cx), UNFILED);
                        this.uploads.held.insert(service, until);
                        true
                    }
                };
                let _ = sender.send(ends);
            },
        );
    })
    .ok()?;
    match receiver.await {
        Ok(false) => Some(()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use gpui::TestAppContext;
    use teto_core::domain::watchlist::Status;
    use teto_core::services::{anilist, mal};

    use super::super::bench::{Bench, MAL, SITE, anime};
    use super::*;
    use crate::sync::{ServiceReport, SyncReport, Unread};

    #[gpui::test]
    fn nothing_leaves_before_a_service_is_allowed_and_only_to_that_one(cx: &mut TestAppContext) {
        let bench = Bench::new("allowed", cx);
        bench.save(anime(1, 3), cx);
        assert_eq!(bench.asked(), 0);
        // Allowing sends nothing of what was there before.
        bench.allow(MAL, true, cx);
        assert_eq!(bench.asked(), 0);
        bench.save(anime(2, 5), cx);
        assert_eq!(bench.there(MAL, 2), Some((Status::Watching, 5)));
        assert_eq!(bench.there(MAL, 1), None);
        assert_eq!(bench.there(Service::AniList, 102), None);
        let sent = bench.list.read_with(cx, |list, _| list.sent().len());
        assert_eq!(sent, 1);

        bench.allow(MAL, false, cx);
        let before = bench.asked();
        bench.save(anime(3, 5), cx);
        assert_eq!(bench.asked(), before);
        assert_eq!(bench.state(MAL, cx), UploadState::default());
    }

    #[gpui::test]
    fn a_refused_account_waits_for_a_new_sign_in_and_loses_nothing(cx: &mut TestAppContext) {
        let bench = Bench::new("sign-in", cx);
        bench.allow(MAL, true, cx);
        bench.fail(Problem::SignIn);
        bench.save(anime(1, 3), cx);
        bench.save(anime(2, 3), cx);
        let state = bench.state(MAL, cx);
        assert!(state.signed_out);
        assert_eq!((state.waiting, state.stopped), (2, 0));
        // It was asked once, and is not asked again with the same token.
        assert_eq!(bench.asked(), 1);
        bench.teto.update(cx, |_, cx| cx.notify());
        cx.run_until_parked();
        assert_eq!(bench.asked(), 1);

        bench.teto.update(cx, |teto, cx| {
            teto.store_secret(mal::ACCESS_TOKEN_SECRET, "another")
                .expect("stored");
            cx.notify();
        });
        cx.run_until_parked();
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 3)));
        assert_eq!(bench.there(MAL, 2), Some((Status::Watching, 3)));
        assert!(!bench.state(MAL, cx).signed_out);
    }

    #[gpui::test]
    fn a_service_that_is_down_is_left_alone_while_the_other_goes_on(cx: &mut TestAppContext) {
        let bench = Bench::new("down", cx);
        bench.allow(MAL, true, cx);
        bench.fail(Problem::Down(503));
        bench.save(anime(1, 3), cx);
        bench.save(anime(2, 3), cx);
        // The second waits too: the pause belongs to the service.
        assert_eq!(bench.asked(), 1);
        assert_eq!(bench.state(MAL, cx).waiting, 2);
        bench.allow(Service::AniList, true, cx);
        bench.save(anime(3, 4), cx);
        assert_eq!(
            bench.there(Service::AniList, 103),
            Some((Status::Watching, 4))
        );
        assert_eq!(bench.state(MAL, cx).waiting, 3);
        // Disconnecting forgets what waited.
        bench.allow(MAL, false, cx);
        assert_eq!(bench.state(MAL, cx).waiting, 0);
    }

    #[gpui::test]
    fn what_a_sync_finds_is_sent_only_once_agreed_to(cx: &mut TestAppContext) {
        let bench = Bench::new("agreed", cx);
        for id in 1..=7 {
            bench.save(anime(id, 3), cx);
        }
        bench.allow(MAL, true, cx);
        let there = Entry {
            updated_at: 1,
            ..anime(1, 2)
        };
        let accounts = bench.world.clone();
        accounts
            .lock()
            .expect("world")
            .lists
            .insert((MAL, 1), there.clone());
        // Both lists were read and merged: the report comes next.
        let report = SyncReport {
            services: Service::ALL
                .map(|service| ServiceReport {
                    name: service.name(),
                    service: Some(service),
                    ..ServiceReport::default()
                })
                .into(),
        };
        let lists = vec![
            (MAL, vec![there], HashSet::new()),
            (Service::AniList, Vec::new(), HashSet::new()),
        ];
        bench
            .list
            .update(cx, |list, cx| list.compare_lists(report, lists, cx));
        cx.run_until_parked();
        let ahead = |cx: &mut TestAppContext| {
            bench.list.read_with(cx, |list, _| {
                let report = list.synced().expect("report");
                report
                    .services
                    .iter()
                    .map(|s| s.ahead.len())
                    .collect::<Vec<_>>()
            })
        };
        // Nothing for AniList, which is not allowed, and nothing asked of anyone.
        assert_eq!(ahead(cx), [7, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(bench.asked(), 0);
        assert_eq!(bench.state(MAL, cx).waiting, 0);

        // Agreeing to what goes to one service sends nothing to the others.
        bench.list.update(cx, |list, cx| {
            list.send_ahead(Some(Service::AniList), cx);
        });
        cx.run_until_parked();
        assert_eq!(
            (ahead(cx), bench.asked()),
            (vec![7, 0, 0, 0, 0, 0, 0, 0], 0)
        );

        // One of them cannot be sent.
        bench.fail(Problem::Refused(400));
        bench.list.update(cx, |list, cx| list.send_ahead(None, cx));
        cx.run_until_parked();
        assert_eq!(ahead(cx), [0; 8]);
        assert_eq!(bench.there(MAL, 7), Some((Status::Watching, 3)));
        let state = bench.state(MAL, cx);
        assert_eq!((state.waiting, state.stopped), (0, 1));
        let heard = bench.heard();
        assert_eq!(
            heard,
            [Uploaded {
                sent: 6,
                stopped: 1
            }]
        );

        // Trying again sends the last one.
        bench
            .list
            .update(cx, |list, cx| list.retry_uploads(MAL, cx));
        cx.run_until_parked();
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 3)));
        assert_eq!(bench.state(MAL, cx).stopped, 0);
        let last = bench.heard().last().copied();
        assert_eq!(
            last,
            Some(Uploaded {
                sent: 1,
                stopped: 0
            })
        );
    }

    #[gpui::test]
    fn a_site_without_an_api_is_asked_for_one_anime_every_few_minutes(cx: &mut TestAppContext) {
        let bench = Bench::new("site-pace", cx);
        bench.allow(SITE, true, cx);
        for id in 1..=5 {
            bench.save(anime(id, 3), cx);
        }
        // The first leaves at once: nothing was asked of the site for long.
        assert_eq!(bench.asked(), 2);
        // Changed again while it waits: it still goes once, as it is then.
        let second = bench
            .list
            .read_with(cx, |list, _| list.entries()[1].clone());
        bench.save(
            Entry {
                progress: 5,
                ..second
            },
            cx,
        );
        assert_eq!(bench.asked(), 2);
        let state = bench.state(SITE, cx);
        assert_eq!(state.waiting, 4);
        // The user is told why, and for how long.
        assert!(
            matches!(&state.hold, Some(Hold::Pace(rest)) if rest.as_secs() >= 99),
            "{state:?}"
        );
        assert!(
            state
                .left
                .is_some_and(|left| left > Duration::from_secs(15 * 60))
        );

        let asked = bench.pass(30, cx);
        assert_eq!((asked.len(), bench.asked()), (4, 10), "{asked:?}");
        assert!(asked[0] >= 1.6, "{asked:?}");
        assert!(
            asked
                .windows(2)
                .all(|pair| (1.6..3.).contains(&(pair[1] - pair[0]))),
            "{asked:?}"
        );
        assert_eq!(bench.there(SITE, 2), Some((Status::Watching, 5)));
        assert_eq!(bench.state(SITE, cx).left, None);
        // The others, which have an API, are not held back by it.
        bench.allow(MAL, true, cx);
        bench.save(anime(9, 3), cx);
        assert_eq!(bench.there(MAL, 9), Some((Status::Watching, 3)));
    }

    /// The app is often opened for a moment only. What waits has to leave all the same, and no
    /// faster than the pace, however many times it is opened.
    #[gpui::test]
    fn what_waits_for_a_site_leaves_even_if_the_app_is_never_open_for_long(
        cx: &mut TestAppContext,
    ) {
        let mut bench = Bench::automatic("site-short", cx);
        bench.keep(vec![anime(1, 5)], cx);
        bench.allow(SITE, true, cx);
        // The list is read first, and that is not an anime: what it lacks goes right after.
        bench.pass(1, cx);
        assert_eq!(bench.there(SITE, 1), Some((Status::Watching, 5)));

        bench.save(anime(2, 1), cx);
        bench.save(anime(3, 1), cx);
        let mut left = vec![0.];
        for launch in 0..6 {
            bench.restart(cx);
            // The other services were done long ago: only the site is asked anything here.
            let asked = bench.pass(2, cx);
            left.extend(asked.into_iter().map(|at| f64::from(launch) * 2. + at));
        }
        assert_eq!(bench.there(SITE, 2), Some((Status::Watching, 1)));
        assert_eq!(bench.there(SITE, 3), Some((Status::Watching, 1)));
        assert_eq!(left.len(), 3, "{left:?}");
        assert!(
            left.windows(2).skip(1).all(|pair| pair[1] - pair[0] >= 1.6),
            "{left:?}"
        );
    }

    #[gpui::test]
    fn what_a_site_is_not_told_of_is_said_until_it_is(cx: &mut TestAppContext) {
        let bench = Bench::new("site-aside", cx);
        bench.allow(SITE, true, cx);
        let aside = |bench: &Bench, cx: &mut TestAppContext| {
            bench.list.read_with(cx, |list, _| {
                let aside = list.aside(SITE).into_iter();
                aside.map(|(_, why)| why.clone()).collect::<Vec<_>>()
            })
        };
        let change = |bench: &Bench, status, progress, cx: &mut TestAppContext| {
            let entry = bench
                .list
                .read_with(cx, |list, _| list.entries()[0].clone());
            let entry = Entry {
                status,
                progress,
                ..entry
            };
            bench.save(entry, cx);
            bench.pass(6, cx);
        };
        let planned = Entry {
            status: Status::Planned,
            ..anime(1, 0)
        };
        bench.save(planned, cx);
        assert_eq!(aside(&bench, cx), [Aside::NoPlace]);
        assert_eq!(bench.state(SITE, cx).aside, 1);
        change(&bench, Status::Watching, 2, cx);
        assert_eq!(aside(&bench, cx), []);
        assert_eq!(bench.there(SITE, 1), Some((Status::Watching, 2)));
        // The site does not say when it was changed: a status that differs stays as it is there.
        change(&bench, Status::OnHold, 2, cx);
        assert_eq!(
            aside(&bench, cx),
            [Aside::Kept(vec![crate::SyncField::Status])]
        );
        assert_eq!(bench.there(SITE, 1), Some((Status::Watching, 2)));
    }

    #[gpui::test]
    fn a_site_whose_switch_is_off_is_never_asked_anything(cx: &mut TestAppContext) {
        let bench = Bench::new("site-off", cx);
        bench.save(anime(1, 3), cx);
        bench.sync(cx);
        assert!(!bench.read().contains(&SITE));
        assert_eq!(bench.pass(60, cx), [] as [f64; 0]);
        // Turned off with something in the queue: it is forgotten.
        bench.allow(SITE, true, cx);
        bench.save(anime(2, 3), cx);
        bench.save(anime(3, 3), cx);
        assert_eq!(bench.state(SITE, cx).waiting, 1);
        bench.allow(SITE, false, cx);
        assert_eq!(bench.pass(60, cx), [] as [f64; 0]);
        assert_eq!(bench.state(SITE, cx), UploadState::default());
    }

    #[gpui::test]
    fn a_sign_of_blocking_pauses_a_site_until_the_user_resumes(cx: &mut TestAppContext) {
        let mut bench = Bench::new("site-blocked", cx);
        bench.allow(SITE, true, cx);
        bench.fail(Problem::Challenge);
        bench.save(anime(1, 3), cx);
        bench.save(anime(2, 3), cx);
        assert_eq!(bench.pass(120, cx), [] as [f64; 0]);
        assert_eq!(bench.asked(), 1);
        let why = Some(Pause::Problem(Problem::Challenge));
        let state = bench.state(SITE, cx);
        assert_eq!((state.waiting, state.paused, state.left), (2, why, None));
        // Closing the app does not start it over, and neither does another change or a sync.
        bench.restart(cx);
        bench.save(anime(3, 3), cx);
        assert_eq!(bench.sync(cx).last(), Some(&Some(Skipped::Paused)));
        assert_eq!(bench.pass(120, cx), [] as [f64; 0]);
        assert!(!bench.read().contains(&SITE));

        let resume = |bench: &Bench, cx: &mut TestAppContext| {
            bench
                .list
                .update(cx, |list, cx| list.resume_uploads(SITE, cx));
            cx.run_until_parked();
        };
        // The first leaves at once, since the site was left alone long enough.
        resume(&bench, cx);
        assert_eq!(bench.asked(), 3);
        assert_eq!(bench.pass(20, cx).len(), 2);
        assert_eq!(bench.state(SITE, cx).waiting, 0);

        // An answer about one anime alone stops everything too, but not again and again.
        let asked = bench.asked();
        bench.fail(Problem::Garbled);
        bench.save(anime(4, 3), cx);
        bench.save(anime(5, 3), cx);
        bench.pass(60, cx);
        assert_eq!(bench.asked(), asked + 1);
        let state = bench.state(SITE, cx);
        assert_eq!((state.waiting, state.stopped), (1, 1));
        resume(&bench, cx);
        assert_eq!(bench.pass(60, cx).len(), 0);
        assert_eq!(bench.there(SITE, 5), Some((Status::Watching, 3)));
        assert_eq!(bench.state(SITE, cx).paused, None);
    }

    #[gpui::test]
    fn a_site_that_cannot_be_reached_is_tried_less_and_less(cx: &mut TestAppContext) {
        let bench = Bench::new("site-away", cx);
        bench.allow(SITE, true, cx);
        for _ in 0..40 {
            bench.fail(Problem::Timeout);
        }
        bench.save(anime(1, 3), cx);
        let hold = bench.state(SITE, cx).hold;
        assert!(matches!(hold, Some(Hold::Pace(_))), "{hold:?}");
        let mut asked = vec![0.];
        asked.extend(bench.pass(12 * 60, cx));
        // As many times as an upload has the right to, then it waits for the user.
        assert_eq!(asked.len(), 8, "{asked:?}");
        let rests: Vec<f64> = asked.windows(2).map(|pair| pair[1] - pair[0]).collect();
        assert!(rests[6] > 20. && rests[6] > rests[0], "{rests:?}");
        let state = bench.state(SITE, cx);
        assert_eq!((state.stopped, state.paused), (1, None));
    }

    #[gpui::test]
    fn uploads_are_paused_resumed_and_cleared_by_hand(cx: &mut TestAppContext) {
        let mut bench = Bench::new("by-hand", cx);
        bench.allow(MAL, true, cx);
        bench
            .list
            .update(cx, |list, cx| list.pause_uploads(MAL, cx));
        bench.save(anime(1, 3), cx);
        bench.save(anime(2, 3), cx);
        bench.restart(cx);
        let state = bench.state(MAL, cx);
        assert_eq!((state.waiting, state.paused), (2, Some(Pause::User)));
        assert_eq!(bench.asked(), 0);
        bench
            .list
            .update(cx, |list, cx| list.clear_uploads(MAL, cx));
        bench
            .list
            .update(cx, |list, cx| list.resume_uploads(MAL, cx));
        cx.run_until_parked();
        assert_eq!(bench.asked(), 0);
        // What comes next is sent as before.
        bench.save(anime(3, 3), cx);
        assert_eq!(bench.there(MAL, 3), Some((Status::Watching, 3)));
        assert_eq!(bench.there(MAL, 1), None);
    }

    #[gpui::test]
    fn the_list_of_a_site_without_an_api_is_not_read_twice_in_a_row(cx: &mut TestAppContext) {
        let mut bench = Bench::new("site-read", cx);
        bench.allow(SITE, true, cx);
        assert_eq!(bench.sync(cx), [None, None, None]);
        assert_eq!(bench.read(), [Service::AniList, Service::MyAnimeList, SITE]);
        // The others are read again, and closing the app changes nothing.
        bench.restart(cx);
        assert_eq!(bench.sync(cx), [None, None, Some(Skipped::Recent)]);
        assert_eq!(bench.read(), [Service::AniList, Service::MyAnimeList]);
        bench.pass(16, cx);
        assert_eq!(bench.sync(cx), [None, None, None]);
        // A refusal while reading pauses it as well.
        bench.pass(16, cx);
        bench.read();
        bench.allow(MAL, false, cx);
        bench.teto.update(cx, |teto, _| {
            for key in [mal::ACCESS_TOKEN_SECRET, anilist::ACCESS_TOKEN_SECRET] {
                teto.store_secret(key, "").expect("cleared");
            }
        });
        bench.refuse_reading(Unread::Problem(Problem::Busy));
        bench.sync(cx);
        assert_eq!(bench.read(), [SITE]);
        let why = Some(Pause::Problem(Problem::Busy));
        assert_eq!(bench.state(SITE, cx).paused, why);
        assert_eq!(bench.sync(cx), [Some(Skipped::Paused)]);
        assert!(bench.read().is_empty());
    }

    #[gpui::test]
    fn an_account_that_allows_few_requests_is_not_read_again_at_once(cx: &mut TestAppContext) {
        let mut bench = Bench::new("list-rest", cx);
        let account = Service::AniSearch;
        bench.sign_in(account, cx);
        assert_eq!(bench.sync(cx), [None, None, None]);
        assert!(bench.read().contains(&account));
        // The others are, and closing the app changes nothing.
        bench.restart(cx);
        assert_eq!(bench.sync(cx), [None, None, Some(Skipped::Recent)]);
        assert!(!bench.read().contains(&account));
        bench.pass(3, cx);
        assert_eq!(bench.sync(cx), [None, None, None]);
        // Another account has not been read yet.
        bench.list.update(cx, |list, cx| list.sign_out(account, cx));
        cx.run_until_parked();
        assert_eq!(bench.sync(cx), [None, None, None]);
    }

    #[gpui::test]
    fn an_anime_is_removed_only_from_the_services_that_were_chosen(cx: &mut TestAppContext) {
        let bench = Bench::new("remove-chosen", cx);
        for id in 1..=3 {
            bench.put(MAL, id, anime(id, 3));
            bench.put(Service::AniList, id + 100, anime(id, 3));
        }
        bench.keep((1..=3).map(|id| anime(id, 3)).collect(), cx);
        let offered = bench.list.read_with(cx, |list, cx| {
            let entry = list.entries()[0].clone();
            list.removable_from(&entry, cx)
        });
        // Whatever the switches say, but for the site they cover, which knows no page here.
        assert_eq!(offered, [MAL, Service::AniList]);
        // Here only: no service is asked anything.
        bench.remove(1, &[], cx);
        assert_eq!(bench.asked(), 0);
        assert!(bench.there(MAL, 1).is_some());
        // Their switches are off, and stay so.
        bench.remove(2, &[MAL], cx);
        assert_eq!(bench.there(MAL, 2), None);
        assert!(bench.there(Service::AniList, 102).is_some());
        assert!(bench.there(MAL, 3).is_some());
        assert_eq!(bench.state(MAL, cx), UploadState::default());
        // Nothing brings any of them back here.
        bench.sync(cx);
        let left = bench.list.read_with(cx, |list, _| list.entries().len());
        assert_eq!(left, 1);
    }

    #[gpui::test]
    fn a_removal_that_fails_waits_is_said_and_outlives_a_restart(cx: &mut TestAppContext) {
        let mut bench = Bench::new("remove-later", cx);
        bench.put(MAL, 1, anime(1, 3));
        bench.put(MAL, 2, anime(2, 3));
        bench.keep(vec![anime(1, 3), anime(2, 3)], cx);
        bench.away(true);
        bench.remove(1, &[MAL], cx);
        let state = bench.state(MAL, cx);
        assert_eq!((state.waiting, state.removals, state.on), (1, 1, false));
        assert!(matches!(
            state.hold,
            Some(Hold::Retry(_, Some(Problem::Offline)))
        ));
        // Read before it is done there: it does not come back, however recent it looks.
        bench.away(false);
        bench.put(
            MAL,
            1,
            Entry {
                updated_at: i64::MAX / 2,
                ..anime(1, 3)
            },
        );
        bench.sync(cx);
        let entries = |bench: &Bench, cx: &mut TestAppContext| {
            bench.list.read_with(cx, |list, _| list.entries().len())
        };
        assert_eq!(entries(&bench, cx), 1);
        bench.restart(cx);
        bench.pass(2, cx);
        assert_eq!(bench.there(MAL, 1), None);
        assert_eq!(bench.state(MAL, cx).removals, 0);

        // Refused for good: it waits for the user, who is told and can try again.
        bench.fail(Problem::Refused(400));
        bench.remove(2, &[MAL], cx);
        assert_eq!(bench.state(MAL, cx).stopped, 1);
        bench.list.read_with(cx, |list, _| {
            assert_eq!(list.removals()[0].problem, Some(Problem::Refused(400)));
        });
        bench
            .list
            .update(cx, |list, cx| list.retry_uploads(MAL, cx));
        cx.run_until_parked();
        assert_eq!(bench.there(MAL, 2), None);
        assert_eq!(bench.state(MAL, cx), UploadState::default());
    }

    #[gpui::test]
    fn an_anime_added_back_or_an_account_signed_out_of_ends_its_removal(cx: &mut TestAppContext) {
        let bench = Bench::new("remove-undone", cx);
        bench.allow(MAL, true, cx);
        for id in 1..=2 {
            bench.put(MAL, id, anime(id, 3));
        }
        bench.keep(vec![anime(1, 3), anime(2, 3)], cx);
        bench
            .list
            .update(cx, |list, cx| list.pause_uploads(MAL, cx));
        bench.remove(1, &[MAL], cx);
        bench.remove(2, &[MAL], cx);
        assert_eq!(bench.state(MAL, cx).waiting, 2);
        bench.save(anime(1, 4), cx);
        assert_eq!(bench.state(MAL, cx).removals, 1);
        // Turning off what is watched does not take back what was asked for by name.
        bench.allow(MAL, false, cx);
        assert_eq!(bench.state(MAL, cx).removals, 1);
        // The next account may be someone else's.
        bench.list.update(cx, |list, cx| list.sign_out(MAL, cx));
        cx.run_until_parked();
        bench
            .list
            .update(cx, |list, cx| list.resume_uploads(MAL, cx));
        cx.run_until_parked();
        assert_eq!(bench.state(MAL, cx).removals, 0);
        assert!(bench.there(MAL, 1).is_some() && bench.there(MAL, 2).is_some());
    }

    #[gpui::test]
    fn a_site_without_an_api_removes_at_its_own_pace_and_only_when_on(cx: &mut TestAppContext) {
        let bench = Bench::new("remove-site", cx);
        let paged = |id: u32| {
            let mut entry = anime(id, 3);
            entry.ids.nautiljon = Some(format!("show+{id}"));
            entry
        };
        for id in 1..=3 {
            bench.put(SITE, id, anime(id, 3));
        }
        bench.keep((1..=3).map(paged).collect(), cx);
        let offered = |cx: &mut TestAppContext| {
            bench.list.read_with(cx, |list, cx| {
                let entry = list.entries()[0].clone();
                list.removable_from(&entry, cx).contains(&SITE)
            })
        };
        assert!(!offered(cx));
        bench.allow(SITE, true, cx);
        assert!(offered(cx));
        bench.remove(1, &[SITE], cx);
        bench.remove(2, &[SITE], cx);
        assert_eq!(bench.there(SITE, 1), None);
        assert!(bench.there(SITE, 2).is_some());
        assert!(matches!(bench.state(SITE, cx).hold, Some(Hold::Pace(_))));
        let asked = bench.pass(3, cx);
        assert!(asked.len() == 1 && asked[0] >= 1.6, "{asked:?}");
        assert_eq!(bench.there(SITE, 2), None);
        // Its switch covers everything: off, it is asked nothing more.
        bench.remove(3, &[SITE], cx);
        bench.allow(SITE, false, cx);
        assert_eq!(bench.pass(60, cx), [] as [f64; 0]);
        assert!(bench.there(SITE, 3).is_some());
        assert_eq!(bench.state(SITE, cx), UploadState::default());
    }

    #[gpui::test]
    fn turning_a_service_off_ends_what_was_agreed_to_without_a_word(cx: &mut TestAppContext) {
        let bench = Bench::new("given-up", cx);
        bench.allow(MAL, true, cx);
        // Trying again when nothing was stopped says nothing either.
        bench
            .list
            .update(cx, |list, cx| list.retry_uploads(MAL, cx));
        cx.run_until_parked();
        bench.fail(Problem::Refused(400));
        bench.save(anime(1, 3), cx);
        assert_eq!(bench.state(MAL, cx).stopped, 1);
        bench.fail(Problem::Down(503));
        bench
            .list
            .update(cx, |list, cx| list.retry_uploads(MAL, cx));
        cx.run_until_parked();
        assert_eq!(bench.state(MAL, cx).waiting, 1);
        bench.allow(MAL, false, cx);
        assert_eq!(bench.state(MAL, cx), UploadState::default());
        assert!(bench.heard().is_empty());
    }
}
