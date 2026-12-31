//! Watching together, as the views read it.
//!
//! `teto_core::together` holds the session, its encryption and its rules; this entity opens or
//! joins one, reads and controls the user's own Jellyfin, media player or page for it, and keeps
//! what the dialogs and the Members panel draw. Out of a session it does the same for the user
//! alone, while something they watch is detected. What a session shares is only what `Episode` and
//! `Moment` hold: which player it is, and what file it has, stay in [`OwnPlayer`].

use std::collections::HashMap;
use std::pin::pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use futures::future::select;
use gpui::{App, Context, Entity, SharedString, Task};
use teto_core::data::detection_cases::DetectionCases;
use teto_core::domain::odb::OfflineDb;
use teto_core::domain::relations::RelationsDb;
use teto_core::domain::watchlist::AnimeIds;
use teto_core::media::jellyfin::{
    EpisodePlace, JellyfinClient, JellyfinSettings, Neighbour, PlaystateCommand,
};
use teto_core::platform::firewall;
use teto_core::platform::players::{OpenVideo, Order, OrderError};
use teto_core::together::{
    Able, Answer, Beyond, Command, Control, End, Episode, Farewell, Follower, Granted, Guest,
    GuestId, Host, Limits, Link, Moment, Name, Network, NetworkKind, OpenError, Own, Person, Place,
    PrivateAddr, PublicAddr, Route, Router, RouterError, SharedTime, Standing, Visit, Way, Wish,
    WishId, bring, networks,
};
use tokio::sync::{Notify, watch};
use zeroize::Zeroizing;

use crate::pages::{OpenPage, OwnPages, PagePlayback};
use crate::players::{Players, controllable, place_in};
use crate::sources::{Known, MpvRules, Reading, read_open};
use crate::teto::{Teto, TetoNow, reading_of};
use crate::{Io, Outcome, Toast, Toasts};

/// How often the user's own playback is read while a session is on.
const READ_EVERY: Duration = Duration::from_secs(2);
/// How long the host's own player is given to show a wish that was carried out, before it is read
/// again for everyone.
const SETTLE: Duration = Duration::from_millis(500);
/// How long a button of the player bar waits for its effect before it takes another press.
const PRESS: Duration = Duration::from_secs(4);
/// How many readings in a row may fail before anyone is told that nothing plays.
const MISSES: u32 = 2;
/// How long a question has to be on screen before a yes counts: one that just came under the
/// pointer was not read.
const READ: Duration = Duration::from_millis(500);
/// How far from the host a wish may be and still be called a pause, and not a jump.
const NEAR: Duration = Duration::from_secs(30);
/// How far the host's playback may be from where it was going and still not have jumped.
const DRIFT: Duration = Duration::from_secs(3);

/// The dialog of a session that is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TogetherDialog {
    Start,
    Join,
    /// The link of the session the user hosts.
    Link,
}

/// How friends come to a session across the internet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Internet {
    /// The router is asked to send the port here for as long as the session lasts.
    ByRouter,
    /// The user set the router themselves, whose address this is.
    ByHand(PublicAddr),
}

/// What a session is opened with.
#[derive(Clone, Debug)]
pub struct Opening {
    /// The one address of this computer it listens on.
    pub address: PrivateAddr,
    pub port: u16,
    /// `None` when only the people of that network can come.
    pub internet: Option<Internet>,
    /// What the user is called.
    pub name: Name,
    /// At most, the user included.
    pub people: usize,
    pub control: Control,
}

/// What is known of the way from the internet to this computer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Doorway {
    #[default]
    Unasked,
    /// The router is being asked.
    Asking,
    /// It answered, and can be asked for the port when this is the internet.
    To(Beyond),
    /// It cannot be asked, or said no to the last session.
    Shut(RouterError),
}

/// Why a session was not opened.
#[derive(Clone, Copy, Debug)]
enum Unopened {
    Here(OpenError),
    Beyond(Beyond),
    Router(RouterError),
}

/// What keeps the user from watching together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Obstacle {
    /// Jellyfin is not connected, and the media players are turned off.
    NoJellyfin,
    /// The settings do not name the user's own Jellyfin account.
    NoUser,
}

/// What a host shares of their playback now.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Shown {
    #[default]
    Nothing,
    /// Something plays that no database knows, so it is not shared.
    Unrecognized,
    /// Neither Jellyfin nor the media players answered.
    Unreadable,
    Playing(Moment),
}

/// What a guest wishes for everyone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WishKind {
    Pause,
    Resume,
    /// To be at another time of the episode, which is said even when it also pauses there.
    Move,
    MoveAndPause,
}

impl WishKind {
    /// What `wish` changes in what the host shares.
    pub fn of(wish: &Moment, shown: &Shown) -> Self {
        let Shown::Playing(host) = shown else {
            return Self::Move;
        };
        let now = Instant::now();
        let near = wish.position_at(now).abs_diff(host.position_at(now)) <= NEAR;
        match (wish.paused, host.paused) {
            (true, false) if near => Self::Pause,
            (false, true) if near => Self::Resume,
            (true, _) => Self::MoveAndPause,
            (false, _) => Self::Move,
        }
    }

    /// The question the host is asked.
    fn question(self) -> &'static str {
        match self {
            Self::Pause => "toast-together-wants-pause",
            Self::Resume => "toast-together-wants-resume",
            Self::Move => "toast-together-wants-move",
            Self::MoveAndPause => "toast-together-wants-move-and-pause",
        }
    }

    /// What the host is told when it was done without asking them.
    fn news(self) -> &'static str {
        match self {
            Self::Pause => "toast-together-paused",
            Self::Resume => "toast-together-resumed",
            Self::Move | Self::MoveAndPause => "toast-together-moved",
        }
    }
}

/// The session the user is in.
#[derive(Debug)]
pub enum Party<'a> {
    Hosting {
        name: &'a Name,
        people: &'a [Person],
        shown: &'a Shown,
        control: Control,
    },
    /// Asking to join, following, or coming back after a cut.
    Visiting {
        name: &'a Name,
        visit: &'a Visit,
        standing: Standing,
        /// Whether what the user did is on its way to everyone.
        asking: bool,
    },
}

/// What the user watches while a session is on, for the player bar.
#[derive(Clone, Copy, Debug)]
pub struct Watching<'a> {
    pub own: &'a Own,
    /// Whether they may change episode. Someone alone does, and the host of a session: everyone
    /// else follows.
    pub leads: bool,
    /// Whether a button was pressed and its effect has not been read yet.
    pub busy: bool,
}

/// How a button of the player bar went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pressed {
    Done,
    /// The library has no episode there.
    NoEpisode,
    Failed,
}

/// What came of one reading of a guest's playback.
enum Followed {
    /// How it stands beside the host's, and whether it was told something.
    Stands(Standing, bool),
    /// What the user pressed was done, or not.
    Pressed(Pressed),
}

impl Pressed {
    /// What came of buttons when there is nothing to tell them to.
    fn none_of(orders: &[Command]) -> Option<Self> {
        (!orders.is_empty()).then_some(Self::Failed)
    }
}

/// What a session needs of the user's Jellyfin, media players and pages: their playback, and four
/// commands for it. It is made of a copy of the settings, and every call of it blocks.
#[derive(Clone)]
pub(crate) struct OwnPlayer {
    pub jellyfin: Option<OwnJellyfin>,
    /// The media players of this computer, which are the user's own.
    pub players: Option<Arc<dyn Players>>,
    /// The user's own rules for what mpv shows.
    pub mpv_rules: MpvRules,
    /// The pages open on the user's tracking sites.
    pub pages: Option<OwnPages>,
    pub odb: Option<Arc<OfflineDb>>,
    pub relations: Option<Arc<RelationsDb>>,
    pub cases: Arc<DetectionCases>,
    pub known: Known,
}

/// The user's account on a Jellyfin server.
#[derive(Clone)]
pub(crate) struct OwnJellyfin {
    pub client: Arc<Mutex<JellyfinClient>>,
    pub settings: JellyfinSettings,
    pub api_key: String,
}

/// One of the user's playbacks, with the player it is in.
struct Playback {
    /// `None` when no database knows what plays.
    own: Option<Own>,
    paused: bool,
    /// Whether it is a page whose video was not started, or hides behind another tab: nobody
    /// follows it.
    idle: bool,
    /// What tells this player from the user's others, from one reading to the next.
    session: String,
    seat: Seat,
}

/// Where a playback is commanded.
enum Seat {
    /// In the Jellyfin session its playback names.
    Jellyfin(EpisodePlace),
    Player(Box<OpenVideo>),
    Page(Box<OpenPage>),
}

/// What a guest carries from one reading to the next.
#[derive(Default)]
struct Pace {
    follower: Follower,
    /// Where the host is, as they said last. It is read with the rest, so that no answer of
    /// theirs is ever weighed against where they were before it.
    host: Option<Moment>,
    /// The player followed last, kept when several play the same episode.
    session: Option<String>,
    /// How the last reading that worked stood, and how many failed since.
    standing: Standing,
    missed: u32,
    /// The session was left: a reading still under way commands nothing any more.
    over: bool,
    /// What the user watched at the last reading.
    own: Option<Own>,
}

/// What a host carries from one reading to the next. Two locks, since the first is held as long
/// as Jellyfin takes to answer.
#[derive(Default)]
struct Lead {
    /// The player that is shared. It stays the one while it is there, so that another
    /// player of the account, someone else's maybe, is never shared in its place.
    session: Mutex<Option<String>>,
    /// The last wish that was granted and still has to be carried out.
    granted: Mutex<Option<Granted>>,
}

enum Phase {
    Idle,
    Opening,
    Hosting {
        host: Host,
        name: Name,
        people: Vec<Person>,
        shown: Shown,
        /// The question about each person who asks to join.
        asking: HashMap<GuestId, Question>,
        /// What each person wishes for everyone, and the question about it.
        wishing: HashMap<GuestId, (WishId, Question)>,
        lead: Arc<Lead>,
        /// How many readings failed in a row.
        missed: u32,
        own: Option<Own>,
    },
    Visiting {
        guest: Guest,
        name: Name,
        visit: Visit,
        pace: Arc<Mutex<Pace>>,
        standing: Standing,
        asking: bool,
        own: Option<Own>,
    },
}

/// A toast that waits for an answer.
#[derive(Clone, Copy)]
struct Question {
    toast: usize,
    since: Instant,
}

impl Question {
    fn new(toast: Toast, cx: &mut App) -> Self {
        Self {
            toast: Toasts::post(toast, cx),
            since: Instant::now(),
        }
    }

    /// Whether it was there long enough to be what the user answers.
    fn read(self) -> bool {
        self.since.elapsed() >= READ
    }
}

/// The session the user hosts or is in, at most one.
pub struct Together {
    teto: Entity<Teto>,
    io: Io,
    dialog: Option<TogetherDialog>,
    networks: Vec<Network>,
    /// What the router of the network last chosen said.
    doorway: Doorway,
    /// The way the router made for the session, closed with it.
    route: Option<Route>,
    /// The port of the session, when the system's firewall keeps friends from it.
    shut_out: Option<u16>,
    /// The port the user did not want a firewall rule for: they are not asked again by themselves.
    declined: Option<u16>,
    phase: Phase,
    /// What the user watches out of a session, and the player it is in.
    alone: Option<Own>,
    player: Arc<Mutex<Option<String>>>,
    /// What the user pressed in the player bar, for the next reading to do, and when.
    orders: Vec<Command>,
    pressed: Option<Instant>,
    /// What reads the user's playback, while there is a reason to, and what makes it read again
    /// at once. What listens to the session ends with it.
    reading: Option<Task<()>>,
    again: Arc<Notify>,
    /// What keeps the time everyone in a session shares.
    hour: Option<SharedTime>,
    _session: Task<()>,
    _networks: Task<()>,
    _doorway: Task<()>,
    _firewall: Task<()>,
}

