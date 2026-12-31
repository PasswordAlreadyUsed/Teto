//! Merging the local list with that of a service.
//!
//! The merge reads only two versions of an entry: the local one and the service's. It follows these
//! rules, in order:
//!
//! 1. nothing is deleted, and progress never decreases: the greater of the two is kept;
//! 2. a finished entry stays finished. A service that says it is "watching" or "rewatching" does
//!    not move it back;
//! 3. a missing value is completed by the other's;
//! 4. when the two have a different status, the most recent one wins, but only if both dates are
//!    known and this does not move the entry back. Otherwise the local status is kept. Of two
//!    scores too, the most recent wins ([`Latest`]), and in doubt the local one stays;
//! 5. of two start dates, the oldest is kept, except that of an anime still to be watched, which is
//!    only that of its addition. The end date is that of whoever watched the most episodes, and the
//!    oldest on a tie ([`merged_dates`]);
//! 6. the comment entered locally is never replaced, only completed.

use std::cmp::Ordering;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::domain::score::Latest;
use crate::domain::watchlist::{Entry, Status};

/// A field that the merge changed, for the summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Field {
    Status,
    Progress,
    Score,
    Dates,
    Rewatches,
    Notes,
    /// Identifiers or number of completed episodes: nothing the user entered.
    Details,
}

/// The result of a merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Merge {
    pub entry: Entry,
    /// What changes in the local list; empty if it already had everything.
    pub changed: Vec<Field>,
    /// What the service says differently and that was not taken over.
    pub kept: Vec<Field>,
}

/// Merges a service's version into the local entry. `score` says which of the two scores is the
/// most recent.
pub fn merge(local: &Entry, remote: &Entry, score: Latest) -> Merge {
    let mut next = local.clone();
    let mut kept = Vec::new();
    let dated = local.updated_at > 0 && remote.updated_at > 0;
    let newer = dated && remote.updated_at > local.updated_at;

    next.ids.completed_by(&remote.ids);
    next.total = local.total.or(remote.total);
    // The episode of a rewatch is only compared with that of another: the service's finished entry
    // would take it straight to the last one.
    let rewatch = local.status == Status::Rewatching && remote.status != Status::Rewatching;
    next.progress = match rewatch {
        true => local.progress,
        false => local.progress.max(remote.progress),
    };
    if let Some(total) = next.total {
        // A service that counts more episodes than the work has is looking at the wrong work.
        next.progress = next.progress.min(total).max(local.progress);
    }

    next.status = merged_status(local, remote, newer);
    if next.status != remote.status {
        kept.push(Field::Status);
    }
    if next.status == Status::Completed && local.status != Status::Completed {
        next.progress = next.progress.max(next.total.unwrap_or(0));
    }

    match (score, remote.score) {
        (_, None) | (Latest::Same, _) => {}
        (Latest::Theirs, theirs) => {
            next.score = theirs;
            next.scored_at = remote.updated_at;
        }
        // Ours is to be sent, or nothing decides: it stays.
        (Latest::Ours | Latest::Unsure, _) => kept.push(Field::Score),
    }

    // Two halves that do not go together leave the local dates alone.
    if let Some(dates) = merged_dates(local, remote) {
        (next.started_on, next.finished_on) = dates;
    }
    let differs = |mine: Option<_>, theirs: Option<_>| theirs.is_some() && mine != theirs;
    if differs(next.started_on, remote.started_on) || differs(next.finished_on, remote.finished_on)
    {
        kept.push(Field::Dates);
    }

    next.rewatches = local.rewatches.max(remote.rewatches);
    if local.notes.trim().is_empty() {
        next.notes.clone_from(&remote.notes);
    } else if !remote.notes.trim().is_empty() && local.notes.trim() != remote.notes.trim() {
        kept.push(Field::Notes);
    }

    let changed = changes(local, &next);
    // Without taking anything over, the entry keeps its date: it has not been modified.
    if !changed.is_empty() {
        next.updated_at = local.updated_at.max(remote.updated_at);
    }
    Merge {
        entry: next,
        changed,
        kept,
    }
}

