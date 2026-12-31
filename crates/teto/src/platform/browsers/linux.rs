//! Reads browsers on Linux and FreeBSD.
//!
//! - MPRIS, on the D-Bus session bus: browsers publish the video currently playing there (title,
//!   state, position, duration and sometimes the page address).
//! - The accessibility interface (`atspi`), under X11 as under Wayland: the page of each window,
//!   its address, and what allows changing it.
//! - X11: the list of windows kept by the window manager and their titles, for a browser that does
//!   not describe itself through the previous interface.
//!
//! A browser is recognized by the `WebBrowser` category of its `.desktop` file, not by a list
//! written here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use x11rb::connection::Connection as _;
use x11rb::protocol::xproto::{Atom, AtomEnum, ConnectionExt as _, Window};
use x11rb::rust_connection::RustConnection;
use zbus::blocking::{Connection, Proxy, fdo};
use zbus::names::BusName;
use zbus::zvariant::{OwnedValue, Value};

use super::atspi::{Desk, Windows};
use super::{
    BrowserScan, BrowserWindow, MediaSession, MediaState, Order, OrderError, Reach, ScanError,
    without_browser_name,
};
use crate::platform::players::system::{abilities_of, order_page};

/// Prefix of the media players on the bus, their object and their interface.
pub(in crate::platform) const PLAYER_PREFIX: &str = "org.mpris.MediaPlayer2.";
pub(in crate::platform) const PLAYER_PATH: &str = "/org/mpris/MediaPlayer2";
pub(in crate::platform) const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// Time given to a player to answer.
const BUS_WAIT: Duration = Duration::from_millis(800);
/// Pause before rereading the installed browsers, and before retrying a lost connection.
const BROWSERS_AGE: Duration = Duration::from_secs(300);
/// Pause before requesting the accessibility interface again, when it is absent or lost.
const DESK_AGE: Duration = Duration::from_secs(30);
/// Maximum length read from an X11 property, in 32-bit words.
const PROPERTY_WORDS: u32 = 1024;

/// The displayed name of a browser, under each window class it may carry.
pub(in crate::platform) type Browsers = HashMap<String, String>;

pub(super) struct Reader {
    bus: Option<Connection>,
    desktop: Option<Desktop>,
    pages: Option<Windows>,
    /// When the accessibility interface was requested.
    pages_asked: Option<Instant>,
    browsers: Browsers,
    browsers_read: Option<Instant>,
}

impl Reader {
    pub(super) fn new() -> Self {
        Self {
            bus: None,
            desktop: None,
            pages: None,
            pages_asked: None,
            browsers: Browsers::new(),
            browsers_read: None,
        }
    }

    pub(super) fn read(&mut self) -> Result<BrowserScan, ScanError> {
        if self
            .browsers_read
            .is_none_or(|at| at.elapsed() >= BROWSERS_AGE)
        {
            self.browsers = installed_browsers(&application_dirs());
            self.browsers_read = Some(Instant::now());
        }
        // Pages first: they say which browser each process is.
        let pages = self.pages();
        let media = self.media();
        let titled = self.windows();
        if media.is_none() && titled.is_none() && pages.is_empty() {
            return Err(ScanError::NoSession);
        }
        let reach = match titled.is_some() && !on_wayland() {
            _ if !pages.is_empty() => Reach::Addresses,
            true => Reach::Titles,
            false => Reach::MediaOnly,
        };
        let described = |window: &BrowserWindow| {
            let mut pages = pages.iter();
            pages.any(|page| page.browser == window.browser)
        };
        let mut windows = titled.unwrap_or_default();
        windows.retain(|window| !described(window));
        windows.splice(0..0, pages);
        Ok(BrowserScan {
            windows,
            media: media.unwrap_or_default(),
            reach,
        })
    }