impl Together {
    pub fn new(teto: Entity<Teto>, io: Io, cx: &mut Context<Self>) -> Self {
        cx.observe(&teto, |this, _, cx| {
            this.watch_alone(cx);
            cx.notify();
        })
        .detach();
        // The program then waits for the router to give the port back.
        cx.on_app_quit(|this, _| {
            this.route = None;
            async {}
        })
        .detach();
        Self {
            teto,
            io,
            dialog: None,
            networks: Vec::new(),
            doorway: Doorway::default(),
            route: None,
            shut_out: None,
            declined: None,
            phase: Phase::Idle,
            alone: None,
            player: Arc::default(),
            orders: Vec::new(),
            pressed: None,
            reading: None,
            again: Arc::default(),
            hour: None,
            _session: Task::ready(()),
            _networks: Task::ready(()),
            _doorway: Task::ready(()),
            _firewall: Task::ready(()),
        }
    }

    pub fn dialog(&self) -> Option<TogetherDialog> {
        self.dialog
    }

    /// Opens a dialog, or closes the one that is open.
    pub fn show(&mut self, dialog: Option<TogetherDialog>, cx: &mut Context<Self>) {
        self.dialog = dialog;
        if dialog == Some(TogetherDialog::Start) {
            self.read_networks(cx);
        }
        // Asked for long after the session began, it is for someone new.
        if dialog == Some(TogetherDialog::Link)
            && let Some(host) = self.host().filter(|host| !host.link_open())
        {
            host.renew_link();
        }
        cx.notify();
    }

    /// The private addresses of this computer, as they were when the dialog opened.
    pub fn networks(&self) -> &[Network] {
        &self.networks
    }

    /// What the router said, to [`ask_router`](Self::ask_router) or for the last session.
    pub fn doorway(&self) -> Doorway {
        self.doorway
    }

    /// Asks the router of `network` whether it can let friends in, and changes nothing in it.
    /// `None` forgets what it said.
    pub fn ask_router(&mut self, network: Option<PrivateAddr>, cx: &mut Context<Self>) {
        self._doorway = Task::ready(());
        self.doorway = Doorway::default();
        if let Some(network) = network {
            self.doorway = Doorway::Asking;
            let asked = self.io.spawn(async move { Router::find(network).await });
            self._doorway = cx.spawn(async move |this, cx| {
                let doorway = match asked.await {
                    Ok(Ok(router)) => Doorway::To(router.beyond()),
                    Ok(Err(error)) => Doorway::Shut(error),
                    Err(_) => Doorway::Shut(RouterError::Silent),
                };
                let _ = this.update(cx, |this, cx| {
                    this.doorway = doorway;
                    cx.notify();
                });
            });
        }
        cx.notify();
    }

    /// Whether the system's firewall keeps friends from the session the user hosts.
    pub fn shut_out(&self) -> bool {
        self.shut_out.is_some()
    }

    /// Asks the user again, through the system, for the firewall rule the session needs.
    pub fn open_firewall(&mut self, cx: &mut Context<Self>) {
        let Some(port) = self.shut_out else {
            return;
        };
        let asked = self.io.spawn_blocking(move || {
            firewall::ask(port) && firewall::lets_in(port, true) != Some(false)
        });
        self._firewall = cx.spawn(async move |this, cx| {
            let open = asked.await.unwrap_or(false);
            let _ = this.update(cx, |this, cx| {
                this.shut_out.take_if(|shut| open && *shut == port);
                cx.notify();
            });
        });
    }

