//! The host's side: the listener, who asks to join, who is in, and what they are told.
//!
//! Nothing of the session is said to anyone before the host let them in.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::ErrorKind;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Semaphore, watch};
use tokio::time::{MissedTickBehavior, interval, sleep, sleep_until, timeout_at};

use super::address::{PrivateAddr, PublicAddr, Target};
use super::limits::{Bucket, Gate, Limits};
use super::link::Link;
use super::protocol::{
    Control, Count, Farewell, FromGuest, FromHost, Moment, Name, Standing, VERSION,
};
use super::secure::{Channel, KeyPair, PublicKey, Secret, SecureError};

/// How long the listener rests after the system refused it a connection.
const REST: std::time::Duration = std::time::Duration::from_millis(200);
/// The port of a session unless the user takes another, always the same so that one rule of a
/// firewall is enough. It is below the ones a
/// system picks for its own connections, on Windows as on Linux.
pub const PORT: u16 = 26386;
/// How many times a port that was just left is asked for again, [`REST`] apart.
const PORT_TRIES: u32 = 5;
/// How often a wish that came too soon after the others is looked at again.
const HELD: Duration = Duration::from_millis(200);

/// Tells the people of one session apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GuestId(u64);

impl GuestId {
    pub fn get(self) -> u64 {
        self.0
    }
}

/// Where someone is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// Waiting for the host to let them in. They know nothing of the session yet.
    Asking,
    In(Standing),
}

/// Someone who has the link, as the host sees them.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub id: GuestId,
    /// What they call themselves, which proves nothing.
    pub name: Name,
    pub place: Place,
    /// What they wish, while the host has not answered.
    pub wish: Option<Wish>,
}

/// Tells wishes apart, so that a yes is only ever to the one that was read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WishId(u64);

/// Where a guest wishes everyone were.
#[derive(Clone, Debug, PartialEq)]
pub struct Wish {
    pub id: WishId,
    pub moment: Moment,
}

/// A wish that was granted: the host's own playback has to be brought there, and the guests
/// follow it as they always do.
#[derive(Clone, Debug, PartialEq)]
pub struct Granted {
    /// Counts the wishes granted. The host says it back once the wish is carried out.
    pub turn: u64,
    pub name: Name,
    pub moment: Moment,
    /// Whether the host said yes themselves, rather than letting anyone do it.
    pub answered: bool,
}

/// Why no session was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenError {
    /// The address could not be listened on.
    Address,
    /// Another session or program of this computer listens on [`PORT`].
    PortTaken,
    /// The system gave no randomness for the keys.
    Keys,
}

/// What a guest's connection is told to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Waiting,
    In,
    Out(Farewell),
    /// Their newer connection took this one's place.
    Replaced,
}

struct Seat {
    /// The count of the connection that holds it.
    connection: u64,
    key: PublicKey,
    /// The count of the secret they came with.
    turn: u64,
    from: IpAddr,
    name: Name,
    place: Place,
    verdict: watch::Sender<Verdict>,
    wish: Option<Waiting>,
    /// The wish that came too soon after the others, until its turn.
    held: Option<Held>,
    /// The wish that was granted and is not carried out yet.
    carried: Option<Carried>,
    /// The answer to what they wished.
    answers: watch::Sender<Option<(Count, bool)>>,
}

/// A wish that waits for the host.
struct Waiting {
    wish: Wish,
    /// What the guest calls it.
    number: Count,
    since: Instant,
}

struct Held {
    number: Count,
    moment: Moment,
    /// Whether it was counted already.
    counted: bool,
}

struct Carried {
    number: Count,
    turn: u64,
    since: Instant,
}

impl Seat {
    fn answer(&self, number: Count, accepted: bool) {
        self.answers.send_replace(Some((number, accepted)));
    }

    /// Says no to what they wish and was not granted yet.
    fn deny(&mut self) {
        let waiting = self.wish.take().map(|waiting| waiting.number);
        let held = self.held.take().map(|held| held.number);
        if let Some(number) = held.or(waiting) {
            self.answer(number, false);
        }
    }

    /// Takes a wish as granted. They are told once the host is there.
    fn grant(&mut self, held: (Count, Moment), turn: u64, now: Instant, answered: bool) -> Granted {
        let (number, moment) = held;
        self.carried = Some(Carried {
            number,
            turn,
            since: now,
        });
        Granted {
            turn,
            name: self.name.clone(),
            moment,
            answered,
        }
    }

    fn wishes(&self, id: WishId) -> bool {
        self.wish
            .as_ref()
            .is_some_and(|waiting| waiting.wish.id == id)
    }
}

/// What a connection hears from the rest of the session once it has a seat.
struct Told {
    connection: u64,
    verdict: watch::Receiver<Verdict>,
    answers: watch::Receiver<Option<(Count, bool)>>,
}