    /// The windows that say which page they show, through the accessibility interface.
    fn pages(&mut self) -> Vec<BrowserWindow> {
        if self.bus.is_none() {
            self.bus = session_bus();
        }
        if self.pages.is_none() && self.pages_asked.is_none_or(|at| at.elapsed() >= DESK_AGE) {
            self.pages_asked = Some(Instant::now());
            self.pages = self.bus.as_ref().and_then(Desk::connect).map(Windows::new);
        }
        let Some(pages) = &mut self.pages else {
            return Vec::new();
        };
        let browsers = &self.browsers;
        let found = pages.read(|process, name| {
            let program = process.and_then(program_of);
            browser_named(browsers, program.as_deref(), name)
        });
        if found.is_none() {
            // The bus has gone away: it is requested again later.
            self.pages = None;
        }
        found.unwrap_or_default()
    }

    /// What the players publish; `None` when there is no session bus.
    fn media(&mut self) -> Option<Vec<MediaSession>> {
        if self.bus.is_none() {
            self.bus = session_bus();
        }
        let bus = self.bus.as_ref()?;
        let names = fdo::DBusProxy::new(bus)
            .ok()
            .and_then(|proxy| proxy.list_names().ok());
        let Some(names) = names else {
            // The bus has gone away: the next reading will reconnect to it.
            self.bus = None;
            return None;
        };
        let processes = self.pages.as_ref().map(|pages| &pages.processes);
        let proxy = fdo::DBusProxy::new(bus).ok();
        // All the browsers of a family sometimes publish under a single name.
        let by_process = |name: &str| {
            let name = BusName::try_from(name).ok()?;
            let process = proxy.as_ref()?.get_connection_unix_process_id(name).ok()?;
            processes?.get(&process).cloned()
        };
        let players = names
            .iter()
            .map(|name| name.as_str())
            .filter(|name| name.starts_with(PLAYER_PREFIX));
        let found = players.filter_map(|name| {
            let short = name.strip_prefix(PLAYER_PREFIX)?.split('.').next()?;
            Some(MediaSession {
                browser: by_process(name)
                    .or_else(|| self.browsers.get(&short.to_lowercase()).cloned()),
                ..player(bus, name)?
            })
        });
        Some(found.collect())
    }

    /// The browser windows, topmost first; `None` without an X11 server.
    fn windows(&mut self) -> Option<Vec<BrowserWindow>> {
        if self.desktop.is_none() {
            self.desktop = Desktop::connect();
        }
        let listed = self.desktop.as_ref()?.windows();
        let Ok(listed) = listed else {
            self.desktop = None;
            return None;
        };
        let found = listed.into_iter().filter_map(|(title, classes)| {
            let browser = classes
                .iter()
                .find_map(|class| self.browsers.get(&class.to_lowercase()))?;
            Some(BrowserWindow {
                title: without_browser_name(&title, browser),
                address: None,
                browser: browser.clone(),
                ..BrowserWindow::default()
            })
        });
        Some(found.collect())
    }
}

/// What controls the pages, on a thread of its own.
pub(super) struct Controls {
    bus: Option<Connection>,
    desk: Option<Desk>,
}

impl Controls {
    pub(super) fn new() -> Self {
        Self {
            bus: None,
            desk: None,
        }
    }

    pub(super) fn order(&mut self, app: &str, title: &str, order: Order) -> Result<(), OrderError> {
        let bus = self.bus.take().or_else(session_bus);
        let bus = bus.ok_or(OrderError::NotConnected)?;
        let done = order_page(&bus, app, title, order);
        self.bus = Some(bus);
        done
    }

    /// The accessibility interface, requested once and kept.
    fn desk(&mut self) -> Result<&Desk, OrderError> {
        if self.desk.is_none() {
            let bus = self.bus.take().or_else(session_bus);
            self.desk = bus.as_ref().and_then(Desk::connect);
            self.bus = bus;
        }
        self.desk.as_ref().ok_or(OrderError::Unsupported)
    }

