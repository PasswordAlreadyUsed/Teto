//! Which of two scores is the most recent: that of here, or that of a service.
//!
//! The date of an entry does not always say so, here or there: an episode changes it too. The local
//! list therefore keeps when the user last scored, and, for each service, the score it had when the
//! two were compared. A score that has changed since on one side only is the most recent; otherwise
//! it is that of the entry changed last. An absence is never more recent.

use crate::domain::upload::Service;

/// The score a service had the last time it was compared with ours, and when, in local time.
/// Written by [`SeenScore::after`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeenScore {
    pub score: Option<u8>,
    pub at: i64,
}

/// A score and its dates, in milliseconds since 1970, 0 when they are not known.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Scored {
    pub score: Option<u8>,
    /// When the score itself changed. No service says so.
    pub at: i64,
    /// When its entry last changed.
    pub entry_at: i64,
}

impl Scored {
    /// The best known date of the score.
    fn date(&self) -> i64 {
        match self.at {
            0 => self.entry_at,
            at => at,
        }
    }
}

/// What to do with the two scores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Latest {
    /// They are the same, to the service's scale.
    Same,
    /// Ours is to be sent.
    Ours,
    /// The service's is to be taken over.
    Theirs,
    /// No date settles them: both stay.
    Unsure,
}

/// Compares the local score with that of `service`.
pub fn latest(service: Service, mine: Scored, its: Scored, seen: Option<SeenScore>) -> Latest {
    let same = |a: Option<u8>, b: Option<u8>| match (a, b) {
        (Some(a), Some(b)) => service.same_score(a, b),
        (a, b) => a == b,
    };
    if same(mine.score, its.score) {
        return Latest::Same;
    }
    match (mine.score, its.score) {
        (None, _) => return Latest::Theirs,
        (_, None) => return Latest::Ours,
        _ => {}
    }
    let changed_here = seen.is_some_and(|seen| mine.at > seen.at);
    let changed_there = seen.is_some_and(|seen| !same(its.score, seen.score));
    let (here, there) = (mine.date(), its.date());
    match (changed_here, changed_there) {
        (true, false) => Latest::Ours,
        (false, true) => Latest::Theirs,
        _ if here <= 0 || there <= 0 || here == there => Latest::Unsure,
        _ if here > there => Latest::Ours,
        _ => Latest::Theirs,
    }
}

impl SeenScore {
    /// What to keep from a comparison made at `now`, so that the next one gives the same answer as
    /// long as neither of the two scores changes. An entry's date, however, may change in the
    /// meantime.
    pub fn after(verdict: Latest, mine: Scored, its: Scored, now: i64) -> Self {
        let now = now.max(mine.at);
        match verdict {
            // Ours has changed since, theirs has not.
            Latest::Ours => Self {
                score: its.score,
                at: mine.at - 1,
            },
            // Theirs has changed since, ours has not.
            Latest::Theirs => Self {
                score: mine.score,
                at: now,
            },
            Latest::Same | Latest::Unsure => Self {
                score: its.score,
                at: now,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Latest::{Ours, Same, Theirs, Unsure};

    /// A score with its own date and its entry's.
    fn at(score: impl Into<Option<u8>>, at: i64, entry_at: i64) -> Scored {
        Scored {
            score: score.into(),
            at,
            entry_at,
        }
    }

    fn seen(score: impl Into<Option<u8>>, at: i64) -> Option<SeenScore> {
        Some(SeenScore {
            score: score.into(),
            at,
        })
    }

    #[test]
    fn the_side_that_changed_since_the_last_look_wins_whatever_the_dates_say() {
        let of = |mine, its, seen| latest(Service::AniList, mine, its, seen);
        // Rated here since; an episode watched there later changes nothing to it.
        assert_eq!(of(at(80, 20, 20), at(50, 0, 99), seen(50, 10)), Ours);
        // Rated there since; an episode watched here is not a date of the score.
        assert_eq!(of(at(80, 5, 90), at(60, 0, 7), seen(80, 10)), Theirs);
        assert_eq!(of(at(80, 0, 0), at(60, 0, 0), seen(80, 10)), Theirs);
        // Both: the newest.
        assert_eq!(of(at(80, 20, 40), at(60, 0, 30), seen(50, 10)), Theirs);
        assert_eq!(of(at(80, 30, 30), at(60, 0, 20), seen(50, 10)), Ours);
    }

    #[test]
    fn when_a_change_of_the_score_cannot_be_told_the_entry_changed_last_wins() {
        let of = |mine, its| latest(Service::AniList, mine, its, None);
        assert_eq!(of(at(80, 0, 20), at(50, 0, 10)), Ours);
        assert_eq!(of(at(80, 0, 10), at(50, 0, 20)), Theirs);
        // Its own date is known here: a later episode does not make it recent.
        assert_eq!(of(at(80, 5, 20), at(50, 0, 10)), Theirs);
        // Nothing to compare.
        for (mine, its) in [((0, 0), 20), ((0, 20), 0), ((0, 0), 0), ((20, 20), 20)] {
            assert_eq!(of(at(80, mine.0, mine.1), at(50, 0, its)), Unsure);
        }
    }

    #[test]
    fn a_missing_score_never_wins() {
        for looked in [None, seen(50, 10), seen(80, 10), seen(None, 10)] {
            for (mine_at, its_at) in [(0, 0), (20, 5), (5, 20)] {
                let of = |mine, its| latest(Service::AniList, mine, its, looked);
                let there = at(50, 0, its_at);
                assert_eq!(of(at(None, mine_at, mine_at), there), Theirs);
                let here = at(80, mine_at, mine_at);
                assert_eq!(of(here, at(None, 0, its_at)), Ours);
            }
        }
    }

    #[test]
    fn a_score_rounded_by_the_service_is_the_same_score() {
        let of = |mine, its, seen| latest(Service::MyAnimeList, mine, its, seen);
        assert_eq!(of(at(85, 20, 20), at(90, 0, 10), None), Same);
        assert_eq!(of(at(85, 5, 5), at(80, 0, 10), None), Same);
        assert_eq!(of(at(85, 5, 5), at(60, 0, 10), seen(90, 6)), Theirs);
        assert_eq!(of(at(None, 5, 5), at(None, 0, 10), None), Same);
    }

    #[test]
    fn an_answer_given_once_holds_until_a_score_changes() {
        for mine in [at(80, 20, 20), at(80, 0, 20), at(80, 5, 20), at(80, 0, 0)] {
            for its in [at(50, 0, 10), at(50, 0, 30), at(50, 0, 0)] {
                let first = latest(Service::AniList, mine, its, None);
                let looked = Some(SeenScore::after(first, mine, its, 1_000));
                // Episodes watched on either side since.
                for (here, there) in [(2_000, 0), (0, 2_000), (2_000, 3_000)] {
                    let mine = Scored {
                        entry_at: mine.entry_at + here,
                        ..mine
                    };
                    let its = Scored {
                        entry_at: its.entry_at + there,
                        ..its
                    };
                    let again = latest(Service::AniList, mine, its, looked);
                    assert!(first == Unsure || again == first, "{mine:?} {its:?}");
                }
                // A new score on either side does change it.
                let rated = at(70, 5_000, 5_000);
                assert_eq!(latest(Service::AniList, rated, its, looked), Ours);
                let rated = at(20, 0, 6_000);
                assert_eq!(latest(Service::AniList, mine, rated, looked), Theirs);
            }
        }
    }
}