    fn read_networks(&mut self, cx: &mut Context<Self>) {
        self._networks = cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async { networks() })
                .await
                .unwrap_or_else(|_| {
                    log::warn!("together: cannot list the network cards");
                    Vec::new()
                });
            let _ = this.update(cx, |this, cx| {
                this.networks = found;
                cx.notify();
            });
        });
    }

    pub fn obstacle(&self, cx: &App) -> Option<Obstacle> {
        let teto = self.teto.read(cx);
        if teto.own_player().is_some() {
            return None;
        }
        match (teto.jellyfin_ready(), teto.jellyfin_user_named()) {
            (false, _) => Some(Obstacle::NoJellyfin),
            (true, false) => Some(Obstacle::NoUser),
            (true, true) => None,
        }
    }

    pub fn party(&self) -> Option<Party<'_>> {
        match &self.phase {
            Phase::Idle | Phase::Opening => None,
            Phase::Hosting {
                host,
                name,
                people,
                shown,
                ..
            } => Some(Party::Hosting {
                name,
                people,
                shown,
                control: host.control(),
            }),
            Phase::Visiting {
                name,
                visit,
                standing,
                asking,
                ..
            } => Some(Party::Visiting {
                name,
                visit,
                standing: *standing,
                asking: *asking,
            }),
        }
    }

    /// What the user watches, in a session or alone, once it was read, for the player bar.
    pub fn watching(&self) -> Option<Watching<'_>> {
        let (own, leads) = match &self.phase {
            Phase::Hosting { own, .. } => (own, true),
            Phase::Visiting { own, .. } => (own, false),
            Phase::Idle | Phase::Opening => (&self.alone, true),
        };
        Some(Watching {
            own: own.as_ref()?,
            leads,
            busy: self.pressed.is_some_and(|at| at.elapsed() < PRESS),
        })
    }

    /// Pauses or resumes the user's own player, as if they had done it there: a host's is
    /// followed by everyone, and a guest's is a wish the host answers.
    pub fn toggle_pause(&mut self, cx: &mut Context<Self>) {
        let command = match self.watching() {
            Some(watching) if watching.own.moment.paused => Command::Resume,
            Some(_) => Command::Pause,
            None => return,
        };
        self.press(command, cx);
    }

    /// Takes the host's own player to the episode before or after, and those who watch with
    /// them follow.
    pub fn skip(&mut self, way: Way, cx: &mut Context<Self>) {
        if self.watching().is_some_and(|watching| watching.leads) {
            self.press(Command::Skip(way), cx);
        }
    }

    /// Takes the user's own player to another time of the episode, as if they had done it there.
    pub fn seek(&mut self, to: Duration, cx: &mut Context<Self>) {
        let Some(watching) = self.watching() else {
            return;
        };
        if !watching.own.able.seek || watching.own.length.is_none() {
            return;
        }
        // It shows at once where it goes: the next reading says where it went.
        let own = match &mut self.phase {
            Phase::Hosting { own, .. } | Phase::Visiting { own, .. } => own,
            Phase::Idle | Phase::Opening => &mut self.alone,
        };
        if let Some(own) = own {
            own.moment.position = to;
            own.moment.at = Instant::now();
        }
        // The last jump asked for is the only one that matters.
        self.orders
            .retain(|order| !matches!(order, Command::Seek(_)));
        self.orders.push(Command::Seek(to));
        self.start_reading(cx);
        cx.notify();
    }

    fn press(&mut self, command: Command, cx: &mut Context<Self>) {
        let able = |watching: Watching<'_>| takes(watching.own, command) && !watching.busy;
        if self.watching().is_some_and(able) {
            self.orders.push(command);
            self.pressed = Some(Instant::now());
            self.start_reading(cx);
            cx.notify();
        }
    }

    /// Whether a session is being opened.
    pub fn opening(&self) -> bool {
        matches!(self.phase, Phase::Opening)
    }

    /// Opens a session on one address of this computer, and shows its link's dialog. The system's
    /// firewall and the router are asked to let friends in, as far as the session needs it; a
    /// refusal of the router opens the first dialog again, which says why.
    pub fn open(&mut self, opening: Opening, cx: &mut Context<Self>) {
        if self.obstacle(cx).is_some() || !matches!(self.phase, Phase::Idle) {
            return;
        }
        let Opening {
            address,
            port,
            internet,
            name,
            people,
            control,
        } = opening;
        self.phase = Phase::Opening;
        self.keep_time();
        let mut networks = self.networks.iter();
        let kind = networks.find(|known| known.address == address);
        let kind = kind.map_or(NetworkKind::Local, |known| known.kind);
        let may_ask = self.declined != Some(port);
        let (called, limits) = (name.clone(), Limits::for_people(people));
        let opened = self.io.spawn(async move {
            // First, since the system asks a question of its own once the port is listened on.
            let far = internet.is_some() || kind != NetworkKind::Local;
            let let_in = kind == NetworkKind::Loopback
                || tokio::task::spawn_blocking(move || {
                    let let_in = || firewall::lets_in(port, far).unwrap_or(true);
                    let_in() || may_ask && firewall::ask(port) && let_in()
                })
                .await
                .unwrap_or(true);
            let (host, route) = open_door(address, port, internet, called, limits).await?;
            Ok::<_, Unopened>((host, route, let_in))
        });
        self._session = cx.spawn(async move |this, cx| {
            let (host, route, let_in) = match opened.await {
                Ok(Ok(opened)) => opened,
                failed => {
                    let _ = this.update(cx, |this, cx| {
                        log::warn!("together: a session could not be opened");
                        this.phase = Phase::Idle;
                        this.hour = None;
                        let key = match failed {
                            Ok(Err(Unopened::Here(OpenError::PortTaken))) => {
                                "toast-together-port-taken"
                            }
                            Ok(Err(Unopened::Beyond(beyond))) => {
                                this.doorway = Doorway::To(beyond);
                                "toast-together-router-failed"
                            }
                            Ok(Err(Unopened::Router(error))) => {
                                this.doorway = Doorway::Shut(error);
                                "toast-together-router-failed"
                            }
                            _ => "toast-together-open-failed",
                        };
                        Toasts::show(Outcome::Failed, key, cx);
                        // What was typed is still there, to change what was wrong.
                        this.dialog.get_or_insert(TogetherDialog::Start);
                        this.watch_alone(cx);
                        cx.notify();
                    });
                    return;
                }
            };
            host.set_control(control);
            let mut people = host.people();
            let mut running = host.running();
            let mut granted = News::of(host.granted());
            let started = this.update(cx, |this, cx| {
                this.phase = Phase::Hosting {
                    host,
                    name,
                    people: Vec::new(),
                    shown: Shown::default(),
                    asking: HashMap::new(),
                    wishing: HashMap::new(),
                    lead: Arc::default(),
                    missed: 0,
                    own: None,
                };
                this.route = route;
                this.shut_out = (!let_in).then_some(port);
                this.declined = this.shut_out.or(this.declined);
                this.dialog = Some(TogetherDialog::Link);
                this.start_reading(cx);
                cx.notify();
            });
            if started.is_err() {
                return;
            }
            loop {
                {
                    let (came, ended) = (pin!(people.changed()), pin!(running.changed()));
                    let given = pin!(granted.changed());
                    select(select(came, ended), given).await;
                }
                let now = people.borrow_and_update().clone();
                let given = granted.take().flatten();
                // A session also ends on its own, once it has lasted long enough.
                let over = !*running.borrow_and_update();
                let told = this.update(cx, |this, cx| match over {
                    true => this.finish("toast-together-over", cx),
                    false => {
                        this.follow_people(now, cx);
                        if let Some(given) = given {
                            this.carry_out(given, cx);
                        }
                    }
                });
                if told.is_err() || over {
                    return;
                }
            }
        });
        cx.notify();
    }

    /// Asks to join the session of `link`.
    pub fn join(&mut self, link: Link, name: Name, cx: &mut Context<Self>) {
        if self.obstacle(cx).is_some() || !matches!(self.phase, Phase::Idle) {
            return;
        }
        self.keep_time();
        let guest = {
            let handle = self.io.handle();
            let _tokio = handle.enter();
            Guest::join(link, name.clone(), Limits::default())
        };
        let mut visits = guest.visit();
        let mut answers = News::of(guest.answers());
        self.phase = Phase::Visiting {
            guest,
            name,
            visit: Visit::Connecting,
            pace: Arc::default(),
            standing: Standing::default(),
            asking: false,
            own: None,
        };
        self._session = cx.spawn(async move |this, cx| {
            loop {
                {
                    let (moved, answered) = (pin!(visits.changed()), pin!(answers.changed()));
                    select(moved, answered).await;
                }
                // Where the host is comes before a yes and is read after it, and is taken first:
                // a yes is about where they are now.
                let answer = answers.take().flatten();
                let now = visits.borrow_and_update().clone();
                let over = matches!(now, Visit::Over(_));
                let told = this.update(cx, |this, cx| {
                    this.follow_visit(now, cx);
                    if let Some(answer) = answer {
                        this.follow_answer(answer, cx);
                    }
                });
                if told.is_err() || over {
                    return;
                }
            }
        });
        cx.notify();
    }

    /// Asks the time servers what time it is, for as long as the session lasts.
    fn keep_time(&mut self) {
        let handle = self.io.handle();
        let _tokio = handle.enter();
        self.hour = Some(SharedTime::keep());
    }

    /// Ends the session the user hosts, or leaves the one they are in.
    pub fn leave(&mut self, cx: &mut Context<Self>) {
        let key = match self.phase {
            Phase::Hosting { .. } => "toast-together-ended",
            Phase::Visiting { .. } => "toast-together-left",
            Phase::Idle | Phase::Opening => return,
        };
        self._session = Task::ready(());
        self.finish(key, cx);
    }

    /// Drops the session, which closes it, and says why.
    fn finish(&mut self, key: &'static str, cx: &mut Context<Self>) {
        match &mut self.phase {
            Phase::Hosting {
                asking,
                wishing,
                lead,
                ..
            } => {
                *locked(&lead.granted) = None;
                let wishes = wishing.drain().map(|(_, (_, question))| question);
                for question in asking.drain().map(|(_, asks)| asks).chain(wishes) {
                    Toasts::close(question.toast, cx);
                }
            }
            Phase::Visiting { pace, .. } => locked(pace).over = true,
            Phase::Idle | Phase::Opening => {}
        }
        self.phase = Phase::Idle;
        self.route = None;
        self.shut_out = None;
        self.hour = None;
        if self.dialog == Some(TogetherDialog::Link) {
            self.dialog = None;
        }
        self.reading = None;
        self.orders.clear();
        self.pressed = None;
        Toasts::show(Outcome::Info, key, cx);
        self.watch_alone(cx);
        cx.notify();
    }

    fn host(&self) -> Option<&Host> {
        match &self.phase {
            Phase::Hosting { host, .. } => Some(host),
            _ => None,
        }
    }

    /// Lets in someone who asks.
    pub fn accept(&mut self, id: GuestId, cx: &mut Context<Self>) {
        let Phase::Hosting {
            host,
            people,
            asking,
            ..
        } = &self.phase
        else {
            return;
        };
        if asking.get(&id).is_some_and(|question| !question.read()) {
            return;
        }
        if !host.accept(id) {
            let there = people.iter().any(|person| person.id == id);
            let key = match there {
                true => "toast-together-full",
                false => "toast-together-gone",
            };
            Toasts::show(Outcome::Warning, key, cx);
        }
    }

    /// Turns away someone who asks.
    pub fn refuse(&mut self, id: GuestId) {
        if let Some(host) = self.host() {
            host.refuse(id);
        }
    }

    /// Sends someone out for good, which replaces the link.
    pub fn remove(&mut self, id: GuestId, cx: &mut Context<Self>) {
        if let Some(host) = self.host() {
            match host.remove(id) {
                true => Toasts::show(Outcome::Done, "toast-together-removed", cx),
                false => Toasts::show(Outcome::Warning, "toast-together-gone", cx),
            }
        }
        cx.notify();
    }

    /// Answers the wish the host read, and no other the guest may have made since.
    pub fn answer(&mut self, id: GuestId, wish: WishId, granted: bool, cx: &mut Context<Self>) {
        let Phase::Hosting { host, wishing, .. } = &self.phase else {
            return;
        };
        let question = wishing.get(&id).filter(|(asked, _)| *asked == wish);
        match granted {
            true if question.is_some_and(|(_, question)| !question.read()) => {}
            true if !host.grant(id, wish) => {
                Toasts::show(Outcome::Warning, "toast-together-wish-late", cx);
            }
            true => {}
            false => host.decline(id, wish),
        }
    }

    /// Changes who decides when a guest pauses, resumes or jumps for everyone.
    pub fn set_control(&mut self, control: Control, cx: &mut Context<Self>) {
        if let Some(host) = self.host() {
            host.set_control(control);
        }
        cx.notify();
    }

    /// Draws another link: the one before takes nobody new any more.
    pub fn renew_link(&mut self, cx: &mut Context<Self>) {
        if let Some(host) = self.host() {
            host.renew_link();
            Toasts::show(Outcome::Done, "toast-together-renewed", cx);
        }
        cx.notify();
    }

    /// The link to give to friends. Asked for only when the user copies or shows it.
    pub fn link(&self) -> Option<Zeroizing<String>> {
        Some(self.host()?.link()?.reveal())
    }

    /// Whether the link still takes new people.
    pub fn link_open(&self) -> bool {
        self.host().is_some_and(Host::link_open)
    }

    /// Follows the host again after the user went on their own.
    pub fn catch_up(&mut self, cx: &mut Context<Self>) {
        if let Phase::Visiting { pace, .. } = &self.phase {
            locked(pace).follower.catch_up();
            self.start_reading(cx);
        }
    }

    /// Wishes that everyone were where the user is, after they went on their own.
    pub fn bring_everyone(&mut self, cx: &mut Context<Self>) {
        if let Phase::Visiting { pace, .. } = &self.phase {
            locked(pace).follower.insist();
            self.start_reading(cx);
        }
    }

    /// Takes the host's answer to what the user wished for everyone.
    fn follow_answer(&mut self, answer: Answer, cx: &mut Context<Self>) {
        let Phase::Visiting { pace, asking, .. } = &mut self.phase else {
            return;
        };
        let waited = {
            let follower = &mut locked(pace).follower;
            let waited = follower.asking();
            follower.answered(answer.number, answer.accepted);
            *asking = follower.asking();
            waited
        };
        if waited && !*asking {
            match answer.accepted {
                true => self.start_reading(cx),
                false => Toasts::show(Outcome::Info, "toast-together-wish-refused", cx),
            }
        }
        cx.notify();
    }

    /// Brings the host's own playback where a guest wished, for everyone to follow.
    fn carry_out(&mut self, given: Granted, cx: &mut Context<Self>) {
        let Phase::Hosting { lead, shown, .. } = &self.phase else {
            return;
        };
        if !given.answered {
            let toast = Toast::new(Outcome::Info, WishKind::of(&given.moment, shown).news())
                .name(SharedString::from(given.name.as_str().to_owned()))
                .detail(i18n::t!("together-wish-at", time = time_of(&given.moment)));
            Toasts::post(toast, cx);
        }
        *locked(&lead.granted) = Some(given);
        self.start_reading(cx);
    }

    /// Takes the people a host sees now, and says who asks to join and who wishes something.
    fn follow_people(&mut self, now: Vec<Person>, cx: &mut Context<Self>) {
        let me = cx.entity().downgrade();
        let Phase::Hosting {
            people,
            asking,
            wishing,
            shown,
            ..
        } = &mut self.phase
        else {
            return;
        };
        let wishes = |id: &GuestId, wish: WishId| {
            let own = now.iter().find(|person| person.id == *id);
            own.and_then(|person| person.wish.as_ref())
                .is_some_and(|own| own.id == wish)
        };
        let settled = wishing.extract_if(|id, (wish, _)| !wishes(id, *wish));
        for (_, (_, question)) in settled {
            Toasts::close(question.toast, cx);
        }
        for person in &now {
            let Some(Wish { id: wish, moment }) = person.wish.clone() else {
                continue;
            };
            if wishing.contains_key(&person.id) {
                continue;
            }
            let id = person.id;
            let (accept, refuse) = (me.clone(), me.clone());
            let toast = Toast::new(Outcome::Info, WishKind::of(&moment, shown).question())
                .name(SharedString::from(person.name.as_str().to_owned()))
                .detail(i18n::t!("together-wish-at", time = time_of(&moment)))
                .lasting()
                .action("together-wish-accept", move |cx| {
                    let _ = accept.update(cx, |this, cx| this.answer(id, wish, true, cx));
                })
                .cancel("together-refuse", move |cx| {
                    let _ = refuse.update(cx, |this, cx| this.answer(id, wish, false, cx));
                });
            wishing.insert(id, (wish, Question::new(toast, cx)));
        }
        let asks = |id: &GuestId| {
            now.iter()
                .any(|person| person.id == *id && person.place == Place::Asking)
        };
        let settled: Vec<GuestId> = asking.keys().filter(|id| !asks(id)).copied().collect();
        for question in settled.iter().filter_map(|id| asking.remove(id)) {
            Toasts::close(question.toast, cx);
        }
        for person in now.iter().filter(|person| person.place == Place::Asking) {
            let id = person.id;
            if asking.contains_key(&id) {
                continue;
            }
            let (accept, refuse) = (me.clone(), me.clone());
            let toast = Toast::new(Outcome::Info, "toast-together-asks")
                .name(SharedString::from(person.name.as_str().to_owned()))
                .note("toast-together-asks-note")
                .lasting()
                .action("together-accept", move |cx| {
                    let _ = accept.update(cx, |this, cx| this.accept(id, cx));
                })
                .cancel("together-refuse", move |cx| {
                    let _ = refuse.update(cx, |this, _| this.refuse(id));
                });
            asking.insert(id, Question::new(toast, cx));
        }
        *people = now;
        cx.notify();
    }

    /// Takes where a guest is now.
    fn follow_visit(&mut self, now: Visit, cx: &mut Context<Self>) {
        let Phase::Visiting { visit, pace, .. } = &mut self.phase else {
            return;
        };
        if let Visit::Over(end) = now {
            return self.finish(end_key(end), cx);
        }
        let entered = matches!(now, Visit::In { .. }) && !matches!(visit, Visit::In { .. });
        let moved = {
            let mut pace = locked(pace);
            let host = match &now {
                Visit::In { now, control, .. } => {
                    pace.follower.ruled(*control);
                    now.clone()
                }
                _ => None,
            };
            let moved = has_moved(pace.host.as_ref(), host.as_ref());
            pace.host = host;
            moved
        };
        *visit = now;
        // What the host does is followed at once, and not at the next reading.
        if entered || moved {
            self.start_reading(cx);
        }
        cx.notify();
    }

    /// Reads what the user watches out of a session, while something is detected and can be read.
    fn watch_alone(&mut self, cx: &mut Context<Self>) {
        let teto = self.teto.read(cx);
        let idle = matches!(self.phase, Phase::Idle) && self.reading.is_none();
        if idle && teto.now_watching().is_some() && teto.own_player().is_some() {
            self.start_reading(cx);
        }
    }

    /// Reads the user's own playback until the session ends, and acts on it, or for as long as
    /// they watch something alone. When it is read already, it is once more right after: a
    /// reading on its way always goes to its end, with what it was told to do.
    fn start_reading(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            return self.again.notify_one();
        }
        let again = self.again.clone();
        self.reading = Some(cx.spawn(async move |this, cx| {
            loop {
                let Ok(turn) = this.update(cx, Self::turn) else {
                    return;
                };
                let seen = cx.background_executor().spawn(async { turn() }).await;
                let goes_on = this.update(cx, |this, cx| {
                    this.apply(seen, cx);
                    let goes_on = this.has_to_read(cx);
                    if !goes_on {
                        this.reading = None;
                    }
                    goes_on
                });
                if !goes_on.unwrap_or(false) {
                    return;
                }
                let rest = cx.background_executor().timer(READ_EVERY);
                select(pin!(rest), pin!(again.notified())).await;
            }
        }));
    }

    fn has_to_read(&self, cx: &App) -> bool {
        match self.phase {
            Phase::Hosting { .. } | Phase::Visiting { .. } => true,
            Phase::Idle | Phase::Opening => {
                self.alone.is_some()
                    || !self.orders.is_empty()
                    || self.teto.read(cx).now_watching().is_some()
            }
        }
    }

    /// One reading, with what it leads to, to run off the UI thread.
    fn turn(&mut self, cx: &mut Context<Self>) -> Box<dyn FnOnce() -> Turn + Send> {
        let player = self.teto.read(cx).own_player();
        let orders = std::mem::take(&mut self.orders);
        match &self.phase {
            Phase::Hosting { lead, .. } => {
                let lead = lead.clone();
                Box::new(move || {
                    // One reading at a time, and the newest wish only.
                    let session = &mut *locked(&lead.session);
                    let wish = locked(&lead.granted).take();
                    let Some(own) = player else {
                        return Turn::Shared {
                            shown: Shown::Unreadable,
                            own: None,
                            carried: wish.map(|wish| (wish.turn, false)),
                            pressed: Pressed::none_of(&orders),
                        };
                    };
                    let carried = wish.map(|wish| (wish.turn, own.lead(session, &wish.moment)));
                    let pressed = own.press_all(session, &orders);
                    if carried.is_some_and(|(_, done)| done) || pressed == Some(Pressed::Done) {
                        std::thread::sleep(SETTLE);
                    }
                    let (shown, own) = own.shared(session);
                    let own = own.map(Box::new);
                    Turn::Shared {
                        shown,
                        own,
                        carried,
                        pressed,
                    }
                })
            }
            Phase::Visiting { pace, .. } => {
                let pace = pace.clone();
                Box::new(move || {
                    let Some(own) = player else {
                        let pressed = Pressed::none_of(&orders);
                        return Turn::Followed(Standing::default(), pressed);
                    };
                    let mut pressed = None;
                    for order in orders {
                        pressed = own.press_following(&pace, order);
                    }
                    // What was pressed is said to the host as soon as it shows.
                    if pressed == Some(Pressed::Done) {
                        std::thread::sleep(SETTLE);
                    }
                    let (mut standing, told) = own.follow_once(&pace);
                    // And what the host did shows in the buttons as soon as it does here.
                    if told {
                        std::thread::sleep(SETTLE);
                        standing = own.follow_once(&pace).0;
                    }
                    Turn::Followed(standing, pressed)
                })
            }
            Phase::Idle | Phase::Opening => {
                let session = self.player.clone();
                Box::new(move || {
                    let Some(own) = player else {
                        return Turn::Alone(None, Pressed::none_of(&orders));
                    };
                    let session = &mut *locked(&session);
                    let pressed = own.press_all(session, &orders);
                    if pressed == Some(Pressed::Done) {
                        std::thread::sleep(SETTLE);
                    }
                    Turn::Alone(own.alone(session).map(Box::new), pressed)
                })
            }
        }
    }

    fn apply(&mut self, turn: Turn, cx: &mut Context<Self>) {
        let pressed = match &turn {
            Turn::Shared { pressed, .. } | Turn::Followed(_, pressed) | Turn::Alone(_, pressed) => {
                *pressed
            }
        };
        if let Some(pressed) = pressed {
            self.pressed = None;
            match pressed {
                Pressed::Done => {}
                Pressed::NoEpisode => {
                    Toasts::show(Outcome::Info, "toast-together-no-episode", cx);
                }
                Pressed::Failed => {
                    Toasts::show(Outcome::Warning, "toast-together-wish-failed", cx);
                }
            }
        }
        match (turn, &mut self.phase) {
            (
                Turn::Shared {
                    shown: now,
                    own: watched,
                    carried,
                    ..
                },
                Phase::Hosting {
                    host,
                    shown,
                    missed,
                    own,
                    ..
                },
            ) => {
                *missed = match now {
                    Shown::Unreadable => *missed + 1,
                    _ => 0,
                };
                // One reading that fails is not the end of the episode for everyone.
                if !(1..=MISSES).contains(missed) {
                    host.share(match &now {
                        Shown::Playing(moment) => Some(moment.clone()),
                        _ => None,
                    });
                    *shown = now;
                    *own = watched.map(|own| *own);
                }
                if let Some((turn, done)) = carried {
                    // Said once where the host is now was shared: a yes leads there.
                    host.carried(turn, done);
                    if !done {
                        Toasts::show(Outcome::Warning, "toast-together-wish-failed", cx);
                    }
                }
            }
            (Turn::Alone(own, _), Phase::Idle | Phase::Opening) => {
                self.alone = own.map(|own| *own);
            }
            (
                Turn::Followed(now, _),
                Phase::Visiting {
                    guest,
                    standing,
                    asking,
                    pace,
                    own,
                    ..
                },
            ) => {
                // Said first: being on one's own does not withdraw a wish, being in step does.
                guest.report(now);
                // Taken only here: a reading given up half way leaves it for the next.
                let pace = &mut *locked(pace);
                own.clone_from(&pace.own);
                let follower = &mut pace.follower;
                if let Some(wish) = follower.wish() {
                    guest.wish(wish);
                }
                *standing = now;
                *asking = follower.asking();
            }
            _ => return,
        }
        cx.notify();
    }
}