/// The way in: a secret, and since when it is given out.
struct Door {
    secret: Secret,
    since: Instant,
    /// The same by the clock on the wall, which goes on while the computer sleeps.
    date: SystemTime,
}

impl Door {
    fn new(secret: Secret) -> Self {
        Self {
            secret,
            since: Instant::now(),
            date: SystemTime::now(),
        }
    }

    /// Whether it takes nobody new any more, by the clock that ran the most.
    fn closed(&self, after: Duration) -> bool {
        let slept = self.date.elapsed().unwrap_or_default();
        self.since.elapsed().max(slept) >= after
    }
}

/// The secret of a link that was replaced, which only those let in with it still come back by.
struct Former {
    secret: Secret,
    turn: u64,
}

/// Someone the host let in, kept by their key: who comes back is who left.
struct Member {
    name: Name,
    /// The count of the secret they have.
    turn: u64,
    /// Where they were last.
    from: IpAddr,
    /// Since when they are gone.
    left: Option<Instant>,
}

struct Room {
    /// `None` when no new secret could be drawn: then nobody else comes in.
    door: Option<Door>,
    former: Vec<Former>,
    /// Counts the secrets, so that a handshake begun with an old one is told from the others.
    turn: u64,
    seats: BTreeMap<GuestId, Seat>,
    accepted: HashMap<PublicKey, Member>,
    /// Whose each id was, once let in: someone who is cut has another when they are back, and
    /// can be put out by the one that was on screen.
    known: HashMap<GuestId, PublicKey>,
    banned: HashSet<PublicKey>,
    last: u64,
    /// Counts the wishes, and the ones granted.
    wished: u64,
    turns: u64,
    gate: Gate,
    /// What each accepted key may still wish. It outlives their connection, so that coming back
    /// gives nothing more.
    wishes: HashMap<PublicKey, Bucket>,
    /// What may still be granted without asking the host.
    granted: Bucket,
    open: bool,
}

pub(super) struct Shared {
    limits: Limits,
    address: PrivateAddr,
    /// Where the internet finds it, when the session is opened to it.
    public: Option<PublicAddr>,
    port: u16,
    name: Name,
    key: KeyPair,
    room: Mutex<Room>,
    people: watch::Sender<Vec<Person>>,
    now: watch::Sender<Now>,
    granted: watch::Sender<Option<Granted>>,
    /// Turns false when the session ends.
    open: watch::Sender<bool>,
}

/// What everyone who is in is told.
#[derive(Clone, Debug, Default)]
struct Now {
    moment: Option<Moment>,
    control: Control,
}

/// An open session. Dropping it ends it: the port is closed and the keys are forgotten.
pub struct Host {
    shared: Arc<Shared>,
}

impl Host {
    /// Opens a session on `address` that people can also reach across the internet, at `public`:
    /// the router there has to send `port` on to `address`. It has to be called on tokio.
    pub async fn open_to_internet(
        address: PrivateAddr,
        port: u16,
        public: PublicAddr,
        name: Name,
        limits: Limits,
    ) -> Result<Self, OpenError> {
        Self::listen_on(address, port, Some(public), name, limits).await
    }

    /// Opens a session on `address` and `port`, 0 being one the system picks, which only tests
    /// want: they run side by side. It has to be called on tokio.
    pub async fn open_on(
        address: PrivateAddr,
        port: u16,
        name: Name,
        limits: Limits,
    ) -> Result<Self, OpenError> {
        Self::listen_on(address, port, None, name, limits).await
    }

    pub(super) async fn listen_on(
        address: PrivateAddr,
        port: u16,
        public: Option<PublicAddr>,
        name: Name,
        limits: Limits,
    ) -> Result<Self, OpenError> {
        let listener = bind(SocketAddr::new(address.ip(), port)).await?;
        let bound = listener.local_addr().map_err(|_| OpenError::Address)?;
        // The system has to have taken the very address asked for, never every one.
        if PrivateAddr::new(bound.ip()) != Some(address) {
            return Err(OpenError::Address);
        }
        let shared = Shared {
            public,
            ..Shared::new(address, bound.port(), name, limits, Instant::now())?
        };
        let shared = Arc::new(shared);
        log::info!("together: a session is open");
        tokio::spawn(listen(listener, shared.clone()));
        Ok(Self { shared })
    }

    /// The link to give, or `None` when it could not be renewed.
    pub fn link(&self) -> Option<Link> {
        let room = self.shared.room();
        let door = room.door.as_ref()?;
        Some(Link {
            address: match self.shared.public {
                Some(public) => Target::Internet(public),
                None => Target::Private(self.shared.address),
            },
            port: self.shared.port,
            host: self.shared.key.public,
            secret: door.secret.clone(),
        })
    }

