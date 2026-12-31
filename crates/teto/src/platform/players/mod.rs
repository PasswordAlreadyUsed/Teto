//! The video open in a media player, and the player's controls.
//!
//! Which players are known, and how, comes from anisthesia (`list`), as in Taiga. Each system
//! has its reader:
//!
//! - Windows (`windows`): the players' windows, the files they hold open, the media sessions of
//!   the system and the audio mixer;
//! - Linux and FreeBSD (`linux`): the players on D-Bus (MPRIS), the files the known ones hold
//!   open (`/proc`), and window titles under X11;
//! - elsewhere (`unsupported`): every scan fails with [`ScanError::Unsupported`].
//!
//! A player is controlled through the first way that works: its own (`control`), else the
//! system's. All of them stay on this computer and are used only while the player runs.
//! `docs/players.md` says what each player needs.
//!
//! Paths and titles are the user's: nothing here writes them to a log, and the `Debug` output
//! of an [`OpenVideo`] leaves them out.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

#[cfg_attr(
    not(any(windows, target_os = "linux", target_os = "freebsd")),
    allow(dead_code)
)]
pub(in crate::platform) mod control;
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
mod list;
#[cfg_attr(
    not(any(windows, target_os = "linux", target_os = "freebsd")),
    allow(dead_code)
)]
mod mpv_conf;
#[cfg(all(test, windows))]
mod real_mpv;
#[cfg(any(windows, target_os = "linux", target_os = "freebsd"))]
mod seen;
pub(in crate::platform) mod worker;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
#[path = "linux.rs"]
pub(in crate::platform) mod system;
#[cfg(not(any(windows, target_os = "linux", target_os = "freebsd")))]
#[path = "unsupported.rs"]
mod system;
#[cfg(windows)]
#[path = "windows/mod.rs"]
pub(in crate::platform) mod system;

pub use control::{Abilities, Channel, Connections, Order, OrderError, VlcAccess, Web};
pub use mpv_conf::{ConfError, ConfStatus, MpvConf};

use control::Target;
use worker::{Silence, Worker};

use crate::domain::spoken::Language;

/// How long a whole scan may take, and an order.
const SCAN_WAIT: Duration = Duration::from_secs(5);
const ORDER_WAIT: Duration = Duration::from_secs(5);

/// Whether this system has a reader. The session itself may still refuse it.
pub const SUPPORTED: bool = cfg!(any(windows, target_os = "linux", target_os = "freebsd"));

/// Whether a player plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PlayerState {
    Playing,
    Paused,
    /// Nothing tells. [`OpenVideo::audible`] may.
    #[default]
    Unknown,
}

/// How a player is controlled, and what it can be told now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub channel: Channel,
    pub can: Abilities,
}

/// The video a player has open.
#[derive(Clone, PartialEq)]
pub struct OpenVideo {
    /// The player's name.
    pub player: String,
    /// `None` when only a window title is known (X11).
    pub process: Option<u32>,
    /// The player's executable.
    pub program: Option<PathBuf>,
    /// The file, when it is known. `domain::file_name::read_path` reads it.
    pub path: Option<PathBuf>,
    /// The folders and the name in the address of a video that is streamed, read the same way.
    pub streamed: Option<PathBuf>,
    /// The whole address of that video, to open it again.
    pub web: Option<Web>,
    /// The title the player shows, often the file's name. `domain::file_name::read_title`
    /// reads it.
    pub title: Option<String>,
    pub state: PlayerState,
    /// Whether the player made a sound in the last half minute, `None` where no system tells.
    pub audible: Option<bool>,
    pub position: Option<Duration>,
    pub duration: Option<Duration>,
    /// The language of the audio track that plays, when the player says it.
    pub language: Option<Language>,
    /// `None` when the player cannot be controlled as it is now.
    pub control: Option<Control>,
    /// The player's own way of being controlled, when it is not on: the user can turn it on.
    pub offers: Option<Channel>,
    target: Option<Target>,
}

impl OpenVideo {
    /// Whether the player is mpv, or one that says it is made of it.
    pub fn is_mpv(&self) -> bool {
        let named = |name: &str| name.to_lowercase().contains("mpv");
        let program = self.program.as_deref().and_then(std::path::Path::file_stem);
        self.offers == Some(Channel::Mpv)
            || self
                .control
                .is_some_and(|control| control.channel == Channel::Mpv)
            || named(&self.player)
            || program.is_some_and(|program| named(&program.to_string_lossy()))
    }

    /// A video for the tests of the crates that use this one: a file open in a player that plays,
    /// says where it is and takes every order.
    #[cfg(feature = "test-support")]
    pub fn stand_in(player: &str, path: &str, position: Duration, duration: Duration) -> Self {
        let every = Abilities {
            pause: true,
            resume: true,
            seek: true,
            next: true,
            previous: true,
        };
        Self {
            player: player.to_owned(),
            process: Some(1),
            program: None,
            path: Some(path.into()),
            streamed: None,
            web: None,
            title: None,
            state: PlayerState::Playing,
            audible: None,
            position: Some(position),
            duration: Some(duration),
            language: None,
            control: Some(Control {
                channel: Channel::Mpv,
                can: every,
            }),
            offers: None,
            target: None,
        }
    }

