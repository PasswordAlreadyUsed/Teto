//! Media players under Linux and FreeBSD.
//!
//! - MPRIS, on the session's D-Bus: a player publishes there what it plays, its state and its
//!   buttons. It is all that a Wayland session needs.
//! - `/proc`: the files held open by the user's own processes, for the programs of the list and
//!   for what they start (SMPlayer plays through an mpv of its own).
//! - X11: the titles of windows, for a player that says nothing else.
//!
//! No system tells which program makes a sound, so `audible` stays `None`.

use std::collections::HashMap;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy, fdo, proxy};
use zbus::names::BusName;
use zbus::proxy::CacheProperties;
use zbus::zvariant::{ObjectPath, OwnedValue, Value};

use super::control::{
    Abilities, Address, Connections, Order, OrderError, Reading, Remote, Target, Web, carry_out,
    connect, file_of_uri, streamed, uri_of_file,
};
use super::list::{Player, players};
use super::seen::Seen;
use super::{OpenVideo, ScanError};
use crate::domain::file_name::{MediaKind, media_kind};
use crate::platform::browsers::MediaState;
use crate::platform::browsers::linux::{
    Browsers, Desktop, PLAYER, PLAYER_PATH, PLAYER_PREFIX, application_dirs, installed_browsers,
    integer, micros, session_bus, text,
};

const ROOT: &str = "org.mpris.MediaPlayer2";
const TRACKS: &str = "org.mpris.MediaPlayer2.TrackList";
/// How long the installed browsers are kept before they are read again.
const BROWSERS_AGE: Duration = Duration::from_secs(300);
/// The process that stands on the bus for a Flatpak application.
const BUS_RELAY: &str = "xdg-dbus-proxy";
/// The state of a socket that waits for connections, in `/proc/net/tcp`.
const LISTENING: &str = "0A";

pub(super) struct Reader {
    bus: Option<Connection>,
    desktop: Option<Desktop>,
    browsers: Browsers,
    browsers_read: Option<Instant>,
}

impl Reader {
    pub(super) fn new() -> Self {
        Self {
            bus: None,
            desktop: None,
            browsers: Browsers::new(),
            browsers_read: None,
        }
    }

    pub(super) fn read(&mut self, connections: &Connections) -> Result<Vec<OpenVideo>, ScanError> {
        let mut found = running();
        self.published(&mut found);
        self.titled(&mut found);
        let mut videos: Vec<OpenVideo> = Vec::new();
        for video in found.into_iter().filter_map(|seen| seen.video(connections)) {
            // The same file seen through a player and through what plays it for the player.
            let twin = videos
                .iter_mut()
                .find(|other| other.path.is_some() && other.path == video.path);
            match twin {
                Some(other) if other.control.is_none() && video.control.is_some() => *other = video,
                Some(_) => {}
                None => videos.push(video),
            }
        }
        Ok(videos)
    }

    /// Adds what the players on the bus say.
    fn published(&mut self, found: &mut Vec<Seen>) {
        if self
            .browsers_read
            .is_none_or(|at| at.elapsed() >= BROWSERS_AGE)
        {
            self.browsers = installed_browsers(&application_dirs());
            self.browsers_read = Some(Instant::now());
        }
        if self.bus.is_none() {
            self.bus = session_bus();
        }
        let Some(bus) = self.bus.clone() else {
            return;
        };
        let names = fdo::DBusProxy::new(&bus)
            .ok()
            .and_then(|proxy| proxy.list_names().ok());
        let Some(names) = names else {
            // The bus is gone: the next scan connects again.
            self.bus = None;
            return;
        };
        for name in names.iter().map(|name| name.as_str()) {
            let Some(short) = name.strip_prefix(PLAYER_PREFIX) else {
                continue;
            };
            if let Some(published) = self.player(&bus, name, short) {
                join(found, published);
            }
        }
    }

