//! The request rate to a service, shared by everything that queries it: posters, list reads and
//! uploads.

use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The window over which a maximum number of requests is counted.
const MINUTE: Duration = Duration::from_secs(60);
/// A pause requested by a service does not block those waiting beyond it; an upload, on the other
/// hand, is postponed for its whole duration.
const BLOCK_MAX: Duration = Duration::from_secs(120);

/// Makes requests wait to stay under the limit of a service.
pub struct Limiter {
    /// The time between two requests.
    gap: Duration,
    /// The number of requests per minute, if the service announces one.
    per_minute: Option<usize>,
    state: Mutex<State>,
}

struct State {
    /// The requests of the last minute, oldest first.
    left: VecDeque<Instant>,
    /// The service asked to wait until then.
    blocked: Option<Instant>,
}

impl Limiter {
    pub const fn new(gap: Duration, per_minute: Option<usize>) -> Self {
        Self {
            gap,
            per_minute,
            state: Mutex::new(State {
                left: VecDeque::new(),
                blocked: None,
            }),
        }
    }

    /// Waits until a request can leave, and counts it. Blocking.
    pub fn wait(&self) {
        self.wait_for(1);
    }

    /// Waits until `calls` requests can follow one another, and counts the first: a write thus
    /// follows closely the read it depends on.
    pub fn wait_for(&self, calls: usize) {
        while let Some(rest) = self.take(calls, Instant::now()) {
            std::thread::sleep(rest);
        }
    }

    /// The service asks to wait.
    pub fn block(&self, rest: Duration) {
        let until = Instant::now() + rest.min(BLOCK_MAX);
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.blocked = Some(state.blocked.map_or(until, |known| known.max(until)));
    }

    /// Takes a slot at `now`, or says how long to wait before asking again.
    fn take(&self, calls: usize, now: Instant) -> Option<Duration> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        while state
            .left
            .front()
            .is_some_and(|at| now.duration_since(*at) >= MINUTE)
        {
            state.left.pop_front();
        }
        let blocked = state.blocked.map(|until| until.duration_since(now));
        let gap = state
            .left
            .back()
            .map(|at| (*at + self.gap).duration_since(now));
        let full = self.per_minute.and_then(|most| {
            // The request whose departure from the window frees the last wanted slot.
            let over = (state.left.len() + calls.min(most)).checked_sub(most + 1)?;
            Some((*state.left.get(over)? + MINUTE).duration_since(now))
        });
        let rest = [blocked, gap, full].into_iter().flatten().max();
        match rest {
            Some(rest) if !rest.is_zero() => Some(rest),
            _ => {
                state.left.push_back(now);
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    #[test]
    fn requests_keep_their_distance_and_stay_under_the_count_of_a_minute() {
        let limiter = Limiter::new(seconds(1), Some(3));
        let start = Instant::now();
        assert_eq!(limiter.take(1, start), None);
        assert_eq!(limiter.take(1, start), Some(seconds(1)));
        assert_eq!(limiter.take(1, start + seconds(1)), None);
        // A read and its write need two places, and only one is left.
        assert_eq!(limiter.take(2, start + seconds(2)), Some(seconds(58)));
        assert_eq!(limiter.take(1, start + seconds(2)), None);
        assert_eq!(limiter.take(1, start + seconds(3)), Some(seconds(57)));
        assert_eq!(limiter.take(1, start + seconds(60)), None);
    }

    #[test]
    fn a_service_that_asks_for_a_pause_gets_it() {
        let limiter = Limiter::new(Duration::ZERO, None);
        limiter.block(seconds(30));
        // A shorter one asked for since does not end it early.
        limiter.block(seconds(1));
        let rest = limiter.take(1, Instant::now()).expect("blocked");
        assert!(rest > seconds(25) && rest <= seconds(30));
        assert_eq!(limiter.take(1, Instant::now() + seconds(31)), None);
        limiter.block(seconds(9_000));
        assert!(limiter.take(1, Instant::now()).expect("blocked") <= BLOCK_MAX);
    }
}
