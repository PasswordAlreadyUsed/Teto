//! The pace of a site that has no API, whose pages are read and imitated.
//!
//! The site announces no limit. These values therefore stay far from what a person would do by
//! hand: a few seconds between two requests for the same anime, a few minutes between two anime,
//! and a cap per hour. Randomness avoids a machine's rhythm. Nothing is ever made up for: time
//! spent switched off does not entitle to more.

use std::ops::RangeInclusive;
use std::time::Duration;

use serde::{Deserialize, Serialize};

const HOUR: i64 = 60 * 60 * 1000;
/// More than the longest wait that is settled. A date further away comes from a clock that has gone
/// backwards.
const LONGEST: i64 = HOUR * 3 / 2;

/// What the user can set, within bounds that stay cautious.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pace {
    /// Between two requests for the same anime, in seconds.
    pub request_secs: u32,
    /// Between two anime, in minutes.
    pub anime_minutes: u32,
    /// The number of anime per hour, at most.
    pub per_hour: u32,
}

impl Default for Pace {
    fn default() -> Self {
        Self {
            request_secs: 5,
            anime_minutes: 2,
            per_hour: 12,
        }
    }
}

impl Pace {
    pub const REQUEST_SECS: RangeInclusive<u32> = 3..=30;
    pub const ANIME_MINUTES: RangeInclusive<u32> = 1..=60;
    pub const PER_HOUR: RangeInclusive<u32> = 1..=30;

    /// The same, brought back within the bounds: a file edited by hand does not allow going faster.
    pub fn bounded(self) -> Self {
        let within =
            |value: u32, range: RangeInclusive<u32>| value.clamp(*range.start(), *range.end());
        Self {
            request_secs: within(self.request_secs, Self::REQUEST_SECS),
            anime_minutes: within(self.anime_minutes, Self::ANIME_MINUTES),
            per_hour: within(self.per_hour, Self::PER_HOUR),
        }
    }

    /// The time between two requests for the same anime, between which to pick at random.
    pub fn between_requests(self) -> RangeInclusive<Duration> {
        let usual = Duration::from_secs(self.bounded().request_secs.into());
        usual.mul_f64(0.6)..=usual.mul_f64(1.8)
    }

    /// The time to leave before the next anime, within a sixth either way: from 1 min 40 to 2 min
    /// 20 for two minutes. `chance` goes from 0 to 1.
    pub fn rest(self, chance: f64) -> Duration {
        self.gap().mul_f64((5. + 2. * chance.clamp(0., 1.)) / 6.)
    }

    fn gap(self) -> Duration {
        Duration::from_secs(u64::from(self.bounded().anime_minutes) * 60)
    }

    /// When the site may be contacted again, based on the starts of actions in the last hour. In
    /// milliseconds since 1970.
    pub fn opens_at(self, turns: &Turns, now: i64) -> i64 {
        // A fixed date, and not a wait counted from now: it would move back each time it is asked
        // for.
        let next = Some(turns.next_at).filter(|at| *at <= now + LONGEST);
        now.max(next.unwrap_or(now))
            .max(self.full_until(turns, now).unwrap_or(now))
    }

    /// True if it is the hour's cap that holds the next anime, rather than the wait between two.
    pub fn is_full(self, turns: &Turns, now: i64) -> bool {
        self.full_until(turns, now)
            .is_some_and(|full| full > now && full >= turns.next_at)
    }

    /// When the oldest of the actions that fill the hour leaves it.
    fn full_until(self, turns: &Turns, now: i64) -> Option<i64> {
        let mut recent: Vec<i64> = turns
            .recent
            .iter()
            .copied()
            .filter(|at| (now - HOUR + 1..=now).contains(at))
            .collect();
        recent.sort_unstable();
        let most = self.bounded().per_hour as usize;
        recent.len().checked_sub(most).map(|at| recent[at] + HOUR)
    }

    /// The time it takes for `waiting` anime, once the first one has left.
    pub fn takes(self, waiting: usize) -> Duration {
        let most = Duration::from_secs(60 * 60) / self.bounded().per_hour;
        self.gap().max(most) * u32::try_from(waiting).unwrap_or(u32::MAX)
    }
}