/// The start and end dates that both sides must have: the oldest start, or that of the only one of
/// the two that started, and the end of whoever watched the most episodes, or the oldest on a tie.
/// A missing date is the other's. `None` if the end would then come before the start: each keeps
/// its own.
pub fn merged_dates(mine: &Entry, theirs: &Entry) -> Option<(Option<Date>, Option<Date>)> {
    let oldest = |a: Option<Date>, b: Option<Date>| match (a, b) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };
    let total = mine.total.or(theirs.total);
    // An anime watched in full is so, whatever the episode where a rewatch stands.
    let seen = |entry: &Entry| match entry.status.is_seen() {
        true => total.unwrap_or(u32::MAX),
        false => entry.progress,
    };
    let start = match (mine.is_only_planned(), theirs.is_only_planned()) {
        (true, false) => theirs.started_on,
        (false, true) => mine.started_on,
        _ => oldest(mine.started_on, theirs.started_on),
    };
    let end = match seen(mine).cmp(&seen(theirs)) {
        Ordering::Greater => mine.finished_on.or(theirs.finished_on),
        Ordering::Equal => oldest(mine.finished_on, theirs.finished_on),
        Ordering::Less => theirs.finished_on.or(mine.finished_on),
    };
    // A service keeps its date as long as no other replaces it, even that of an addition.
    let shown = start.or(mine.started_on).or(theirs.started_on);
    let agree = shown.zip(end).is_none_or(|(start, end)| start <= end);
    agree.then_some((start, end))
}

fn merged_status(local: &Entry, remote: &Entry, newer: bool) -> Status {
    use Status::{Completed, Planned, Rewatching};
    let (mine, theirs) = (local.status, remote.status);
    if mine == theirs {
        return mine;
    }
    match (mine, theirs) {
        // Finished does not go back, and a local rewatch is a decision.
        (Completed | Rewatching, _) => mine,
        (_, Completed) => Completed,
        // A started anime does not become "to watch" again.
        (_, Planned) if local.progress > 0 => mine,
        // A simple local project gives way to what is started elsewhere.
        (Planned, _) if local.progress == 0 && remote.progress > 0 => theirs,
        _ if newer => theirs,
        _ => mine,
    }
}

