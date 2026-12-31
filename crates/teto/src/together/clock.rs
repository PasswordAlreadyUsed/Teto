//! One hour for everyone. The clocks of two computers are often seconds apart, so both ask the
//! time servers of `pool.ntp.org`, and a position can be sent with the very moment it was read.
//!
//! The time comes unproven, from servers anyone may run: it is only believed when it agrees with
//! how long a message can have been on its way ([`elapsed`]). Nothing but the time is asked, and
//! only while a session is open.

use std::net::SocketAddr;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::net::UdpSocket;
use tokio::time::{sleep, timeout};

const SERVERS: &str = "pool.ntp.org:123";
/// How many of its servers are asked at once: the name leads to four.
const ASKED: usize = 4;
const WAIT: Duration = Duration::from_secs(2);
/// How far apart two servers may be and still agree, beside what their answers took to come.
const AGREE: Duration = Duration::from_millis(100);
/// How often the time is asked again, and when nobody answered. The pool asks to be left alone
/// for at least a minute.
const AGAIN: Duration = Duration::from_secs(20 * 60);
const RETRY: Duration = Duration::from_secs(90);
/// How long a time is good for: a computer's clock drifts by less than a tenth of a second.
const GOOD: Duration = Duration::from_secs(60 * 60);
/// How much longer than its sender says a message may have been on its way, and how much less,
/// for two clocks that are not exactly the same.
const LONGEST_WAY: Duration = Duration::from_secs(10);
const SHORT: Duration = Duration::from_millis(300);

/// The length of a request and of the part of an answer that is read.
const PACKET: usize = 48;
/// Version 4, asked by a client.
const REQUEST: u8 = 0x23;
/// Seconds between 1900, where these clocks start, and 1970.
const SINCE_1900: u64 = 2_208_988_800;

/// The time of the servers at one instant of this computer, in milliseconds since 1970.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Known {
    millis: u64,
    at: Instant,
}

/// It is the same for every session of this computer.
static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// What time it was for everyone at `at`, in milliseconds since 1970. `None` until the servers
/// told, and once that is too old.
pub(super) fn shared_time(at: Instant) -> Option<u64> {
    (*KNOWN.lock().unwrap_or_else(PoisonError::into_inner))?.time(at)
}

impl Known {
    fn time(&self, at: Instant) -> Option<u64> {
        let millis = |long: Duration| u64::try_from(long.as_millis()).ok();
        match at.checked_duration_since(self.at) {
            Some(after) if after > GOOD => None,
            Some(after) => self.millis.checked_add(millis(after)?),
            None => self.millis.checked_sub(millis(self.at - at)?),
        }
    }
}

/// How long ago something was read, that was read at `read_at` for everyone and `age` before it
/// was sent. The two times have to agree but for the way: a clock that is wrong, or someone who
/// lies, moves nobody by more than a slow network would.
pub(super) fn elapsed(read_at: Option<u64>, now: Option<u64>, age: Duration) -> Duration {
    let shared = read_at
        .zip(now)
        .and_then(|(read_at, now)| now.checked_sub(read_at))
        .map(Duration::from_millis);
    match shared {
        Some(shared) if shared + SHORT >= age && shared <= age + LONGEST_WAY => shared,
        _ => age,
    }
}

/// Keeps the time of the servers known, until it is dropped.
pub struct SharedTime(tokio::task::JoinHandle<()>);

impl SharedTime {
    /// It has to be called on tokio.
    pub fn keep() -> Self {
        Self(tokio::spawn(keep()))
    }
}

impl Drop for SharedTime {
    fn drop(&mut self) {
        self.0.abort();
    }
}

async fn keep() {
    loop {
        let found = ask().await;
        let rest = match found {
            Some(known) => {
                *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(known);
                log::debug!("together: the shared time is known");
                AGAIN
            }
            None => {
                log::debug!("together: no time server answered, or they do not agree");
                RETRY
            }
        };
        sleep(rest).await;
    }
}

