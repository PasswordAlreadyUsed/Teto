//! The guest's side: joining with a link, listening to the host, and coming back after a cut.

use std::time::{Duration, Instant};

use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{MissedTickBehavior, interval, sleep, timeout, timeout_at};

use super::follow::Wished;
use super::limits::{Bucket, Limits};
use super::link::Link;
use super::protocol::{Bounded, Control, Farewell, FromGuest, FromHost, Moment, Name, Standing};
use super::secure::{Channel, KeyPair, SecureError};

/// The first pause before coming back, and the longest: each one doubles.
const PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(15);

/// Why a guest is no longer in the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// Nothing answered at the link's address.
    Unreachable,
    /// Something answered and hung up: the link is not good, or not any more.
    LinkRefused,
    /// The host said goodbye.
    Told(Farewell),
    /// The connection was cut and could not be made again.
    Lost,
    /// The host said something this version does not understand.
    Confused,
}

/// Where a guest is with a session.
#[derive(Clone, Debug, PartialEq)]
pub enum Visit {
    Connecting,
    /// The host has not answered yet.
    Waiting,
    In {
        host: Name,
        /// What the host plays, when it is something that can be followed.
        now: Option<Moment>,
        /// Who decides when the guest pauses or moves for everyone.
        control: Control,
    },
    /// The connection was cut and is being made again.
    ComingBack,
    Over(End),
}

/// A session joined with a link. Dropping it leaves the session.
pub struct Guest {
    visit: watch::Receiver<Visit>,
    standing: watch::Sender<Standing>,
    wish: watch::Sender<Option<Wished>>,
    answers: watch::Receiver<Option<Answer>>,
    work: JoinHandle<()>,
}

/// What the host said of the wish of that number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answer {
    pub number: u32,
    pub accepted: bool,
}

/// The ends of a [`Guest`]'s channels its connection holds.
struct Line {
    visits: watch::Sender<Visit>,
    standings: watch::Receiver<Standing>,
    wishes: watch::Receiver<Option<Wished>>,
    answers: watch::Sender<Option<Answer>>,
    /// The wish that was sent and not answered.
    pending: Option<u32>,
}

impl Guest {
    /// Asks to join the session of `link`. It has to be called on tokio.
    pub fn join(link: Link, name: Name, limits: Limits) -> Self {
        let (visits, visit) = watch::channel(Visit::Connecting);
        let (standing, standings) = watch::channel(Standing::default());
        let (wish, wishes) = watch::channel(None);
        let (answered, answers) = watch::channel(None);
        let work = tokio::spawn(async move {
            let mut line = Line {
                visits,
                standings,
                wishes,
                answers: answered,
                pending: None,
            };
            let end = attend(&link, &name, &limits, &mut line).await;
            line.visits.send_replace(Visit::Over(end));
        });
        Self {
            visit,
            standing,
            wish,
            answers,
            work,
        }
    }

    /// Tells the host where the guest wishes everyone were. The last wish counts.
    pub fn wish(&self, wish: Wished) {
        self.wish.send_replace(Some(wish));
    }

    /// The host's last answer to what was wished.
    pub fn answers(&self) -> watch::Receiver<Option<Answer>> {
        self.answers.clone()
    }

    /// Where the guest is, as it changes.
    pub fn visit(&self) -> watch::Receiver<Visit> {
        self.visit.clone()
    }

    /// Tells the host how the guest's playback stands.
    pub fn report(&self, standing: Standing) {
        self.standing.send_if_modified(|before| {
            let changed = *before != standing;
            *before = standing;
            changed
        });
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        self.work.abort();
    }
}

impl std::fmt::Debug for Guest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Guest(..)")
    }
}