    /// One player of the bus, unless it is a browser or it plays no video.
    fn player(&self, bus: &Connection, name: &str, short: &str) -> Option<Seen> {
        let process = process_of(bus, name);
        let program = process
            .and_then(program_of)
            .filter(|program| stem(program).as_deref() != Some(BUS_RELAY));
        let process = process.filter(|_| program.is_some());
        let root = proxy_of(bus, name, ROOT).ok()?;
        let entry: Option<String> = root.get_property("DesktopEntry").ok();
        let executable = program.as_deref().and_then(stem);
        // "mpv", or "firefox.instance_1_42".
        let instance = short.split('.').next().unwrap_or(short);
        let known_as = [executable.as_deref(), Some(instance), entry.as_deref()];
        let mut names = known_as.iter().flatten();
        if names.any(|name| self.browsers.contains_key(&name.to_lowercase())) {
            return None;
        }
        let known = known_as
            .iter()
            .flatten()
            .find_map(|name| player_named(name));
        let reading = Bus {
            proxy: proxy_of(bus, name, PLAYER).ok()?,
        }
        .reading()
        .ok()??;
        let video = reading
            .path
            .as_ref()
            .and_then(|path| media_kind(&path.file_name()?.to_string_lossy()))
            == Some(MediaKind::Video);
        // Music players are there too: one that is not in the list has to show a video file.
        if known.is_none() && !video {
            return None;
        }
        let shown = root.get_property::<String>("Identity").ok();
        Some(Seen {
            name: known
                .map(|player| player.name.clone())
                .or(shown)
                .unwrap_or_else(|| instance.to_owned()),
            known,
            process,
            program,
            session: Some((Address::Mpris(name.to_owned()), reading)),
            ..Seen::default()
        })
    }

    /// Adds the titles of the windows of the players of the list.
    fn titled(&mut self, found: &mut Vec<Seen>) {
        if self.desktop.is_none() {
            self.desktop = Desktop::connect();
        }
        let Some(windows) = self.desktop.as_ref().map(Desktop::windows) else {
            return;
        };
        let Ok(windows) = windows else {
            self.desktop = None;
            return;
        };
        for (title, classes) in windows {
            let Some(player) = classes.iter().find_map(|class| player_named(class)) else {
                continue;
            };
            let mut own = found
                .iter_mut()
                .filter(|seen| seen.known.is_some_and(|known| known.name == player.name));
            match (own.next(), own.next()) {
                // Two of the same player: the window is of one of them, not known which.
                (Some(_), Some(_)) => {}
                (Some(seen), None) => seen.titles.push(title),
                (None, _) => found.push(Seen {
                    name: player.name.clone(),
                    known: Some(player),
                    titles: vec![title],
                    ..Seen::default()
                }),
            }
        }
    }
}

/// Carries out the orders, on a thread of its own.
pub(super) struct Controls {
    bus: Option<Connection>,
}

impl Controls {
    pub(super) fn new() -> Self {
        Self { bus: None }
    }

    pub(super) fn order(
        &mut self,
        target: &Target,
        order: Order,
        connections: &Connections,
    ) -> Result<(), OrderError> {
        // The number of a closed process is given to another one.
        if let Some(process) = target.process
            && program_of(process) != target.program
        {
            return Err(OrderError::Gone);
        }
        let Address::Mpris(name) = &target.address else {
            let process = target.process.ok_or(OrderError::Gone)?;
            return carry_out(
                connect(&target.address, process, connections)?.as_mut(),
                order,
            );
        };
        let bus = match self.bus.take().or_else(session_bus) {
            Some(bus) => bus,
            None => return Err(OrderError::NotConnected),
        };
        let owner = process_of(&bus, name).ok_or(OrderError::Gone)?;
        if target.process.is_some_and(|process| process != owner) {
            return Err(OrderError::Gone);
        }
        let mut player = Bus {
            proxy: proxy_of(&bus, name, PLAYER).map_err(|_| OrderError::Gone)?,
        };
        let done = carry_out(&mut player, order);
        // Kept for the next order, unless it was lost before this point.
        self.bus = Some(bus);
        done
    }
}