    /// The configuration of this player, when it is one that `mpv.conf` sets up.
    pub fn mpv_conf(&self) -> Option<MpvConf> {
        MpvConf::of_player(&self.player, self.program.as_deref())
    }
}

/// Neither the file nor the title.
impl std::fmt::Debug for OpenVideo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenVideo")
            .field("player", &self.player)
            .field("process", &self.process)
            .field("path", &self.path.as_ref().map(|_| "…"))
            .field("streamed", &self.streamed.as_ref().map(|_| "…"))
            .field("web", &self.web)
            .field("title", &self.title.as_ref().map(|_| "…"))
            .field("state", &self.state)
            .field("audible", &self.audible)
            .field("position", &self.position)
            .field("duration", &self.duration)
            .field("control", &self.control)
            .field("offers", &self.offers)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    /// This system has no reader.
    Unsupported,
    /// The previous scan has not answered yet.
    Busy,
    /// The scan did not answer in time, or its thread is gone.
    NoAnswer,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ScanError::Unsupported => "media players cannot be read on this system",
            ScanError::Busy => "the previous player scan has not answered yet",
            ScanError::NoAnswer => "the player scan did not answer in time",
        })
    }
}

impl std::error::Error for ScanError {}

impl From<Silence> for ScanError {
    fn from(silence: Silence) -> Self {
        match silence {
            Silence::Busy => Self::Busy,
            Silence::NoAnswer => Self::NoAnswer,
        }
    }
}

type Scan = Result<Vec<OpenVideo>, ScanError>;
type Ordered = (Target, Order, Arc<Connections>);

/// Reads the players and passes them orders. Each has its own thread: a frozen player delays
/// neither the interface, nor the other detections, nor an order to another player.
pub struct PlayerScanner {
    connections: Mutex<Arc<Connections>>,
    scans: Worker<Arc<Connections>, Scan>,
    orders: Worker<Ordered, Result<(), OrderError>>,
}

impl Default for PlayerScanner {
    fn default() -> Self {
        Self::new(Connections::default())
    }
}

impl PlayerScanner {
    /// Starts the two threads, which end with this object.
    pub fn new(connections: Connections) -> Self {
        Self {
            connections: Mutex::new(Arc::new(connections)),
            scans: Worker::start(
                "player-scan",
                SCAN_WAIT,
                system::Reader::new,
                |reader, connections: Arc<Connections>| reader.read(&connections),
            ),
            orders: Worker::start(
                "player-orders",
                ORDER_WAIT,
                system::Controls::new,
                |controls, (target, order, connections): Ordered| {
                    controls.order(&target, order, &connections)
                },
            ),
        }
    }

    /// Replaces the ports and the password of the players' own interfaces.
    pub fn connect(&self, connections: Connections) {
        *self
            .connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Arc::new(connections);
    }

    /// The video of every player, the front window's first. Blocks for a few seconds at most:
    /// call it off the interface's thread.
    pub fn scan(&self) -> Scan {
        self.scans.ask(self.connections())?
    }

    /// Tells the player of a scanned video what to do. It is refused when the player is gone,
    /// cannot do it, or has no file beside this one. Blocks like [`PlayerScanner::scan`].
    pub fn order(&self, video: &OpenVideo, order: Order) -> Result<(), OrderError> {
        let target = video.target.clone().ok_or(OrderError::NotConnected)?;
        self.orders.ask((target, order, self.connections()))?
    }

    fn connections(&self) -> Arc<Connections> {
        self.connections
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_video_in_a_log_says_neither_its_file_nor_its_title() {
        let video = OpenVideo {
            player: "mpv".into(),
            process: Some(1),
            program: None,
            path: Some("/a/Some Show - 05.mkv".into()),
            streamed: Some("/b/Some Show - 05.mkv".into()),
            web: Some(Web("https://example.com/b/Some Show - 05.mkv?key=1".into())),
            title: Some("Some Show - 05".into()),
            state: PlayerState::Playing,
            audible: None,
            position: None,
            duration: None,
            language: None,
            control: None,
            offers: Some(Channel::Mpv),
            target: None,
        };
        let text = format!("{video:?}");
        assert!(!text.contains("Some Show"), "{text}");
        assert!(text.contains("mpv"), "{text}");
    }

    /// To run by hand. Says how many players were found and how each can be controlled, never
    /// what they play.
    #[test]
    #[ignore = "reads the real desktop"]
    fn reads_the_players_of_the_real_desktop() {
        let scanner = PlayerScanner::default();
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let videos = scanner.scan().expect("scan");
            println!("{} players in {:?}", videos.len(), started.elapsed());
            for video in videos {
                println!("{video:?}");
            }
        }
    }
}
