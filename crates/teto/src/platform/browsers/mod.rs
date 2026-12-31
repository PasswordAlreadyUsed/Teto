//! Pages open in the browsers, read from outside.
//!
//! Nothing is installed in the browser: no extension, no script, no proxy, no certificate, no
//! debugging mode. Each system has its reader, which only uses the public interfaces of the
//! desktop. The same ones serve to control the video of a page and to change episode
//! (`state::pages`):
//!
//! - Windows (`windows`): window titles (Win32), address bar (UI Automation), sound output (audio
//!   mixer) and the video playing (system media sessions);
//! - Linux and FreeBSD (`linux`): media players published on D-Bus (MPRIS), pages and address bar
//!   through the accessibility interface (`atspi`), and window titles under X11 for a browser that
//!   does not describe itself there;
//! - elsewhere (`unsupported`): each scan fails with [`ScanError::Unsupported`].
//!
//! [`Reach`] says what the last scan could see, so that the interface can explain it instead of
//! staying silent.

use std::time::Duration;

use crate::domain::site::shown_address;
use crate::platform::browser::open_url;
use crate::platform::players::worker::{Silence, Worker};
use crate::platform::players::{Abilities, Order, OrderError};

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
mod atspi;
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
pub(super) mod linux;
// Its rules are tried everywhere, and only apply where `atspi` follows them.
#[cfg(any(test, target_os = "linux", target_os = "freebsd"))]
mod tree;
#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "freebsd")))]
mod unsupported;
#[cfg(target_os = "windows")]
pub(super) mod windows;

#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use linux::{Controls, Reader};
#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "freebsd")))]
use unsupported::{Controls, Reader};
#[cfg(target_os = "windows")]
use windows::{Controls, Reader};

/// The browser executable declared under this name.
#[cfg(target_os = "windows")]
pub(super) fn program_of(browser: &str) -> Option<std::path::PathBuf> {
    windows::program_of(browser)
}

/// Time allowed for a complete scan before giving control back.
const ANSWER_WAIT: Duration = Duration::from_secs(5);
/// Time allowed for a command, page change included.
const DEED_WAIT: Duration = Duration::from_secs(10);

/// True if this system has a reader. The session itself may still refuse it.
pub const SUPPORTED: bool = cfg!(any(
    target_os = "windows",
    target_os = "linux",
    target_os = "freebsd"
));

/// Playback state reported by the system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaState {
    Playing,
    Paused,
}

/// A system media session: what a tab is playing.
#[derive(Debug, Clone, PartialEq)]
pub struct MediaSession {
    pub title: String,
    /// Address of the page, when the reader publishes it (MPRIS only).
    pub address: Option<String>,
    pub state: MediaState,
    pub position: Option<Duration>,
    pub duration: Option<Duration>,
    /// Since when the page has said nothing about its position, when the system knows it.
    pub told: Option<Duration>,
    /// The name under which the application publishes itself to the system.
    pub app: String,
    /// The browser this session belongs to, when its published name says so.
    pub browser: Option<String>,
    /// The commands the page accepts at the moment.
    pub can: Abilities,
}

/// A browser window and the tab it shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BrowserWindow {
    /// Title of the page, without the browser name when it is known.
    pub title: String,
    /// Text of the address bar, if it could be read and looks like an address.
    pub address: Option<String>,
    /// Name of the browser.
    pub browser: String,
    /// True if the browser is making sound, false if it is silent, `None` if the system does not
    /// say. The sound is that of the whole browser: no system details it per window or per tab.
    pub audible: Option<bool>,
    /// The system window, when its page can be changed.
    pub handle: Option<isize>,
}

/// What the session lets read, from the most to the least complete.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reach {
    /// Windows with their address, and playback state.
    #[default]
    Addresses,
    /// Windows without their address, and playback state when it is published.
    Titles,
    /// Only the videos published by the browser, without any window.
    MediaOnly,
}