/// Stays in the session until it is over, coming back with the same key when the connection is
/// cut after the host let the guest in.
async fn attend(link: &Link, name: &Name, limits: &Limits, line: &mut Line) -> End {
    let Ok(key) = KeyPair::generate() else {
        return End::Unreachable;
    };
    let mut cut: Option<Instant> = None;
    let mut pause = PAUSE;
    loop {
        let mut welcomed = false;
        let start = Instant::now();
        let end = visit(link, name, &key, limits, line, &mut welcomed).await;
        // A host that welcomes and hangs up again and again does not start the count over.
        if welcomed && (cut.is_none() || start.elapsed() >= limits.silence) {
            cut = Some(Instant::now());
            pause = PAUSE;
        }
        let Some(since) = cut else {
            return end;
        };
        if matches!(end, End::Told(_) | End::Confused) {
            return end;
        }
        if since.elapsed() + pause > limits.retry {
            return End::Lost;
        }
        line.visits.send_replace(Visit::ComingBack);
        sleep(pause).await;
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

/// One connection to the host, from its first byte to its last.
async fn visit(
    link: &Link,
    name: &Name,
    key: &KeyPair,
    limits: &Limits,
    line: &mut Line,
    welcomed: &mut bool,
) -> End {
    let stream = match timeout(limits.handshake, TcpStream::connect(link.target())).await {
        Ok(Ok(stream)) => stream,
        _ => return End::Unreachable,
    };
    let _ = stream.set_nodelay(true);
    let shake = Channel::dial(stream, key, link.host, &link.secret, limits.write);
    let mut channel = match timeout(limits.handshake, shake).await {
        Ok(Ok(channel)) => channel,
        _ => return End::LinkRefused,
    };
    if channel.send(&FromGuest::hello(name.clone())).await.is_err() {
        return End::LinkRefused;
    }
    match listen(&mut channel, limits, line, welcomed).await {
        Ok(reason) => End::Told(reason),
        // The host proved who it is and still says something this version does not know. A frame
        // that is not the host's is only a cut: anyone on the way can spoil one.
        Err(SecureError::BadMessage) => End::Confused,
        Err(_) if *welcomed || *line.visits.borrow() == Visit::Waiting => End::Lost,
        Err(_) => End::LinkRefused,
    }
}

async fn listen(
    channel: &mut Channel<TcpStream>,
    limits: &Limits,
    line: &mut Line,
    welcomed: &mut bool,
) -> Result<Farewell, SecureError> {
    let Line {
        visits,
        standings,
        wishes,
        answers,
        pending,
    } = line;
    let mut beat = interval(limits.beat);
    beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut messages = Bucket::new(limits.messages, Instant::now());
    let mut heard = tokio::time::Instant::now();
    let mut host: Option<Name> = None;
    loop {
        tokio::select! {
            received = timeout_at(heard + limits.silence, channel.receive::<FromHost>()) => {
                let message = received.map_err(|_| SecureError::Closed)??;
                heard = tokio::time::Instant::now();
                if !messages.take(Instant::now()) {
                    return Err(SecureError::BadMessage);
                }
                match (message, &host) {
                    (FromHost::Bye { reason }, _) => return Ok(reason),
                    (FromHost::Waiting {}, None) => {
                        visits.send_replace(Visit::Waiting);
                    }
                    (FromHost::Welcome { name }, None) => {
                        *welcomed = true;
                        visits.send_replace(Visit::In {
                            host: name.clone(),
                            now: None,
                            control: Control::default(),
                        });
                        host = Some(name);
                        // What was said while waiting told nothing: say it now. The host forgot
                        // what waited when the connection was cut.
                        standings.mark_changed();
                        if pending.is_some() {
                            wishes.mark_changed();
                        }
                    }
                    (FromHost::Now { playing, control }, Some(host)) => {
                        let now = playing.map(|playing| Moment::received(playing, Instant::now()));
                        visits.send_replace(Visit::In { host: host.clone(), now, control });
                    }
                    (FromHost::Answer { number, accepted }, Some(_)) => {
                        let number = number.get() as u32;
                        pending.take_if(|pending| *pending == number);
                        answers.send_replace(Some(Answer { number, accepted }));
                    }
                    // Out of turn: this is not a host that can be trusted to be one.
                    _ => return Err(SecureError::BadMessage),
                }
            }
            changed = standings.changed(), if host.is_some() => {
                changed.map_err(|_| SecureError::Closed)?;
                let standing = *standings.borrow_and_update();
                channel.send(&FromGuest::Report { standing }).await?;
            }
            changed = wishes.changed(), if host.is_some() => {
                changed.map_err(|_| SecureError::Closed)?;
                let wish = wishes.borrow_and_update().clone();
                let Some(Wished { number, moment }) = wish else {
                    continue;
                };
                let Some(playing) = moment.sent(Instant::now()) else {
                    // It waited too long for the connection to come back to say anything true.
                    *pending = None;
                    answers.send_replace(Some(Answer { number, accepted: false }));
                    continue;
                };
                *pending = Some(number);
                let number = Bounded::clamped(u64::from(number));
                channel.send(&FromGuest::Ask { number, playing }).await?;
            }
            _ = beat.tick() => {
                // Someone who waits says only that they are there.
                let standing = match host.is_some() {
                    true => *standings.borrow(),
                    false => Standing::default(),
                };
                channel.send(&FromGuest::Report { standing }).await?;
            }
        }
    }
}