/// Where a service stands: what the database keeps of it from one launch to the next.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Turns {
    /// Nothing leaves before this date.
    pub next_at: i64,
    /// The starts of actions in the last hour.
    pub recent: Vec<i64>,
    /// When the account's list was last read in full.
    pub pulled_at: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: i64 = 60 * 1000;
    /// Any day will do.
    const START: i64 = 1_790_000_000_000;

    /// When each of `count` anime leaves, one after the other, on a clock that only moves.
    fn departures(pace: Pace, count: usize, chance: impl Fn(usize) -> f64) -> Vec<i64> {
        let mut turns = Turns::default();
        let mut now = START;
        (0..count)
            .map(|turn| {
                now = pace.opens_at(&turns, now);
                turns.recent.push(now);
                turns.next_at = now + pace.rest(chance(turn)).as_millis() as i64;
                now
            })
            .collect()
    }

    #[test]
    fn anime_leave_minutes_apart_and_never_more_than_the_cap_in_any_hour() {
        let spread = |turn: usize| [0., 1., 0.3, 0.9][turn % 4];
        for pace in [
            Pace::default(),
            Pace {
                anime_minutes: 1,
                per_hour: 30,
                ..Pace::default()
            },
            Pace {
                anime_minutes: 1,
                per_hour: 2,
                ..Pace::default()
            },
        ] {
            let left = departures(pace, 80, spread);
            let least = i64::from(pace.anime_minutes) * MINUTE * 5 / 6;
            assert!(left.windows(2).all(|pair| pair[1] - pair[0] >= least));
            let most = pace.per_hour as usize;
            assert!(
                left.windows(most + 1).all(|run| run[most] - run[0] >= HOUR),
                "{pace:?}"
            );
        }
        // Not at an even beat, which only a machine keeps.
        let left = departures(Pace::default(), 4, spread);
        assert_ne!(left[1] - left[0], left[2] - left[1]);
    }

    #[test]
    fn the_usual_wait_between_two_anime_is_two_minutes_give_or_take_twenty_seconds() {
        let rest = |chance| Pace::default().rest(chance).as_secs_f64().round();
        assert_eq!([0., 0.5, 1.].map(rest), [100., 120., 140.]);
    }

    #[test]
    fn a_restart_neither_forgets_a_turn_nor_makes_up_for_lost_time() {
        let pace = Pace::default();
        let turns = Turns {
            next_at: START + 2 * MINUTE,
            recent: vec![START],
            pulled_at: None,
        };
        assert_eq!(pace.opens_at(&turns, START + MINUTE), START + 2 * MINUTE);
        // Off for a week: one goes, not all that were missed.
        let later = START + 7 * 24 * HOUR;
        assert_eq!(pace.opens_at(&turns, later), later);
        // A clock set back does not stop everything until it catches up.
        let before = START - 30 * 24 * HOUR;
        assert!(pace.opens_at(&turns, before) <= before + HOUR);
        // And what is waited for comes: the date does not move away as time goes by.
        let minutes = (0..60).map(|minute| before + minute * MINUTE);
        assert!(
            minutes
                .into_iter()
                .any(|now| pace.opens_at(&turns, now) <= now)
        );
    }

    #[test]
    fn the_cap_of_the_hour_is_told_from_the_wait_between_two_anime() {
        let pace = Pace {
            per_hour: 2,
            ..Pace::default()
        };
        let mut turns = Turns {
            next_at: START + 3 * MINUTE,
            recent: vec![START],
            pulled_at: None,
        };
        assert!(!pace.is_full(&turns, START + MINUTE));
        turns.recent.push(START + MINUTE);
        assert!(pace.is_full(&turns, START + 2 * MINUTE));
        assert_eq!(pace.opens_at(&turns, START + 2 * MINUTE), START + HOUR);
        assert!(!pace.is_full(&turns, START + HOUR));
    }

    #[test]
    fn values_written_by_hand_in_the_file_stay_within_the_bounds() {
        let read: Pace =
            serde_json::from_str(r#"{"request_secs":0,"per_hour":900}"#).expect("pace");
        assert_eq!(
            read.bounded(),
            Pace {
                request_secs: 3,
                anime_minutes: 2,
                per_hour: 30
            }
        );
        assert!(*read.between_requests().start() >= Duration::from_millis(1800));
        let none = Pace {
            anime_minutes: 0,
            ..read
        };
        assert!(none.rest(0.) >= Duration::from_secs(45));
    }

    #[test]
    fn the_time_left_follows_the_slower_of_the_gap_and_the_cap() {
        assert_eq!(Pace::default().takes(0), Duration::ZERO);
        assert_eq!(Pace::default().takes(12), Duration::from_secs(60 * 60));
        let slow = Pace {
            anime_minutes: 20,
            ..Pace::default()
        };
        assert_eq!(slow.takes(2), Duration::from_secs(40 * 60));
    }
}
