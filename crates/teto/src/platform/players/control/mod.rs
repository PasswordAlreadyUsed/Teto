//! The ways to ask a player what it plays and to tell it what to do.
//!
//! Each is a [`Remote`] in its own file. None leaves this computer, and none sends anything
//! before it is known that the other end belongs to the player that was found: another program
//! could wait on the same pipe or port.

use std::path::{Path, PathBuf};
use std::time::Duration;

use zeroize::Zeroizing;

use super::worker::Silence;
use crate::domain::spoken::Language;
use crate::platform::browsers::MediaState;

#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
mod kodi;
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
mod mpv;
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
mod web;

/// The port the web interface of MPC-HC and MPC-BE listens on unless it was changed.
const MPC_PORT: u16 = 13579;
/// The port of Kodi's JSON-RPC over TCP unless it was changed.
const KODI_PORT: u16 = 9090;
/// How long before the end a jump stops: going past it would open the next file.
const ENDING: Duration = Duration::from_secs(1);
/// How many files of a folder are looked at, for the episode beside another.
const MAX_FILES: usize = 20_000;

/// What a player can be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    Pause,
    Resume,
    /// To a position from the start of the file.
    Seek(Duration),
    /// To the file after, or before, this one.
    Next,
    Previous,
}

/// What a player can be told at this moment.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Abilities {
    pub pause: bool,
    pub resume: bool,
    pub seek: bool,
    pub next: bool,
    pub previous: bool,
}

impl Abilities {
    pub fn allow(&self, order: Order) -> bool {
        match order {
            Order::Pause => self.pause,
            Order::Resume => self.resume,
            Order::Seek(_) => self.seek,
            Order::Next => self.next,
            Order::Previous => self.previous,
        }
    }

    pub fn any(&self) -> bool {
        self.pause || self.resume || self.seek || self.next || self.previous
    }
}

/// The way a player is spoken to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Channel {
    /// mpv's JSON IPC, on by a line of `mpv.conf` ([`super::MpvConf`]).
    Mpv,
    /// VLC's web interface, with its password.
    Vlc,
    /// The web interface of MPC-HC and MPC-BE.
    Mpc,
    /// Kodi's JSON-RPC.
    Kodi,
    /// The window messages of PotPlayer.
    PotPlayer,
    /// The media sessions of Windows.
    MediaSession,
    /// The media players of a Linux desktop.
    Mpris,
}

impl Channel {
    /// The interface a player of the list has of its own.
    #[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
    pub(super) fn of(player: &str) -> Option<Self> {
        match player {
            "mpv" | "mpv.net" => Some(Self::Mpv),
            "VLC media player" => Some(Self::Vlc),
            "MPC-HC" | "MPC-BE" => Some(Self::Mpc),
            "Kodi" => Some(Self::Kodi),
            "PotPlayer" => Some(Self::PotPlayer),
            _ => None,
        }
    }
}

/// Why an order was not carried out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderError {
    /// This system cannot control a player.
    Unsupported,
    /// The player was closed.
    Gone,
    /// The player's interface is off, or another program answers in its place.
    NotConnected,
    /// The password was refused.
    WrongPassword,
    /// Nothing is open in the player.
    NothingOpen,
    /// The player cannot do this with what is open.
    NotAble,
    /// There is no file after, or before, this one.
    NoNeighbour,
    /// Several windows of the player are open and nothing tells them apart.
    Ambiguous,
    /// The player said no.
    Refused,
    /// The player did not answer in time.
    NoAnswer,
    /// The previous order has not been answered yet.
    Busy,
}

impl std::fmt::Display for OrderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unsupported => "players cannot be controlled on this system",
            Self::Gone => "the player was closed",
            Self::NotConnected => "the player's interface is not on",
            Self::WrongPassword => "the player refused the password",
            Self::NothingOpen => "nothing is open in the player",
            Self::NotAble => "the player cannot do this now",
            Self::NoNeighbour => "there is no other file to go to",
            Self::Ambiguous => "several windows of the player cannot be told apart",
            Self::Refused => "the player refused",
            Self::NoAnswer => "the player did not answer in time",
            Self::Busy => "the previous order has not been answered yet",
        })
    }
}

impl std::error::Error for OrderError {}

impl From<Silence> for OrderError {
    fn from(silence: Silence) -> Self {
        match silence {
            Silence::Busy => Self::Busy,
            Silence::NoAnswer => Self::NoAnswer,
        }
    }
}

/// Where the players' own interfaces listen, as set in the players. Each is asked only when
/// the port belongs to the player that is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connections {
    /// `None` until the user gives the password VLC asks for.
    pub vlc: Option<VlcAccess>,
    pub mpc: Option<u16>,
    pub kodi: Option<u16>,
}