    /// Whether the link still takes new people.
    pub fn link_open(&self) -> bool {
        let link = self.shared.limits.link;
        let room = self.shared.room();
        room.door.as_ref().is_some_and(|door| !door.closed(link))
    }

    /// Draws another link. The one before takes nobody new any more: the people who are in stay
    /// in and can still come back with it, and those who still ask with it are sent away.
    pub fn renew_link(&self) {
        let mut room = self.shared.room();
        room.renew();
        self.shared.publish(&room);
    }

    /// Who is there, as it changes.
    pub fn people(&self) -> watch::Receiver<Vec<Person>> {
        self.shared.people.subscribe()
    }

    /// Turns false when the session ends, on its own after a while included.
    pub fn running(&self) -> watch::Receiver<bool> {
        self.shared.open.subscribe()
    }

    /// Lets in someone who asks. `false` when they are gone or every place is taken.
    pub fn accept(&self, id: GuestId) -> bool {
        let mut room = self.shared.room();
        if room.inside() >= self.shared.limits.guests {
            return false;
        }
        let Some(seat) = room.seats.get_mut(&id) else {
            return false;
        };
        seat.place = Place::In(Standing::default());
        seat.verdict.send_replace(Verdict::In);
        let key = seat.key;
        let member = Member {
            name: seat.name.clone(),
            turn: seat.turn,
            from: seat.from,
            left: None,
        };
        room.known.insert(id, key);
        room.accepted.insert(key, member);
        self.shared.publish(&room);
        true
    }

    /// Turns away someone who asks. The key they asked with is not listened to again.
    pub fn refuse(&self, id: GuestId) {
        let mut room = self.shared.room();
        room.dismiss(id, Farewell::Refused);
        self.shared.publish(&room);
    }

    /// Sends someone out for good: their key is banned and the link is replaced, so what they
    /// have opens nothing any more. It works on someone whose connection was just cut, or who
    /// came back since. `false` when nobody of that id was ever let in.
    pub fn remove(&self, id: GuestId) -> bool {
        let mut room = self.shared.room();
        let Some(key) = room.known.get(&id).copied() else {
            return false;
        };
        let there = room.seats.iter().find(|(_, seat)| seat.key == key);
        if let Some(now) = there.map(|(id, _)| *id) {
            room.dismiss(now, Farewell::Removed);
        }
        room.forbid(key);
        room.renew();
        // What they have opens nothing at all any more, not even an answer.
        room.former.clear();
        self.shared.publish(&room);
        true
    }

    /// Tells everyone who is in where the host is, or that nothing they can follow plays.
    pub fn share(&self, moment: Option<Moment>) {
        self.shared.now.send_modify(|now| now.moment = moment);
    }

    /// Who decides when a guest pauses, resumes or jumps for everyone.
    pub fn control(&self) -> Control {
        self.shared.now.borrow().control
    }

    /// Changes who decides. What waits for the host is done at once when anyone may do it, the
    /// last wish last, and what was about to be done is asked when they have to be.
    pub fn set_control(&self, control: Control) {
        self.shared.rule(control, Instant::now());
    }

    /// The wishes that were granted, by the host or because anyone may: the last one matters.
    pub fn granted(&self) -> watch::Receiver<Option<Granted>> {
        self.shared.granted.subscribe()
    }

    /// Grants a wish. `false` when it does not wait any more, replaced by another one included,
    /// or when it is about an episode the host left.
    pub fn grant(&self, id: GuestId, wish: WishId) -> bool {
        self.shared.grant(id, wish, Instant::now())
    }

    /// Says that the wish granted as `turn` was carried out, or could not be, once where the
    /// host is now was [shared](Self::share). It answers the ones granted before it too: the
    /// last one is where everyone goes.
    pub fn carried(&self, turn: u64, done: bool) {
        let mut room = self.shared.room();
        for seat in room.seats.values_mut() {
            if let Some(carried) = seat.carried.take_if(|carried| carried.turn <= turn) {
                seat.answer(carried.number, done);
            }
        }
    }

    /// Says no to a wish. Who made it stays where they are, on their own.
    pub fn decline(&self, id: GuestId, wish: WishId) {
        let mut room = self.shared.room();
        if let Some(seat) = room.seats.get_mut(&id).filter(|seat| seat.wishes(wish)) {
            seat.deny();
        }
        self.shared.publish(&room);
    }

    pub fn end(&self) {
        self.shared.end();
    }
}

#[cfg(test)]
impl Host {
    /// A session nobody can reach, for people who are only simulated.
    pub(super) fn unheard(limits: Limits, now: Instant) -> Self {
        let address = PrivateAddr::new(std::net::Ipv4Addr::LOCALHOST.into()).expect("loopback");
        let name = Name::new("Host").expect("a name");
        let shared = Shared::new(address, PORT, name, limits, now);
        Self {
            shared: Arc::new(shared.expect("a session")),
        }
    }