/// What a page can be told, by the browser that publishes its video under that name.
pub(in crate::platform) fn abilities_of(bus: &Connection, name: &str) -> Abilities {
    let reading = proxy_of(bus, name, PLAYER)
        .ok()
        .and_then(|proxy| Bus { proxy }.reading().ok().flatten());
    reading.map(|reading| reading.can).unwrap_or_default()
}

/// Tells the page a browser publishes under that name what to do, while it plays that title.
pub(in crate::platform) fn order_page(
    bus: &Connection,
    name: &str,
    title: &str,
    order: Order,
) -> Result<(), OrderError> {
    let proxy = proxy_of(bus, name, PLAYER).map_err(|_| OrderError::Gone)?;
    let mut page = Bus { proxy };
    let shown = page.reading()?.and_then(|reading| reading.title);
    match shown.as_deref() == Some(title) {
        true => carry_out(&mut page, order),
        false => Err(OrderError::Gone),
    }
}

/// One player of the bus.
struct Bus {
    proxy: Proxy<'static>,
}

impl Bus {
    fn flag(&self, name: &str) -> bool {
        self.proxy.get_property(name).unwrap_or(false)
    }

    fn metadata(&self) -> Result<HashMap<String, OwnedValue>, OrderError> {
        self.proxy
            .get_property("Metadata")
            .map_err(|_| OrderError::Gone)
    }

    /// Whether its playlist has something before what plays, and after. A player may say that
    /// "next" can be pressed when nothing follows, and stop: its list tells, when it shows one.
    fn neighbours(&self, metadata: &HashMap<String, OwnedValue>) -> (bool, bool) {
        let ordered = !self.flag("Shuffle");
        let tracks = (|| {
            let (bus, name) = (self.proxy.connection(), self.proxy.destination());
            let list = proxy_of(bus, name, TRACKS).ok()?;
            let tracks: Vec<ObjectPath<'static>> = list
                .get_property::<OwnedValue>("Tracks")
                .ok()
                .and_then(|tracks| Vec::try_from(tracks).ok())?;
            let current = metadata.get("mpris:trackid").and_then(track)?;
            let at = tracks.iter().position(|track| *track == current)?;
            Some((at > 0, at + 1 < tracks.len()))
        })();
        tracks.filter(|_| ordered).unwrap_or((true, true))
    }

    fn call<Body>(&self, method: &'static str, body: &Body) -> Result<(), OrderError>
    where
        Body: serde::Serialize + zbus::zvariant::DynamicType,
    {
        self.proxy
            .call::<_, _, ()>(method, body)
            .map_err(|error| match error {
                zbus::Error::MethodError(..) => OrderError::Refused,
                zbus::Error::InputOutput(_) => OrderError::NoAnswer,
                _ => OrderError::Gone,
            })
    }
}

impl Remote for Bus {
    fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
        let status: String = self
            .proxy
            .get_property("PlaybackStatus")
            .map_err(|_| OrderError::Gone)?;
        let state = match status.as_str() {
            "Playing" => MediaState::Playing,
            "Paused" => MediaState::Paused,
            _ => return Ok(None),
        };
        let metadata = self.metadata()?;
        let controlled = self.flag("CanControl");
        let can = |name: &str| controlled && self.flag(name);
        // Optional: not every player publishes them.
        let position = self.proxy.get_property::<i64>("Position").ok();
        let address = metadata.get("xesam:url").and_then(text);
        let (before, after) = self.neighbours(&metadata);
        Ok(Some(Reading {
            path: address.as_deref().and_then(file_of_uri),
            streamed: address.as_deref().and_then(streamed),
            web: address.as_deref().and_then(Web::of),
            title: metadata.get("xesam:title").and_then(text),
            state: Some(state),
            position: position.and_then(micros),
            duration: metadata
                .get("mpris:length")
                .and_then(integer)
                .and_then(micros)
                .filter(|length| !length.is_zero()),
            language: None,
            can: Abilities {
                pause: can("CanPause"),
                resume: can("CanPlay"),
                // `SetPosition` needs the track it is about.
                seek: can("CanSeek") && metadata.get("mpris:trackid").and_then(track).is_some(),
                next: after && can("CanGoNext"),
                previous: before && can("CanGoPrevious"),
            },
        }))
    }

