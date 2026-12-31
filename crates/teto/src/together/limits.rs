//! Every cap, pause and rate of a session, and what counts against them.

use std::collections::HashMap;
use std::net::IpAddr;
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};

/// How many addresses are counted at once, so counting cannot itself fill the memory.
const ADDRESSES: usize = 256;

/// How many people a session takes unless the host says otherwise, themselves included.
pub const USUAL_PEOPLE: usize = 5;
/// How many it may take.
pub const PEOPLE: RangeInclusive<usize> = 2..=20;
/// Connections kept beside the guests and those who wait, for handshakes.
const SPARE: usize = 4;

/// So many at once, then so many a second.
#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub burst: u32,
    pub per_second: f32,
}

/// The limits of a session. The tests shorten the pauses; the app uses the defaults.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Connections at once, those still in their handshake included.
    pub connections: usize,
    /// People waiting for the host's answer.
    pub waiting: usize,
    pub guests: usize,
    /// How long a connection has for its handshake and its first message.
    pub handshake: Duration,
    /// How long someone waits for the host's answer.
    pub answer: Duration,
    /// How long a side may stay silent.
    pub silence: Duration,
    /// How often each side speaks when it has nothing new to say.
    pub beat: Duration,
    /// How long one write may take.
    pub write: Duration,
    /// How long a link takes new people.
    pub link: Duration,
    pub session: Duration,
    /// How long a guest whose connection was cut keeps trying.
    pub retry: Duration,
    /// How long after a cut the host lets them back in without being asked.
    pub back: Duration,
    pub arrivals_per_address: Rate,
    pub arrivals: Rate,
    pub messages: Rate,
    /// What one guest may wish for everyone. More waits for its turn.
    pub wishes: Rate,
    /// What all of them may have granted without the host being asked.
    pub granted: Rate,
    /// How long a wish waits for the host's answer.
    pub wish: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self::for_people(USUAL_PEOPLE)
    }
}

impl Limits {
    /// The limits of a session of `people`, the host included, brought within [`PEOPLE`].
    pub fn for_people(people: usize) -> Self {
        let guests = people.clamp(*PEOPLE.start(), *PEOPLE.end()) - 1;
        let waiting = guests.clamp(4, 8);
        Self {
            connections: guests + waiting + SPARE,
            waiting,
            guests,
            handshake: Duration::from_secs(5),
            answer: Duration::from_secs(120),
            silence: Duration::from_secs(30),
            beat: Duration::from_secs(10),
            write: Duration::from_secs(5),
            link: Duration::from_secs(5 * 60),
            session: Duration::from_secs(12 * 60 * 60),
            retry: Duration::from_secs(120),
            back: Duration::from_secs(180),
            arrivals_per_address: Rate {
                burst: 5,
                per_second: 0.2,
            },
            arrivals: Rate {
                burst: 20,
                per_second: 2.,
            },
            messages: Rate {
                burst: 20,
                per_second: 4.,
            },
            wishes: Rate {
                burst: 5,
                per_second: 0.5,
            },
            granted: Rate {
                burst: 10,
                per_second: 1.,
            },
            wish: Duration::from_secs(60),
        }
    }
}

/// Counts events against a [`Rate`].
pub(super) struct Bucket {
    rate: Rate,
    left: f64,
    at: Instant,
}

impl Bucket {
    pub fn new(rate: Rate, now: Instant) -> Self {
        Self {
            rate,
            left: f64::from(rate.burst),
            at: now,
        }
    }

    /// Whether one more event would fit.
    pub fn ready(&mut self, now: Instant) -> bool {
        self.fill(now);
        self.left >= 1.
    }

    /// Whether one more event fits, counting it when it does.
    pub fn take(&mut self, now: Instant) -> bool {
        let fits = self.ready(now);
        if fits {
            self.left -= 1.;
        }
        fits
    }

    fn fill(&mut self, now: Instant) {
        let gone = now.saturating_duration_since(self.at).as_secs_f64();
        self.left =
            (self.left + gone * f64::from(self.rate.per_second)).min(f64::from(self.rate.burst));
        self.at = now;
    }