    pub(super) fn inner(&self) -> &Shared {
        &self.shared
    }

    /// Someone who is in, and what they are answered.
    pub(super) fn seated(&self, called: &str) -> (GuestId, watch::Receiver<Option<(Count, bool)>>) {
        self.seated_from(called, std::net::Ipv4Addr::LOCALHOST.into())
    }

    pub(super) fn seated_from(
        &self,
        called: &str,
        from: IpAddr,
    ) -> (GuestId, watch::Receiver<Option<(Count, bool)>>) {
        let key = KeyPair::generate().expect("a key").public;
        let name = Name::new(called).expect("a name");
        let turn = self.shared.room().turn;
        let (id, told) = self.shared.seat(key, from, name, turn).expect("a seat");
        assert!(self.accept(id));
        (id, told.answers)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.shared.end();
    }
}

impl std::fmt::Debug for Host {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Host(..)")
    }
}

impl Shared {
    pub(super) fn new(
        address: PrivateAddr,
        port: u16,
        name: Name,
        limits: Limits,
        now: Instant,
    ) -> Result<Self, OpenError> {
        let key = KeyPair::generate().map_err(|_| OpenError::Keys)?;
        let secret = Secret::random().map_err(|_| OpenError::Keys)?;
        Ok(Self {
            limits,
            address,
            public: None,
            port,
            name,
            key,
            room: Mutex::new(Room {
                door: Some(Door::new(secret)),
                former: Vec::new(),
                turn: 0,
                seats: BTreeMap::new(),
                accepted: HashMap::new(),
                known: HashMap::new(),
                banned: HashSet::new(),
                last: 0,
                wished: 0,
                turns: 0,
                gate: Gate::new(&limits, now),
                wishes: HashMap::new(),
                granted: Bucket::new(limits.granted, now),
                open: true,
            }),
            people: watch::Sender::new(Vec::new()),
            now: watch::Sender::new(Now::default()),
            granted: watch::Sender::new(None),
            open: watch::Sender::new(true),
        })
    }

    fn room(&self) -> MutexGuard<'_, Room> {
        self.room.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publish(&self, room: &Room) {
        let people = room.seats.iter().map(|(id, seat)| Person {
            id: *id,
            name: seat.name.clone(),
            place: seat.place,
            wish: seat.wish.as_ref().map(|waiting| waiting.wish.clone()),
        });
        let people: Vec<Person> = people.collect();
        self.people.send_if_modified(|before| {
            let changed = *before != people;
            *before = people;
            changed
        });
    }

    fn end(&self) {
        let mut room = self.room();
        if !std::mem::replace(&mut room.open, false) {
            return;
        }
        log::info!("together: the session is closed");
        room.door = None;
        room.former.clear();
        for seat in std::mem::take(&mut room.seats).into_values() {
            seat.verdict.send_replace(Verdict::Out(Farewell::Ended));
        }
        self.publish(&room);
        self.open.send_replace(false);
    }

    /// Takes in someone who proved they have the link, or says why not. `None` is no answer.
    fn seat(
        &self,
        key: PublicKey,
        from: IpAddr,
        name: Name,
        turn: u64,
    ) -> Result<(GuestId, Told), Option<Farewell>> {
        let mut room = self.room();
        let former = room.former.iter().any(|former| former.turn == turn);
        if !room.open || room.turn != turn && !former {
            return Err(None);
        }
        if room.banned.contains(&key) {
            return Err(Some(Farewell::Refused));
        }
        // Someone who comes back soon keeps the name the host accepted, whatever they say now.
        let back = room.accepted.get(&key).and_then(|member| {
            let soon = member.left.is_none_or(|at| at.elapsed() < self.limits.back);
            soon.then(|| member.name.clone())
        });
        let known = back.is_some();
        let expired = room
            .door
            .as_ref()
            .is_none_or(|door| door.closed(self.limits.link));
        if (expired || former) && !known {
            return Err(Some(Farewell::Expired));
        }
        // Someone who comes back before their old connection was seen to be dead.
        let old = room.seats.iter().find(|(_, seat)| seat.key == key);
        if let Some(id) = old.map(|(id, _)| *id)
            && let Some(seat) = room.seats.remove(&id)
        {
            seat.verdict.send_replace(Verdict::Replaced);
        }
        let asking = room.seats.len() - room.inside();
        let full = match known {
            true => room.inside() >= self.limits.guests,
            false => asking >= self.limits.waiting,
        };
        if full {
            self.publish(&room);
            return Err(Some(Farewell::Full));
        }
        let (place, verdict) = match known {
            true => (Place::In(Standing::default()), Verdict::In),
            false => (Place::Asking, Verdict::Waiting),
        };
        room.last += 1;
        let connection = room.last;
        let id = GuestId(connection);
        let name = back.unwrap_or_else(|| room.unique(name, &self.name, self.limits.back));
        if known {
            room.known.insert(id, key);
        }
        if let Some(member) = room.accepted.get_mut(&key).filter(|_| known) {
            member.left = None;
            member.from = from;
            member.turn = turn;
        }
        let (verdict, verdicts) = watch::channel(verdict);
        let (answers, answered) = watch::channel(None);
        room.seats.insert(
            id,
            Seat {
                connection,
                key,
                turn,
                from,
                name,
                place,
                verdict,
                wish: None,
                held: None,
                carried: None,
                answers,
            },
        );
        self.publish(&room);
        let told = Told {
            connection,
            verdict: verdicts,
            answers: answered,
        };
        Ok((id, told))
    }