/// A channel waited on beside others, where what is new must be told apart from what came before.
/// Waiting for a change already marks it as seen, so the channel itself cannot tell.
struct News<T> {
    channel: watch::Receiver<T>,
    seen: T,
}

impl<T: Clone + PartialEq> News<T> {
    fn of(channel: watch::Receiver<T>) -> Self {
        let seen = channel.borrow().clone();
        Self { channel, seen }
    }

    /// Waits for a change. It may be given up and called again.
    async fn changed(&mut self) {
        let _ = self.channel.changed().await;
    }

    /// What the channel holds, unless it was given already.
    fn take(&mut self) -> Option<T> {
        let now = self.channel.borrow_and_update().clone();
        let fresh = now != self.seen;
        self.seen = now;
        fresh.then(|| self.seen.clone())
    }
}

/// Whether what a host plays is not what it was going to be by now.
fn has_moved(before: Option<&Moment>, now: Option<&Moment>) -> bool {
    let (Some(before), Some(now)) = (before, now) else {
        return before.is_some() != now.is_some();
    };
    let at = Instant::now();
    before.paused != now.paused
        || !before.episode.same(&now.episode)
        || before.position_at(at).abs_diff(now.position_at(at)) > DRIFT
}

/// What one reading of the user's playback came to.
enum Turn {
    /// What the user watches out of a session.
    Alone(Option<Box<Own>>, Option<Pressed>),
    Shared {
        /// What the host shares, and what they watch, which holds more.
        shown: Shown,
        own: Option<Box<Own>>,
        /// The turn of the wish that was granted, if any was, and whether their player did it.
        carried: Option<(u64, bool)>,
        pressed: Option<Pressed>,
    },
    Followed(Standing, Option<Pressed>),
}

impl OwnPlayer {
    /// The user's playbacks, the ones that play first. `None` when nothing plays that could be
    /// read and something did not answer.
    fn read(&self) -> Option<Vec<Playback>> {
        let jellyfin = self
            .jellyfin
            .as_ref()
            .map(|jellyfin| self.on_jellyfin(jellyfin));
        let players = self
            .players
            .as_ref()
            .map(|players| self.in_players(&**players));
        let pages = self.pages.as_ref().map(|pages| self.on_pages(pages));
        let silent = [&jellyfin, &players, &pages]
            .into_iter()
            .any(|read| matches!(read, Some(None)));
        let read = [jellyfin, players, pages].into_iter().flatten().flatten();
        let mut playbacks: Vec<Playback> = read.flatten().collect();
        playbacks.sort_by_key(|playback| playback.paused);
        (!playbacks.is_empty() || !silent).then_some(playbacks)
    }

    /// What plays in the media players that say where they are.
    fn in_players(&self, players: &dyn Players) -> Option<Vec<Playback>> {
        let videos = players
            .scan()
            .inspect_err(|error| log::warn!("together: the media players are not read ({error})"))
            .ok()?;
        let at = Instant::now();
        let read = videos.into_iter().filter_map(|video| {
            let (position, paused) = place_in(&video)?;
            let reading = read_open(&video, &self.mpv_rules);
            let episode = reading.and_then(|reading| self.recognize(reading));
            Some(Playback {
                own: episode.map(|episode| Own {
                    moment: Moment {
                        episode,
                        position,
                        paused,
                        at,
                    },
                    able: Able::all(controllable(&video)),
                    length: video.duration,
                    exact: true,
                    fine: true,
                }),
                paused,
                idle: false,
                // The process stands for the player as long as it runs.
                session: format!("{} {:?}", video.player, video.process),
                seat: Seat::Player(Box::new(video)),
            })
        });
        Some(read.collect())
    }

    /// What plays on the user's tracking sites.
    fn on_pages(&self, pages: &OwnPages) -> Option<Vec<Playback>> {
        let read = pages.read()?;
        let at = Instant::now();
        let read = read.into_iter().map(|playback| {
            let PagePlayback {
                reading,
                position,
                paused,
                length,
                able,
                idle,
                session,
                page,
            } = playback;
            let episode = self.recognize(reading);
            Playback {
                own: episode.map(|episode| Own {
                    moment: Moment {
                        episode,
                        position,
                        paused,
                        at,
                    },
                    able,
                    length,
                    exact: false,
                    // The system counts from the moment the page last said where it is.
                    fine: true,
                }),
                paused,
                idle,
                session,
                seat: Seat::Page(Box::new(page)),
            }
        });
        Some(read.collect())
    }

    /// What the user plays on Jellyfin.
    fn on_jellyfin(&self, jellyfin: &OwnJellyfin) -> Option<Vec<Playback>> {
        let playbacks = {
            let client = &jellyfin.client;
            let mut client = client.lock().unwrap_or_else(PoisonError::into_inner);
            client.poll(&jellyfin.settings, &jellyfin.api_key)
        };
        let at = Instant::now();
        let playbacks = playbacks
            .inspect_err(|error| log::warn!("together: Jellyfin did not answer ({error})"))
            .ok()?;
        let read = playbacks.into_iter().map(|playback| {
            let (position, paused) = (playback.position, playback.paused);
            let able = Able::all(playback.controllable);
            let length = playback.duration_secs;
            let length = length.and_then(|length| Duration::try_from_secs_f64(length).ok());
            let session = playback.session_id.clone();
            let place = playback.place.clone();
            // A special is read as the first season, which it is not: nobody can be on it.
            let special = playback.special;
            let episode = self.recognize(reading_of(playback)).filter(|_| !special);
            let own = episode.map(|episode| Own {
                moment: Moment {
                    episode,
                    position,
                    paused,
                    at,
                },
                able,
                length,
                // Jellyfin counts the seconds itself while a player loads.
                exact: false,
                fine: false,
            });
            Playback {
                own,
                paused,
                idle: false,
                session,
                seat: Seat::Jellyfin(place),
            }
        });
        Some(read.collect())
    }