    /// A lost interface is requested again at the next pass.
    fn kept<Done>(&mut self, done: Result<Done, OrderError>) -> Result<Done, OrderError> {
        if matches!(done, Err(OrderError::NotConnected)) {
            self.desk = None;
        }
        done
    }

    pub(super) fn go(&mut self, window: isize, from: &str, to: &str) -> Result<(), OrderError> {
        let done = self.desk()?.go(window, from, to);
        self.kept(done)
    }
}

/// A process's program, without its directory.
fn program_of(process: u32) -> Option<String> {
    let program = std::fs::read_link(format!("/proc/{process}/exe")).ok()?;
    let name = program.file_name()?.to_string_lossy().to_lowercase();
    // An update replaced the file of a program that is still running.
    Some(name.trim_end_matches(" (deleted)").to_owned())
}

/// The browser that presents itself under this name and this program. A `.desktop` file may give
/// the program a longer name (`marque-navigateur-stable`).
fn browser_named(browsers: &Browsers, program: Option<&str>, name: &str) -> Option<String> {
    let name = name.trim().to_lowercase();
    let dashed = name.replace(' ', "-");
    let known = [program, Some(name.as_str()), Some(dashed.as_str())];
    if let Some(found) = known
        .into_iter()
        .flatten()
        .find_map(|name| browsers.get(name))
    {
        return Some(found.clone());
    }
    if let Some(found) = browsers.values().find(|known| known.to_lowercase() == name) {
        return Some(found.clone());
    }
    let program = program.filter(|program| program.len() > 3)?;
    let part_of = |class: &String| class.split(['-', '_', '.']).any(|part| part == program);
    let classes = browsers.iter().filter(|(class, _)| part_of(class));
    // Two browsers whose program has the same name: the one whose name is displayed.
    classes
        .min_by_key(|(class, shown)| (!shown.to_lowercase().contains(&name), class.len()))
        .map(|(_, shown)| shown.clone())
}

/// The session bus, each call of which is time-limited.
pub(in crate::platform) fn session_bus() -> Option<Connection> {
    zbus::blocking::connection::Builder::session()
        .and_then(|builder| builder.method_timeout(BUS_WAIT).build())
        .inspect_err(|error| log::debug!("teto: no D-Bus session ({error})"))
        .ok()
}

/// What an MPRIS player reads; `None` if it is stopped or silent.
fn player(bus: &Connection, name: &str) -> Option<MediaSession> {
    let proxy = Proxy::new(bus, name, PLAYER_PATH, PLAYER).ok()?;
    let status: String = proxy.get_property("PlaybackStatus").ok()?;
    let state = match status.as_str() {
        "Playing" => MediaState::Playing,
        "Paused" => MediaState::Paused,
        _ => return None,
    };
    let metadata: HashMap<String, OwnedValue> = proxy.get_property("Metadata").ok()?;
    let title = text(metadata.get("xesam:title")?)?;
    // Optional: not all browsers publish them.
    let position = proxy.get_property::<i64>("Position").ok();
    Some(MediaSession {
        title,
        address: metadata.get("xesam:url").and_then(text),
        state,
        position: position.and_then(micros),
        duration: metadata
            .get("mpris:length")
            .and_then(integer)
            .and_then(micros)
            .filter(|length| !length.is_zero()),
        told: None,
        app: name.to_owned(),
        browser: None,
        can: abilities_of(bus, name),
    })
}

pub(in crate::platform) fn text(value: &OwnedValue) -> Option<String> {
    match &**value {
        Value::Str(text) => Some(text.to_string()).filter(|text| !text.trim().is_empty()),
        _ => None,
    }
}

/// `mpris:length` is an `i64`, but some players send it as a `u64`.
pub(in crate::platform) fn integer(value: &OwnedValue) -> Option<i64> {
    match &**value {
        Value::I64(number) => Some(*number),
        Value::U64(number) => i64::try_from(*number).ok(),
        _ => None,
    }
}