    /// Whether a connection from `ip` is listened to at all. Across the internet it is only while
    /// the link takes new people, or when someone the host let in was there: the rest of the
    /// time, the door is shut to everyone who scans it.
    pub(super) fn may_knock(&self, ip: IpAddr) -> bool {
        if PrivateAddr::new(ip).is_some() {
            return true;
        }
        if self.public.is_none() {
            return false;
        }
        let room = self.room();
        let new = room.door.as_ref();
        new.is_some_and(|door| !door.closed(self.limits.link))
            || room.accepted.values().any(|member| member.from == ip)
    }

    /// Whether the host is on the episode a wish is about.
    fn plays(&self, wish: &Moment) -> bool {
        let now = self.now.borrow();
        now.moment
            .as_ref()
            .is_some_and(|moment| moment.episode.same(&wish.episode))
    }

    /// Changes who decides, and what becomes of the wishes that wait.
    pub(super) fn rule(&self, control: Control, now: Instant) {
        let changed = self.now.send_if_modified(|said| {
            let changed = said.control != control;
            said.control = control;
            changed
        });
        if !changed {
            return;
        }
        let mut room = self.room();
        let mut turns: Vec<(Instant, GuestId)> = Vec::new();
        for (id, seat) in &mut room.seats {
            if control == Control::Anyone
                && let Some(waiting) = seat.wish.take()
            {
                turns.push((waiting.since, *id));
                seat.held = Some(Held {
                    number: waiting.number,
                    moment: waiting.wish.moment,
                    counted: true,
                });
            } else if seat.held.is_some() {
                turns.push((now, *id));
            }
        }
        turns.sort();
        for (_, id) in turns {
            self.release(&mut room, id, now);
        }
        self.publish(&room);
    }

    pub(super) fn grant(&self, id: GuestId, wish: WishId, now: Instant) -> bool {
        let mut room = self.room();
        let Room { seats, turns, .. } = &mut *room;
        let seat = seats.get_mut(&id).filter(|seat| seat.wishes(wish));
        let Some(seat) = seat else {
            return false;
        };
        let Some(Waiting { wish, number, .. }) = seat.wish.take() else {
            return false;
        };
        let fits = self.plays(&wish.moment);
        match fits {
            true => {
                *turns += 1;
                let granted = seat.grant((number, wish.moment), *turns, now, true);
                self.granted.send_replace(Some(granted));
            }
            false => seat.answer(number, false),
        }
        self.publish(&room);
        fits
    }

    /// Takes what a guest wishes for everyone, in the place of what they wished before.
    pub(super) fn wish(&self, id: GuestId, number: Count, moment: Moment, now: Instant) {
        let mut room = self.room();
        let Some(seat) = room.seats.get_mut(&id) else {
            return;
        };
        if !matches!(seat.place, Place::In(_)) {
            return seat.answer(number, false);
        }
        seat.wish = None;
        seat.carried = None;
        seat.held = Some(Held {
            number,
            moment,
            counted: false,
        });
        self.release(&mut room, id, now);
        self.publish(&room);
    }