    fn send(&mut self, order: Order) -> Result<(), OrderError> {
        match order {
            Order::Pause => self.call("Pause", &()),
            Order::Resume => self.call("Play", &()),
            Order::Next => self.call("Next", &()),
            Order::Previous => self.call("Previous", &()),
            Order::Seek(to) => {
                let metadata = self.metadata()?;
                let track = metadata
                    .get("mpris:trackid")
                    .and_then(track)
                    .ok_or(OrderError::NotAble)?;
                let to = i64::try_from(to.as_micros()).map_err(|_| OrderError::NotAble)?;
                self.call("SetPosition", &(track, to))
            }
        }
    }

    fn open(&mut self, path: &Path) -> Result<(), OrderError> {
        let uri = uri_of_file(path).ok_or(OrderError::NoNeighbour)?;
        self.call("OpenUri", &(uri,))
    }
}

/// The id of a track, which some players send as text.
fn track(value: &OwnedValue) -> Option<ObjectPath<'static>> {
    match &**value {
        Value::ObjectPath(path) => Some(path.to_owned()),
        Value::Str(text) => ObjectPath::try_from(text.to_string()).ok(),
        _ => None,
    }
}

/// A proxy that asks again each time: a position kept from before would be wrong.
fn proxy_of(bus: &Connection, name: &str, interface: &'static str) -> zbus::Result<Proxy<'static>> {
    proxy::Builder::<Proxy<'static>>::new(bus)
        .destination(name.to_owned())?
        .path(PLAYER_PATH)?
        .interface(interface)?
        .cache_properties(CacheProperties::No)
        .build()
}

fn process_of(bus: &Connection, name: &str) -> Option<u32> {
    fdo::DBusProxy::new(bus)
        .ok()?
        .get_connection_unix_process_id(BusName::try_from(name).ok()?)
        .ok()
}

/// Puts what a player publishes with what was seen of its process. Without a process, as for a
/// Flatpak application, it goes to the only player of that name.
fn join(found: &mut Vec<Seen>, published: Seen) {
    let same = |seen: &Seen| match published.process {
        Some(process) => seen.process == Some(process),
        None => {
            seen.session.is_none()
                && published.known.is_some()
                && seen.known.map(|known| &known.name) == published.known.map(|known| &known.name)
        }
    };
    let mut own = found.iter_mut().filter(|seen| same(seen));
    match (own.next(), own.next()) {
        (Some(seen), None) => seen.session = published.session,
        _ => found.push(published),
    }
}

/// The player of the list a program, a window class or a name of the bus belongs to. Kodi's
/// program is "kodi.bin" or "kodi-x11".
fn player_named(name: &str) -> Option<&'static Player> {
    let runs = |name: &str| players().iter().find(|player| player.runs(name));
    runs(name).or_else(|| runs(name.split(['-', '.']).next()?))
}