impl Default for Connections {
    fn default() -> Self {
        Self {
            vlc: None,
            mpc: Some(MPC_PORT),
            kodi: Some(KODI_PORT),
        }
    }
}

/// The port and the password of VLC's web interface.
#[derive(Clone, PartialEq, Eq)]
pub struct VlcAccess {
    port: u16,
    password: Zeroizing<String>,
}

impl VlcAccess {
    /// The port VLC listens on unless it was changed.
    pub const PORT: u16 = 8080;

    pub fn new(port: u16, password: String) -> Self {
        Self {
            port,
            password: Zeroizing::new(password),
        }
    }
}

impl std::fmt::Debug for VlcAccess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VlcAccess")
            .field("port", &self.port)
            .field("password", &"…")
            .finish()
    }
}

/// Where a player is spoken to.
#[derive(Clone, PartialEq)]
pub(super) enum Address {
    /// The name of its pipe or socket.
    Mpv(String),
    Vlc,
    Mpc,
    Kodi,
    /// Its window.
    PotPlayer(isize),
    /// The id of the application and the title of its session.
    #[cfg(windows)]
    Session {
        app: String,
        title: String,
    },
    /// Its name on the bus.
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    Mpris(String),
}

impl Address {
    #[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
    pub(super) fn channel(&self) -> Channel {
        match self {
            Self::Mpv(_) => Channel::Mpv,
            Self::Vlc => Channel::Vlc,
            Self::Mpc => Channel::Mpc,
            Self::Kodi => Channel::Kodi,
            Self::PotPlayer(_) => Channel::PotPlayer,
            #[cfg(windows)]
            Self::Session { .. } => Channel::MediaSession,
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            Self::Mpris(_) => Channel::Mpris,
        }
    }
}

/// The player an order is for.
#[derive(Clone, PartialEq)]
pub(super) struct Target {
    pub process: Option<u32>,
    pub program: Option<PathBuf>,
    pub address: Address,
}

/// The whole address of a video on the web, that no log shows.
#[derive(Clone, PartialEq, Eq)]
pub struct Web(pub String);

impl Web {
    pub(in crate::platform) fn of(address: &str) -> Option<Self> {
        let (scheme, _) = address.split_once("://")?;
        let web = ["http", "https"]
            .iter()
            .any(|web| scheme.eq_ignore_ascii_case(web));
        web.then(|| Self(address.to_owned()))
    }
}

impl std::fmt::Debug for Web {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("…")
    }
}

/// What a player says of itself.
#[derive(Debug, Clone, Default, PartialEq)]
pub(in crate::platform) struct Reading {
    /// The file, when it is one of this computer or its network.
    pub path: Option<PathBuf>,
    /// The folders and the name in the address of a video that is streamed.
    pub streamed: Option<PathBuf>,
    /// The whole address of that video, to open it again. It may hold a key: it is never shown.
    pub web: Option<Web>,
    pub title: Option<String>,
    pub state: Option<MediaState>,
    pub position: Option<Duration>,
    pub duration: Option<Duration>,
    /// The language of the audio track that plays, when the player says it.
    pub language: Option<Language>,
    pub can: Abilities,
}

/// A connection to one player. Every call ends within about a second.
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
pub(in crate::platform) trait Remote {
    /// `None` when nothing is open.
    fn reading(&mut self) -> Result<Option<Reading>, OrderError>;

    /// Sends an order that [`carry_out`] checked.
    fn send(&mut self, order: Order) -> Result<(), OrderError>;

    /// Plays that file in the place of the one that is open. Not every player can be told to.
    fn open(&mut self, _: &Path) -> Result<(), OrderError> {
        Err(OrderError::NoNeighbour)
    }
}

/// Connects to a player's own interface.
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
pub(super) fn connect(
    address: &Address,
    process: u32,
    connections: &Connections,
) -> Result<Box<dyn Remote>, OrderError> {
    use super::system;

    // Another program on the same port must not get the player's password, or our trust.
    let port = |port: Option<u16>| {
        port.filter(|port| system::listens(process, *port))
            .ok_or(OrderError::NotConnected)
    };
    Ok(match address {
        Address::Mpv(address) => Box::new(mpv::Mpv::connect(address, process)?),
        Address::Vlc => {
            let access = connections.vlc.as_ref().ok_or(OrderError::NotConnected)?;
            port(Some(access.port))?;
            Box::new(web::Vlc::new(access.port, access.password.clone()))
        }
        Address::Mpc => Box::new(web::Mpc::new(port(connections.mpc)?)),
        Address::Kodi => Box::new(kodi::Kodi::connect(port(connections.kodi)?)?),
        #[cfg(windows)]
        Address::PotPlayer(window) => Box::new(system::PotPlayer::new(*window, process)?),
        // Those of the system belong to the thread that opened them.
        _ => return Err(OrderError::NotConnected),
    })
}