    /// Asks the host about the wish of a guest that is held, or grants it, once its turn has
    /// come. One that comes too soon after the others is late, and never refused: the last thing
    /// someone does is where they want everyone to be.
    fn release(&self, room: &mut Room, id: GuestId, now: Instant) {
        let limits = &self.limits;
        let Room {
            seats,
            wishes,
            granted,
            wished,
            turns,
            ..
        } = room;
        let Some(seat) = seats.get_mut(&id) else {
            return;
        };
        let Some(held) = seat.held.take() else {
            return;
        };
        if !self.plays(&held.moment) {
            return seat.answer(held.number, false);
        }
        // Read apart: `plays` borrows the same value, and two borrows at once could lock up.
        let control = self.now.borrow().control;
        let own = wishes
            .entry(seat.key)
            .or_insert_with(|| Bucket::new(limits.wishes, now));
        let ready =
            (held.counted || own.ready(now)) && (control == Control::Ask || granted.ready(now));
        if !ready {
            seat.held = Some(held);
            return;
        }
        if !held.counted {
            own.take(now);
        }
        match control {
            Control::Ask => {
                *wished += 1;
                seat.wish = Some(Waiting {
                    wish: Wish {
                        id: WishId(*wished),
                        moment: held.moment,
                    },
                    number: held.number,
                    since: now,
                });
            }
            Control::Anyone => {
                granted.take(now);
                *turns += 1;
                let given = seat.grant((held.number, held.moment), *turns, now, false);
                self.granted.send_replace(Some(given));
            }
        }
    }

    /// Whether a wish of that guest waits for its turn.
    pub(super) fn holds(&self, id: GuestId) -> bool {
        self.room()
            .seats
            .get(&id)
            .is_some_and(|seat| seat.held.is_some())
    }

    /// Looks again at the wish of a guest that waits for its turn.
    pub(super) fn release_held(&self, id: GuestId, now: Instant) {
        let mut room = self.room();
        self.release(&mut room, id, now);
        self.publish(&room);
    }

    /// Says no to a wish the host left without an answer for too long, or that they granted and
    /// that nothing came of.
    pub(super) fn forget_wish(&self, id: GuestId, now: Instant) {
        let mut room = self.room();
        let Some(seat) = room.seats.get_mut(&id) else {
            return;
        };
        let long = |since: Instant| now.saturating_duration_since(since) >= self.limits.wish;
        if let Some(carried) = seat.carried.take_if(|carried| long(carried.since)) {
            seat.answer(carried.number, false);
        }
        if seat
            .wish
            .as_ref()
            .is_some_and(|waiting| long(waiting.since))
        {
            seat.deny();
            self.publish(&room);
        }
    }

    pub(super) fn report(&self, id: GuestId, standing: Standing) {
        let mut room = self.room();
        if let Some(seat) = room.seats.get_mut(&id)
            && let Place::In(before) = &mut seat.place
        {
            *before = standing;
            // Together again, on the way back, or gone elsewhere: they wish nothing any more.
            // Nothing playing does not say so, since one reading that failed looks the same.
            if matches!(
                standing,
                Standing::InStep | Standing::Adjusting | Standing::OtherEpisode
            ) {
                seat.deny();
            }
        }
        self.publish(&room);
    }

    fn leave(&self, id: GuestId, connection: u64) {
        let mut room = self.room();
        let own = |seat: &Seat| seat.connection == connection;
        if room.seats.get(&id).is_some_and(own)
            && let Some(seat) = room.seats.remove(&id)
            && let Some(member) = room.accepted.get_mut(&seat.key)
        {
            member.left = Some(Instant::now());
        }
        self.publish(&room);
    }
}

impl Room {
    fn inside(&self) -> usize {
        let inside = |seat: &&Seat| matches!(seat.place, Place::In(_));
        self.seats.values().filter(inside).count()
    }

    /// Bans someone and tells their connection. Whether they were there.
    fn dismiss(&mut self, id: GuestId, reason: Farewell) -> bool {
        let Some(seat) = self.seats.remove(&id) else {
            return false;
        };
        self.forbid(seat.key);
        seat.verdict.send_replace(Verdict::Out(reason));
        true
    }

    /// Never listens to a key again.
    fn forbid(&mut self, key: PublicKey) {
        self.accepted.remove(&key);
        self.wishes.remove(&key);
        self.known.retain(|_, known| *known != key);
        self.banned.insert(key);
    }

    /// Replaces the secret. Without a new one the old one goes all the same, and so do those who
    /// ask with it: they may be the very person it is replaced for. It is kept for the people
    /// let in with it, for as long as there are.
    fn renew(&mut self) {
        if let Some(door) = self.door.take() {
            let (secret, turn) = (door.secret, self.turn);
            self.former.push(Former { secret, turn });
        }
        let accepted = &self.accepted;
        self.former
            .retain(|former| accepted.values().any(|member| member.turn == former.turn));
        self.turn += 1;
        self.door = Secret::random().ok().map(Door::new);
        self.seats.retain(|_, seat| {
            let asks = seat.place == Place::Asking;
            if asks {
                seat.verdict.send_replace(Verdict::Out(Farewell::Expired));
            }
            !asks
        });
    }