async fn ask() -> Option<Known> {
    let servers = timeout(WAIT, tokio::net::lookup_host(SERVERS)).await;
    let servers: Vec<SocketAddr> = servers.ok()?.ok()?.take(ASKED).collect();
    let mut asked = tokio::task::JoinSet::new();
    for server in servers {
        asked.spawn(async move { timeout(WAIT, ask_one(server)).await.ok()? });
    }
    let mut answers = Vec::new();
    while let Some(answer) = asked.join_next().await {
        answers.extend(answer.ok().flatten());
    }
    agreed(&answers)
}

/// What one server said, and how long it took.
#[derive(Clone, Copy, Debug)]
struct Said {
    known: Known,
    took: Duration,
}

async fn ask_one(server: SocketAddr) -> Option<Said> {
    let any: SocketAddr = match server {
        SocketAddr::V4(_) => ([0, 0, 0, 0], 0).into(),
        SocketAddr::V6(_) => ([0u16; 8], 0).into(),
    };
    let socket = UdpSocket::bind(any).await.ok()?;
    // From here on, what another address sends is dropped by the system.
    socket.connect(server).await.ok()?;
    // The time a client writes is sent back as it is: a random one says nothing of this
    // computer, and an answer without it is not to this question.
    let mut mark = [0; 8];
    getrandom::fill(&mut mark).ok()?;
    let mut packet = [0; PACKET];
    packet[0] = REQUEST;
    packet[40..].copy_from_slice(&mark);
    let start = Instant::now();
    socket.send(&packet).await.ok()?;
    let mut answer = [0; 128];
    let length = socket.recv(&mut answer).await.ok()?;
    let took = start.elapsed();
    let (came, left) = read(answer.get(..length)?, mark)?;
    // Half of the way was there and half back, without what the server took.
    let way = took.checked_sub(Duration::from_millis(left.saturating_sub(came)))?;
    Some(Said {
        known: Known {
            millis: left + u64::try_from((way / 2).as_millis()).ok()?,
            at: start + took,
        },
        took: way,
    })
}

/// When a server received the question and when it answered, in milliseconds since 1970. `None`
/// for anything but a good answer to the question that had `mark`.
fn read(answer: &[u8], mark: [u8; 8]) -> Option<(u64, u64)> {
    let answer: &[u8; PACKET] = answer.first_chunk()?;
    let (leap, mode, stratum) = (answer[0] >> 6, answer[0] & 7, answer[1]);
    // A server says so itself when it does not know the time, or wants no more questions.
    if mode != 4 || leap == 3 || !(1..=15).contains(&stratum) || answer[24..32] != mark {
        return None;
    }
    let time = |at: usize| {
        let whole = u32::from_be_bytes(*answer[at..].first_chunk()?);
        let part = u32::from_be_bytes(*answer[at + 4..].first_chunk()?);
        // The count starts over in 2036.
        let turn = if whole < 1 << 31 { 1 << 32 } else { 0 };
        let seconds = (u64::from(whole) + turn).checked_sub(SINCE_1900)?;
        (whole != 0).then_some(seconds * 1000 + ((u64::from(part) * 1000) >> 32))
    };
    let (came, left) = (time(32)?, time(40)?);
    (came <= left).then_some((came, left))
}