    fn full(&mut self, now: Instant) -> bool {
        self.fill(now);
        self.left >= f64::from(self.rate.burst)
    }
}

/// Counts the connections that arrive, by address and over all.
pub(super) struct Gate {
    per_address: Rate,
    addresses: HashMap<IpAddr, Bucket>,
    all: Bucket,
}

impl Gate {
    pub fn new(limits: &Limits, now: Instant) -> Self {
        Self {
            per_address: limits.arrivals_per_address,
            addresses: HashMap::new(),
            all: Bucket::new(limits.arrivals, now),
        }
    }

    /// Whether a connection from `ip` may go on. One address that insists is stopped by its own
    /// count, and so uses nothing of the others'.
    pub fn admits(&mut self, ip: IpAddr, now: Instant) -> bool {
        let ip = origin(ip);
        if self.addresses.len() >= ADDRESSES && !self.addresses.contains_key(&ip) {
            self.addresses.retain(|_, bucket| !bucket.full(now));
            if self.addresses.len() >= ADDRESSES {
                return false;
            }
        }
        let rate = self.per_address;
        let own = self
            .addresses
            .entry(ip)
            .or_insert_with(|| Bucket::new(rate, now));
        own.take(now) && self.all.take(now)
    }
}

/// What an address is counted as: itself, or its /64 for IPv6, since one computer can take any
/// address of its /64.
fn origin(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(ip) if !ip.is_loopback() => {
            let [a, b, c, d, ..] = ip.segments();
            IpAddr::from([a, b, c, d, 0, 0, 0, 0])
        }
        ip => ip,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_takes_five_people_and_never_more_than_twenty() {
        assert_eq!(Limits::default().guests, 4);
        for (asked, guests) in [(0, 1), (2, 1), (5, 4), (20, 19), (usize::MAX, 19)] {
            let limits = Limits::for_people(asked);
            assert_eq!(limits.guests, guests);
            assert!(limits.connections > limits.guests + limits.waiting);
        }
        assert_eq!(Limits::default().link, Duration::from_secs(300));
        assert_eq!(Limits::default().session, Duration::from_secs(12 * 3600));
    }

    #[test]
    fn a_bucket_empties_and_fills_again() {
        let start = Instant::now();
        let rate = Rate {
            burst: 2,
            per_second: 0.5,
        };
        let mut bucket = Bucket::new(rate, start);
        assert!(bucket.take(start) && bucket.take(start));
        assert!(!bucket.take(start));
        assert!(!bucket.take(start + Duration::from_secs(1)));
        assert!(bucket.take(start + Duration::from_secs(2)));
        // A long rest never gives more than the burst.
        let later = start + Duration::from_secs(3600);
        assert!(bucket.take(later) && bucket.take(later) && !bucket.take(later));
    }

    #[test]
    fn one_address_that_insists_does_not_close_the_door_to_the_others() {
        let now = Instant::now();
        let mut gate = Gate::new(&Limits::default(), now);
        let noisy = IpAddr::from([192, 168, 1, 66]);
        let taken = (0..1000).filter(|_| gate.admits(noisy, now)).count();
        assert_eq!(taken, 5);
        assert!(gate.admits(IpAddr::from([192, 168, 1, 7]), now));
    }

    #[test]
    fn many_addresses_are_stopped_by_the_overall_rate_and_do_not_fill_the_memory() {
        let now = Instant::now();
        let mut gate = Gate::new(&Limits::default(), now);
        let taken = (0..10_000u32)
            .filter(|at| {
                let [_, _, high, low] = at.to_be_bytes();
                gate.admits(IpAddr::from([10, 0, high, low]), now)
            })
            .count();
        assert_eq!(taken, 20);
        assert!(gate.addresses.len() <= ADDRESSES);
    }

    #[test]
    fn a_computer_cannot_change_its_ipv6_address_to_count_as_new() {
        let now = Instant::now();
        let mut gate = Gate::new(&Limits::default(), now);
        let taken = (0..100u16)
            .filter(|at| gate.admits(IpAddr::from([0xfd00, 0, 0, 1, 0, 0, 0, *at]), now))
            .count();
        assert_eq!(taken, 5);
    }
}