    /// `name`, or with a number when the host or someone let in already goes by it, small and
    /// capital letters alike, someone who may still come back included. The brackets are kept for that
    /// number, so that nobody numbers themselves.
    fn unique(&self, name: Name, host: &Name, back: Duration) -> Name {
        let plain: String = name
            .as_str()
            .chars()
            .filter(|c| !matches!(c, '(' | ')' | '\u{ff08}' | '\u{ff09}'))
            .collect();
        let name = Name::new(&plain).or_else(|| Name::new("?")).unwrap_or(name);
        let folded = |name: &Name| name.as_str().to_lowercase();
        let taken = |name: &Name| {
            let wanted = folded(name);
            let there = self.seats.values().map(|seat| &seat.name);
            let soon = |member: &&Member| member.left.is_none_or(|at| at.elapsed() < back);
            let members = self.accepted.values().filter(soon);
            let members = members.map(|member| &member.name);
            let mut names = there.chain(members).chain([host]);
            names.any(|name| folded(name) == wanted)
        };
        if !taken(&name) {
            return name;
        }
        // The number goes first, where cutting a long name cannot take it off.
        (2..=self.seats.len() + self.accepted.len() + 3)
            .filter_map(|number| Name::new(&format!("({number}) {}", name.as_str())))
            .find(|numbered| !taken(numbered))
            .unwrap_or(name)
    }
}

/// Listens on that very port. One that was just left can take a moment to be free again.
async fn bind(at: SocketAddr) -> Result<TcpListener, OpenError> {
    let mut tries = 0;
    loop {
        let listener = match is_shared(at.port()) {
            true => Err(ErrorKind::AddrInUse.into()),
            false => TcpListener::bind(at).await,
        };
        match listener {
            Ok(listener) => return Ok(listener),
            Err(error) if error.kind() != ErrorKind::AddrInUse => return Err(OpenError::Address),
            Err(_) if tries == PORT_TRIES => return Err(OpenError::PortTaken),
            Err(_) => tries += 1,
        }
        sleep(REST).await;
    }
}

/// Whether another program has `port` on every address of this computer. Windows then still gives
/// it on one of them, which would take that program's visitors, and leave it with the session's
/// once the session ends.
fn is_shared(port: u16) -> bool {
    use socket2::{Domain, Socket, Type};
    let taken = |domain: Domain, ip: IpAddr| -> std::io::Result<()> {
        let socket = Socket::new(domain, Type::STREAM, None)?;
        if domain == Domain::IPV6 {
            socket.set_only_v6(false)?;
        }
        // Without listening: nothing can come.
        socket.bind(&SocketAddr::new(ip, port).into())
    };
    let every = [
        (Domain::IPV4, IpAddr::from([0, 0, 0, 0])),
        (Domain::IPV6, IpAddr::from([0u16; 8])),
    ];
    // Elsewhere the system already says no to the port itself.
    cfg!(windows)
        && port != 0
        && every.into_iter().any(|(domain, ip)| {
            let held = [ErrorKind::AddrInUse, ErrorKind::PermissionDenied];
            taken(domain, ip).is_err_and(|error| held.contains(&error.kind()))
        })
}

/// Takes connections until the session ends, which closes the port.
async fn listen(listener: TcpListener, shared: Arc<Shared>) {
    let mut open = shared.open.subscribe();
    let places = Arc::new(Semaphore::new(shared.limits.connections));
    let end = sleep(shared.limits.session);
    tokio::pin!(end);
    loop {
        let arrival = tokio::select! {
            _ = open.wait_for(|open| !open) => return,
            () = &mut end => return shared.end(),
            arrival = listener.accept() => arrival,
        };
        let Ok((stream, from)) = arrival else {
            sleep(REST).await;
            continue;
        };
        if !shared.may_knock(from.ip()) {
            log::debug!("together: a connection from outside was refused");
            continue;
        }
        if !shared.room().gate.admits(from.ip(), Instant::now()) {
            log::debug!("together: too many connections, one was refused");
            continue;
        }
        let Ok(place) = places.clone().try_acquire_owned() else {
            log::debug!("together: every connection is taken, one was refused");
            continue;
        };
        let shared = shared.clone();
        tokio::spawn(async move {
            if let Err(error) = serve(stream, from.ip(), &shared).await {
                log::debug!("together: a connection ended ({error:?})");
            }
            drop(place);
        });
    }
}

/// One connection, from its first byte to its last.
async fn serve(stream: TcpStream, from: IpAddr, shared: &Shared) -> Result<(), SecureError> {
    let _ = stream.set_nodelay(true);
    let mut open = shared.open.subscribe();
    let deadline = tokio::time::Instant::now() + shared.limits.handshake;
    let arrival = tokio::select! {
        _ = open.wait_for(|open| !open) => return Ok(()),
        arrival = timeout_at(deadline, arrive(stream, shared, deadline)) => arrival,
    };
    let (mut channel, name, turn) = arrival.map_err(|_| SecureError::Slow)??;
    match shared.seat(channel.peer, from, name, turn) {
        Ok((id, told)) => {
            let connection = told.connection;
            let served = stay(&mut channel, id, told, shared).await;
            shared.leave(id, connection);
            served
        }
        Err(Some(reason)) => channel.close_with(&FromHost::Bye { reason }).await,
        Err(None) => Err(SecureError::Refused),
    }
}