/// Checks an order against what the player can do now, then sends it. A player that already is
/// as it should be is left alone. One whose playlist ends here is given the episode beside this
/// one in its folder.
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
pub(in crate::platform) fn carry_out(
    remote: &mut dyn Remote,
    order: Order,
) -> Result<(), OrderError> {
    let reading = remote.reading()?.ok_or(OrderError::NothingOpen)?;
    match (order, reading.state) {
        (Order::Pause, Some(MediaState::Paused)) | (Order::Resume, Some(MediaState::Playing)) => {
            return Ok(());
        }
        _ => {}
    }
    if !reading.can.allow(order) {
        if !matches!(order, Order::Next | Order::Previous) {
            return Err(OrderError::NotAble);
        }
        let beside = reading
            .path
            .as_deref()
            .and_then(|path| beside(path, order == Order::Next));
        return remote.open(&beside.ok_or(OrderError::NoNeighbour)?);
    }
    let order = match (order, reading.duration) {
        (Order::Seek(to), Some(duration)) => Order::Seek(to.min(duration.saturating_sub(ENDING))),
        _ => order,
    };
    remote.send(order)
}

/// The episode after a file, or before it, in the folder it is in.
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
fn beside(path: &Path, next: bool) -> Option<PathBuf> {
    let files = std::fs::read_dir(path.parent()?).ok()?;
    let files: Vec<PathBuf> = files
        .filter_map(|file| Some(file.ok()?.path()))
        .take(MAX_FILES)
        .collect();
    crate::domain::file_name::beside(path, &files, next).cloned()
}

/// The address of a file, for a player that opens addresses.
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
pub(super) fn uri_of_file(path: &Path) -> Option<String> {
    let path = path.to_str()?.replace('\\', "/");
    let start = match (path.starts_with("//"), path.starts_with('/')) {
        // "//server/share"
        (true, _) => "file:",
        (_, true) => "file://",
        // "C:/Videos"
        _ => "file:///",
    };
    let mut uri = start.to_owned();
    for byte in path.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' | b'~' => {
                uri.push(char::from(byte));
            }
            other => uri.push_str(&format!("%{other:02X}")),
        }
    }
    Some(uri)
}

/// What the address of a video on the web says of it: its folders and its name. The rest of the
/// address is not kept.
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
pub(super) fn streamed(address: &str) -> Option<PathBuf> {
    let (scheme, rest) = address.split_once("://")?;
    if !["http", "https"]
        .iter()
        .any(|web| scheme.eq_ignore_ascii_case(web))
    {
        return None;
    }
    let path = &rest[rest.find('/')?..];
    let path = path.split(['?', '#']).next().unwrap_or_default();
    // Decoded piece by piece: a "%2F" is not between two folders.
    let parts = path.split('/').filter(|part| !part.is_empty());
    let parts =
        parts.map(|part| crate::domain::site::percent_decoded(part).replace(['/', '\\'], " "));
    let path: PathBuf = std::iter::once("/".to_owned()).chain(parts).collect();
    path.file_name().is_some().then_some(path)
}

/// The file a `file:` address names. Any other address is not a file.
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
pub(super) fn file_of_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file:")?;
    let path = crate::domain::site::percent_decoded(rest);
    let path = match path.strip_prefix("//") {
        // An empty host, or this computer's.
        Some(host) => match host.strip_prefix("localhost").unwrap_or(host) {
            local if local.starts_with('/') => local.to_owned(),
            shared => format!("//{shared}"),
        },
        None => path,
    };
    if cfg!(windows) {
        // "/C:/Videos/a.mkv"
        let drive = path
            .strip_prefix('/')
            .filter(|path| path.as_bytes().get(1) == Some(&b':'));
        return Some(PathBuf::from(drive.unwrap_or(&path).replace('/', "\\")));
    }
    Some(PathBuf::from(path))
}

