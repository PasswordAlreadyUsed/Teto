//! What an upload can change on a service that does not date its entries, like Nautiljon.
//!
//! Nothing there says which side of a change is the more recent. A different value is therefore
//! always left; only one more episode, the end of the anime, an absent date and one more viewing
//! get through. This service takes neither a score, nor a comment, nor planned anime: its list only
//! holds those that have started.
//!
//! It counts finished viewings and has no status for one in progress: an anime rewatched there
//! stays completed, and gains a viewing once it has been rewatched in full.

use jiff::civil::Date;

use crate::domain::sync::Field;
use crate::domain::watchlist::{Entry, Status};

use super::{Change, Found, Plan, Problem, There, ends, fits, forward, last_episode};

/// True if the site's list has a place for this entry. Adding it there counts the first episode:
/// nothing goes there before it has been watched.
pub(super) fn takes(entry: &Entry) -> bool {
    match entry.status {
        Status::Completed | Status::Rewatching => true,
        Status::Watching | Status::OnHold | Status::Dropped => entry.progress > 0,
        Status::Planned => false,
    }
}

pub(super) fn plan(local: &Entry, found: &Found) -> Result<Plan, Problem> {
    if !takes(local) {
        return Ok(Plan::default());
    }
    // An anime that is watched again has been watched in full: that is all this site can say about
    // it.
    let seen_before = Entry {
        status: Status::Completed,
        progress: local.total.unwrap_or(local.progress),
        ..local.clone()
    };
    let local = match local.status {
        Status::Rewatching => &seen_before,
        _ => local,
    };
    let its = found.there.as_ref();
    let mut change = Change::default();
    let mut kept = Vec::new();
    let before = its.map_or(Status::Watching, |there| there.entry.status);

    let status = match before {
        Status::Completed => {
            if local.status != Status::Completed {
                kept.push(Field::Status);
            }
            Status::Completed
        }
        before => {
            let done = local.status == Status::Completed || ends(local, found);
            let seen = its.map_or(0, |there| there.entry.progress);
            let reached = match done {
                true => last_episode(local, found)?,
                false => local.progress,
            };
            if reached > seen {
                // A sequel can be numbered there following the previous season.
                same_length(local, found)?;
                fits(local, found)?;
                change.progress = forward(seen, reached);
            }
            match (done, found.airing) {
                (true, false) => Status::Completed,
                // The site only accepts "Terminé" once the broadcast has ended: a sync will offer
                // it later.
                (true, true) => {
                    kept.push(Field::Status);
                    before
                }
                (false, _) if just_added(its) => local.status,
                (false, _) => {
                    if before != local.status {
                        kept.push(Field::Status);
                    }
                    before
                }
            }
        }
    };
    change.status = match its {
        None => Some(status),
        Some(_) => Some(status).filter(|status| *status != before),
    };

    if status == Status::Completed && local.status == Status::Completed {
        // Adding counts the first viewing, and nothing else says how many there are.
        let there = its.filter(|there| there.counted);
        let known = there
            .map(|there| there.entry.rewatches)
            .or_else(|| its.is_none().then_some(0));
        change.rewatches = known
            .filter(|known| *known < local.rewatches)
            .map(|_| local.rewatches);
        if known.is_some_and(|known| known > local.rewatches) {
            kept.push(Field::Rewatches);
        }
    }

    (change.started_on, change.finished_on) = missing_dates(local, its, status);
    let differs =
        |mine: Option<Date>, its: Option<Date>| mine.zip(its).is_some_and(|(a, b)| a != b);
    if its.is_some_and(|there| {
        differs(local.started_on, there.entry.started_on)
            || differs(local.finished_on, there.entry.finished_on)
    }) {
        kept.push(Field::Dates);
    }
    Ok(Plan { change, kept })
}

/// True if the entry is not there, or as adding creates it: in progress, at the first episode,
/// without a date. An upload cut off just after adding finds it that way, and its status still has
/// to be given.
fn just_added(its: Option<&There>) -> bool {
    its.is_none_or(|there| {
        there.entry.status == Status::Watching
            && there.entry.progress <= 1
            && !there.started
            && !there.finished
    })
}

/// The dates missing there: the start, and the end of a finished anime. A date already there, even
/// a partial one, may have been put in by the user.
fn missing_dates(
    local: &Entry,
    its: Option<&There>,
    status: Status,
) -> (Option<Date>, Option<Date>) {
    let started = local
        .started_on
        .filter(|_| its.is_none_or(|there| !there.started));
    let finished = local
        .finished_on
        .filter(|_| status == Status::Completed && its.is_none_or(|there| !there.finished));
    let vague = its.is_some_and(|there| {
        (there.started && there.entry.started_on.is_none())
            || (there.finished && there.entry.finished_on.is_none())
    });
    let start = started.or_else(|| its.and_then(|there| there.entry.started_on));
    let end = finished.or_else(|| its.and_then(|there| there.entry.finished_on));
    match vague || start.zip(end).is_some_and(|(start, end)| end < start) {
        true => (None, None),
        false => (started, finished),
    }
}