/// The handshake and the first message, with the count of the secret they were made with.
async fn arrive(
    stream: TcpStream,
    shared: &Shared,
    deadline: tokio::time::Instant,
) -> Result<(Channel<TcpStream>, Name, u64), SecureError> {
    let (turns, secrets): (Vec<u64>, Vec<Secret>) = {
        let room = shared.room();
        let door = room.door.as_ref();
        let door = door.map(|door| (room.turn, door.secret.clone()));
        let former = room.former.iter();
        let former = former.map(|former| (former.turn, former.secret.clone()));
        door.into_iter().chain(former).unzip()
    };
    let write = shared.limits.write;
    let opened = Channel::accept_until(stream, &shared.key, &secrets, write, deadline).await?;
    let (mut channel, place) = opened;
    let turn = turns[place];
    match channel.receive().await? {
        FromGuest::Hello { version, name } if version.get() == u64::from(VERSION) => {
            Ok((channel, name, turn))
        }
        _ => Err(SecureError::BadMessage),
    }
}

/// Everything after the first message: waiting for the host's answer, then following.
async fn stay(
    channel: &mut Channel<TcpStream>,
    id: GuestId,
    told: Told,
    shared: &Shared,
) -> Result<(), SecureError> {
    let Told {
        mut verdict,
        mut answers,
        ..
    } = told;
    let limits = &shared.limits;
    let mut now = shared.now.subscribe();
    let mut beat = interval(limits.beat);
    beat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut held = interval(HELD);
    held.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut messages = Bucket::new(limits.messages, Instant::now());
    let answer = tokio::time::Instant::now() + limits.answer;
    let mut heard = tokio::time::Instant::now();
    let mut inside = false;
    verdict.mark_changed();
    loop {
        tokio::select! {
            // What the host decided goes before anything else.
            biased;
            changed = verdict.changed() => {
                if changed.is_err() {
                    return Ok(());
                }
                let told = *verdict.borrow_and_update();
                match told {
                    Verdict::Waiting => channel.send(&FromHost::Waiting {}).await?,
                    Verdict::In => {
                        inside = true;
                        let name = shared.name.clone();
                        channel.send(&FromHost::Welcome { name }).await?;
                        channel.send(&current(&mut now)).await?;
                    }
                    Verdict::Out(reason) => return channel.close_with(&FromHost::Bye { reason }).await,
                    Verdict::Replaced => return Ok(()),
                }
            }
            () = sleep_until(answer), if !inside => {
                return channel.close_with(&FromHost::Bye { reason: Farewell::Refused }).await;
            }
            received = timeout_at(heard + limits.silence, channel.receive::<FromGuest>()) => {
                let message = received.map_err(|_| SecureError::Closed)??;
                heard = tokio::time::Instant::now();
                if !messages.take(Instant::now()) {
                    return Err(SecureError::BadMessage);
                }
                match message {
                    FromGuest::Report { standing } => shared.report(id, standing),
                    FromGuest::Ask { number, playing } if inside => {
                        let now = Instant::now();
                        shared.wish(id, number, Moment::received(playing, now), now);
                    }
                    FromGuest::Ask { .. } | FromGuest::Hello { .. } => {
                        return Err(SecureError::BadMessage);
                    }
                }
            }
            changed = answers.changed(), if inside => {
                if changed.is_err() {
                    return Ok(());
                }
                let answer = *answers.borrow_and_update();
                if let Some((number, accepted)) = answer {
                    // Where the host went goes before the yes: who hears it follows again.
                    if accepted {
                        channel.send(&current(&mut now)).await?;
                    }
                    channel.send(&FromHost::Answer { number, accepted }).await?;
                }
            }
            _ = now.changed(), if inside => channel.send(&current(&mut now)).await?,
            _ = held.tick(), if shared.holds(id) => shared.release_held(id, Instant::now()),
            _ = beat.tick() => {
                shared.forget_wish(id, Instant::now());
                match inside {
                    true => channel.send(&current(&mut now)).await?,
                    false => channel.send(&FromHost::Waiting {}).await?,
                }
            }
        }
    }
}

fn current(now: &mut watch::Receiver<Now>) -> FromHost {
    let now = now.borrow_and_update();
    FromHost::Now {
        playing: now
            .moment
            .as_ref()
            .and_then(|moment| moment.sent(Instant::now())),
        control: now.control,
    }
}