/// Everything a scan has seen, foreground windows first.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BrowserScan {
    pub windows: Vec<BrowserWindow>,
    pub media: Vec<MediaSession>,
    pub reach: Reach,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    /// This system is not supported.
    Unsupported,
    /// Neither a session bus nor an X11 server: the session lets nothing be read.
    NoSession,
    /// A previous scan has not answered yet.
    Busy,
    /// The scan did not answer in time, or its thread stopped.
    NoAnswer,
}

impl std::fmt::Display for ScanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            ScanError::Unsupported => "browser windows cannot be read on this system",
            ScanError::NoSession => "neither a D-Bus session nor an X11 server can be reached",
            ScanError::Busy => "the previous browser scan has not answered yet",
            ScanError::NoAnswer => "the browser scan did not answer in time",
        })
    }
}

/// What can be asked of a browser, beyond a scan.
enum Deed {
    /// To this application's session, which reads this title.
    Order {
        app: String,
        title: String,
        order: Order,
    },
    /// Replaces the page `from` of a window with the page `to`.
    Go {
        window: isize,
        from: String,
        to: String,
    },
    /// Opens the page `to` in another tab, and closes that of the page `from`.
    #[cfg(target_os = "windows")]
    Open {
        window: isize,
        from: String,
        to: String,
    },
}

/// Scanning and control of the browsers. Each has its own thread: a frozen window or bus blocks
/// neither the interface, nor the other detections, nor a command.
pub struct BrowserScanner {
    scans: Worker<(), Result<BrowserScan, ScanError>>,
    deeds: Worker<Deed, Result<(), OrderError>>,
}

impl Default for BrowserScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserScanner {
    /// Starts the two threads, which stop with this object.
    pub fn new() -> Self {
        Self {
            scans: Worker::start("browser-scan", ANSWER_WAIT, Reader::new, |reader, ()| {
                reader.read()
            }),
            deeds: Worker::start(
                "browser-orders",
                DEED_WAIT,
                Controls::new,
                |controls, deed| match deed {
                    Deed::Order { app, title, order } => controls.order(&app, &title, order),
                    Deed::Go { window, from, to } => controls.go(window, &from, &to),
                    #[cfg(target_os = "windows")]
                    Deed::Open { window, from, to } => controls.open(window, &from, &to),
                },
            ),
        }
    }

    /// Scans the browsers. Blocking for a few seconds at most: call it off the interface thread.
    pub fn scan(&self) -> Result<BrowserScan, ScanError> {
        self.scans.ask(()).map_err(|silence| match silence {
            Silence::Busy => ScanError::Busy,
            Silence::NoAnswer => ScanError::NoAnswer,
        })?
    }

    /// Controls the video of a scanned page. Refused as soon as the browser's session is playing
    /// something else. Blocking, like [`BrowserScanner::scan`].
    pub fn order(&self, video: &MediaSession, order: Order) -> Result<(), OrderError> {
        self.deeds.ask(Deed::Order {
            app: video.app.clone(),
            title: video.title.clone(),
            order,
        })?
    }

    /// Replaces the page of a scanned window with the page `to`, in the same tab. Refused if the
    /// displayed tab is no longer the one from the scan.
    pub fn go(&self, window: &BrowserWindow, to: &str) -> Result<(), OrderError> {
        let handle = window.handle.ok_or(OrderError::Unsupported)?;
        let from = window.address.clone().ok_or(OrderError::NotAble)?;
        self.deeds.ask(Deed::Go {
            window: handle,
            from,
            to: to.to_owned(),
        })?
    }

