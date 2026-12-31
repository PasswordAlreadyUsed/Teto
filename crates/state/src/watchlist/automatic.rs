//! Syncing on its own: when the lists are read without being asked, and what is then sent.
//!
//! In automatic mode the lists are read shortly after the app opens, then at a regular interval,
//! and again soon after an account is signed in or nothing could be read. What the local list is
//! ahead on is sent to the services the user allowed. It is quiet: only what the user has to act
//! on makes a message. Every rule of a sync and of an upload stays the same.

use std::collections::HashMap;
use std::time::Duration;

use gpui::{AsyncApp, Context, Task, WeakEntity};
use teto_core::domain::upload::{ByHand, Service};

use super::uploads::later;
use super::{Watchlist, WatchlistState, failed, opened};
use crate::sync::SyncReport;
use crate::{Outcome, Toast, Toasts};

/// How long after the app opened, or an account was signed in, the lists are read.
const SOON: Duration = Duration::from_secs(20);
/// How long after one automatic sync the next one comes.
const EVERY: Duration = Duration::from_secs(30 * 60);
/// How long after a sync that could read nothing the next one comes, twice as long each time.
const MISSED: Duration = Duration::from_secs(2 * 60);
/// How long a sync whose turn has come waits for the list to be free.
const BUSY: Duration = Duration::from_secs(30);
/// The longest sleep before looking at the clock again, since the computer may sleep too.
const NAP: Duration = Duration::from_secs(5 * 60);
/// How long the list of a site without an API is not read again on its own.
pub(super) const RARELY: Duration = Duration::from_secs(12 * 60 * 60);
/// How many anime may be added to a service without asking. More is a first copy of the list,
/// which nothing takes back at once: the user agrees to it once, and each time for a site without
/// an API, which has its own page for it.
const MANY: usize = 20;

/// The automatic syncs as the watchlist entity follows them.
#[derive(Default)]
pub(super) struct Automatic {
    /// When the next one comes, in milliseconds since 1970.
    next_at: i64,
    /// How many in a row could read nothing.
    misses: u32,
    /// The accounts signed in, by a mark of each, as they were last seen.
    marks: Vec<Option<u64>>,
    /// The loop that waits for the next one, while the mode is automatic.
    task: Option<Task<()>>,
}

impl Watchlist {
    /// Whether the lists are kept in sync without being asked.
    pub fn is_automatic(&self, cx: &gpui::App) -> bool {
        self.teto.read(cx).is_automatic()
    }

    /// Chooses whether the lists are kept in sync without being asked. By hand, a service the
    /// user never decided about is sent nothing.
    pub fn set_automatic(&mut self, automatic: bool, cx: &mut Context<Self>) {
        let saved = self
            .teto
            .update(cx, |teto, _| teto.set_automatic(automatic));
        if let Err(error) = saved {
            failed(error, cx);
        }
        for service in Service::ALL {
            let on = self.teto.read(cx).uploads_to(service);
            if let Some(gate) = self.uploads.gates.get(&service)
                && gate.is_on() != on
            {
                gate.set_on(on);
                if !on {
                    self.forget_uploads(service, cx);
                }
            }
        }
        self.sync_soon(cx);
        cx.notify();
    }

    /// Has the next automatic sync come soon, for something changed that it could take up.
    pub(super) fn sync_soon(&mut self, cx: &mut Context<Self>) {
        self.automatic.misses = 0;
        self.automatic.next_at = later((self.clock)(cx), SOON);
        self.wait_for_sync(cx);
    }