#[cfg(test)]
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        reading: Option<Reading>,
        sent: Vec<Order>,
        opened: Vec<PathBuf>,
    }

    impl Remote for Fake {
        fn reading(&mut self) -> Result<Option<Reading>, OrderError> {
            Ok(self.reading.clone())
        }

        fn send(&mut self, order: Order) -> Result<(), OrderError> {
            self.sent.push(order);
            Ok(())
        }

        fn open(&mut self, path: &Path) -> Result<(), OrderError> {
            self.opened.push(path.to_owned());
            Ok(())
        }
    }

    #[test]
    fn a_player_without_a_playlist_is_given_the_episode_beside_in_the_folder() {
        let folder = std::env::temp_dir().join(format!("teto-beside-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("a folder");
        for name in ["Some Show - 04.mkv", "Some Show - 05.mkv", "Other - 06.mkv"] {
            std::fs::write(folder.join(name), "").expect("a file");
        }
        let mut player = Fake {
            reading: Some(Reading {
                path: Some(folder.join("Some Show - 05.mkv")),
                ..Reading::default()
            }),
            ..Fake::default()
        };
        assert_eq!(carry_out(&mut player, Order::Previous), Ok(()));
        assert_eq!(player.opened, [folder.join("Some Show - 04.mkv")]);
        assert_eq!(
            carry_out(&mut player, Order::Next),
            Err(OrderError::NoNeighbour)
        );
        assert!(player.sent.is_empty());
        std::fs::remove_dir_all(&folder).expect("removed");
    }

    #[test]
    fn a_streamed_video_is_known_by_its_folders_and_its_name() {
        let path =
            |address| streamed(address).map(|path| path.to_string_lossy().replace('\\', "/"));
        assert_eq!(
            path("https://me:secret@example.com/tv/Some%20Show/%C3%89pisode%2005.mkv?key=1#t")
                .as_deref(),
            Some("/tv/Some Show/Épisode 05.mkv")
        );
        assert_eq!(
            path("http://example.com/a%2Fb%5C..%2F05.mkv").as_deref(),
            Some("/a b .. 05.mkv")
        );
        for address in [
            "https://example.com",
            "https://example.com/",
            "rtsp://a/b.mkv",
            "a.mkv",
        ] {
            assert_eq!(path(address), None, "{address}");
        }
    }

    #[test]
    fn the_address_of_a_file_leads_back_to_it() {
        let file = match cfg!(windows) {
            true => r"C:\Vidéos\Some Show #1\05 100%.mkv",
            false => "/home/me/Vidéos/Some Show #1/05 100%.mkv",
        };
        let uri = uri_of_file(Path::new(file)).expect("an address");
        assert!(
            uri.starts_with("file:///") && !uri.contains([' ', '#']),
            "{uri}"
        );
        assert_eq!(file_of_uri(&uri), Some(PathBuf::from(file)));
    }

    #[test]
    fn an_order_is_checked_before_it_is_sent() {
        let mut player = Fake {
            reading: Some(Reading {
                state: Some(MediaState::Playing),
                duration: Some(Duration::from_secs(100)),
                can: Abilities {
                    pause: true,
                    resume: true,
                    seek: true,
                    next: true,
                    previous: false,
                },
                ..Reading::default()
            }),
            ..Fake::default()
        };
        let mut order = |order| carry_out(&mut player, order);
        assert_eq!(order(Order::Resume), Ok(()), "it plays already");
        assert_eq!(order(Order::Pause), Ok(()));
        assert_eq!(order(Order::Seek(Duration::from_secs(500))), Ok(()));
        assert_eq!(order(Order::Next), Ok(()));
        assert_eq!(order(Order::Previous), Err(OrderError::NoNeighbour));
        assert_eq!(
            player.sent,
            [
                Order::Pause,
                Order::Seek(Duration::from_secs(99)),
                Order::Next
            ]
        );
        player.reading = None;
        assert_eq!(
            carry_out(&mut player, Order::Pause),
            Err(OrderError::NothingOpen)
        );
    }

    #[test]
    fn the_password_is_not_in_a_log() {
        let connections = Connections {
            vlc: Some(VlcAccess::new(8080, "hunter2".into())),
            ..Connections::default()
        };
        assert!(!format!("{connections:?}").contains("hunter2"));
    }

    #[test]
    fn a_file_address_gives_its_path() {
        let path = |uri| file_of_uri(uri).map(|path| path.to_string_lossy().replace('\\', "/"));
        assert_eq!(
            path("file:///home/me/%C3%89t%C3%A9%20-%2005.mkv").as_deref(),
            Some("/home/me/Été - 05.mkv")
        );
        assert_eq!(
            path("file://server/share/05.mkv").as_deref(),
            Some("//server/share/05.mkv")
        );
        assert_eq!(path("https://example.com/05.mkv"), None);
        if cfg!(windows) {
            assert_eq!(
                path("file:///C:/Some%20Show/05.mkv").as_deref(),
                Some("C:/Some Show/05.mkv")
            );
        }
    }
}