pub(in crate::platform) fn micros(value: i64) -> Option<Duration> {
    u64::try_from(value).ok().map(Duration::from_micros)
}

/// True if the session is a Wayland session, where X11 shows only some of the windows.
fn on_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some_and(|display| !display.is_empty())
}

/// A title and the classes (instance and class) of an X11 window.
pub(in crate::platform) type Listed = (String, Vec<String>);

/// A connection to the X11 server and the properties read through it.
pub(in crate::platform) struct Desktop {
    connection: RustConnection,
    root: Window,
    stacking: Atom,
    listing: Atom,
    name: Atom,
    utf8: Atom,
}

impl Desktop {
    pub(in crate::platform) fn connect() -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots.get(screen)?.root;
        let atom = |name: &str| {
            let cookie = connection.intern_atom(false, name.as_bytes()).ok()?;
            Some(cookie.reply().ok()?.atom)
        };
        let (stacking, listing) = (
            atom("_NET_CLIENT_LIST_STACKING")?,
            atom("_NET_CLIENT_LIST")?,
        );
        let (name, utf8) = (atom("_NET_WM_NAME")?, atom("UTF8_STRING")?);
        Some(Self {
            connection,
            root,
            stacking,
            listing,
            name,
            utf8,
        })
    }

    /// The managed windows, topmost first. A window closed during the reading is ignored; a lost
    /// connection is an error.
    pub(in crate::platform) fn windows(
        &self,
    ) -> Result<Vec<Listed>, x11rb::errors::ConnectionError> {
        let mut clients = self.clients(self.stacking)?;
        if clients.is_empty() {
            clients = self.clients(self.listing)?;
        }
        let mut windows = Vec::with_capacity(clients.len());
        for window in clients.into_iter().rev() {
            let title = match self.property(window, self.name, self.utf8)? {
                title if title.is_empty() => {
                    self.property(window, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into())?
                }
                title => title,
            };
            let title = String::from_utf8_lossy(&title).into_owned();
            let classes =
                self.property(window, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into())?;
            let classes = classes
                .split(|byte| *byte == 0)
                .filter(|class| !class.is_empty())
                .map(|class| String::from_utf8_lossy(class).into_owned())
                .collect();
            if !title.trim().is_empty() {
                windows.push((title, classes));
            }
        }
        Ok(windows)
    }

    fn clients(&self, list: Atom) -> Result<Vec<Window>, x11rb::errors::ConnectionError> {
        let cookie = self.connection.get_property(
            false,
            self.root,
            list,
            AtomEnum::WINDOW,
            0,
            PROPERTY_WORDS,
        )?;
        let reply = cookie.reply().ok();
        Ok(reply
            .and_then(|reply| Some(reply.value32()?.collect()))
            .unwrap_or_default())
    }

    fn property(
        &self,
        window: Window,
        name: Atom,
        kind: Atom,
    ) -> Result<Vec<u8>, x11rb::errors::ConnectionError> {
        let cookie = self
            .connection
            .get_property(false, window, name, kind, 0, PROPERTY_WORDS)?;
        Ok(cookie.reply().map(|reply| reply.value).unwrap_or_default())
    }
}

/// The desktop application folders, the user's first.
pub(in crate::platform) fn application_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let user = std::env::var_os("XDG_DATA_HOME")
        .filter(|dir| !dir.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|home| home.join(".local/share")));
    let system = std::env::var("XDG_DATA_DIRS")
        .ok()
        .filter(|dirs| !dirs.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".to_owned());
    user.into_iter()
        .chain(std::env::split_paths(&system))
        .map(|dir| dir.join("applications"))
        .collect()
}