/// The players of the list that run, with the files they hold open.
fn running() -> Vec<Seen> {
    let Ok(user) = std::fs::metadata("/proc/self").map(|own| own.uid()) else {
        return Vec::new();
    };
    let processes: Vec<(u32, u32, PathBuf)> = std::fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let process: u32 = entry.file_name().to_str()?.parse().ok()?;
            let own = entry.metadata().is_ok_and(|data| data.uid() == user);
            let program = own.then(|| program_of(process))??;
            Some((process, parent_of(process)?, program))
        })
        .collect();
    let is_player = |program: &Path| stem(program).and_then(|stem| player_named(&stem));
    let known: HashMap<u32, &'static Player> = processes
        .iter()
        .filter_map(|(process, _, program)| Some((*process, is_player(program)?)))
        .collect();
    let mut found: Vec<Seen> = Vec::new();
    for (process, parent, program) in &processes {
        // What a player started plays for it.
        let Some(player) = known.get(process).copied() else {
            continue;
        };
        if known.contains_key(parent) {
            continue;
        }
        let children = processes
            .iter()
            .filter(|(_, parent, _)| parent == process)
            .map(|(child, _, _)| *child);
        found.push(Seen {
            name: player.name.clone(),
            known: Some(player),
            process: Some(*process),
            program: Some(program.clone()),
            files: std::iter::once(*process)
                .chain(children)
                .flat_map(open_files)
                .collect(),
            ..Seen::default()
        });
    }
    found
}