    /// The episode a reading is of.
    fn recognize(&self, reading: Reading) -> Option<Episode> {
        let known = &self.known;
        let now = known.recognize(reading, &self.odb, &self.relations, &self.cases);
        episode_of(&now)
    }

    /// What a host who shared nothing yet shares.
    #[cfg(test)]
    fn share(&self) -> Shown {
        self.share_from(&mut None)
    }

    /// What a host shares, from the player they shared last while it is there.
    #[cfg(test)]
    fn share_from(&self, session: &mut Option<String>) -> Shown {
        self.shared(session).0
    }

    /// What a host shares, from the player they shared last while it is there, and that
    /// playback as they see it themselves.
    fn shared(&self, session: &mut Option<String>) -> (Shown, Option<Own>) {
        let Some(playbacks) = self.read() else {
            return (Shown::Unreadable, None);
        };
        match shared_of(playbacks, session) {
            None => (Shown::Nothing, None),
            Some(Playback { own: None, .. }) => (Shown::Unrecognized, None),
            Some(Playback {
                own, idle: true, ..
            }) => (Shown::Nothing, own),
            Some(Playback { own: Some(own), .. }) => {
                (Shown::Playing(own.moment.clone()), Some(own))
            }
        }
    }

    /// Does what the host pressed, on the player they share.
    fn press(&self, session: &mut Option<String>, command: Command) -> Pressed {
        match self.read().and_then(|read| shared_of(read, session)) {
            Some(playback) => self.pressed(&playback, command),
            None => Pressed::Failed,
        }
    }

    /// Does what the user pressed, in order. `None` when they pressed nothing, and what went
    /// wrong when something did.
    fn press_all(&self, session: &mut Option<String>, commands: &[Command]) -> Option<Pressed> {
        commands
            .iter()
            .map(|command| self.press(session, *command))
            .reduce(|before, now| match before {
                Pressed::Done => now,
                failed => failed,
            })
    }

    /// What the user watches alone: what they watched last while it plays, or else what does.
    fn alone(&self, session: &mut Option<String>) -> Option<Own> {
        let playbacks = self.read()?;
        let last = playbacks
            .iter()
            .find(|playback| Some(&playback.session) == session.as_ref());
        let plays = playbacks.iter().any(|playback| !playback.paused);
        if last.is_some_and(|last| last.paused) && plays {
            *session = None;
        }
        shared_of(playbacks, session)?.own
    }

    fn pressed(&self, playback: &Playback, command: Command) -> Pressed {
        let able = |own: &Own| takes(own, command);
        if !playback.own.as_ref().is_some_and(able) {
            return Pressed::Failed;
        }
        match self.give(&playback.session, &playback.seat, command) {
            Some(true) => Pressed::Done,
            Some(false) => Pressed::NoEpisode,
            None => Pressed::Failed,
        }
    }

    /// Brings what a host shares where a guest wished, on the same episode only. `false` when it
    /// could not be done.
    fn lead(&self, session: &mut Option<String>, wish: &Moment) -> bool {
        let shared = self.read().and_then(|read| shared_of(read, session));
        let Some(Playback {
            own: Some(own),
            session,
            seat,
            ..
        }) = shared
        else {
            return false;
        };
        own.able.follows()
            && own.moment.episode.same(&wish.episode)
            && self.send(&session, &seat, bring(&own, wish, Instant::now()))
    }

    /// Gives the user's own player its commands, in order. `false` at the first one refused.
    fn send(&self, session: &str, seat: &Seat, commands: Vec<Command>) -> bool {
        commands
            .into_iter()
            .all(|command| self.give(session, seat, command).is_some())
    }

    /// Gives the user's own player one command. `None` when it was refused, and `false` for an
    /// episode that is not beside this one.
    fn give(&self, session: &str, seat: &Seat, command: Command) -> Option<bool> {
        match seat {
            Seat::Jellyfin(place) => self.jellyfin.as_ref()?.give(session, place, command),
            Seat::Player(video) => tell_player(&**self.players.as_ref()?, video, command),
            Seat::Page(page) => self.pages.as_ref()?.give(page, command),
        }
    }

    /// Reads the user's playback once and brings it to the host's, when it has to and may be.
    #[cfg(test)]
    fn follow(&self, pace: &Mutex<Pace>, host: Option<&Moment>) -> Standing {
        locked(pace).host = host.cloned();
        self.follow_once(pace).0
    }

    /// Does what a guest pressed. The next reading takes it for what they did in their player.
    fn press_following(&self, pace: &Mutex<Pace>, order: Command) -> Option<Pressed> {
        match self.follow_or_press(pace, Some(order)) {
            Followed::Pressed(pressed) => Some(pressed),
            Followed::Stands(..) => Some(Pressed::Failed),
        }
    }

    /// Reads the user's playback once and brings it to the host's, when it has to and may be. The
    /// second value says whether it was told something.
    fn follow_once(&self, pace: &Mutex<Pace>) -> (Standing, bool) {
        match self.follow_or_press(pace, None) {
            Followed::Stands(standing, told) => (standing, told),
            Followed::Pressed(_) => (Standing::default(), false),
        }
    }

    /// Reads the user's playback once, and does `order` or else what following the host takes.
    fn follow_or_press(&self, pace: &Mutex<Pace>, order: Option<Command>) -> Followed {
        let Some(mut playbacks) = self.read() else {
            let mut pace = locked(pace);
            pace.missed += 1;
            let standing = match pace.missed <= MISSES {
                true => pace.standing,
                false => {
                    pace.own = None;
                    Standing::NothingPlaying
                }
            };
            return Followed::Stands(standing, false);
        };
        let (standing, commands, session, seat) = {
            let mut pace = locked(pace);
            let host = pace.host.clone();
            let host = host.as_ref();
            pace.missed = 0;
            let last = pace.session.take();
            // The one on the host's episode, the one followed so far, then one that plays.
            playbacks.sort_by_key(|playback| {
                let same = playback
                    .own
                    .as_ref()
                    .zip(host)
                    .is_some_and(|(own, host)| own.moment.episode.same(&host.episode));
                let followed = last.as_ref() == Some(&playback.session);
                (!same, !followed, playback.paused)
            });
            let Some(playback) = playbacks.into_iter().next() else {
                pace.own = None;
                pace.standing = pace.follower.step(host, None, Instant::now()).0;
                return Followed::Stands(pace.standing, false);
            };
            pace.own.clone_from(&playback.own);
            if last.is_some_and(|last| last != playback.session) {
                let own = playback.own.as_ref().map(|own| &own.moment);
                pace.follower.change_player(own);
            }
            pace.session = Some(playback.session.clone());
            if let Some(order) = order.filter(|_| !pace.over) {
                let pressed = self.pressed(&playback, order);
                if let (Command::Seek(to), Pressed::Done) = (order, pressed) {
                    pace.follower.meant(to, Instant::now());
                }
                return Followed::Pressed(pressed);
            }
            if playback.idle {
                pace.standing = pace.follower.step(host, None, Instant::now()).0;
                return Followed::Stands(pace.standing, false);
            }
            if playback.own.is_none() && host.is_some() {
                // It may be the same episode, but nothing says so.
                pace.standing = Standing::OtherEpisode;
                return Followed::Stands(pace.standing, false);
            }
            let (standing, commands) =
                pace.follower
                    .step(host, playback.own.as_ref(), Instant::now());
            pace.standing = standing;
            if pace.over {
                return Followed::Stands(standing, false);
            }
            (standing, commands, playback.session, playback.seat)
        };
        let told = !commands.is_empty();
        match self.send(&session, &seat, commands) {
            true => Followed::Stands(standing, told),
            false => Followed::Stands(Standing::NoControl, false),
        }
    }
}

impl OwnJellyfin {
    /// Gives the player of `session` one command. `None` when Jellyfin refused it, and `false`
    /// for an episode the library does not have.
    fn give(&self, session: &str, place: &EpisodePlace, command: Command) -> Option<bool> {
        let client = self.client.lock().unwrap_or_else(PoisonError::into_inner);
        let (settings, key) = (&self.settings, &self.api_key);
        let tell = |command| {
            client
                .command(settings, key, session, command)
                .map(|()| true)
        };
        match command {
            Command::Pause => tell(PlaystateCommand::Pause),
            Command::Resume => tell(PlaystateCommand::Unpause),
            Command::Seek(position) => tell(PlaystateCommand::Seek(position)),
            Command::Skip(way) => {
                let to = match way {
                    Way::Previous => Neighbour::Previous,
                    Way::Next => Neighbour::Next,
                };
                client.skip(settings, key, session, place, to)
            }
        }
        .inspect_err(|error| log::warn!("together: Jellyfin refused a command ({error})"))
        .ok()
    }
}

/// Whether a player can be told that.
fn takes(own: &Own, command: Command) -> bool {
    match command {
        Command::Pause | Command::Resume => own.able.toggle,
        Command::Seek(_) => own.able.seek,
        Command::Skip(way) => own.able.skips(way),
    }
}

/// Gives a media player one command. `None` when it could not be done, and `false` when no file
/// is beside this one.
fn tell_player(players: &dyn Players, video: &OpenVideo, command: Command) -> Option<bool> {
    let order = match command {
        Command::Pause => Order::Pause,
        Command::Resume => Order::Resume,
        Command::Seek(position) => Order::Seek(position),
        Command::Skip(Way::Previous) => Order::Previous,
        Command::Skip(Way::Next) => Order::Next,
    };
    match (players.order(video, order), command) {
        (Ok(()), _) => Some(true),
        (Err(OrderError::NoNeighbour | OrderError::NotAble), Command::Skip(_)) => Some(false),
        (Err(error), _) => {
            log::warn!("together: a media player refused a command ({error})");
            None
        }
    }
}

/// The playback a host shares among theirs: the one they shared last while it is there, unless it
/// is paused and the same episode goes on in another player, and else the first that plays.
fn shared_of(playbacks: Vec<Playback>, session: &mut Option<String>) -> Option<Playback> {
    let last = playbacks
        .iter()
        .position(|playback| Some(&playback.session) == session.as_ref());
    let moved = last.and_then(|last| {
        let left = playbacks[last]
            .own
            .as_ref()
            .filter(|own| own.moment.paused)?;
        playbacks.iter().position(|playback| {
            let own = playback.own.as_ref();
            own.is_some_and(|own| {
                !own.moment.paused && own.moment.episode.same(&left.moment.episode)
            })
        })
    });
    let place = moved.or(last).unwrap_or_default();
    let shared = playbacks.into_iter().nth(place)?;
    *session = Some(shared.session.clone());
    Some(shared)
}