    /// Opens the page `to` in a tab of its own, when nothing changes the page of the tab of
    /// `window`. Under Windows, it is in the same browser, and the old tab is closed; elsewhere, in
    /// the one the desktop chooses.
    pub fn open(&self, window: Option<&BrowserWindow>, to: &str) -> Result<(), OrderError> {
        // With its scheme, it is never an option for the program that receives it.
        let to = match to.contains("://") {
            true => to.to_owned(),
            false => format!("https://{to}"),
        };
        #[cfg(target_os = "windows")]
        if let Some(window) = window
            && let (Some(handle), Some(from)) = (window.handle, window.address.clone())
        {
            return self.deeds.ask(Deed::Open {
                window: handle,
                from,
                to,
            })?;
        }
        #[cfg(not(target_os = "windows"))]
        let _ = window;
        open_url(&to).map_err(|_| OrderError::Refused)
    }
}

/// True if a proposal named `name` leads to `to` and not to a page whose address starts the same
/// way.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn leads_to(name: &str, to: &str) -> bool {
    let to = shown_address(to);
    name.match_indices(to).any(|(at, _)| {
        let rest = &name[at + to.len()..];
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        rest.chars()
            .next()
            .is_none_or(|next| next.is_whitespace() || matches!(next, ',' | ')'))
    })
}

/// Removes from a window title the browser name, added at the end after a dash. The zero-width
/// spaces a browser slips into it are ignored.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn without_browser_name(title: &str, browser: &str) -> String {
    let title: String = title.chars().filter(|c| *c != '\u{200b}').collect();
    let title = title.trim();
    if browser.is_empty() {
        return title.to_owned();
    }
    let without = |name: &str| {
        let rest = title.strip_suffix(name)?.trim_end();
        let page = rest.strip_suffix(['-', '–', '—'])?;
        Some(page.trim_end().to_owned())
    };
    // Some declare themselves under a longer name than that of their windows.
    let shorter = browser.rmatch_indices(' ').map(|(at, _)| &browser[..at]);
    std::iter::once(browser)
        .chain(shorter)
        .find_map(without)
        .unwrap_or_else(|| title.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_browser_name_leaves_the_title_and_nothing_else_does() {
        assert_eq!(
            without_browser_name("Some Show - Ep 1 - Google Chrome", "Google Chrome"),
            "Some Show - Ep 1"
        );
        assert_eq!(
            without_browser_name("Some Show — Mozilla Firefox", "Mozilla Firefox"),
            "Some Show"
        );
        assert_eq!(
            without_browser_name("Some Show - Microsoft\u{200b} Edge", "Microsoft Edge"),
            "Some Show"
        );
        assert_eq!(
            without_browser_name("About Mozilla Firefox", "Mozilla Firefox"),
            "About Mozilla Firefox"
        );
        assert_eq!(without_browser_name("Some Show", ""), "Some Show");
        // Declared under a longer name than the one it gives its windows.
        assert_eq!(
            without_browser_name("Some Show - Ep 1 - Brand", "Brand GX Stable"),
            "Some Show - Ep 1"
        );
        assert_eq!(
            without_browser_name("Some Show - Brand", "Other Brand"),
            "Some Show - Brand"
        );
    }

    /// To run by hand, with a browser open on a page whose title contains `TETO_TEST_TITLE`. It
    /// only shows this page.
    #[test]
    #[ignore = "reads the real desktop"]
    fn finds_the_page_open_in_a_real_browser() {
        let wanted = std::env::var("TETO_TEST_TITLE").expect("TETO_TEST_TITLE");
        let scanner = BrowserScanner::new();
        for _ in 0..2 {
            let started = std::time::Instant::now();
            let scan = scanner.scan().expect("scan");
            println!("scan took {:?}, reach {:?}", started.elapsed(), scan.reach);
            let windows = scan.windows.iter().filter(|w| w.title.contains(&wanted));
            let media = scan.media.iter().filter(|m| m.title.contains(&wanted));
            let (windows, media): (Vec<_>, Vec<_>) = (windows.collect(), media.collect());
            println!("{windows:?}\n{media:?}");
            assert!(
                !(windows.is_empty() && media.is_empty()),
                "the page is found by its title"
            );
        }
    }
}