fn same_length(local: &Entry, found: &Found) -> Result<(), Problem> {
    match (local.total, found.total) {
        (Some(here), Some(there)) if here != there => Err(Problem::Length { here, there }),
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::upload::{ByHand, Known, Service};
    use Status::{Completed, Dropped, OnHold, Planned, Rewatching, Watching};

    fn day(text: &str) -> Option<Date> {
        text.parse().ok()
    }

    fn entry(status: Status, progress: u32, start: &str, end: &str) -> Entry {
        Entry {
            title: "Some Show".to_owned(),
            status,
            progress,
            total: Some(12),
            started_on: day(start),
            finished_on: day(end),
            // As new as can be: it must not matter.
            updated_at: i64::MAX,
            ..Entry::default()
        }
    }

    fn found(its: Entry) -> Found {
        Found {
            total: Some(12),
            there: Some(There::of(its)),
            ..Found::default()
        }
    }

    const ABSENT: Found = Found {
        ids: crate::domain::watchlist::AnimeIds {
            mal: None,
            anilist: None,
            anidb: None,
            nautiljon: None,
        },
        total: Some(12),
        airing: false,
        there: None,
    };

    fn planned(local: &Entry, found: &Found) -> Plan {
        let (hand, known) = (ByHand { status: true }, Known::default());
        crate::domain::upload::plan(Service::Nautiljon, local, found, hand, known).expect("plan")
    }

    #[test]
    fn the_first_episode_starts_and_the_last_one_ends_with_their_dates() {
        let first = planned(&entry(Watching, 1, "2026-01-01", ""), &ABSENT).change;
        assert_eq!(first.status, Some(Watching));
        assert_eq!(
            (first.progress, first.started_on),
            (Some(1), day("2026-01-01"))
        );

        let done = entry(Completed, 12, "2026-01-01", "2026-02-01");
        let last = planned(&done, &found(entry(Watching, 11, "2026-01-01", ""))).change;
        assert_eq!((last.status, last.progress), (Some(Completed), Some(12)));
        assert_eq!(
            (last.started_on, last.finished_on),
            (None, day("2026-02-01"))
        );
        // A film: added at its only episode, there is still to end it.
        let film = Entry {
            total: Some(1),
            progress: 1,
            ..done
        };
        let there = Found {
            total: Some(1),
            ..found(entry(Watching, 1, "", ""))
        };
        let change = planned(&film, &there).change;
        assert_eq!((change.status, change.progress), (Some(Completed), None));
    }

    #[test]
    fn a_show_on_air_is_not_ended_before_the_site_allows_it() {
        let done = entry(Completed, 12, "2026-01-01", "2026-02-01");
        let airing = Found {
            airing: true,
            ..found(entry(Watching, 11, "2026-01-01", ""))
        };
        let plan = planned(&done, &airing);
        assert_eq!((plan.change.status, plan.change.progress), (None, Some(12)));
        // Its end is not given to an entry that is still going on.
        assert_eq!(plan.change.finished_on, None);
        assert_eq!(plan.kept, [Field::Status]);
        let later = planned(&done, &found(entry(Watching, 12, "2026-01-01", "")));
        assert_eq!(later.change.status, Some(Completed));
        assert_eq!(later.change.finished_on, day("2026-02-01"));
    }

    #[test]
    fn nothing_that_is_there_is_replaced_moved_back_or_undone() {
        // Changed here by hand and just now: nothing there says when it was changed there.
        let kept = planned(
            &entry(Dropped, 4, "2026-01-01", ""),
            &found(entry(OnHold, 4, "2025-01-01", "")),
        );
        assert!(kept.change.is_empty());
        assert_eq!(kept.kept, [Field::Status, Field::Dates]);
        // An episode ahead still goes, with the status left as it is.
        let ahead = planned(
            &entry(Watching, 6, "", ""),
            &found(entry(OnHold, 4, "", "")),
        );
        assert_eq!(
            (ahead.change.status, ahead.change.progress),
            (None, Some(6))
        );
        for local in [
            entry(Watching, 3, "2025-01-01", ""),
            entry(Dropped, 12, "2025-01-01", ""),
            entry(Completed, 12, "2026-01-01", "2026-02-01"),
        ] {
            let its = entry(Completed, 12, "2025-01-01", "2025-02-01");
            assert!(planned(&local, &found(its)).change.is_empty(), "{local:?}");
        }
        // A partial date is one the user wrote.
        let mut partial = found(entry(Watching, 4, "", ""));
        if let Some(there) = &mut partial.there {
            there.started = true;
        }
        let change = planned(&entry(Watching, 4, "2026-01-01", ""), &partial).change;
        assert!(change.is_empty());
    }

    #[test]
    fn plans_and_scores_are_not_for_this_service() {
        let watched = found(entry(Completed, 12, "2025-01-01", "2025-02-01"));
        for local in [entry(Planned, 0, "", ""), entry(Watching, 0, "", "")] {
            assert_eq!(planned(&local, &ABSENT), Plan::default());
            assert_eq!(planned(&local, &watched), Plan::default());
        }
        let scored = Entry {
            score: Some(90),
            notes: "private".into(),
            ..entry(Completed, 12, "2025-01-01", "2025-02-01")
        };
        assert!(planned(&scored, &watched).change.is_empty());
    }

    #[test]
    fn a_rewatch_counts_once_it_is_over_and_the_anime_stays_ended_meanwhile() {
        let again = |status, progress, rewatches| Entry {
            rewatches,
            ..entry(status, progress, "2025-01-01", "2025-02-01")
        };
        let once = found(again(Completed, 12, 0));
        assert_eq!(planned(&again(Rewatching, 3, 0), &once), Plan::default());
        let over = planned(&again(Completed, 12, 1), &once);
        let expected = Change {
            rewatches: Some(1),
            ..Change::default()
        };
        assert_eq!((over.change, over.kept), (expected, vec![]));
        assert_eq!(over.change.over(&again(Completed, 12, 0)).rewatches, 1);
        // The one before is told while the next goes on.
        let next = planned(&again(Rewatching, 3, 1), &once);
        assert_eq!(next.change, expected);

        // More there is left there, and a list that does not count says nothing.
        let more = planned(&again(Completed, 12, 1), &found(again(Completed, 12, 4)));
        assert_eq!(
            (more.change, more.kept),
            (Change::default(), vec![Field::Rewatches])
        );
        let mut silent = once;
        silent.there.as_mut().expect("there").counted = false;
        assert_eq!(planned(&again(Completed, 12, 1), &silent), Plan::default());

        // One that the site does not have yet is added as it was seen.
        let added = planned(&again(Rewatching, 3, 2), &ABSENT).change;
        assert_eq!((added.status, added.progress), (Some(Completed), Some(12)));
        assert_eq!(added.rewatches, Some(2));
    }

    #[test]
    fn two_lengths_stop_an_episode_since_a_sequel_may_go_on_from_the_season_before() {
        let refused = |local: &Entry, its: Found| super::plan(local, &its).expect_err("refused");
        let long = Found {
            total: Some(24),
            ..found(entry(Watching, 15, "", ""))
        };
        assert!(super::plan(&entry(Watching, 6, "", ""), &long).is_ok_and(|p| p.change.is_empty()));
        let behind = Found {
            total: Some(24),
            ..found(entry(Watching, 2, "", ""))
        };
        let length = Problem::Length {
            here: 12,
            there: 24,
        };
        assert_eq!(refused(&entry(Watching, 6, "", ""), behind.clone()), length);
        assert_eq!(refused(&entry(Completed, 12, "", ""), behind), length);
    }

    #[test]
    fn an_entry_left_as_the_site_adds_it_still_takes_its_status_and_start() {
        let held = entry(OnHold, 5, "2026-01-01", "");
        let change = planned(&held, &found(entry(Watching, 1, "", ""))).change;
        assert_eq!((change.status, change.progress), (Some(OnHold), Some(5)));
        assert_eq!(change.started_on, day("2026-01-01"));
    }

    #[test]
    fn a_second_plan_has_nothing_to_do() {
        let dates = ["", "2025-01-01", "2026-01-01"];
        for mine in Status::ALL {
            for its in [Watching, Completed, OnHold, Dropped] {
                for (seen, there_seen) in [(1, 1), (5, 1), (5, 5), (5, 8), (12, 11), (12, 12)] {
                    for (start, there_start) in dates.iter().flat_map(|a| dates.map(|b| (a, b))) {
                        for airing in [false, true] {
                            let local = entry(mine, seen, start, "2026-03-01");
                            let remote = entry(its, there_seen, there_start, "");
                            let of = |its: &Entry| {
                                planned(
                                    &local,
                                    &Found {
                                        airing,
                                        ..found(its.clone())
                                    },
                                )
                                .change
                            };
                            let after = of(&remote).over(&remote);
                            let what = format!("{local:?}\n{remote:?}\n{after:?}");
                            assert!(after.progress >= remote.progress, "{what}");
                            assert!(its != Completed || after.status == Completed, "{what}");
                            assert!(!airing || its == Completed || after.status != Completed);
                            assert!(
                                remote
                                    .started_on
                                    .is_none_or(|d| after.started_on == Some(d))
                            );
                            assert!(of(&after).is_empty(), "{what}");
                        }
                    }
                }
            }
        }
    }
}