    /// Starts the loop that waits for the next automatic sync over, or ends it by hand.
    fn wait_for_sync(&mut self, cx: &mut Context<Self>) {
        self.automatic.task = self.is_automatic(cx).then(|| {
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                while let Ok(rest) = this.update(cx, |this, cx| this.sync_in_turn(cx)) {
                    cx.background_executor().timer(rest).await;
                }
            })
        });
    }

    /// Syncs if the turn has come, and answers how long to wait before looking again.
    fn sync_in_turn(&mut self, cx: &mut Context<Self>) -> Duration {
        let now = (self.clock)(cx);
        let rest = self.automatic.next_at - now;
        if rest > 0 {
            return Duration::from_millis(rest.unsigned_abs()).min(NAP);
        }
        // A list that is not open, was lost or is about to be replaced is not one to compare
        // the services with, and without the offline database the anime of two services could
        // be taken for two different ones.
        let known = self.teto.read(cx).odb_ready();
        let ready = self.state == WatchlistState::Ready && !self.lost && known;
        if !ready || self.syncing.is_some() || self.review.upgrade().is_some() {
            return BUSY;
        }
        self.automatic.next_at = later(now, EVERY);
        self.start_sync(true, cx);
        EVERY.min(NAP)
    }

    /// Looks at which accounts are signed in: a new one has its list read soon.
    pub(super) fn follow_accounts(&mut self, cx: &mut Context<Self>) {
        let teto = self.teto.read(cx);
        let marks: Vec<Option<u64>> = Service::ALL
            .into_iter()
            .map(|service| teto.token_mark(service))
            .collect();
        if marks == self.automatic.marks {
            return;
        }
        let before = std::mem::replace(&mut self.automatic.marks, marks);
        let mut now = self.automatic.marks.iter().filter(|mark| mark.is_some());
        let new = now.any(|mark| !before.contains(mark));
        // A refusal was of the account that was signed in then.
        let marks = Service::ALL.into_iter().zip(&self.automatic.marks);
        let marks: HashMap<Service, u64> = marks
            .filter_map(|(service, mark)| Some((service, (*mark)?)))
            .collect();
        self.uploads
            .refused
            .retain(|service, mark| marks.get(service) == Some(mark));
        // A token renewed by the sync that runs is no news.
        if new && self.syncing.is_none() {
            self.sync_soon(cx);
        }
    }

    /// Plans the next automatic sync after one ended, sooner when nothing could be read: that is
    /// how the network coming back is noticed.
    pub(super) fn synced_at(&mut self, report: &SyncReport, cx: &mut Context<Self>) {
        let unread = |service: &crate::ServiceReport| {
            service.skipped.is_some() || service.error.is_some() || service.problem.is_some()
        };
        let missed = !report.services.is_empty() && report.services.iter().all(unread);
        let failed = report
            .services
            .iter()
            .any(|service| service.error.is_some());
        let rest = match missed && failed {
            true => {
                let doubled = MISSED * 2u32.saturating_pow(self.automatic.misses.min(8));
                self.automatic.misses += 1;
                doubled.min(EVERY)
            }
            false => {
                self.automatic.misses = 0;
                EVERY
            }
        };
        self.automatic.next_at = later((self.clock)(cx), rest);
        self.wait_for_sync(cx);
    }

    /// Takes out of `report` what an automatic sync sends without asking. An anime that could not
    /// be sent before is left to the user, and so are one that was removed from the service and a
    /// first copy of the list.
    pub(super) fn found_ahead(
        &self,
        report: &mut SyncReport,
        cx: &gpui::App,
    ) -> Vec<(Service, i64)> {
        let tried = |service: Service, entry: i64| {
            let rows = &self.uploads.rows;
            rows.iter()
                .any(|row| row.service == service && row.entry_id == entry)
        };
        let mut found = Vec::new();
        for part in &mut report.services {
            let Some(service) = part.service else {
                continue;
            };
            part.ahead.retain(|unsent| !tried(service, unsent.entry_id));
            let (gone, ahead): (Vec<_>, Vec<_>) = std::mem::take(&mut part.ahead)
                .into_iter()
                .partition(|unsent| unsent.gone);
            part.ahead = gone;
            let many = match service.is_unofficial() {
                true => ahead.len() > MANY,
                false => {
                    let added = ahead.iter().filter(|unsent| unsent.added).count();
                    added > MANY && !self.teto.read(cx).copies_to(service)
                }
            };
            if many {
                part.ahead.extend(ahead);
                continue;
            }
            found.extend(ahead.into_iter().map(|unsent| (service, unsent.entry_id)));
        }
        found
    }

    /// Queues what an automatic sync found. The user only hears of what could not be sent.
    pub(super) fn send_found(&mut self, found: Vec<(Service, i64)>, cx: &mut Context<Self>) {
        if found.is_empty() {
            return;
        }
        self.run(
            cx,
            move |database| {
                let list = opened(database)?;
                for (service, entry) in &found {
                    list.queue_upload(*service, *entry, ByHand::default())?;
                }
                Ok(found)
            },
            |this, result, cx| {
                match result {
                    Ok(found) => {
                        let batch = this.uploads.batch.get_or_insert_default();
                        batch.quiet |= batch.left.is_empty();
                        batch.left.extend(found);
                    }
                    Err(error) => log::warn!("watchlist: cannot queue what is ahead ({error})"),
                }
                this.stir(cx);
            },
        );
    }

    /// Says that the list was not where it was left, since the user is who knows why.
    pub(super) fn warn_lost(&self, cx: &mut Context<Self>) {
        log::warn!("watchlist: the list is gone, an empty one was made");
        Toasts::post(
            Toast::new(Outcome::Warning, "toast-watchlist-lost").lasting(),
            cx,
        );
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;
    use teto_core::domain::upload::Problem;
    use teto_core::domain::watchlist::Status;

    use super::super::bench::{Bench, MAL, SITE, anime};
    use super::*;
    use crate::sync::{Skipped, Unread};

    const ANILIST: Service = Service::AniList;

    #[gpui::test]
    fn the_lists_are_read_at_launch_then_at_an_interval_and_what_is_ahead_is_sent_once(
        cx: &mut TestAppContext,
    ) {
        let bench = Bench::automatic("auto", cx);
        bench.put(MAL, 1, anime(1, 2));
        bench.keep(vec![anime(1, 5), anime(2, 3)], cx);
        assert!(bench.read().is_empty());
        bench.pass(1, cx);
        assert_eq!(bench.read(), [ANILIST, MAL]);
        // Both services are on without a word from the user, and both get what they lacked.
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 5)));
        assert_eq!(bench.there(MAL, 2), Some((Status::Watching, 3)));
        assert_eq!(bench.there(ANILIST, 101), Some((Status::Watching, 5)));
        // Four anime, read and written once each, and nobody is told: all is well.
        assert_eq!(bench.asked(), 8);
        assert_eq!(bench.heard(), []);
        bench.pass(28, cx);
        assert!(bench.read().is_empty());
        bench.pass(3, cx);
        assert_eq!(bench.read(), [ANILIST, MAL]);
        assert_eq!(bench.asked(), 8);
        // The switch of the site without an API waits for the user.
        assert!(!bench.state(SITE, cx).on);
        assert_eq!(bench.there(SITE, 1), None);
    }

    #[gpui::test]
    fn by_hand_nothing_is_read_or_sent_until_it_is_asked_for(cx: &mut TestAppContext) {
        let bench = Bench::new("auto-by-hand", cx);
        bench.keep(vec![anime(1, 5)], cx);
        bench.save(anime(2, 5), cx);
        bench.pass(120, cx);
        assert!(bench.read().is_empty());
        assert_eq!(bench.asked(), 0);
        bench.allow(MAL, true, cx);
        bench.sync(cx);
        assert_eq!(bench.asked(), 0);
        assert_eq!(bench.ahead(MAL, cx), 2);
        // Back to automatic: the lists are read again soon, and it goes.
        bench
            .list
            .update(cx, |list, cx| list.set_automatic(true, cx));
        bench.pass(1, cx);
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 5)));
        // And by hand again: what was never decided about is off.
        bench
            .list
            .update(cx, |list, cx| list.set_automatic(false, cx));
        cx.run_until_parked();
        assert!(bench.state(MAL, cx).on && !bench.state(ANILIST, cx).on);
        bench.read();
        bench.pass(120, cx);
        assert!(bench.read().is_empty());
    }

    #[gpui::test]
    fn a_switch_turned_off_stays_off_after_a_restart(cx: &mut TestAppContext) {
        let mut bench = Bench::automatic("auto-off", cx);
        bench.allow(MAL, false, cx);
        bench.restart(cx);
        bench.save(anime(1, 5), cx);
        bench.pass(40, cx);
        assert_eq!(bench.there(MAL, 1), None);
        assert_eq!(bench.there(ANILIST, 101), Some((Status::Watching, 5)));
        assert!(!bench.state(MAL, cx).on);
        // Its list is still read: only what is sent has a switch.
        assert!(bench.read().contains(&MAL));
    }

    #[gpui::test]
    fn without_an_account_nothing_is_asked_until_one_is_signed_in(cx: &mut TestAppContext) {
        let bench = Bench::automatic("auto-no-account", cx);
        for service in Service::ALL {
            bench.sign_out(service, cx);
        }
        bench.save(anime(1, 5), cx);
        bench.pass(120, cx);
        assert!(bench.read().is_empty());
        assert_eq!(bench.asked(), 0);
        assert_eq!(bench.state(MAL, cx).waiting, 0);
        bench.sign_in(MAL, cx);
        bench.pass(1, cx);
        assert_eq!(bench.read(), [MAL]);
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 5)));
    }

    #[gpui::test]
    fn a_network_that_is_away_is_looked_for_again_and_its_return_catches_up(
        cx: &mut TestAppContext,
    ) {
        let bench = Bench::automatic("auto-away", cx);
        bench.away(true);
        bench.keep(vec![anime(1, 5)], cx);
        bench.pass(60, cx);
        // After 2, 4, 8, 16 then 30 minutes, not every time it could be tried.
        let tried = bench.read().len() / 2;
        assert!((4..=6).contains(&tried), "{tried}");
        assert_eq!(bench.heard(), []);
        bench.away(false);
        bench.pass(31, cx);
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 5)));
    }

    #[gpui::test]
    fn an_account_that_is_refused_is_said_once_and_not_asked_again(cx: &mut TestAppContext) {
        let bench = Bench::automatic("auto-refused", cx);
        bench.sign_out(ANILIST, cx);
        bench.read();
        bench.refuse_reading(Unread::Problem(Problem::SignIn));
        bench.pass(1, cx);
        assert_eq!(bench.read(), [MAL]);
        assert!(bench.state(MAL, cx).signed_out);
        bench.pass(120, cx);
        assert!(bench.read().is_empty());
        bench.sign_out(MAL, cx);
        bench.sign_in(MAL, cx);
        bench.pass(1, cx);
        assert_eq!(bench.read(), [MAL]);
        assert!(!bench.state(MAL, cx).signed_out);
    }

    #[gpui::test]
    fn no_sync_starts_by_itself_during_an_import_or_another_sync(cx: &mut TestAppContext) {
        let bench = Bench::automatic("auto-guards", cx);
        let reviewing = std::sync::Arc::new(());
        let held = std::sync::Arc::downgrade(&reviewing);
        bench.list.update(cx, |list, _| list.review = held);
        bench.pass(90, cx);
        assert!(bench.read().is_empty());
        drop(reviewing);
        bench.pass(1, cx);
        assert_eq!(bench.read(), [ANILIST, MAL]);
        // Asked for by hand twice while one runs: there is one.
        bench.list.update(cx, |list, cx| {
            list.start_sync(true, cx);
            list.sync(cx);
            list.sync(cx);
        });
        cx.run_until_parked();
        assert_eq!(bench.read(), [ANILIST, MAL]);
    }

    #[gpui::test]
    fn a_list_that_was_lost_is_not_synced_before_the_user_asks(cx: &mut TestAppContext) {
        let mut bench = Bench::automatic("auto-lost", cx);
        bench.put(MAL, 1, anime(1, 5));
        bench.pass(1, cx);
        bench.read();
        let entries = |bench: &Bench, cx: &mut TestAppContext| {
            bench.list.read_with(cx, |list, _| list.entries().len())
        };
        assert_eq!(entries(&bench, cx), 1);
        bench.lose_list(cx);
        bench.pass(120, cx);
        assert!(bench.read().is_empty());
        assert_eq!(entries(&bench, cx), 0);
        // The button is the answer: the services fill the list again, and it goes on from there.
        bench.sync(cx);
        assert_eq!(entries(&bench, cx), 1);
        bench.read();
        bench.pass(31, cx);
        assert_eq!(bench.read(), [ANILIST, MAL]);
    }

    #[gpui::test]
    fn what_could_not_be_sent_waits_for_the_user_and_not_for_the_next_sync(
        cx: &mut TestAppContext,
    ) {
        let bench = Bench::automatic("auto-stopped", cx);
        bench.sign_out(ANILIST, cx);
        bench.keep(vec![anime(1, 5), anime(2, 5)], cx);
        bench.fail(Problem::Refused(400));
        bench.pass(1, cx);
        assert_eq!(bench.state(MAL, cx).stopped, 1);
        // One message for the lot, and nothing is asked again by the next ones.
        let heard = bench.heard();
        assert_eq!((heard.len(), heard[0].stopped), (1, 1));
        let asked = bench.asked();
        bench.pass(100, cx);
        assert_eq!(bench.asked(), asked);
        assert_eq!(bench.heard().len(), 1);
    }

    #[gpui::test]
    fn an_anime_removed_on_a_service_is_not_put_back_without_the_user(cx: &mut TestAppContext) {
        let bench = Bench::automatic("auto-gone", cx);
        bench.sign_out(ANILIST, cx);
        bench.keep(vec![anime(1, 5), anime(2, 5)], cx);
        bench.pass(1, cx);
        assert!(bench.there(MAL, 1).is_some() && bench.there(MAL, 2).is_some());
        bench.world.lock().expect("world").lists.remove(&(MAL, 1));
        bench.pass(100, cx);
        assert_eq!(bench.there(MAL, 1), None);
        // It is offered in the report, and goes once agreed to.
        assert_eq!(bench.ahead(MAL, cx), 1);
        bench.list.update(cx, |list, cx| list.send_ahead(None, cx));
        cx.run_until_parked();
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 5)));
    }

    #[gpui::test]
    fn an_account_without_scores_is_filled_and_an_anime_removed_there_stays_out(
        cx: &mut TestAppContext,
    ) {
        const ANNICT: Service = Service::Annict;
        let bench = Bench::automatic("auto-unscored", cx);
        bench.keep(vec![anime(1, 5), anime(2, 5)], cx);
        bench.put(ANNICT, 1, anime(1, 5));
        bench.sign_in(ANNICT, cx);
        bench.pass(1, cx);
        assert_eq!(bench.there(ANNICT, 2), Some((Status::Watching, 5)));
        // One that was there already, and one that was sent.
        for id in [1, 2] {
            bench
                .world
                .lock()
                .expect("world")
                .lists
                .remove(&(ANNICT, id));
        }
        bench.pass(60, cx);
        assert_eq!(
            [1, 2].map(|id| bench.there(ANNICT, id)),
            [None, None],
            "put back"
        );
        assert_eq!(bench.ahead(ANNICT, cx), 2);
    }

    #[gpui::test]
    fn a_first_copy_of_the_list_is_agreed_to_once_and_the_rest_follows(cx: &mut TestAppContext) {
        let mut bench = Bench::automatic("auto-copy", cx);
        // One list is full already, the other has nothing yet.
        for id in 1..=21 {
            bench.put(MAL, id, anime(id, 4));
        }
        bench.keep((1..=21).map(|id| anime(id, 5)).collect(), cx);
        bench.pass(1, cx);
        assert_eq!(bench.there(MAL, 1), Some((Status::Watching, 5)));
        assert_eq!(bench.there(ANILIST, 101), None);
        assert_eq!(bench.ahead(ANILIST, cx), 21);
        // It is not forgotten, nor done by itself later.
        bench.pass(31, cx);
        assert_eq!(bench.there(ANILIST, 101), None);
        bench.list.update(cx, |list, cx| list.send_ahead(None, cx));
        bench.pass(1, cx);
        assert_eq!(bench.there(ANILIST, 121), Some((Status::Watching, 5)));
        // Agreed to: as many more go without a word, after a restart too.
        bench.restart(cx);
        bench.keep((31..=55).map(|id| anime(id, 1)).collect(), cx);
        bench.pass(31, cx);
        assert_eq!(bench.there(ANILIST, 155), Some((Status::Watching, 1)));
    }

    #[gpui::test]
    fn a_site_without_an_api_is_read_rarely_and_never_given_a_whole_list(cx: &mut TestAppContext) {
        let mut bench = Bench::automatic("auto-site", cx);
        bench.allow(SITE, true, cx);
        bench.keep((1..=21).map(|id| anime(id, 5)).collect(), cx);
        bench.pass(60, cx);
        let count = |read: Vec<Service>| read.into_iter().filter(|of| *of == SITE).count();
        assert_eq!(count(bench.read()), 1);
        // Too many for a few clicks: the user decides, and the site has its own page for it.
        assert_eq!(bench.state(SITE, cx).waiting, 0);
        assert_eq!(bench.there(SITE, 1), None);
        bench.restart(cx);
        bench.pass(10 * 60, cx);
        assert_eq!(count(bench.read()), 0);
        bench.pass(2 * 60, cx);
        assert_eq!(count(bench.read()), 1);
        assert_eq!(bench.ahead(SITE, cx), 21);
        // Asked for by hand, it is read sooner.
        bench.pass(16, cx);
        assert_eq!(bench.sync(cx).last(), Some(&None));
        assert_eq!(bench.sync(cx).last(), Some(&Some(Skipped::Recent)));
        // An episode watched is sent without asking, as to the others.
        bench.save(anime(30, 1), cx);
        bench.pass(6, cx);
        assert_eq!(bench.there(SITE, 30), Some((Status::Watching, 1)));
    }
}