/// The installed browsers, found by their desktop category.
pub(in crate::platform) fn installed_browsers(dirs: &[PathBuf]) -> Browsers {
    let mut browsers = Browsers::new();
    let files = dirs
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|file| Some(file.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|kind| kind == "desktop"));
    for path in files {
        let Ok(entry) = std::fs::read_to_string(&path) else {
            continue;
        };
        if let Some((name, classes)) = desktop_browser(&path, &entry) {
            for class in classes {
                browsers.entry(class).or_insert_with(|| name.clone());
            }
        }
    }
    browsers
}

/// The name and possible window classes of a `.desktop` file, if it describes a browser: the
/// announced class, the file name and the executable.
fn desktop_browser(path: &Path, entry: &str) -> Option<(String, Vec<String>)> {
    let mut fields: HashMap<&str, &str> = HashMap::new();
    let main = entry
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['));
    for (key, value) in main.filter_map(|line| line.split_once('=')) {
        fields.entry(key.trim()).or_insert_with(|| value.trim());
    }
    let browser = fields
        .get("Categories")?
        .split(';')
        .any(|category| category == "WebBrowser");
    if !browser {
        return None;
    }
    let program = fields
        .get("Exec")
        .and_then(|command| command.split_whitespace().next())
        .map(|program| program.trim_matches('"'))
        .and_then(|program| Path::new(program).file_name())
        .map(|name| name.to_string_lossy().to_lowercase());
    let classes = fields
        .get("StartupWMClass")
        .map(|class| class.to_lowercase())
        .into_iter()
        .chain(path.file_stem().map(|s| s.to_string_lossy().to_lowercase()))
        // A common launcher (`flatpak`, `env`) does not name a browser.
        .chain(program.filter(|program| !matches!(program.as_str(), "flatpak" | "env" | "snap")))
        .collect();
    Some(((*fields.get("Name")?).to_owned(), classes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_is_known_by_its_program_or_the_name_it_gives() {
        let browsers = Browsers::from(
            [
                ("firefox", "Firefox"),
                ("google-chrome", "Google Chrome"),
                ("google-chrome-stable", "Google Chrome"),
                ("brave-browser", "Brave Web Browser"),
                ("chromium", "Chromium Web Browser"),
            ]
            .map(|(class, name)| (class.to_owned(), name.to_owned())),
        );
        let named = |program, name| browser_named(&browsers, program, name);
        for (program, name, expected) in [
            (Some("firefox"), "Firefox", "Firefox"),
            (Some("chrome"), "Google Chrome", "Google Chrome"),
            (Some("brave"), "Brave Browser", "Brave Web Browser"),
            (Some("chromium"), "Chromium", "Chromium Web Browser"),
            // In a sandbox, the process is that of a relay.
            (Some("xdg-dbus-proxy"), "Google Chrome", "Google Chrome"),
            (None, "Brave Browser", "Brave Web Browser"),
        ] {
            assert_eq!(named(program, name).as_deref(), Some(expected), "{name}");
        }
        for (program, name) in [
            (Some("code"), "Code"),
            (Some("discord"), "Discord"),
            (None, ""),
        ] {
            assert_eq!(named(program, name), None, "{name}");
        }
    }

    #[test]
    fn a_browser_is_known_by_its_desktop_category() {
        let entry = "[Desktop Entry]\nName=Some Browser\nName[fr]=Un navigateur\n\
                     Exec=/usr/lib/some/some-browser %u\nCategories=Network;WebBrowser;\n\
                     StartupWMClass=Some-Browser\n[Desktop Action new]\nName=New window\n";
        let (name, classes) =
            desktop_browser(Path::new("/a/org.some.Browser.desktop"), entry).expect("browser");
        assert_eq!(name, "Some Browser");
        assert_eq!(
            classes,
            ["some-browser", "org.some.browser", "some-browser"]
        );

        let editor = "[Desktop Entry]\nName=Editor\nExec=editor\nCategories=Utility;\n";
        assert_eq!(desktop_browser(Path::new("/a/e.desktop"), editor), None);

        let flatpak =
            "[Desktop Entry]\nName=B\nExec=/usr/bin/flatpak run b\nCategories=WebBrowser\n";
        let (_, classes) =
            desktop_browser(Path::new("/a/org.b.desktop"), flatpak).expect("browser");
        assert_eq!(classes, ["org.b"]);
    }

    /// A dummy player on the session bus, to read what a real browser would publish.
    struct FakePlayer;

    #[zbus::interface(name = "org.mpris.MediaPlayer2.Player")]
    impl FakePlayer {
        #[zbus(property)]
        fn playback_status(&self) -> String {
            "Paused".to_owned()
        }

        #[zbus(property)]
        fn metadata(&self) -> HashMap<String, Value<'static>> {
            HashMap::from([
                ("xesam:title".to_owned(), Value::from("Some Show S1 E5")),
                (
                    "xesam:url".to_owned(),
                    Value::from("https://example.com/watch/5"),
                ),
                ("mpris:length".to_owned(), Value::from(1_200_000_000_i64)),
            ])
        }

        #[zbus(property)]
        fn position(&self) -> i64 {
            300_000_000
        }
    }

    /// Requires a session bus: `dbus-run-session -- cargo test -- --ignored`.
    #[test]
    #[ignore = "needs a D-Bus session"]
    fn a_player_on_the_bus_is_read_with_its_page() {
        let _player = zbus::blocking::connection::Builder::session()
            .and_then(|builder| builder.name("org.mpris.MediaPlayer2.teto_test"))
            .and_then(|builder| builder.serve_at(PLAYER_PATH, FakePlayer))
            .and_then(|builder| builder.build())
            .expect("fake player");
        let media = Reader::new().media().expect("a session bus");
        let found = media
            .iter()
            .find(|media| media.title == "Some Show S1 E5")
            .expect("the player is listed");
        assert_eq!(
            found.address.as_deref(),
            Some("https://example.com/watch/5")
        );
        assert_eq!(found.state, MediaState::Paused);
        assert_eq!(found.position, Some(Duration::from_secs(300)));
        assert_eq!(found.duration, Some(Duration::from_secs(1200)));
    }

    /// Requires an X11 server: `xvfb-run cargo test -- --ignored`. The window list is set by the
    /// test, in place of a window manager.
    #[test]
    #[ignore = "needs an X11 server"]
    fn a_browser_window_is_read_by_its_x11_title() {
        use x11rb::protocol::xproto::{CreateWindowAux, PropMode, WindowClass};
        use x11rb::wrapper::ConnectionExt as _;

        let desktop = Desktop::connect().expect("an X11 server");
        let x = &desktop.connection;
        let window = |title: &str, class: &[u8]| {
            let id = x.generate_id().expect("id");
            x.create_window(
                0,
                id,
                desktop.root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                0,
                &CreateWindowAux::new(),
            )
            .expect("window");
            x.change_property8(
                PropMode::REPLACE,
                id,
                desktop.name,
                desktop.utf8,
                title.as_bytes(),
            )
            .expect("title");
            x.change_property8(
                PropMode::REPLACE,
                id,
                AtomEnum::WM_CLASS,
                AtomEnum::STRING,
                class,
            )
            .expect("class");
            id
        };
        let browser = window("Légende S1 E5 — Some Browser", b"Navigator\0Some-Browser\0");
        let editor = window("notes.txt", b"editor\0Editor\0");
        x.change_property32(
            PropMode::REPLACE,
            desktop.root,
            desktop.stacking,
            AtomEnum::WINDOW,
            &[browser, editor],
        )
        .expect("list");
        x.flush().expect("flush");

        let mut reader = Reader::new();
        reader.browsers = Browsers::from([("some-browser".to_owned(), "Some Browser".to_owned())]);
        assert_eq!(
            reader.windows().expect("an X11 server"),
            [BrowserWindow {
                title: "Légende S1 E5".to_owned(),
                address: None,
                browser: "Some Browser".to_owned(),
                ..BrowserWindow::default()
            }]
        );
    }
}