/// The videos and the music a process holds open.
fn open_files(process: u32) -> Vec<PathBuf> {
    std::fs::read_dir(format!("/proc/{process}/fd"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| std::fs::read_link(entry.path()).ok())
        .filter(|path| {
            path.is_absolute()
                && path
                    .file_name()
                    .is_some_and(|name| media_kind(&name.to_string_lossy()).is_some())
        })
        .collect()
}

fn program_of(process: u32) -> Option<PathBuf> {
    let program = std::fs::read_link(format!("/proc/{process}/exe")).ok()?;
    // An update replaced the file of a program that still runs.
    Some(
        match program.to_str().and_then(|p| p.strip_suffix(" (deleted)")) {
            Some(before) => PathBuf::from(before),
            None => program,
        },
    )
}

fn parent_of(process: u32) -> Option<u32> {
    let stat = std::fs::read_to_string(format!("/proc/{process}/stat")).ok()?;
    parent_in(&stat)
}

/// "42 (a name (with) anything) S 7 …": the parent is the second word after the name.
fn parent_in(stat: &str) -> Option<u32> {
    let (_, after) = stat.rsplit_once(')')?;
    after.split_whitespace().nth(1)?.parse().ok()
}

fn stem(program: &Path) -> Option<String> {
    Some(program.file_stem()?.to_string_lossy().into_owned())
}

/// Whether a process waits for connections on a port, over IPv4 or IPv6.
pub(super) fn listens(process: u32, port: u16) -> bool {
    let sockets: Vec<String> = ["/proc/net/tcp", "/proc/net/tcp6"]
        .iter()
        .filter_map(|table| std::fs::read_to_string(table).ok())
        .flat_map(|table| listening_sockets(&table, port))
        .map(|socket| format!("socket:[{socket}]"))
        .collect();
    std::fs::read_dir(format!("/proc/{process}/fd"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| std::fs::read_link(entry.path()).ok())
        .any(|link| {
            sockets
                .iter()
                .any(|socket| link.as_os_str() == socket.as_str())
        })
}

/// The inodes of the sockets that wait on a port, in a table of `/proc/net`.
fn listening_sockets(table: &str, port: u16) -> Vec<String> {
    table
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            let (_, local) = words.nth(1)?.rsplit_once(':')?;
            let state = words.nth(1)?;
            let inode = words.nth(5)?;
            let same = u16::from_str_radix(local, 16) == Ok(port) && state == LISTENING;
            same.then(|| inode.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::players::{Channel, PlayerScanner, PlayerState};

    #[test]
    fn a_table_of_sockets_and_a_process_line_are_read() {
        let table = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt \
                     uid timeout inode\n   \
                     0: 0100007F:2382 00000000:0000 0A 00000000:00000000 00:00000000 00000000  \
                     1000        0 31337 1 0000000000000000 100 0 0 10 0\n   \
                     1: 0100007F:2382 0100007F:9C40 01 00000000:00000000 00:00000000 00000000  \
                     1000        0 31338 1 0000000000000000 20 4 30 10 -1\n";
        assert_eq!(listening_sockets(table, 9090), ["31337"]);
        assert!(listening_sockets(table, 9091).is_empty());
        assert_eq!(parent_in("42 (a (b) c) S 7 42 42 0"), Some(7));
    }

    #[test]
    fn a_program_of_a_linux_system_is_a_player_of_the_list() {
        for (name, player) in [
            ("mpv", "mpv"),
            ("kodi-x11", "Kodi"),
            ("kodi", "Kodi"),
            ("mpc-qt", "Media Player Classic Qute Theater"),
            ("vlc", "VLC media player"),
        ] {
            assert_eq!(player_named(name).map(|p| p.name.as_str()), Some(player));
        }
        assert!(player_named("bash").is_none());
    }

    #[test]
    fn a_port_belongs_to_the_process_that_listens_on_it() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("a port");
        let port = listener.local_addr().expect("address").port();
        assert!(listens(std::process::id(), port));
        assert!(!listens(1, port));
    }

    /// A player on the bus that keeps what it was told.
    #[derive(Clone, Default)]
    struct FakePlayer {
        told: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    }

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl FakePlayer {
        fn pause(&self) {
            self.told.lock().expect("lock").push("pause".into());
        }

        fn set_position(&self, track: ObjectPath<'_>, position: i64) {
            let told = format!("{} {position}", track.as_str());
            self.told.lock().expect("lock").push(told);
        }

        #[zbus(property)]
        fn playback_status(&self) -> String {
            "Playing".to_owned()
        }

        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, Value<'static>> {
            let track = ObjectPath::from_static_str_unchecked("/track/1");
            HashMap::from([
                ("mpris:trackid".to_owned(), Value::from(track)),
                (
                    "xesam:url".to_owned(),
                    Value::from("file:///v/Some%20Show%20-%2005.mkv"),
                ),
                ("mpris:length".to_owned(), Value::from(1_200_000_000_i64)),
            ])
        }

        #[zbus(property)]
        fn position(&self) -> i64 {
            300_000_000
        }

        #[zbus(property)]
        fn can_control(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_pause(&self) -> bool {
            true
        }

        #[zbus(property)]
        fn can_seek(&self) -> bool {
            true
        }
    }

    /// Needs a session bus: `dbus-run-session -- cargo test -- --ignored`.
    #[test]
    #[ignore = "needs a D-Bus session"]
    fn a_player_on_the_bus_is_read_and_obeys() {
        let player = FakePlayer::default();
        let _served = zbus::blocking::connection::Builder::session()
            .and_then(|builder| builder.name("org.mpris.MediaPlayer2.teto_test_player"))
            .and_then(|builder| builder.serve_at(PLAYER_PATH, player.clone()))
            .and_then(|builder| builder.build())
            .expect("fake player");
        let scanner = PlayerScanner::default();
        let videos = scanner.scan().expect("scan");
        let video = videos
            .iter()
            .find(|video| video.path.as_deref() == Some(Path::new("/v/Some Show - 05.mkv")))
            .expect("the player is found by its video");
        assert_eq!(video.state, PlayerState::Playing);
        assert_eq!(video.position, Some(Duration::from_secs(300)));
        assert_eq!(video.duration, Some(Duration::from_secs(1200)));
        assert_eq!(video.control.map(|c| c.channel), Some(Channel::Mpris));
        scanner.order(video, Order::Pause).expect("pause");
        scanner
            .order(video, Order::Seek(Duration::from_secs(60)))
            .expect("seek");
        assert_eq!(
            scanner.order(video, Order::Next),
            Err(OrderError::NoNeighbour)
        );
        let told = player.told.lock().expect("lock").clone();
        assert_eq!(told, ["pause", "/track/1 60000000"]);
    }
}