fn changes(before: &Entry, after: &Entry) -> Vec<Field> {
    [
        (before.status != after.status, Field::Status),
        (before.progress != after.progress, Field::Progress),
        (before.score != after.score, Field::Score),
        (
            before.started_on != after.started_on || before.finished_on != after.finished_on,
            Field::Dates,
        ),
        (before.rewatches != after.rewatches, Field::Rewatches),
        (before.notes != after.notes, Field::Notes),
        (
            before.ids != after.ids || before.total != after.total,
            Field::Details,
        ),
    ]
    .into_iter()
    .filter_map(|(changed, field)| changed.then_some(field))
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::upload::{Known, Service, latest_score};
    use crate::domain::watchlist::AnimeIds;

    /// Merges what a service that was never looked at before says.
    fn merge(local: &Entry, remote: &Entry) -> Merge {
        let score = latest_score(Service::AniList, local, remote, Known::default());
        super::merge(local, remote, score)
    }

    fn entry(status: Status, progress: u32, updated_at: i64) -> Entry {
        Entry {
            title: "Some Show".to_owned(),
            ids: AnimeIds {
                mal: Some(1),
                ..AnimeIds::default()
            },
            status,
            progress,
            total: Some(12),
            updated_at,
            ..Entry::default()
        }
    }

    #[test]
    fn progress_never_goes_down_whatever_is_newest() {
        for (local, remote) in [(3, 7), (7, 3)] {
            for (mine, theirs) in [(1, 2), (2, 1), (0, 5)] {
                let merged = merge(
                    &entry(Status::Watching, local, mine),
                    &entry(Status::Watching, remote, theirs),
                );
                assert_eq!(merged.entry.progress, 7);
            }
        }
    }

    #[test]
    fn the_day_an_anime_was_planned_is_not_the_day_it_was_begun() {
        let on = |status, progress, start: &str| Entry {
            started_on: start.parse().ok(),
            ..entry(status, progress, 1)
        };
        let planned = on(Status::Planned, 0, "2026-12-20");
        let begun = on(Status::Watching, 1, "2026-12-25");
        for (mine, theirs) in [(&planned, &begun), (&begun, &planned)] {
            let (start, _) = merged_dates(mine, theirs).expect("dates");
            assert_eq!(start, begun.started_on);
        }
        let earlier = on(Status::Planned, 0, "2026-12-18");
        let (start, _) = merged_dates(&planned, &earlier).expect("dates");
        assert_eq!(start, earlier.started_on);
        // The day it was planned is not given to one that began on an unknown day.
        let unknown = on(Status::Watching, 1, "");
        assert_eq!(merged_dates(&planned, &unknown), Some((None, None)));
    }

    #[test]
    fn a_completed_entry_stays_completed() {
        let local = entry(Status::Completed, 12, 1);
        for status in Status::ALL {
            let merged = merge(&local, &entry(status, 2, 99));
            assert_eq!(
                (merged.entry.status, merged.entry.progress),
                (Status::Completed, 12)
            );
            assert!(merged.changed.is_empty(), "{status:?}");
        }
        // And a completion seen elsewhere is taken even when it is older.
        let merged = merge(
            &entry(Status::Dropped, 5, 99),
            &entry(Status::Completed, 12, 1),
        );
        assert_eq!(merged.entry.status, Status::Completed);
        assert_eq!(merged.entry.progress, 12);
    }

    #[test]
    fn the_newest_status_and_score_win_only_when_both_dates_are_known() {
        let scored = |status, score, at| Entry {
            score: Some(score),
            ..entry(status, 4, at)
        };
        let newer = merge(
            &scored(Status::Watching, 50, 10),
            &scored(Status::OnHold, 80, 20),
        );
        assert_eq!(
            (newer.entry.status, newer.entry.score),
            (Status::OnHold, Some(80))
        );
        assert_eq!(newer.entry.updated_at, 20);
        for (mine, theirs) in [(20, 10), (0, 20), (20, 0)] {
            let kept = merge(
                &scored(Status::Watching, 50, mine),
                &scored(Status::OnHold, 80, theirs),
            );
            assert_eq!(
                (kept.entry.status, kept.entry.score),
                (Status::Watching, Some(50))
            );
            assert_eq!(kept.kept, [Field::Status, Field::Score]);
            assert_eq!(kept.entry.updated_at, mine);
        }
    }

    #[test]
    fn a_newer_score_is_taken_with_its_date() {
        let mine = Entry {
            score: Some(50),
            scored_at: 3,
            ..entry(Status::Completed, 12, 5)
        };
        let theirs = Entry {
            score: Some(80),
            ..entry(Status::Completed, 12, 9)
        };
        let taken = super::merge(&mine, &theirs, Latest::Theirs);
        assert_eq!((taken.entry.score, taken.entry.scored_at), (Some(80), 9));
        assert_eq!(taken.changed, [Field::Score]);
        let ours = super::merge(&mine, &theirs, Latest::Ours);
        assert_eq!((ours.entry.score, ours.entry.scored_at), (Some(50), 3));
        // An absence is never taken.
        let absent = super::merge(&mine, &entry(Status::Completed, 12, 9), Latest::Theirs);
        assert_eq!(absent.entry.score, Some(50));
    }

    #[test]
    fn a_started_anime_does_not_go_back_to_planned_and_a_plan_gives_way() {
        let merged = merge(
            &entry(Status::Watching, 4, 1),
            &entry(Status::Planned, 0, 99),
        );
        assert_eq!(merged.entry.status, Status::Watching);
        let merged = merge(
            &entry(Status::Planned, 0, 99),
            &entry(Status::Watching, 4, 1),
        );
        assert_eq!(
            (merged.entry.status, merged.entry.progress),
            (Status::Watching, 4)
        );
    }

    #[test]
    fn a_rewatch_going_on_here_is_not_ended_from_elsewhere() {
        let local = Entry {
            rewatches: 1,
            ..entry(Status::Rewatching, 3, 1)
        };
        let remote = Entry {
            rewatches: 2,
            ..entry(Status::Completed, 3, 99)
        };
        let merged = merge(&local, &remote);
        assert_eq!(merged.entry.status, Status::Rewatching);
        assert_eq!(merged.entry.rewatches, 2);
    }

    #[test]
    fn a_rewatch_keeps_its_episode_against_an_anime_already_seen() {
        let local = entry(Status::Rewatching, 3, 1);
        for its in [Status::Completed, Status::Watching, Status::Dropped] {
            let merged = merge(&local, &entry(its, 12, 99));
            assert_eq!(merged.entry.progress, 3, "{its:?}");
        }
        let further = merge(&local, &entry(Status::Rewatching, 5, 99));
        assert_eq!(further.entry.progress, 5);
    }

    #[test]
    fn what_was_typed_here_is_completed_but_never_replaced() {
        let day = |text: &str| Some(text.parse().expect("date"));
        let local = Entry {
            notes: "mine".into(),
            finished_on: day("2026-02-01"),
            ..entry(Status::Watching, 4, 1)
        };
        let remote = Entry {
            notes: "theirs".into(),
            started_on: day("2026-01-01"),
            finished_on: day("2026-03-01"),
            ..entry(Status::Watching, 4, 99)
        };
        let merged = merge(&local, &remote);
        assert_eq!(merged.entry.notes, "mine");
        assert_eq!(merged.entry.started_on, day("2026-01-01"));
        assert_eq!(merged.entry.finished_on, day("2026-02-01"));
        assert_eq!(merged.kept, [Field::Dates, Field::Notes]);

        // A start that would come after the end typed here is not taken.
        let late = Entry {
            started_on: day("2026-05-01"),
            ..entry(Status::Watching, 4, 99)
        };
        assert_eq!(merge(&local, &late).entry.started_on, None);
    }

    #[test]
    fn of_two_viewings_the_oldest_dates_are_kept_whatever_is_newest() {
        let dated = |status, start: &str, end: &str, at| Entry {
            started_on: start.parse().ok(),
            finished_on: end.parse().ok(),
            ..entry(status, 12, at)
        };
        let old = |at| dated(Status::Completed, "2020-01-01", "2020-02-01", at);
        let new = |at| dated(Status::Completed, "2026-01-01", "2026-02-01", at);
        for (mine, theirs) in [(1, 2), (2, 1), (0, 0)] {
            for (local, remote) in [(old(mine), new(theirs)), (new(mine), old(theirs))] {
                let merged = merge(&local, &remote).entry;
                assert_eq!(merged.started_on, old(0).started_on);
                assert_eq!(merged.finished_on, old(0).finished_on);
            }
        }
    }

    #[test]
    fn merging_again_changes_nothing_more() {
        let local = entry(Status::Watching, 2, 5);
        let remote = Entry {
            score: Some(70),
            rewatches: 1,
            ..entry(Status::OnHold, 6, 9)
        };
        let once = merge(&local, &remote).entry;
        assert!(merge(&once, &remote).changed.is_empty());
    }

    #[test]
    fn a_count_past_the_length_of_the_show_is_cut() {
        let merged = merge(
            &entry(Status::Watching, 4, 1),
            &entry(Status::Watching, 40, 2),
        );
        assert_eq!(merged.entry.progress, 12);
        assert_eq!(merged.entry.checked().map(|_| ()), Ok(()));
    }
}