/// The time most of the servers agree on, from the one that answered the fastest. This computer's
/// own clock has no part in it: one that answers alone is believed, within what [`elapsed`] allows.
fn agreed(answers: &[Said]) -> Option<Known> {
    let agree = |one: &Said, other: &Said| {
        let at = one.known.at.max(other.known.at);
        let apart = one.known.time(at).zip(other.known.time(at));
        apart.is_some_and(|(one_says, other_says)| {
            let allowed = AGREE + (one.took + other.took) / 2;
            Duration::from_millis(one_says.abs_diff(other_says)) <= allowed
        })
    };
    answers
        .iter()
        .filter(|one| answers.iter().filter(|other| agree(one, other)).count() * 2 > answers.len())
        .min_by_key(|one| one.took)
        .map(|one| one.known)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARK: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];
    /// A moment of 2026.
    const NOON: u64 = 1_798_200_000;

    fn answer(seconds: u64, fraction: u32) -> [u8; PACKET] {
        let mut packet = [0; PACKET];
        packet[0] = 0x24;
        packet[1] = 2;
        packet[24..32].copy_from_slice(&MARK);
        let whole = u32::try_from((seconds + SINCE_1900) % (1 << 32)).expect("a time");
        for at in [32, 40] {
            packet[at..at + 4].copy_from_slice(&whole.to_be_bytes());
            packet[at + 4..at + 8].copy_from_slice(&fraction.to_be_bytes());
        }
        packet
    }

    #[test]
    fn an_answer_gives_the_time_and_anything_else_gives_nothing() {
        let good = answer(NOON, 1 << 31);
        let noon = NOON * 1000 + 500;
        assert_eq!(read(&good, MARK), Some((noon, noon)));
        // After the count started over.
        let later = 2_100_000_000;
        assert_eq!(
            read(&answer(later, 0), MARK),
            Some((later * 1000, later * 1000))
        );
        assert_eq!(read(&good, [0; 8]), None, "the answer to another question");
        assert_eq!(read(&good[..PACKET - 1], MARK), None);
        assert_eq!(read(&[], MARK), None);
        // Not an answer, no time known, sent away, no time given, answered before it was asked.
        for (at, value) in [(0, 0x23), (0, 0xe4), (1, 0), (1, 16)] {
            let mut bad = good;
            bad[at] = value;
            assert_eq!(read(&bad, MARK), None, "{at} {value}");
        }
        let mut bad = good;
        bad[40..48].fill(0);
        assert_eq!(read(&bad, MARK), None);
        let mut bad = good;
        bad[36..40].fill(0xff);
        assert_eq!(read(&bad, MARK), None);
    }

    fn said(millis: u64, took: u64) -> Said {
        Said {
            known: Known {
                millis,
                at: Instant::now(),
            },
            took: Duration::from_millis(took),
        }
    }

    #[test]
    fn the_servers_have_to_agree() {
        let noon = NOON * 1000;
        let (good, fast, wrong) = (said(noon, 40), said(noon + 30, 10), said(noon + 9_000, 1));
        let found = agreed(&[good, wrong, fast]).expect("two of three");
        assert_eq!(found, fast.known);
        assert_eq!(agreed(&[good, wrong]), None);
        assert_eq!(agreed(&[]), None);
        assert_eq!(agreed(&[good]), Some(good.known), "alone");
    }

    #[test]
    fn a_time_goes_on_with_this_computer_and_gets_too_old() {
        let known = said(NOON * 1000, 0).known;
        let after = |seconds| known.at + Duration::from_secs(seconds);
        assert_eq!(known.time(known.at), Some(NOON * 1000));
        assert_eq!(known.time(after(90)), Some((NOON + 90) * 1000));
        assert_eq!(known.time(after(2 * 3600)), None);
        let later = Known {
            at: after(5),
            ..known
        };
        assert_eq!(later.time(known.at), Some((NOON - 5) * 1000));
    }

    #[test]
    fn the_way_of_a_message_counts_and_a_wrong_clock_does_not() {
        let age = Duration::from_millis(400);
        let after = |now: u64| elapsed(Some(1_000_000), Some(now), age);
        assert_eq!(
            after(1_000_900),
            Duration::from_millis(900),
            "500 ms on its way"
        );
        assert_eq!(
            after(1_000_350),
            Duration::from_millis(350),
            "clocks a little apart"
        );
        for wrong in [0, 999_000, 1_000_000, 1_011_000, u64::MAX] {
            assert_eq!(after(wrong), age, "{wrong}");
        }
        assert_eq!(elapsed(None, Some(5), age), age);
        assert_eq!(elapsed(Some(5), None, age), age);
    }

    /// Asks the real servers. To run by hand.
    #[tokio::test]
    #[ignore = "asks pool.ntp.org"]
    async fn the_real_servers_agree() {
        let known = ask().await.expect("the time");
        let own = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("a date");
        let says = Duration::from_millis(known.time(Instant::now()).expect("the time"));
        println!("this computer is {:?} off", says.abs_diff(own));
    }
}