/// The time of the episode a wish is about, as a clock reads it.
fn time_of(wish: &Moment) -> String {
    let seconds = wish.position.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// The episode as it can be shared, or `None` when only the user's library knows it.
fn episode_of(now: &TetoNow) -> Option<Episode> {
    let ids = AnimeIds {
        mal: now.mal_id,
        anilist: now.anilist_id,
        anidb: now.anidb_id,
        nautiljon: None,
    };
    Episode::new(
        &ids,
        // The offline database's title, never the library's.
        now.resolved_title.as_deref(),
        now.season,
        now.episode,
        now.local_episode.unwrap_or(now.episode),
        now.is_movie,
    )
}

fn locked<T>(shared: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The message that says why a guest is out.
fn end_key(end: End) -> &'static str {
    match end {
        End::Unreachable => "toast-together-unreachable",
        End::LinkRefused => "toast-together-link-refused",
        End::Lost => "toast-together-lost",
        End::Confused => "toast-together-confused",
        End::Told(Farewell::Refused) => "toast-together-refused",
        End::Told(Farewell::Removed) => "toast-together-put-out",
        End::Told(Farewell::Ended) => "toast-together-host-ended",
        End::Told(Farewell::Expired) => "toast-together-expired",
        End::Told(Farewell::Full) => "toast-together-host-full",
    }
}

/// Opens the session itself, then the way to it from the internet: the router never sends anyone
/// where nothing listens, and sends nobody any more when this fails.
async fn open_door(
    address: PrivateAddr,
    port: u16,
    internet: Option<Internet>,
    name: Name,
    limits: Limits,
) -> Result<(Host, Option<Route>), Unopened> {
    let (public, router) = match internet {
        None => {
            let host = Host::open_on(address, port, name, limits).await;
            return Ok((host.map_err(Unopened::Here)?, None));
        }
        Some(Internet::ByHand(public)) => (public, None),
        Some(Internet::ByRouter) => {
            let router = Router::find(address).await.map_err(Unopened::Router)?;
            match router.beyond() {
                Beyond::Internet(public) => (public, Some(router)),
                beyond => return Err(Unopened::Beyond(beyond)),
            }
        }
    };
    let host = Host::open_to_internet(address, port, public, name, limits).await;
    let host = host.map_err(Unopened::Here)?;
    let route = match router {
        Some(router) => Some(router.open(port).await.map_err(Unopened::Router)?),
        None => None,
    };
    Ok((host, route))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener};
    use std::sync::atomic::{AtomicBool, Ordering};
    use teto_core::domain::odb::OdbEntry;
    use teto_core::domain::site::{CompiledSite, RuleTarget, SiteId, SiteRule, TrackingSite};
    use teto_core::platform::browsers::{BrowserScan, BrowserWindow, MediaSession, MediaState};
    use teto_core::platform::players::Abilities;

    use crate::pages::Browsers;

    /// A Jellyfin with one player, which obeys the commands it is sent.
    struct Server {
        address: SocketAddr,
        player: Arc<Mutex<Player>>,
        over: Arc<AtomicBool>,
    }

    struct Player {
        user: &'static str,
        series: &'static str,
        episode: u32,
        seconds: f64,
        since: Instant,
        paused: bool,
        obeys: bool,
        /// Every request that is not a reading.
        commands: Vec<String>,
    }

    const KEY: &str = "secret-token-123";
    const SERIES: &str = "Some Show";

    impl Player {
        fn position(&self) -> f64 {
            match self.paused {
                true => self.seconds,
                false => self.seconds + self.since.elapsed().as_secs_f64(),
            }
        }

        fn sessions(&self) -> String {
            serde_json::json!([{
                "Id": "session-9",
                "UserId": "user-9",
                "UserName": self.user,
                "DeviceName": "Living room",
                "ServerId": "server-9",
                "SupportsRemoteControl": true,
                "PlayState": {
                    "PositionTicks": self.position() * 10_000_000.,
                    "IsPaused": self.paused,
                },
                "NowPlayingItem": {
                    "Id": "item-9",
                    "Type": "Episode",
                    "SeriesName": self.series,
                    "SeriesId": "series-9",
                    "Path": "/library/file-9.mkv",
                    "ParentIndexNumber": 1,
                    "IndexNumber": self.episode,
                    "RunTimeTicks": 14_400_000_000u64,
                    "Tags": ["anime"],
                },
            }])
            .to_string()
        }

        fn obey(&mut self, line: &str) {
            self.commands.push(line.to_owned());
            if !self.obeys {
                return;
            }
            self.seconds = self.position();
            self.since = Instant::now();
            let play = "POST /Sessions/session-9/Playing?playCommand=PlayNow&itemIds=";
            if let Some(item) = line.strip_prefix(play) {
                match item.split(' ').next() {
                    Some("item-8") => self.episode -= 1,
                    Some("item-10") => self.episode += 1,
                    item => panic!("another item than a neighbour: {item:?}"),
                }
                (self.seconds, self.paused) = (0., false);
                return;
            }
            let order = line
                .strip_prefix("POST /Sessions/session-9/Playing/")
                .and_then(|rest| rest.split(' ').next())
                .expect("a command for the user's own session");
            match order.split_once('=') {
                Some(("Seek?seekPositionTicks", ticks)) => {
                    self.seconds = ticks.parse::<f64>().expect("ticks") / 10_000_000.;
                }
                _ if order == "Pause" => self.paused = true,
                _ if order == "Unpause" => self.paused = false,
                _ => panic!("another command than the three allowed: {order}"),
            }
        }
    }

    impl Server {
        fn start(user: &'static str, episode: u32, seconds: f64) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("a listener");
            listener.set_nonblocking(true).expect("non-blocking");
            let server = Self {
                address: listener.local_addr().expect("its address"),
                player: Arc::new(Mutex::new(Player {
                    user,
                    series: SERIES,
                    episode,
                    seconds,
                    since: Instant::now(),
                    paused: false,
                    obeys: true,
                    commands: Vec::new(),
                })),
                over: Arc::default(),
            };
            let (player, over) = (server.player.clone(), server.over.clone());
            std::thread::spawn(move || {
                while !over.load(Ordering::Relaxed) {
                    let Ok((mut stream, _)) = listener.accept() else {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    };
                    let _ = stream.set_nonblocking(false);
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                    let mut request = Vec::new();
                    let mut buffer = [0u8; 1024];
                    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                        match stream.read(&mut buffer) {
                            Ok(0) | Err(_) => break,
                            Ok(read) => request.extend_from_slice(&buffer[..read]),
                        }
                    }
                    let request = String::from_utf8_lossy(&request).into_owned();
                    let line = request.lines().next().unwrap_or_default();
                    let mut player = player.lock().expect("the player");
                    let body = match line.split(' ').next() {
                        Some("GET") if line.starts_with("GET /Sessions?") => player.sessions(),
                        Some("GET") if line.starts_with("GET /Shows/series-9/") => {
                            let items = ["item-8", "item-9", "item-10"];
                            // The series ends at episode 5.
                            let last = 2 + usize::from(player.episode < 5);
                            let near = items[..last].iter();
                            let near: Vec<_> =
                                near.map(|id| serde_json::json!({ "Id": id })).collect();
                            serde_json::json!({ "Items": near }).to_string()
                        }
                        Some("GET") => "{}".to_owned(),
                        _ => {
                            assert!(!line.contains(KEY));
                            player.obey(line);
                            String::new()
                        }
                    };
                    drop(player);
                    let answer = format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(answer.as_bytes());
                }
            });
            server
        }

        fn player(&self) -> std::sync::MutexGuard<'_, Player> {
            self.player.lock().expect("the player")
        }

        /// What the app of `user` reads and controls there.
        fn own(&self, user: &str) -> OwnPlayer {
            OwnPlayer {
                jellyfin: Some(OwnJellyfin {
                    client: Arc::new(Mutex::new(JellyfinClient::new())),
                    settings: JellyfinSettings {
                        enabled: true,
                        server_url: format!("http://{}", self.address),
                        user_filter: user.to_owned(),
                        ..JellyfinSettings::default()
                    },
                    api_key: KEY.to_owned(),
                }),
                players: None,
                mpv_rules: MpvRules::default(),
                pages: None,
                odb: Some(Arc::new(OfflineDb::from_entries(vec![OdbEntry {
                    mal_id: Some(10),
                    anilist_id: Some(20),
                    anidb_id: Some(30),
                    title: "The Public Title".to_owned(),
                    synonyms: vec![SERIES.to_owned()],
                    kind: "TV".to_owned(),
                    episodes: Some(12),
                    year: Some(2020),
                    season: None,
                    related: Vec::new(),
                }]))),
                relations: Some(Arc::new(RelationsDb::parse(""))),
                cases: Arc::default(),
                known: Known::default(),
            }
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            self.over.store(true, Ordering::Relaxed);
        }
    }

    fn moment(shown: Shown) -> Moment {
        match shown {
            Shown::Playing(moment) => moment,
            other => panic!("nothing to share: {other:?}"),
        }
    }

    #[test]
    fn only_the_public_name_of_a_recognized_episode_of_the_user_is_shared() {
        let server = Server::start("Alice", 3, 600.);
        let shared = moment(server.own("alice").share());
        assert_eq!(shared.episode.title(), Some("The Public Title"));
        assert_eq!((shared.episode.season(), shared.episode.number()), (1, 3));
        let position = shared.position.as_secs_f64();
        assert!((600. ..605.).contains(&position), "{position}");

        // Someone else's playback on the same server is neither shared nor followed.
        let bob = server.own("Bob");
        assert_eq!(bob.share(), Shown::Nothing);
        let pace = Mutex::default();
        assert_eq!(bob.follow(&pace, Some(&shared)), Standing::NothingPlaying);

        // A file no database knows has only a private name.
        server.player().series = "holiday video 2024";
        assert_eq!(server.own("Alice").share(), Shown::Unrecognized);
        let alice = server.own("Alice");
        assert_eq!(alice.follow(&pace, Some(&shared)), Standing::OtherEpisode);
        assert!(server.player().commands.is_empty());

        let gone = server.own("Alice");
        drop(server);
        std::thread::sleep(Duration::from_millis(50));
        assert_eq!(gone.share(), Shown::Unreadable);
    }

    #[test]
    fn a_remembered_episode_is_recognized_again_once_its_base_changes() {
        let server = Server::start("Ann", 3, 600.);
        let mut ann = server.own("Ann");
        let base = ann.odb.take();
        assert_eq!(ann.share(), Shown::Unrecognized);
        ann.odb = base;
        assert_eq!(moment(ann.share()).episode.number(), 3);
        server.player().episode = 4;
        assert_eq!(moment(ann.share()).episode.number(), 4);
    }

    #[test]
    fn another_episode_is_never_controlled() {
        let host = moment(Server::start("Host", 3, 600.).own("Host").share());
        let server = Server::start("Ann", 4, 0.);
        let (ann, pace) = (server.own("Ann"), Mutex::default());
        for _ in 0..5 {
            assert_eq!(ann.follow(&pace, Some(&host)), Standing::OtherEpisode);
        }
        assert_eq!(ann.follow(&pace, None), Standing::NothingPlaying);
        assert!(server.player().commands.is_empty());
    }

    #[test]
    fn what_was_waited_for_is_still_news_and_is_given_once() {
        let runtime = Io::new().expect("tokio");
        let (sender, receiver) = watch::channel(0);
        let mut news = News::of(receiver);
        assert_eq!(news.take(), None);
        sender.send_replace(1);
        runtime.handle().block_on(news.changed());
        assert_eq!(news.take(), Some(1));
        assert_eq!(news.take(), None);
        sender.send_replace(2);
        assert_eq!(news.take(), Some(2));
    }

    #[test]
    fn a_granted_wish_moves_the_host_there_on_the_same_episode_only() {
        let server = Server::start("Host", 3, 600.);
        let host = server.own("Host");
        let shared = moment(host.share());
        let wish = Moment {
            position: Duration::from_secs(754),
            paused: true,
            ..shared
        };
        let mut session = None;
        assert!(host.lead(&mut session, &wish));
        {
            let player = server.player();
            assert!(player.paused);
            assert_eq!(player.position(), 754.);
        }
        // Already there: nothing more is sent.
        let given = server.player().commands.len();
        assert!(host.lead(&mut session, &wish));
        assert_eq!(server.player().commands.len(), given);

        // Not past the end, not for someone else's playback, and not on another episode.
        let far = Moment {
            position: Duration::from_secs(80_000),
            ..wish.clone()
        };
        assert!(host.lead(&mut session, &far));
        assert_eq!(server.player().position(), 1435.);
        let given = server.player().commands.len();
        assert!(!server.own("Bob").lead(&mut None, &wish));
        server.player().episode = 4;
        assert!(!host.lead(&mut session, &wish));
        assert_eq!(server.player().commands.len(), given);
    }

    fn playback(session: &str, number: u32, paused: bool) -> Playback {
        let ids = AnimeIds {
            mal: Some(10),
            ..AnimeIds::default()
        };
        let moment = Moment {
            episode: Episode::new(&ids, None, 1, number, number, false).expect("an episode"),
            position: Duration::from_secs(60),
            paused,
            at: Instant::now(),
        };
        Playback {
            own: Some(Own {
                moment,
                able: Able::all(true),
                length: None,
                exact: true,
                fine: false,
            }),
            paused,
            idle: false,
            session: session.to_owned(),
            seat: Seat::Jellyfin(EpisodePlace::default()),
        }
    }

    #[test]
    fn a_host_shares_one_player_and_not_the_other_ones_of_the_account() {
        let mut session = None;
        let mut shared = |playbacks: Vec<Playback>| {
            shared_of(playbacks, &mut session).map(|playback| playback.session)
        };
        let study = |paused| playback("study", 3, paused);
        let other = |number| playback("other", number, false);
        assert_eq!(
            shared(vec![study(false), other(7)]).as_deref(),
            Some("study")
        );
        // Paused, it comes after the one that plays: it is still the one that is shared.
        assert_eq!(
            shared(vec![other(7), study(true)]).as_deref(),
            Some("study")
        );
        // The same episode taken up on another player is the host who moved.
        assert_eq!(
            shared(vec![other(3), study(true)]).as_deref(),
            Some("other")
        );
        assert_eq!(shared(vec![study(false)]).as_deref(), Some("study"));
        assert_eq!(shared(Vec::new()), None);
    }

    #[test]
    fn a_guest_who_leaves_or_changes_player_is_not_commanded() {
        let host = moment(Server::start("Host", 3, 600.).own("Host").share());
        let server = Server::start("Ann", 3, 0.);
        let (ann, pace) = (server.own("Ann"), Mutex::<Pace>::default());
        locked(&pace).over = true;
        ann.follow(&pace, Some(&host));
        assert!(server.player().commands.is_empty());

        let pace = Mutex::new(Pace {
            session: Some("the phone that was closed".to_owned()),
            ..Pace::default()
        });
        server.player().paused = true;
        for _ in 0..3 {
            assert_eq!(ann.follow(&pace, Some(&host)), Standing::OnTheirOwn);
        }
        assert!(server.player().commands.is_empty());
        assert!(locked(&pace).follower.wish().is_none());
    }

    #[test]
    fn a_wish_far_from_the_host_is_not_called_a_pause() {
        let shown = |position: u64, paused| {
            let mut own = playback("s", 3, paused).own.expect("a playback");
            own.moment.position = Duration::from_secs(position);
            own.moment
        };
        let host = Shown::Playing(shown(600, false));
        assert_eq!(WishKind::of(&shown(598, true), &host), WishKind::Pause);
        assert_eq!(
            WishKind::of(&shown(1200, true), &host),
            WishKind::MoveAndPause
        );
        assert_eq!(WishKind::of(&shown(1200, false), &host), WishKind::Move);
    }

    #[test]
    fn a_player_that_ignores_a_command_is_not_flooded_with_it() {
        let host = moment(Server::start("Host", 3, 600.).own("Host").share());
        let server = Server::start("Ann", 3, 0.);
        server.player().obeys = false;
        let (ann, pace) = (server.own("Ann"), Mutex::default());
        for _ in 0..10 {
            assert_eq!(ann.follow(&pace, Some(&host)), Standing::Adjusting);
        }
        assert_eq!(server.player().commands.len(), 1);
    }

    #[test]
    fn a_pause_pressed_by_a_guest_is_theirs_and_so_a_wish_for_everyone() {
        let host = moment(Server::start("Host", 3, 600.).own("Host").share());
        let server = Server::start("Ann", 3, 600.);
        let (ann, pace) = (server.own("Ann"), Mutex::default());
        assert_eq!(ann.follow(&pace, Some(&host)), Standing::InStep);
        let pressed = ann.press_following(&pace, Command::Pause);
        assert_eq!(pressed, Some(Pressed::Done));
        assert!(server.player().paused);
        assert_eq!(ann.follow(&pace, Some(&host)), Standing::OnTheirOwn);
        let wish = locked(&pace).follower.wish().expect("a wish");
        assert!(wish.moment.paused);
    }

    #[test]
    fn a_host_who_skips_takes_the_guests_to_the_same_episode() {
        let (host_server, server) = (
            Server::start("Host", 3, 600.),
            Server::start("Ann", 3, 600.),
        );
        let (host, ann) = (host_server.own("Host"), server.own("Ann"));
        let pace = Mutex::default();
        let mut session = None;
        let shared = |session: &mut Option<String>| moment(host.share_from(session));
        let step = |now: Moment| ann.follow(&pace, Some(&now));
        assert_eq!(step(shared(&mut session)), Standing::InStep);

        let next = Command::Skip(Way::Next);
        assert_eq!(host.press(&mut session, next), Pressed::Done);
        assert_eq!(host_server.player().episode, 4);
        assert_eq!(step(shared(&mut session)), Standing::Adjusting);
        assert_eq!(server.player().episode, 4);
        assert_eq!(step(shared(&mut session)), Standing::InStep);

        // Nothing comes after the last one, and nobody moves.
        assert_eq!(host.press(&mut session, next), Pressed::Done);
        assert_eq!(host.press(&mut session, next), Pressed::NoEpisode);
        assert_eq!(host_server.player().episode, 5);
    }

    /// A media player with the episodes of one folder.
    struct Playlist(Mutex<OpenVideo>, Mutex<Vec<Order>>);

    impl Playlist {
        fn at(episode: u32, seconds: u64) -> Arc<Self> {
            let video = OpenVideo::stand_in(
                "mpv",
                &Self::file(episode),
                Duration::from_secs(seconds),
                Duration::from_secs(1440),
            );
            Arc::new(Self(Mutex::new(video), Mutex::default()))
        }

        fn file(episode: u32) -> String {
            format!("/home/me/Videos/[Group] {SERIES} - {episode:02} (1080p).mkv")
        }

        fn own(self: &Arc<Self>, databases: OwnPlayer) -> OwnPlayer {
            let players: Arc<dyn Players> = self.clone();
            OwnPlayer {
                jellyfin: None,
                players: Some(players),
                ..databases
            }
        }
    }

    impl Players for Playlist {
        fn scan(&self) -> Result<Vec<OpenVideo>, teto_core::platform::players::ScanError> {
            Ok(vec![locked(&self.0).clone()])
        }

        fn order(&self, _: &OpenVideo, order: Order) -> Result<(), OrderError> {
            use teto_core::platform::players::PlayerState;

            locked(&self.1).push(order);
            let mut video = locked(&self.0);
            match order {
                Order::Pause => video.state = PlayerState::Paused,
                Order::Resume => video.state = PlayerState::Playing,
                Order::Seek(position) => video.position = Some(position),
                Order::Next => {
                    video.path = Some(Self::file(4).into());
                    video.position = Some(Duration::ZERO);
                }
                Order::Previous => return Err(OrderError::NoNeighbour),
            }
            Ok(())
        }
    }

    #[test]
    fn a_guest_in_a_media_player_follows_a_host_on_jellyfin() {
        let server = Server::start("Host", 3, 600.);
        let host = server.own("Host");
        let mpv = Playlist::at(3, 0);
        let (ann, pace) = (mpv.own(server.own("Ann")), Mutex::default());
        let step = || ann.follow(&pace, Some(&moment(host.share())));

        assert_eq!(step(), Standing::Adjusting);
        assert_eq!(step(), Standing::InStep);
        let place = locked(&mpv.0).position.expect("a position");
        assert!(place.as_secs().abs_diff(600) <= 1, "{place:?}");

        // On to the next file of the folder with them.
        assert_eq!(
            host.press(&mut None, Command::Skip(Way::Next)),
            Pressed::Done
        );
        assert_eq!(step(), Standing::Adjusting);
        assert_eq!(locked(&mpv.1).last(), Some(&Order::Next));
        assert_eq!(step(), Standing::InStep);
    }

    /// A browser with one page of the user's site, whose video obeys.
    struct Tab(
        Mutex<(BrowserWindow, Option<MediaSession>)>,
        Mutex<Vec<String>>,
        /// Whether its address bar refuses to be written.
        bool,
    );

    impl Tab {
        const PAGE: &str = "https://example.com/some-show/some-show-03-vf/";
        const TITLE: &str = "Some Show Episode 3";

        fn media(title: &str, seconds: u64) -> MediaSession {
            let every = Abilities {
                pause: true,
                resume: true,
                seek: true,
                ..Abilities::default()
            };
            MediaSession {
                title: title.to_owned(),
                address: None,
                state: MediaState::Playing,
                position: Some(Duration::from_secs(seconds)),
                duration: Some(Duration::from_secs(1440)),
                told: None,
                app: "browser".to_owned(),
                browser: Some("Browser".to_owned()),
                can: every,
            }
        }

        fn at(seconds: u64) -> Arc<Self> {
            let media = Self::media(Self::TITLE, seconds);
            let window = BrowserWindow {
                title: format!("{} - Example", Self::TITLE),
                address: Some(Self::PAGE.to_owned()),
                // Another tab may be what is heard.
                audible: Some(true),
                browser: "Browser".to_owned(),
                handle: Some(1),
            };
            Arc::new(Self(
                Mutex::new((window, Some(media))),
                Mutex::default(),
                false,
            ))
        }

        fn show(&self, to: &str) {
            locked(&self.1).push(to.to_owned());
            let (window, media) = &mut *locked(&self.0);
            window.address = Some(to.to_owned());
            window.title = window.title.replace('3', "4");
            *media = None;
        }

        fn own(self: &Arc<Self>, databases: OwnPlayer) -> OwnPlayer {
            let site = TrackingSite {
                id: SiteId(1),
                name: "Example".to_owned(),
                address: "example.com".to_owned(),
                enabled: true,
                rules: vec![SiteRule {
                    target: RuleTarget::Title,
                    pattern: r"^(?<title>.+?) Episode (?<episode>\d+)".to_owned(),
                }],
            };
            let browsers: Arc<dyn Browsers> = self.clone();
            OwnPlayer {
                jellyfin: None,
                pages: Some(OwnPages {
                    browsers,
                    sites: vec![Arc::new(CompiledSite::new(site).expect("a site"))],
                    memory: Arc::default(),
                }),
                ..databases
            }
        }

        fn video(&self, change: impl FnOnce(&mut MediaSession)) {
            change(locked(&self.0).1.as_mut().expect("a video"));
        }
    }

    impl Browsers for Tab {
        fn scan(&self) -> Result<BrowserScan, teto_core::platform::browsers::ScanError> {
            let (window, media) = locked(&self.0).clone();
            Ok(BrowserScan {
                windows: vec![window],
                media: media.into_iter().collect(),
                ..BrowserScan::default()
            })
        }

        fn order(&self, _: &MediaSession, order: Order) -> Result<(), OrderError> {
            locked(&self.1).push(format!("{order:?}"));
            self.video(|video| match order {
                Order::Pause => video.state = MediaState::Paused,
                Order::Resume => video.state = MediaState::Playing,
                Order::Seek(to) => video.position = Some(to),
                Order::Next | Order::Previous => panic!("a page's own next is anything"),
            });
            Ok(())
        }

        fn go(&self, _: &BrowserWindow, to: &str) -> Result<(), OrderError> {
            if self.2 {
                return Err(OrderError::Refused);
            }
            self.show(to);
            Ok(())
        }

        fn open(&self, window: Option<&BrowserWindow>, to: &str) -> Result<(), OrderError> {
            assert!(self.2, "the tab itself is changed");
            assert!(window.is_some(), "in the same browser");
            self.show(to);
            Ok(())
        }
    }

    #[test]
    fn a_page_of_a_site_leads_and_follows_like_a_player() {
        let server = Server::start("Host", 3, 600.);
        let host = server.own("Host");
        let tab = Tab::at(100);
        let (ann, pace) = (tab.own(server.own("Ann")), Mutex::default());
        let now = moment(host.share());
        assert_eq!(ann.follow(&pace, Some(&now)), Standing::Adjusting);
        assert_eq!(
            ann.follow(&pace, Some(&moment(host.share()))),
            Standing::InStep
        );
        assert!(matches!(&locked(&tab.1)[..], [seek] if seek.starts_with("Seek")));

        // It leads as well, and shares the episode without its page.
        let mut session = None;
        let shared = moment(ann.share_from(&mut session));
        assert_eq!(shared.episode.title(), Some("The Public Title"));
        let wish = Moment {
            paused: true,
            position: Duration::from_secs(700),
            ..shared
        };
        assert!(ann.lead(&mut session, &wish));
        let led = moment(ann.share_from(&mut session));
        assert!(led.paused && led.position == Duration::from_secs(700));

        // The episode beside is the same address with another number, in the same tab. Nothing is
        // pressed there: the user starts it.
        locked(&tab.1).clear();
        let next = Command::Skip(Way::Next);
        assert_eq!(ann.press(&mut session, next), Pressed::Done);
        let there = "https://example.com/some-show/some-show-04-vf/";
        assert_eq!(*locked(&tab.1), [there]);
        assert_eq!(
            ann.share_from(&mut session),
            Shown::Nothing,
            "nothing plays"
        );
        locked(&tab.0).1 = Some(Tab::media("Some Show Episode 4", 5));
        assert_eq!(moment(ann.share_from(&mut session)).episode.number(), 4);
    }

    #[test]
    fn an_episode_gets_a_tab_of_its_own_when_the_page_cannot_be_changed() {
        let server = Server::start("Host", 3, 600.);
        let mut tab = Arc::into_inner(Tab::at(100)).expect("one owner");
        tab.2 = true;
        let tab = Arc::new(tab);
        let ann = tab.own(server.own("Ann"));
        let next = Command::Skip(Way::Next);
        assert_eq!(ann.press(&mut None, next), Pressed::Done);
        let there = "https://example.com/some-show/some-show-04-vf/";
        assert_eq!(*locked(&tab.1), ["Pause", there]);
    }

    #[test]
    fn a_tab_whose_video_gave_its_place_to_another_tab_only_changes_episode() {
        let server = Server::start("Host", 3, 600.);
        let tab = Tab::at(100);
        let ann = tab.own(server.own("Ann"));
        let mut session = None;
        assert!(ann.alone(&mut session).is_some());

        // Another tab of the browser plays, and this one is in front again: nothing says where
        // its video is, but it was read.
        locked(&tab.0).1 = Some(MediaSession {
            title: "Something else".to_owned(),
            ..Tab::media("", 20)
        });
        let own = ann.alone(&mut session).expect("the page in front");
        assert_eq!(own.moment.position, Duration::from_secs(100));
        assert_eq!(own.length, Some(Duration::from_secs(1440)));
        assert_eq!(
            ann.share_from(&mut session),
            Shown::Nothing,
            "nobody follows it"
        );

        // Its video cannot be reached, and the other tab's is not taken for it. Its address can.
        assert!(own.moment.paused && own.able.next && own.able.previous);
        assert!(!own.able.toggle && !own.able.seek);
        locked(&tab.1).clear();
        for order in [Command::Resume, Command::Seek(Duration::from_secs(300))] {
            assert_eq!(ann.press(&mut session, order), Pressed::Failed);
        }
        assert!(locked(&tab.1).is_empty());
        let next = Command::Skip(Way::Next);
        assert_eq!(ann.press(&mut session, next), Pressed::Done);
    }

    #[test]
    fn an_advertisement_is_not_the_episode_and_a_doubtful_video_is_left_alone() {
        let server = Server::start("Host", 3, 600.);
        let tab = Tab::at(100);
        let ann = tab.own(server.own("Ann"));
        let length = |seconds| {
            tab.video(|video| video.duration = Some(Duration::from_secs(seconds)));
        };
        length(20);
        assert_eq!(ann.share(), Shown::Nothing, "before the episode");
        length(1440);
        assert!(matches!(ann.share(), Shown::Playing(_)));
        length(90);
        assert_eq!(ann.share(), Shown::Nothing, "in the middle of it");
        length(1440);

        // A page that cannot be moved is still paused, and nobody can be followed with it. One
        // whose address says nothing has no episode beside it.
        let able = || ann.alone(&mut None).map(|own| own.able).expect("a page");
        assert_eq!(able(), Able::all(true));
        tab.video(|video| video.can.seek = false);
        assert!(able().toggle && !able().seek && !able().follows());
        let address = locked(&tab.0)
            .0
            .address
            .replace("example.com/watch".to_owned());
        assert!(able().toggle && !able().next && !able().previous);
        locked(&tab.0).0.address = address;
        // One that does not say where it is can be paused, and nobody follows it.
        tab.video(|video| video.can.seek = true);
        let place = locked(&tab.0)
            .1
            .as_mut()
            .and_then(|video| video.position.take());
        assert!(able().toggle);
        assert_eq!(ann.share(), Shown::Nothing);
        tab.video(|video| video.position = place);
        // Another browser's video of that title is not this page's.
        tab.video(|video| {
            video.can.seek = true;
            video.browser = Some("Another".to_owned());
        });
        let mut session = None;
        assert_eq!(ann.share_from(&mut session), Shown::Nothing);
        locked(&tab.1).clear();
        ann.press(&mut session, Command::Pause);
        assert!(locked(&tab.1).is_empty(), "it is not told anything");
    }

    #[test]
    fn someone_alone_controls_what_plays_and_not_what_was_paused_long_ago() {
        let server = Server::start("Ann", 3, 600.);
        let mpv = Playlist::at(3, 60);
        let mut ann = mpv.own(server.own("Ann"));
        ann.jellyfin = server.own("Ann").jellyfin;
        server.player().paused = true;
        let mut session = None;
        let place = |own: Option<Own>| own.expect("something").moment.position.as_secs();
        assert_eq!(place(ann.alone(&mut session)), 60, "the one that plays");
        assert_eq!(
            ann.press_all(
                &mut session,
                &[Command::Pause, Command::Seek(Duration::from_secs(90))]
            ),
            Some(Pressed::Done)
        );
        assert_eq!(place(ann.alone(&mut session)), 90, "it stays the one");
        server.player().paused = false;
        assert!(place(ann.alone(&mut session)) >= 600, "another was started");
        assert_eq!(ann.press_all(&mut session, &[]), None);
    }

    #[test]
    fn a_host_in_a_media_player_shares_the_episode_and_never_the_file() {
        let server = Server::start("Host", 3, 0.);
        let mpv = Playlist::at(3, 60);
        let host = mpv.own(server.own("Host"));
        let shared = moment(host.share());
        assert_eq!(shared.episode.title(), Some("The Public Title"));
        assert_eq!(shared.position, Duration::from_secs(60));
        let told = serde_json::to_string(&shared.episode).expect("JSON");
        for private in ["mkv", "home", "Videos", "Group", "mpv", SERIES] {
            assert!(!told.contains(private), "{private}: {told}");
        }
        let mut session = None;
        let wish = Moment {
            paused: true,
            ..shared
        };
        assert!(host.lead(&mut session, &wish));
        assert!(moment(host.share()).paused);
        let back = Command::Skip(Way::Previous);
        assert_eq!(host.press(&mut session, back), Pressed::NoEpisode);

        // A player that does not say where it is would bring everyone back to the start.
        locked(&mpv.0).position = None;
        assert_eq!(host.share(), Shown::Nothing);
    }

    /// The whole way: the host's Jellyfin is read, sent over the encrypted session, and brings
    /// the guest's own Jellyfin to the same place.
    #[test]
    fn a_guest_follows_the_host_from_jellyfin_to_jellyfin() {
        let io = Io::new().expect("tokio");
        let host_server = Server::start("Host", 3, 600.);
        let guest_server = Server::start("Ann", 3, 10.);
        let (host_own, guest_own) = (host_server.own("Host"), guest_server.own("Ann"));

        let name = |text: &str| Name::new(text).expect("a name");
        let address = PrivateAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST)).expect("loopback");
        let runtime = io.handle();
        let host = runtime
            .block_on(Host::open_on(address, 0, name("Host"), Limits::default()))
            .expect("a session");
        let guest = {
            let _tokio = runtime.enter();
            Guest::join(host.link().expect("a link"), name("Ann"), Limits::default())
        };
        let wait = |ready: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !ready() {
                assert!(start.elapsed() < Duration::from_secs(5), "never came");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let people = host.people();
        wait(&|| people.borrow().len() == 1);
        let ann = people.borrow()[0].id;
        assert!(host.accept(ann));

        let visit = guest.visit();
        let heard = |wanted: &dyn Fn(&Moment) -> bool| {
            host.share(Some(moment(host_own.share())));
            let found = || match &*visit.borrow() {
                Visit::In { now: Some(now), .. } if wanted(now) => Some(now.clone()),
                _ => None,
            };
            wait(&|| found().is_some());
            found().expect("just waited for it")
        };
        let pace = Mutex::default();
        let now = heard(&|now| !now.paused);
        assert_eq!(guest_own.follow(&pace, Some(&now)), Standing::Adjusting);
        let standing = guest_own.follow(&pace, Some(&now));
        assert_eq!(standing, Standing::InStep);
        let apart = host_server.player().position() - guest_server.player().position();
        assert!(apart.abs() < 1., "{apart}");
        guest.report(standing);
        wait(&|| people.borrow()[0].place == Place::In(Standing::InStep));

        // The host pauses, and the cooldown of the first command is over.
        {
            let mut player = host_server.player();
            player.seconds = player.position();
            player.paused = true;
        }
        let now = heard(&|now| now.paused);
        std::thread::sleep(Duration::from_secs(6));
        guest_own.follow(&pace, Some(&now));
        assert!(guest_server.player().paused);

        // The user resumes on their own: they are left alone until they ask.
        guest_own.follow(&pace, Some(&now));
        {
            let mut player = guest_server.player();
            player.paused = false;
            player.since = Instant::now();
        }
        let given = guest_server.player().commands.len();
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(guest_own.follow(&pace, Some(&now)), Standing::OnTheirOwn);
        assert_eq!(guest_server.player().commands.len(), given);
        locked(&pace).follower.catch_up();
        assert_eq!(guest_own.follow(&pace, Some(&now)), Standing::Adjusting);
        assert!(guest_server.player().paused);

        // Nothing of either Jellyfin went into what the other side was told.
        let told = format!("{:?}", serde_json::to_string(&now.episode).expect("JSON"));
        for private in [
            "session-9",
            "user-9",
            "server-9",
            "item-9",
            "file-9",
            "Living",
            KEY,
            SERIES,
            "127.0.0.1",
        ] {
            assert!(!told.contains(private), "{private}: {told}");
        }
        assert!(
            host_server.player().commands.is_empty(),
            "the host is only read"
        );
    }
}
