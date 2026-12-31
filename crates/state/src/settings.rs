//! User preferences and runtime state
//!
//! Preferences a user sets on purpose go in `settings.toml` as [`Values`]. Everything the app
//! changes on its own while running, such as the window frame, goes in `state.json` as
//! [`StateValues`].
//! [`AppSettings`] holds both and saves each on its own debounce, so a sidebar drag never
//! rewrites the preferences file.

mod file;
mod themes;

pub use self::themes::{ThemeFamily, ThemeVariant};

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use anyhow::{Context as _, Result};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use gpui::WindowDecorations;
use gpui::{
    App, Bounds, Context, DisplayId, EventEmitter, Pixels, Size, Subscription, Task, Window,
    WindowBounds, point, px, size,
};
use serde::{Deserialize, Serialize};
use ui::{Layout, Look, Pace, Rounding, RowSize, Sorting, Stillness, ThemeKind, ThemeOverrides};

use crate::discord::ApplicationId;
use crate::panels::{Item, Panels, StoredPanels};
use crate::{Hub, Outcome, Toasts};

/// Which panel the right sidebar shows. The aliases are panels an older version had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SideTab {
    /// The people in the Session the user is in.
    #[default]
    #[serde(alias = "queue", alias = "comments")]
    Members,
    /// The voice actors of the anime on show.
    #[serde(alias = "lyrics")]
    Voices,
}

/// A window's saved position and size in logical pixels, plus whether it was maximized.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Frame {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    maximized: bool,
}

impl Frame {
    fn of(window: &Window) -> Self {
        let placement = window.window_bounds();
        let bounds = placement.get_bounds();
        Self {
            x: bounds.origin.x / px(1.),
            y: bounds.origin.y / px(1.),
            width: bounds.size.width / px(1.),
            height: bounds.size.height / px(1.),
            maximized: matches!(placement, WindowBounds::Maximized(_)),
        }
    }

    /// Rejects what a corrupt write could produce: a non-finite coordinate or an empty size.
    fn sane(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|it| it.is_finite())
            && self.width > 0.
            && self.height > 0.
    }

    /// Turns the frame back into a gpui placement, never smaller than `least`.
    fn placement(self, least: Size<Pixels>) -> WindowBounds {
        let bounds = Bounds {
            origin: point(px(self.x), px(self.y)),
            size: size(
                px(self.width).max(least.width),
                px(self.height).max(least.height),
            ),
        };
        match self.maximized {
            true => WindowBounds::Maximized(bounds),
            false => WindowBounds::Windowed(bounds),
        }
    }
}

fn system_font() -> String {
    SYSTEM_FONT.to_owned()
}

/// How long a save waits after the last change, so a slider drag lands as one write.
const SAVE_DELAY: Duration = Duration::from_millis(300);
/// How long a save that failed waits before it is tried again.
const SAVE_RETRY_DELAY: Duration = Duration::from_secs(1);
const SAVE_RETRIES: usize = 3;
const THEMES_DIRECTORY: &str = "themes";
/// The lowest frame rate cap settings.toml can set, so a typo cannot leave the window unusable.
const MIN_FRAME_RATE: u32 = 15;
const DEFAULT_SIDEBAR_WIDTH: f32 = 195.;
const DEFAULT_SIDEBAR_RIGHT_WIDTH: f32 = 254.;
const DEFAULT_FONT_SIZE: f32 = 14.;
const DEFAULT_STARTUP: &str = "home";
/// "Whatever the platform uses".
pub const SYSTEM_FONT: &str = "auto";

/// Every preference `settings.toml` holds, one field per table of the file. Missing keys take
/// their defaults, and only values that differ from them are written.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Values {
    general: General,
    appearance: Appearance,
    window: WindowStyle,
    motion: Motion,
    player_bar: PlayerBar,
    sessions: Sessions,
    discord: Discord,
    /// What every slot of the title bar, the sidebar and the player bar holds, once the
    /// user arranged them. Until then the slots follow the defaults.
    panels: Option<StoredPanels>,
    /// The keys the user chose for shortcuts under Settings, Keybinds, by shortcut id. A shortcut
    /// missing here keeps its defaults, and an empty list leaves it without a key.
    #[serde(deserialize_with = "read_keybinds")]
    keybinds: BTreeMap<String, Vec<String>>,
}

/// What closing the window does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    /// The user has not chosen yet.
    Ask,
    /// Teto goes on in the tray.
    Stay,
    Quit,
}

impl Closing {
    pub const ALL: [Self; 3] = [Self::Ask, Self::Stay, Self::Quit];
}

/// The `[general]` table: language, the first screen and how Teto sits on the desktop.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct General {
    language: String,
    #[serde(default = "system_font")]
    font: String,
    startup: String,
    close_to_tray: bool,
    /// Closing the window asks what to do, until the user answered once.
    ask_on_close: bool,
    tray_icon: bool,
}

/// The `[appearance]` table: theme, icons and the shape of the interface.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Appearance {
    theme: String,
    icons: String,
    rounding: String,
    /// How tall table rows stand, by its id. See `RowSize`.
    row_size: String,
    /// How wide pages stretch on a wide window, by its id. See `PageWidth`.
    page_width: String,
    font_size: f32,
    /// How many times larger than the display's own scale the whole interface draws, icons
    /// and spacing included.
    interface_scale: f32,
    /// Whether the app paints its frosted treatments. The key kept its old name, which stood
    /// for a blurred desktop behind the window, so a stored preference carries over.
    blur: bool,
    /// Whether pages lay a darkened accent behind the hero, which stands lower to leave it room.
    /// Set only in settings.toml.
    backdrops: bool,
}

/// The `[window]` table: the window frame and its controls.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct WindowStyle {
    transparent: bool,
    transparency: f32,
    /// The image laid behind the whole window, by its path. None leaves the window plain.
    background_image: Option<PathBuf>,
    /// How see-through the window is over `background_image`. It is kept apart from
    /// `transparency`, so taking the image away leaves the window as it was before.
    background_image_transparency: f32,
    /// Whether a see-through window asks the platform to blur the desktop behind it.
    blur: bool,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    server_side_decorations: bool,
    /// The window's own corner rounding, independent of `appearance.rounding`, the UI element radius.
    /// On Windows this maps onto DWM's two fixed presets and on macOS onto the toolbar styles
    /// AppKit sizes its corners by. On Linux/FreeBSD it only has an effect with client-side
    /// decorations, since server-side ones are the compositor's call.
    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "freebsd",
        target_os = "macos"
    ))]
    rounding: String,
    controls: bool,
    controls_on_left: bool,
    /// Whether the window controls Teto draws are colored dots. Set only in settings.toml.
    #[cfg(not(target_os = "macos"))]
    traffic_lights: bool,
    /// Whether the dots swap minimize and maximize, so they keep the order of the plain controls
    /// with close at the outer edge. Set only in settings.toml.
    #[cfg(not(target_os = "macos"))]
    traffic_lights_reversed: bool,
}

/// The `[motion]` table: animation and frame rate.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Motion {
    reduce: String,
    pace: String,
    /// The frame rate cap of the window while it is behind others, 0 for none.
    #[serde(deserialize_with = "read_frame_rate")]
    battery_saver: u32,
    /// The frame rate cap of the window at all times, 0 for none.
    #[serde(deserialize_with = "read_frame_rate")]
    frame_cap: u32,
}

/// The `[player_bar]` table: the player bar.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct PlayerBar {
    layout: String,
    /// When the player bar floats as an island, by its id. See `PlayerBarIsland`.
    island: String,
    /// Whether the island stands in the middle of the page between the sidebars rather than in
    /// the middle of the window.
    island_page: bool,
    transparent: bool,
    /// Whether the player bar's right clock counts down what is left of the episode instead of
    /// showing its length.
    time_left: bool,
}

/// The `[sessions]` table: Teto Sessions.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Sessions {
    /// The port a session the user hosts is reached on.
    port: u16,
}

/// The `[discord]` table: the Discord status.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Discord {
    presence: bool,
    /// The id of an application the user made on Discord, empty to go under Teto's.
    application: String,
    show_paused: bool,
    mal_button: bool,
    anilist_button: bool,
    teto_link: bool,
}

/// The arrangement of the workspace's player bar, independent of its surface material and of
/// whether it floats as an island.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerBarLayout {
    #[default]
    Classic,
    Centered,
    Compact,
    /// The transport, the episode over a thin seek line that opens under the pointer, and the
    /// tools, in one low row.
    Minimal,
}

impl PlayerBarLayout {
    pub const ALL: [Self; 4] = [Self::Classic, Self::Centered, Self::Compact, Self::Minimal];

    pub fn id(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Centered => "centered",
            Self::Compact => "compact",
            Self::Minimal => "minimal",
        }
    }

    /// The label's Fluent key, resolved by the view when it renders the layout cards.
    pub fn key(self) -> &'static str {
        match self {
            Self::Classic => "settings-player-bar-classic",
            Self::Centered => "settings-player-bar-centered",
            Self::Compact => "settings-player-bar-compact",
            Self::Minimal => "settings-player-bar-minimal",
        }
    }

    /// Reads a saved layout id, keeping the original bar for missing or unknown choices.
    pub fn from_id(id: &str) -> Self {
        match id {
            "centered" => Self::Centered,
            "compact" => Self::Compact,
            "minimal" => Self::Minimal,
            _ => Self::Classic,
        }
    }
}

/// When the player bar floats over the page as a rounded island rather than running along the
/// window's foot. The island holds the chosen layout, and a window without room for it keeps
/// the bar whatever the choice.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PlayerBarIsland {
    #[default]
    Off,
    /// Only on a vast window, where a bar across the whole foot would stretch thin.
    Wide,
    /// As soon as the window has room for the layout as an island.
    Fits,
}

impl PlayerBarIsland {
    pub const ALL: [Self; 3] = [Self::Off, Self::Wide, Self::Fits];

    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Wide => "wide",
            Self::Fits => "fits",
        }
    }

    /// The segment's Fluent key, resolved by the view when it renders the choice.
    pub fn key(self) -> &'static str {
        match self {
            Self::Off => "settings-player-bar-island-off",
            Self::Wide => "settings-player-bar-island-wide",
            Self::Fits => "settings-player-bar-island-fits",
        }
    }

    /// Reads a saved choice, keeping the bar for missing or unknown ones.
    pub fn from_id(id: &str) -> Self {
        match id {
            "wide" => Self::Wide,
            "fits" => Self::Fits,
            _ => Self::Off,
        }
    }
}

/// How wide pages stretch on a wide window. `Centered` caps a page at `metrics.page` and stands
/// it in the middle of the content area, `Wide` lets it fill the whole content area.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PageWidth {
    #[default]
    Centered,
    Wide,
}

impl PageWidth {
    pub const ALL: [Self; 2] = [Self::Centered, Self::Wide];

    pub fn id(self) -> &'static str {
        match self {
            Self::Centered => "centered",
            Self::Wide => "wide",
        }
    }

    /// The label's Fluent key, resolved by the view when it renders the option cards.
    pub fn key(self) -> &'static str {
        match self {
            Self::Centered => "settings-page-width-centered",
            Self::Wide => "settings-page-width-wide",
        }
    }

    /// Reads a saved width id, keeping the centred layout for missing or unknown choices.
    pub fn from_id(id: &str) -> Self {
        match id {
            "wide" => Self::Wide,
            _ => Self::Centered,
        }
    }
}

/// Whether a settings save should be tried again after a transient failure, which carries the
/// error so the last attempt can show it.
enum SettingsSave {
    Complete,
    Retry(String),
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: i18n::AUTO.to_owned(),
            font: system_font(),
            startup: DEFAULT_STARTUP.to_owned(),
            close_to_tray: true,
            ask_on_close: true,
            tray_icon: true,
        }
    }
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: "dark".to_owned(),
            icons: icons::BASE.to_owned(),
            rounding: Rounding::Rounded.id().to_owned(),
            row_size: RowSize::default().id().to_owned(),
            page_width: PageWidth::default().id().to_owned(),
            font_size: DEFAULT_FONT_SIZE,
            interface_scale: 1.,
            blur: true,
            backdrops: true,
        }
    }
}

impl Default for WindowStyle {
    fn default() -> Self {
        Self {
            transparent: false,
            transparency: ui::BACKDROP_TRANSPARENCY,
            background_image: None,
            background_image_transparency: ui::WALLPAPER_TRANSPARENCY,
            blur: true,
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            server_side_decorations: true,
            #[cfg(target_os = "windows")]
            rounding: Rounding::Rounded.id().to_owned(),
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            rounding: Rounding::Square.id().to_owned(),
            #[cfg(target_os = "macos")]
            rounding: Rounding::Subtle.id().to_owned(),
            controls: true,
            controls_on_left: false,
            #[cfg(not(target_os = "macos"))]
            traffic_lights: false,
            #[cfg(not(target_os = "macos"))]
            traffic_lights_reversed: false,
        }
    }
}

impl Default for Motion {
    fn default() -> Self {
        Self {
            reduce: Stillness::default().id().to_owned(),
            pace: Pace::default().id().to_owned(),
            battery_saver: 0,
            frame_cap: 0,
        }
    }
}

impl Default for PlayerBar {
    fn default() -> Self {
        Self {
            layout: PlayerBarLayout::default().id().to_owned(),
            island: PlayerBarIsland::default().id().to_owned(),
            island_page: true,
            transparent: true,
            time_left: false,
        }
    }
}

impl Default for Sessions {
    fn default() -> Self {
        Self {
            port: teto_core::together::PORT,
        }
    }
}

impl Default for Discord {
    fn default() -> Self {
        Self {
            presence: false,
            application: String::new(),
            show_paused: false,
            mal_button: true,
            anilist_button: true,
            teto_link: true,
        }
    }
}

/// One narrowed filter axis as stored per table: a flag that is on, or a range the user
/// shrank. Whole ranges and flags that are off read as untouched and take no space.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FilterValue {
    Flag(bool),
    Range(f32, f32),
}

/// Everything `state.json` holds: values the app changes on its own
/// while running, so saving them never rewrites `settings.toml`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
struct StateValues {
    sidebar_width: f32,
    sidebar_open: bool,
    sidebar_rail: bool,
    sidebar_right_width: f32,
    sidebar_right_open: bool,
    sidebar_right_tab: SideTab,
    tables: HashMap<String, Layout>,
    sorting: HashMap<String, Option<Sorting>>,
    filters: HashMap<String, HashMap<String, FilterValue>>,
    window: Option<Frame>,
    system_theme: String,
    /// The variant last chosen in each theme family, by family id.
    theme_variants: HashMap<String, String>,
}

impl Default for StateValues {
    fn default() -> Self {
        Self {
            sidebar_width: DEFAULT_SIDEBAR_WIDTH,
            sidebar_open: true,
            sidebar_rail: false,
            sidebar_right_width: DEFAULT_SIDEBAR_RIGHT_WIDTH,
            sidebar_right_open: false,
            sidebar_right_tab: SideTab::Members,
            tables: HashMap::new(),
            sorting: HashMap::new(),
            filters: HashMap::new(),
            window: None,
            system_theme: ThemeKind::Dark.id().to_owned(),
            theme_variants: HashMap::new(),
        }
    }
}

/// Stages the runtime JSON for writes to the state file beside the settings.
struct StateStore {
    path: Option<PathBuf>,
    /// The encoded runtime state last loaded or written.
    saved: Mutex<Option<String>>,
    /// The encoded runtime state no writer has taken yet.
    staged: Mutex<Option<String>>,
}

impl StateStore {
    fn new(path: Option<PathBuf>) -> Self {
        Self {
            path,
            saved: Mutex::new(None),
            staged: Mutex::new(None),
        }
    }

    /// A store kept in the file at `path`, as the settings tests use.
    #[cfg(test)]
    fn at(path: PathBuf) -> Self {
        Self::new(Some(path))
    }

    /// The runtime state last saved, none before the first save.
    fn load(&self) -> Result<Option<StateValues>> {
        let mut saved = lock(&self.saved);
        if saved.is_none()
            && let Some(path) = &self.path
        {
            match fs::read_to_string(path) {
                Ok(encoded) => *saved = Some(encoded),
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(error).context("cannot read app state");
                }
            }
        }
        match saved.as_deref() {
            Some(encoded) => Ok(Some(
                serde_json::from_str(encoded).context("cannot decode app state")?,
            )),
            None => Ok(None),
        }
    }

    /// Encodes `state` as the next value to write, replacing one no writer has taken yet.
    fn stage(&self, state: &StateValues) -> Result<()> {
        let encoded = serde_json::to_string(state).context("cannot encode app state")?;
        *lock(&self.staged) = Some(encoded);
        Ok(())
    }

    /// Takes the latest staged value and writes it to the state file. A failed write leaves it
    /// staged unless a newer one arrived, and the UI thread calls this only on quit.
    fn write_staged(&self) -> Result<()> {
        let Some(staged) = lock(&self.staged).take() else {
            return Ok(());
        };
        let written = self.write(&staged);
        if written.is_err() {
            lock(&self.staged).get_or_insert(staged);
        }
        written.context("cannot save app state")
    }

    fn write(&self, encoded: &str) -> Result<()> {
        let mut saved = lock(&self.saved);
        *saved = Some(encoded.to_owned());
        if let Some(path) = &self.path {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).context("cannot create the state folder")?;
            }
            fs::write(path, encoded).context("cannot write app state")?;
        }
        Ok(())
    }

    #[cfg(test)]
    fn save(&self, state: &StateValues) -> Result<()> {
        self.stage(state)?;
        self.write_staged()
    }
}

/// Preferences from `settings.toml` and runtime state from `state.json`, each saved on its own
/// debounce. `broken` protects a file that does not read from being overwritten with defaults.
pub struct AppSettings {
    values: Values,
    state: StateValues,
    path: PathBuf,
    /// The theme files in the user's themes folder.
    themes: Vec<ThemeVariant>,
    /// The bundled themes and `themes`, grouped the way the Appearance page lists them.
    families: Vec<ThemeFamily>,
    store: Arc<StateStore>,
    save: Option<Task<()>>,
    save_state: Option<Task<()>>,
    /// Set from a runtime state change until the debounce stages it for writing.
    state_changed: bool,
    watch: Option<Subscription>,
    writable: bool,
    /// What `settings.toml` held when it was last read or written, so the watcher can tell our
    /// own writes from another program's and a save can edit the text in place.
    disk: Option<Vec<u8>>,
    /// The line to fix while `settings.toml` does not read.
    broken: Option<usize>,
    /// Set once a save gives up after its retries, so the failure toast shows once until a
    /// save lands again.
    failing: bool,
}

/// Emitted after settings reload or the selected custom palette changes.
/// Theme owners repaint because a reload never calls `Theme::set` itself.
pub struct Reloaded;

impl EventEmitter<Reloaded> for AppSettings {}

impl AppSettings {
    /// Loads from the standard config path, with the runtime state in the JSON file beside
    /// the settings.
    pub fn load() -> Self {
        let path = settings_path();
        let store = StateStore::new(
            path.parent()
                .map(|folder| folder.join("state.json"))
                .or_else(|| Some(path.clone())),
        );
        Self::load_from(path, store)
    }

    /// A missing or unreadable `state.json` yields the default runtime state. Without a
    /// `settings.toml`, one holding only the header is made, so there is one to edit.
    fn load_from(path: PathBuf, store: StateStore) -> Self {
        let state = match store.load() {
            Ok(Some(saved)) => saved,
            Ok(None) => StateValues::default(),
            Err(error) => {
                log::warn!("settings: cannot load app state: {error:#}");
                StateValues::default()
            }
        };
        let (bytes, writable) = match fs::read(&path) {
            Ok(bytes) => (Some(bytes), true),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => (None, true),
            Err(error) => {
                log::warn!("settings: cannot read {}: {error}", path.display());
                (None, false)
            }
        };
        let read = bytes.map(|bytes| {
            let text = String::from_utf8_lossy(&bytes);
            warn_unknown(&path, &text);
            (file::read(&text), bytes)
        });
        let (values, writable, disk, broken) = match read {
            Some((Ok(values), bytes)) => (values, writable, Some(bytes), None),
            Some((Err(line), _)) => {
                log::warn!("settings: cannot read {}, line {line}", path.display());
                (Values::default(), false, None, Some(line))
            }
            None if writable => {
                let created = path
                    .parent()
                    .map_or(Ok(()), fs::create_dir_all)
                    .context("cannot create the settings folder")
                    .and_then(|()| write_settings(&path, file::HEADER.as_bytes()));
                let disk = match created {
                    Ok(()) => Some(file::HEADER.as_bytes().to_vec()),
                    Err(error) => {
                        log::warn!("settings: cannot create {}: {error:#}", path.display());
                        None
                    }
                };
                (Values::default(), true, disk, None)
            }
            None => (Values::default(), false, None, None),
        };

        let themes = themes::load(&themes_path(&path), &[]).themes;
        let families = themes::catalog(&themes);

        Self {
            values,
            state,
            path,
            themes,
            families,
            store: Arc::new(store),
            save: None,
            save_state: None,
            state_changed: false,
            watch: None,
            writable,
            disk,
            broken,
            failing: false,
        }
    }

    /// Tells the user that `settings.toml` does not read, and that changes are not saved until it
    /// does. Does nothing while the file is fine.
    pub fn report_broken(&self, cx: &mut App) {
        if let Some(line) = self.broken {
            Toasts::about(
                Outcome::Failed,
                "toast-settings-broken",
                line.to_string(),
                cx,
            );
        }
    }

    /// Whether the player bar holds the Sessions button.
    pub fn sessions_button(&self) -> bool {
        self.panels().holds(Item::Sessions)
    }

    /// What every slot of the bars holds.
    pub fn panels(&self) -> Panels {
        match &self.values.panels {
            Some(stored) => Panels::read(stored),
            None => Panels::default(),
        }
    }

    /// The port a session the user hosts is reached on, the usual one when the file holds one that
    /// cannot be.
    pub fn session_port(&self) -> u16 {
        match teto_core::platform::firewall::PORTS.contains(&self.values.sessions.port) {
            true => self.values.sessions.port,
            false => teto_core::together::PORT,
        }
    }

    /// Whether what is watched is shown on the user's Discord profile.
    pub fn discord_presence(&self) -> bool {
        self.values.discord.presence
    }

    /// The user's own application for the Discord status, when they gave a valid id. Without one the
    /// status goes under Teto's.
    pub fn discord_application(&self) -> Option<ApplicationId> {
        ApplicationId::read(&self.values.discord.application).ok()
    }

    /// Whether the Discord status stays up while the episode is paused.
    pub fn discord_show_paused(&self) -> bool {
        self.values.discord.show_paused
    }

    /// Whether the Discord status carries a button to the anime's MyAnimeList page.
    pub fn discord_mal_button(&self) -> bool {
        self.values.discord.mal_button
    }

    /// Whether the Discord status carries a button to the anime's AniList page.
    pub fn discord_anilist_button(&self) -> bool {
        self.values.discord.anilist_button
    }

    /// Whether the Discord status leads to Teto's own page.
    pub fn discord_teto_link(&self) -> bool {
        self.values.discord.teto_link
    }

    pub fn close_to_tray(&self) -> bool {
        self.values.general.close_to_tray
    }

    pub fn closing(&self) -> Closing {
        match (self.close_to_tray(), self.values.general.ask_on_close) {
            (true, true) => Closing::Ask,
            (true, false) => Closing::Stay,
            (false, _) => Closing::Quit,
        }
    }

    pub fn tray_icon(&self) -> bool {
        self.values.general.tray_icon
    }

    /// Whether the values come from a `settings.toml` Teto can save to. It is false while the
    /// file cannot be read or does not parse, when defaults stand in for what the user chose.
    pub fn writable(&self) -> bool {
        self.writable
    }

    pub fn sidebar_width(&self) -> f32 {
        self.state.sidebar_width
    }

    pub fn sidebar_open(&self) -> bool {
        self.state.sidebar_open
    }

    pub fn sidebar_rail(&self) -> bool {
        self.state.sidebar_rail
    }

    pub fn sidebar_right_width(&self) -> f32 {
        self.state.sidebar_right_width
    }

    pub fn sidebar_right_open(&self) -> bool {
        self.state.sidebar_right_open
    }

    /// The panel the right sidebar shows.
    pub fn sidebar_right_tab(&self) -> SideTab {
        self.state.sidebar_right_tab
    }

    pub fn language(&self) -> &str {
        &self.values.general.language
    }

    pub fn font(&self) -> &str {
        &self.values.general.font
    }

    pub fn startup(&self) -> &str {
        &self.values.general.startup
    }

    pub fn theme(&self) -> &str {
        &self.values.appearance.theme
    }

    /// Every theme file, bundled first and then the user's, grouped into families. The built-in
    /// System, Dark and Light themes are not in it and stay in `ThemeKind::ALL`.
    pub fn theme_families(&self) -> &[ThemeFamily] {
        &self.families
    }

    /// The family and variant of the selected theme, or `None` while a built-in theme is
    /// selected or the selected file is gone.
    pub fn theme_variant(&self) -> Option<(&ThemeFamily, &ThemeVariant)> {
        self.families.iter().find_map(|family| {
            family
                .variant(self.theme())
                .map(|variant| (family, variant))
        })
    }

    /// The variant choosing `family` would select: the one last chosen in it, else the first
    /// whose lightness matches the system appearance, else the first.
    pub fn family_variant(&self, family: &str, cx: &App) -> Option<&ThemeVariant> {
        let family = self.families.iter().find(|found| found.id == family)?;
        let light = ThemeKind::System.resolved(cx) == ThemeKind::Light;
        self.state
            .theme_variants
            .get(&family.id)
            .and_then(|id| family.variant(id))
            .or_else(|| {
                family
                    .variants
                    .iter()
                    .find(|variant| variant.is_light() == light)
            })
            .or_else(|| family.variants.first())
    }

    /// The arrangement of the workspace's playback controls. Unknown saved ids use Classic, and
    /// so does Compact while the bar may float as an island, which is as low in every layout.
    /// Compact stays saved and comes back once the island is off.
    pub fn player_bar_layout(&self) -> PlayerBarLayout {
        match PlayerBarLayout::from_id(&self.values.player_bar.layout) {
            PlayerBarLayout::Compact if self.player_bar_island() != PlayerBarIsland::Off => {
                PlayerBarLayout::Classic
            }
            layout => layout,
        }
    }

    /// When the player bar floats as an island. Unknown saved ids keep the bar.
    pub fn player_bar_island(&self) -> PlayerBarIsland {
        PlayerBarIsland::from_id(&self.values.player_bar.island)
    }

    /// Whether the island stands in the middle of the page rather than of the window.
    pub fn player_bar_island_page(&self) -> bool {
        self.values.player_bar.island_page
    }

    /// Whether the user asked for a see-through player bar. What the bar does is
    /// `player_bar_translucent`, which also needs the blur.
    pub fn player_bar_transparent(&self) -> bool {
        self.values.player_bar.transparent
    }

    /// Whether the player bar is drawn see-through with pages scrolling under it. It takes Blur
    /// UI as well, since without the blur the bar's text would sit on the bare page.
    pub fn player_bar_translucent(&self) -> bool {
        self.player_bar_transparent() && self.blur()
    }

    /// Whether the player bar shows the time left in the episode where it would show its length.
    pub fn player_bar_time_left(&self) -> bool {
        self.values.player_bar.time_left
    }

    pub fn icons(&self) -> &str {
        &self.values.appearance.icons
    }

    pub fn rounding(&self) -> &str {
        &self.values.appearance.rounding
    }

    /// How tall table rows stand. An unknown saved id reads as standard.
    pub fn row_size(&self) -> RowSize {
        RowSize::from_id(&self.values.appearance.row_size)
    }

    /// How wide pages stretch on a wide window. An unknown saved id reads as centred.
    pub fn page_width(&self) -> PageWidth {
        PageWidth::from_id(&self.values.appearance.page_width)
    }

    /// Whether pages lay a darkened accent behind the hero.
    pub fn backdrops(&self) -> bool {
        self.values.appearance.backdrops
    }

    /// Whether the app paints its frosted treatments. See `ui::blurring`.
    pub fn blur(&self) -> bool {
        self.values.appearance.blur
    }

    pub fn blur_window(&self) -> bool {
        self.values.window.blur
    }

    pub fn stillness(&self) -> Stillness {
        Stillness::from_id(&self.values.motion.reduce)
    }

    pub fn pace(&self) -> Pace {
        Pace::from_id(&self.values.motion.pace)
    }

    /// The shortest frame interval of the window while it is behind others. Set only in
    /// settings.toml and read once at start.
    pub fn battery_saver(&self) -> Option<Duration> {
        frame_interval(self.values.motion.battery_saver)
    }

    /// The shortest frame interval the window keeps even while it is in front. Set only in
    /// settings.toml and read once at start.
    pub fn frame_cap(&self) -> Option<Duration> {
        frame_interval(self.values.motion.frame_cap)
    }

    pub fn system_theme(&self) -> ThemeKind {
        ThemeKind::from_id(&self.state.system_theme)
    }

    pub fn look(&self) -> Look {
        Look {
            kind: ThemeKind::from_id(self.theme()),
            rounding: Rounding::from_id(self.rounding()),
            rows: self.row_size(),
            font: self.font_size(),
            transparent: self.transparent(),
            transparency: self.transparency(),
            blur: self.blur(),
            blur_window: self.blur_window(),
            tint: None,
            tint_secondary: None,
        }
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub fn server_side_decorations(&self) -> bool {
        self.values.window.server_side_decorations
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub fn window_decorations(&self) -> WindowDecorations {
        match self.server_side_decorations() {
            true => WindowDecorations::Server,
            false => WindowDecorations::Client,
        }
    }

    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "freebsd",
        target_os = "macos"
    ))]
    pub fn window_rounding(&self) -> Rounding {
        Rounding::from_id(&self.values.window.rounding)
    }

    pub fn window_controls(&self) -> bool {
        self.values.window.controls
    }

    #[cfg(not(target_os = "macos"))]
    pub fn traffic_light_controls(&self) -> bool {
        self.values.window.traffic_lights
    }

    /// Whether the traffic light controls swap minimize and maximize.
    #[cfg(not(target_os = "macos"))]
    pub fn traffic_light_reversed(&self) -> bool {
        self.values.window.traffic_lights_reversed
    }

    pub fn controls_on_left(&self) -> bool {
        self.values.window.controls_on_left
    }

    pub fn font_size(&self) -> f32 {
        self.values
            .appearance
            .font_size
            .clamp(ui::MIN_FONT, ui::MAX_FONT)
    }

    /// How many times larger than the display's own scale the window draws everything.
    pub fn interface_scale(&self) -> f32 {
        self.values
            .appearance
            .interface_scale
            .clamp(ui::MIN_SCALE, ui::MAX_SCALE)
    }

    /// Whether the window's fills are thinned to show what is behind them: the background
    /// image when there is one, the desktop otherwise.
    pub fn transparent(&self) -> bool {
        match self.background_image() {
            Some(_) => self.transparency() > 0.,
            None => self.values.window.transparent,
        }
    }

    /// How see-through the window is over the background image when there is one, and over
    /// the desktop otherwise.
    pub fn transparency(&self) -> f32 {
        let window = &self.values.window;
        match window.background_image {
            Some(_) => window.background_image_transparency,
            None => window.transparency,
        }
        .clamp(0., ui::MAX_TRANSPARENCY)
    }

    /// The image laid behind the whole window, when the user chose one.
    pub fn background_image(&self) -> Option<&Path> {
        self.values.window.background_image.as_deref()
    }

    /// The colours and sizes the selected theme file sets, none for a built-in theme.
    pub fn theme_overrides(&self) -> ThemeOverrides {
        self.theme_variant()
            .map(|(_, variant)| variant.overrides.clone())
            .unwrap_or_default()
    }

    /// Deletes the user's theme family `id` from the themes folder and says whether it worked.
    /// A selected theme in it falls back to Dark. A failure is logged and shown as a toast.
    pub fn delete_theme_family(&mut self, id: &str, cx: &mut Context<Self>) -> bool {
        let Some(family) = self.families.iter().find(|family| family.id == id).cloned() else {
            return false;
        };
        let directory = themes_path(&self.path);
        if let Err(error) = themes::remove(&family, &directory) {
            log::warn!("settings: cannot delete theme {id}: {error:#}");
            Toasts::about(
                Outcome::Failed,
                "toast-theme-delete-failed",
                family.name,
                cx,
            );
            return false;
        }
        log::info!("settings: deleted theme {id}");
        let loaded = themes::load(&directory, &self.themes);
        self.families = themes::catalog(&loaded.themes);
        self.themes = loaded.themes;
        if family.variant(self.theme()).is_some() {
            self.set_theme(ThemeKind::Dark.id(), cx);
        }
        if self.state.theme_variants.remove(id).is_some() {
            self.schedule_state_save(cx);
        }
        cx.notify();
        true
    }

    /// Creates and returns the folder that holds custom themes.
    pub fn ensure_themes_directory(&self) -> PathBuf {
        let path = themes_path(&self.path);
        if let Err(error) = fs::create_dir_all(&path) {
            log::warn!("settings: cannot create {}: {error}", path.display());
        }
        path
    }

    pub fn set_sessions_button(&mut self, shown: bool, cx: &mut Context<Self>) {
        let mut panels = self.panels();
        match shown {
            true => _ = panels.show(Item::Sessions),
            false => panels.hide(Item::Sessions),
        }
        self.set_panels(panels, cx);
    }

    pub fn set_panels(&mut self, panels: Panels, cx: &mut Context<Self>) {
        let stored = Some(panels.stored());
        if self.values.panels == stored {
            return;
        }
        self.values.panels = stored;
        self.schedule_save(cx);
    }

    /// Puts the bars back the way a first run has them.
    pub fn reset_panels(&mut self, cx: &mut Context<Self>) {
        self.values.panels = None;
        self.schedule_save(cx);
    }

    pub fn set_session_port(&mut self, port: u16, cx: &mut Context<Self>) {
        if self.values.sessions.port != port {
            self.values.sessions.port = port;
            self.schedule_save(cx);
        }
    }

    pub fn set_discord_presence(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.values.discord.presence = enabled;
        self.schedule_save(cx);
    }

    /// Keeps the user's own application for the status, or forgets it, which leaves Teto's.
    pub fn set_discord_application(&mut self, id: Option<ApplicationId>, cx: &mut Context<Self>) {
        self.values.discord.application = id.map_or_else(String::new, |id| id.as_str().to_owned());
        self.schedule_save(cx);
    }

    pub fn set_discord_mal_button(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.values.discord.mal_button = shown;
        self.schedule_save(cx);
    }

    pub fn set_discord_anilist_button(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.values.discord.anilist_button = shown;
        self.schedule_save(cx);
    }

    pub fn set_discord_teto_link(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.values.discord.teto_link = shown;
        self.schedule_save(cx);
    }

    pub fn set_discord_show_paused(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.values.discord.show_paused = enabled;
        self.schedule_save(cx);
    }

    /// The keys the user chose for shortcuts, by shortcut id.
    pub fn keybinds(&self) -> &BTreeMap<String, Vec<String>> {
        &self.values.keybinds
    }

    /// Replaces the keys the user chose for shortcuts. The app binds them once observers hear
    /// of the change.
    pub fn set_keybinds(
        &mut self,
        keybinds: BTreeMap<String, Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        self.values.keybinds = keybinds;
        self.schedule_save(cx);
    }

    pub fn set_closing(&mut self, closing: Closing, cx: &mut Context<Self>) {
        self.values.general.close_to_tray = closing != Closing::Quit;
        self.values.general.ask_on_close = closing == Closing::Ask;
        self.schedule_save(cx);
    }

    pub fn set_tray_icon(&mut self, tray_icon: bool, cx: &mut Context<Self>) {
        self.values.general.tray_icon = tray_icon;
        self.schedule_save(cx);
    }

    pub fn table(&self, table: &str) -> Layout {
        self.state.tables.get(table).cloned().unwrap_or_default()
    }

    /// Saves quietly: a column drag calls this on every move, and the table already shows the
    /// layout it hands in, while waking every settings observer would rebuild far more.
    pub fn set_table(&mut self, table: &str, layout: Layout, cx: &mut Context<Self>) {
        if self.state.tables.get(table) == Some(&layout) {
            return;
        }
        self.state.tables.insert(table.to_owned(), layout);
        self.save_state_quietly(cx);
    }

    pub fn sorting(&self, table: &str) -> Option<Option<Sorting>> {
        self.state.sorting.get(table).cloned()
    }

    pub fn set_sorting(&mut self, table: &str, sorting: Option<Sorting>, cx: &mut Context<Self>) {
        if self.state.sorting.get(table) == Some(&sorting) {
            return;
        }
        self.state.sorting.insert(table.to_owned(), sorting);
        self.schedule_state_save(cx);
    }

    /// The narrowed filter axes stored under a table key, if any.
    pub fn filters(&self, table: &str) -> Option<HashMap<String, FilterValue>> {
        self.state.filters.get(table).cloned()
    }

    /// Stores the narrowed filter axes of a table. An empty map drops the entry, so resetting
    /// a table clears its stored filters on the next store.
    pub fn set_filters(
        &mut self,
        table: &str,
        filters: HashMap<String, FilterValue>,
        cx: &mut Context<Self>,
    ) {
        if filters.is_empty() {
            if self.state.filters.remove(table).is_none() {
                return;
            }
        } else {
            if self.state.filters.get(table) == Some(&filters) {
                return;
            }
            self.state.filters.insert(table.to_owned(), filters);
        }
        self.schedule_state_save(cx);
    }

    /// Saves quietly: a drag of the edge calls this on every move, and the sidebar holds its
    /// own width and fold while it runs, reading these only when it is built.
    pub fn set_sidebar(&mut self, width: f32, open: bool, rail: bool, cx: &mut Context<Self>) {
        if self.state.sidebar_width == width
            && self.state.sidebar_open == open
            && self.state.sidebar_rail == rail
        {
            return;
        }
        self.state.sidebar_width = width;
        self.state.sidebar_open = open;
        self.state.sidebar_rail = rail;
        self.save_state_quietly(cx);
    }

    /// Saves quietly, for the same reason as `set_sidebar`.
    pub fn set_sidebar_right_width(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.state.sidebar_right_width == width {
            return;
        }
        self.state.sidebar_right_width = width;
        self.save_state_quietly(cx);
    }

    pub fn set_sidebar_right_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.state.sidebar_right_open = open;
        self.schedule_state_save(cx);
    }

    pub fn set_sidebar_right_tab(&mut self, tab: SideTab, cx: &mut Context<Self>) {
        if self.state.sidebar_right_tab == tab {
            return;
        }
        self.state.sidebar_right_tab = tab;
        self.schedule_state_save(cx);
    }

    pub fn set_language(&mut self, language: impl Into<String>, cx: &mut Context<Self>) {
        self.values.general.language = language.into();
        i18n::set(i18n::resolve(&self.values.general.language));
        cx.refresh_windows();
        self.schedule_save(cx);
    }

    pub fn set_font(&mut self, font: impl Into<String>, cx: &mut Context<Self>) {
        let font = font.into();
        if self.values.general.font == font {
            return;
        }
        self.values.general.font = font;
        cx.refresh_windows();
        self.schedule_save(cx);
    }

    pub fn set_startup(&mut self, screen: impl Into<String>, cx: &mut Context<Self>) {
        let screen = screen.into();
        if self.values.general.startup == screen {
            return;
        }
        self.values.general.startup = screen;
        self.schedule_save(cx);
    }

    /// Selects a built-in theme by its `ThemeKind` id or a theme file by its variant id, and
    /// remembers a variant as the one its family opens on next time.
    pub fn set_theme(&mut self, theme: impl Into<String>, cx: &mut Context<Self>) {
        self.values.appearance.theme = theme.into();
        if let Some(family) = self.theme_variant().map(|(family, _)| family.id.clone())
            && self.state.theme_variants.get(&family) != Some(&self.values.appearance.theme)
        {
            let variant = self.values.appearance.theme.clone();
            self.state.theme_variants.insert(family, variant);
            self.schedule_state_save(cx);
        }
        self.schedule_save(cx);
    }

    /// Selects the variant `family_variant` picks for `family`. Returns false and changes
    /// nothing when there is no such family.
    pub fn set_theme_family(&mut self, family: &str, cx: &mut Context<Self>) -> bool {
        let Some(variant) = self
            .family_variant(family, cx)
            .map(|variant| variant.id.clone())
        else {
            return false;
        };
        self.set_theme(variant, cx);
        true
    }

    /// Applies a player bar layout immediately and saves it in the appearance preferences.
    pub fn set_player_bar_layout(&mut self, layout: PlayerBarLayout, cx: &mut Context<Self>) {
        self.values.player_bar.layout = layout.id().to_owned();
        self.schedule_save(cx);
    }

    /// Applies when the player bar floats as an island and saves it.
    pub fn set_player_bar_island(&mut self, island: PlayerBarIsland, cx: &mut Context<Self>) {
        self.values.player_bar.island = island.id().to_owned();
        self.schedule_save(cx);
    }

    pub fn set_player_bar_island_page(&mut self, page: bool, cx: &mut Context<Self>) {
        self.values.player_bar.island_page = page;
        self.schedule_save(cx);
    }

    /// Lets the page scroll under the player bar, or restores the solid bar below the page.
    pub fn set_player_bar_transparent(&mut self, transparent: bool, cx: &mut Context<Self>) {
        self.values.player_bar.transparent = transparent;
        self.schedule_save(cx);
    }

    pub fn set_player_bar_time_left(&mut self, time_left: bool, cx: &mut Context<Self>) {
        self.values.player_bar.time_left = time_left;
        self.schedule_save(cx);
    }

    pub fn set_icons(&mut self, pack: impl Into<String>, cx: &mut Context<Self>) {
        let pack = pack.into();
        if self.values.appearance.icons == pack {
            return;
        }
        icons::set(&pack);
        self.values.appearance.icons = pack;
        cx.refresh_windows();
        self.schedule_save(cx);
    }

    pub fn set_rounding(&mut self, rounding: impl Into<String>, cx: &mut Context<Self>) {
        self.values.appearance.rounding = rounding.into();
        self.schedule_save(cx);
    }

    pub fn set_row_size(&mut self, rows: RowSize, cx: &mut Context<Self>) {
        self.values.appearance.row_size = rows.id().to_owned();
        self.schedule_save(cx);
    }

    /// Saves the page width and redraws every window, since each page reads it while rendering.
    pub fn set_page_width(&mut self, width: PageWidth, cx: &mut Context<Self>) {
        if self.page_width() == width {
            return;
        }
        self.values.appearance.page_width = width.id().to_owned();
        cx.refresh_windows();
        self.schedule_save(cx);
    }

    pub fn set_blur(&mut self, blur: bool, cx: &mut Context<Self>) {
        self.values.appearance.blur = blur;
        self.schedule_save(cx);
    }

    pub fn set_blur_window(&mut self, blur: bool, cx: &mut Context<Self>) {
        self.values.window.blur = blur;
        self.schedule_save(cx);
    }

    pub fn set_stillness(&mut self, stillness: Stillness, cx: &mut Context<Self>) {
        if self.stillness() == stillness {
            return;
        }
        self.values.motion.reduce = stillness.id().to_owned();
        ui::motion::apply(stillness, self.pace(), cx);
        self.schedule_save(cx);
    }

    pub fn set_pace(&mut self, pace: Pace, cx: &mut Context<Self>) {
        if self.pace() == pace {
            return;
        }
        self.values.motion.pace = pace.id().to_owned();
        ui::motion::apply(self.stillness(), pace, cx);
        self.schedule_save(cx);
    }

    pub fn set_system_theme(&mut self, kind: ThemeKind, cx: &mut Context<Self>) {
        if self.system_theme() == kind {
            return;
        }
        self.state.system_theme = kind.id().to_owned();
        self.schedule_state_save(cx);
    }

    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    pub fn set_server_side_decorations(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.values.window.server_side_decorations = shown;
        self.schedule_save(cx);
    }

    #[cfg(any(
        target_os = "windows",
        target_os = "linux",
        target_os = "freebsd",
        target_os = "macos"
    ))]
    pub fn set_window_rounding(&mut self, rounding: Rounding, cx: &mut Context<Self>) {
        self.values.window.rounding = rounding.id().to_owned();
        self.schedule_save(cx);
    }

    pub fn set_window_controls(&mut self, shown: bool, cx: &mut Context<Self>) {
        self.values.window.controls = shown;
        self.schedule_save(cx);
    }

    pub fn set_controls_on_left(&mut self, left: bool, cx: &mut Context<Self>) {
        self.values.window.controls_on_left = left;
        self.schedule_save(cx);
    }

    pub fn set_font_size(&mut self, size: f32, cx: &mut Context<Self>) {
        self.values.appearance.font_size = size.clamp(ui::MIN_FONT, ui::MAX_FONT);
        self.schedule_save(cx);
    }

    pub fn reset_font_size(&mut self, cx: &mut Context<Self>) {
        self.set_font_size(DEFAULT_FONT_SIZE, cx);
    }

    /// Keeps `scale` to two decimals, so the file holds `1.1` rather than a float's tail.
    pub fn set_interface_scale(&mut self, scale: f32, cx: &mut Context<Self>) {
        let scale = (scale.clamp(ui::MIN_SCALE, ui::MAX_SCALE) * 100.).round() / 100.;
        self.values.appearance.interface_scale = scale;
        self.schedule_save(cx);
    }

    /// Makes the window see-through to the desktop or opaque. A window with a background
    /// image shows that instead, at its own transparency, so this waits until the image goes.
    pub fn set_transparent(&mut self, transparent: bool, cx: &mut Context<Self>) {
        if self.background_image().is_none() {
            self.values.window.transparent = transparent;
        }
        self.schedule_save(cx);
    }

    /// Sets how see-through the window is over what `transparency` reads: the background
    /// image when there is one, the desktop otherwise.
    pub fn set_transparency(&mut self, transparency: f32, cx: &mut Context<Self>) {
        let transparency = transparency.clamp(0., ui::MAX_TRANSPARENCY);
        let window = &mut self.values.window;
        match window.background_image {
            Some(_) => window.background_image_transparency = transparency,
            None => window.transparency = transparency,
        }
        self.schedule_save(cx);
    }

    /// Lays `image` behind the whole window, or takes the image away with none. A window that
    /// had no image starts at `ui::WALLPAPER_TRANSPARENCY`, wherever the slider was left the last
    /// time one was shown. Swapping one image for another keeps the slider where it is.
    pub fn set_background_image(&mut self, image: Option<PathBuf>, cx: &mut Context<Self>) {
        let window = &mut self.values.window;
        if image.is_some() && window.background_image.is_none() {
            window.background_image_transparency = ui::WALLPAPER_TRANSPARENCY;
        }
        window.background_image = image;
        self.schedule_save(cx);
    }

    /// Saves the window frame now and on every move or resize.
    pub fn watch_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_frame(window, cx);
        self.watch = Some(cx.observe_window_bounds(window, |this, window, cx| {
            this.keep_frame(window, cx);
        }));
    }

    fn keep_frame(&mut self, window: &Window, cx: &mut Context<Self>) {
        let frame = Frame::of(window);
        if !frame.sane() || self.state.window == Some(frame) {
            return;
        }
        self.state.window = Some(frame);
        // Nothing draws the stored frame, so a move or resize wakes no observer.
        self.save_state_quietly(cx);
    }

    /// Wakes observers and debounces a `settings.toml` write.
    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.save_quietly(cx);
    }

    /// Debounces a `settings.toml` write. Replacing the task restarts the delay.
    fn save_quietly(&mut self, cx: &mut Context<Self>) {
        self.save = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            for attempt in 0..=SAVE_RETRIES {
                let Ok(result) = this.update(cx, |this, cx| this.save_now(cx)) else {
                    break;
                };
                let SettingsSave::Retry(error) = result else {
                    break;
                };
                if attempt == SAVE_RETRIES {
                    this.update(cx, |this, cx| this.give_up(error, cx)).ok();
                    break;
                }
                cx.background_executor().timer(SAVE_RETRY_DELAY).await;
            }
        }));
    }

    /// Wakes observers and debounces a `state.json` write.
    fn schedule_state_save(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.save_state_quietly(cx);
    }

    /// Debounces a `state.json` write without waking settings observers. The state is encoded
    /// on the UI thread and written on a background one.
    fn save_state_quietly(&mut self, cx: &mut Context<Self>) {
        self.state_changed = true;
        self.save_state = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            let Ok(store) = this.update(cx, |this, _| this.stage_state()) else {
                return;
            };
            // Should a newer save drop this task before the write runs, the value stays staged
            // and that save writes it.
            let written = cx
                .background_executor()
                .spawn(async move { store.write_staged() })
                .await;
            if let Err(error) = written {
                log::error!("settings: cannot save app state: {error:#}");
            }
        }));
    }

    /// Stages the current runtime state for the next write and hands back the store to write it.
    fn stage_state(&mut self) -> Arc<StateStore> {
        self.state_changed = false;
        if let Err(error) = self.store.stage(&self.state) {
            log::error!("settings: cannot save app state: {error:#}");
        }
        self.store.clone()
    }

    /// Writes the settings and any runtime state not yet on disk before the app exits, waiting
    /// for a write already under way.
    pub fn save_on_quit(&mut self, cx: &mut Context<Self>) {
        cx.on_app_quit(|this, cx| {
            if this.save.take().is_some() {
                this.save_now(cx);
            }
            this.save_state = None;
            if this.state_changed {
                this.stage_state();
            }
            if let Err(error) = this.store.write_staged() {
                log::error!("settings: cannot save app state on quit: {error:#}");
            }
            std::future::ready(())
        })
        .detach();
    }

    /// Tells the user that `settings.toml` could not be written, once per run of failed saves.
    fn give_up(&mut self, error: String, cx: &mut App) {
        if std::mem::replace(&mut self.failing, true) {
            return;
        }
        Toasts::with_detail(
            Outcome::Failed,
            "toast-settings-save-failed",
            None,
            error,
            cx,
        );
    }

    /// Writes `settings.toml` now, or logs why it cannot. A save skipped because another
    /// program changed the file warns the user when the reload that follows drops their change.
    fn save_now(&mut self, cx: &mut App) -> SettingsSave {
        if !self.writable {
            return SettingsSave::Complete;
        }
        let Some(parent) = self.path.parent() else {
            return SettingsSave::Complete;
        };
        if let Err(error) = fs::create_dir_all(parent) {
            log::error!("settings: cannot create {}: {error}", parent.display());
            return SettingsSave::Retry(error.to_string());
        }

        let previous = self.disk.as_deref().map(String::from_utf8_lossy);
        let bytes = match file::write(&self.values, previous.as_deref().unwrap_or("")) {
            Ok(text) => text.into_bytes(),
            Err(error) => {
                log::error!("settings: cannot serialize values: {error}");
                return SettingsSave::Complete;
            }
        };
        let current = match fs::read(&self.path) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => {
                log::warn!("settings: cannot read {}: {error}", self.path.display());
                return SettingsSave::Retry(error.to_string());
            }
        };
        if current != self.disk {
            log::warn!(
                "settings: not saving {}, file changed on disk",
                self.path.display()
            );
            if current
                .as_deref()
                .is_some_and(|current| overrides(current, &self.values))
            {
                Toasts::show(Outcome::Warning, "toast-settings-overwritten", cx);
            }
            return SettingsSave::Complete;
        }
        if let Err(error) = save_settings(&self.path, &bytes, current.as_deref()) {
            log::error!("settings: cannot write {}: {error:#}", self.path.display());
            return SettingsSave::Retry(format!("{error:#}"));
        }
        self.disk = Some(bytes);
        self.failing = false;
        SettingsSave::Complete
    }

    /// Makes the config and themes folders the settings live in.
    pub fn watch_files(&mut self, _cx: &mut Context<Self>) {
        if let Some(folder) = self.path.parent()
            && let Err(error) = fs::create_dir_all(folder)
        {
            log::warn!("settings: cannot create {}: {error}", folder.display());
        }
        let themes = themes_path(&self.path);
        if let Err(error) = fs::create_dir_all(&themes) {
            log::warn!("settings: cannot create {}: {error}", themes.display());
        }
    }
}

/// The saved window frame and its display, if its centre still lands on a connected display.
pub fn window_placement(least: Size<Pixels>, cx: &App) -> Option<(WindowBounds, DisplayId)> {
    let frame = Hub::global(cx).settings.read(cx).state.window?;
    if !frame.sane() {
        return None;
    }

    let placement = frame.placement(least);
    let bounds = placement.get_bounds();
    cx.displays()
        .iter()
        .find(|display| display.bounds().contains(&bounds.center()))
        .map(|display| (placement, display.id()))
}

/// Starts saving the window frame for the next launch.
pub fn remember_window(window: &mut Window, cx: &mut App) {
    let settings = Hub::global(cx).settings.clone();
    settings.update(cx, |settings, cx| settings.watch_window(window, cx));
}

/// Whether reloading `current` from disk would replace `ours`. A file that does not read is left
/// to the broken-file toast, since the reload keeps our values.
fn overrides(current: &[u8], ours: &Values) -> bool {
    file::read(&String::from_utf8_lossy(current))
        .is_ok_and(|theirs| file::json(&theirs).ok() != file::json(ours).ok())
}

fn themes_path(settings: &Path) -> PathBuf {
    settings
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(THEMES_DIRECTORY)
}

/// Keeps the previous valid settings in `settings.backup.toml` before saving a new version.
/// Unchanged saves and empty or broken previous files leave the backup alone. The caller must
/// check that `previous` still matches the last contents it accepted from disk.
fn save_settings(path: &Path, bytes: &[u8], previous: Option<&[u8]>) -> Result<()> {
    if previous == Some(bytes) {
        return Ok(());
    }
    if let Some(previous) =
        previous.filter(|previous| file::read(&String::from_utf8_lossy(previous)).is_ok())
    {
        write_settings(&path.with_file_name("settings.backup.toml"), previous)
            .context("cannot back up settings")?;
    }
    write_settings(path, bytes)
}

/// Replaces settings with a synced file beside the destination, so an interrupted save leaves
/// the previous contents intact. Symlinks keep pointing to their target. On unix only the owner
/// may read it, since an older Teto kept scrobbling keys in it.
fn write_settings(path: &Path, bytes: &[u8]) -> Result<()> {
    let path = match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(path).context("cannot resolve settings symlink")?
        }
        Ok(_) => path.to_owned(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => path.to_owned(),
        Err(error) => return Err(error).context("cannot inspect settings file"),
    };
    let parent = path.parent().context("cannot find settings directory")?;
    match fs::metadata(&path) {
        Ok(metadata) => anyhow::ensure!(
            !metadata.permissions().readonly(),
            "cannot write read-only settings file"
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).context("cannot read settings permissions"),
    }
    let mut temporary = tempfile::Builder::new()
        .prefix(".settings-")
        .tempfile_in(parent)
        .context("cannot create temporary settings file")?;
    temporary
        .write_all(bytes)
        .context("cannot write temporary settings file")?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        temporary
            .as_file()
            .set_permissions(fs::Permissions::from_mode(0o600))
            .context("cannot restrict settings permissions")?;
    }
    temporary
        .as_file()
        .sync_all()
        .context("cannot sync temporary settings file")?;
    temporary
        .persist(&path)
        .map_err(|error| error.error)
        .context("cannot replace settings file")?;
    #[cfg(unix)]
    if let Err(error) = fs::File::open(parent).and_then(|folder| folder.sync_all()) {
        log::debug!("settings: cannot sync {}: {error}", parent.display());
    }
    Ok(())
}

/// Locks `mutex` even after a panic elsewhere poisoned it, since neither the kept connection nor
/// the staged text is ever left half changed.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn settings_path() -> PathBuf {
    crate::roots::config_root()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("teto")
        .join("settings.toml")
}

/// Logs the keys of the settings file at `path` that hold no setting.
fn warn_unknown(path: &Path, text: &str) {
    let unknown = file::unknown(text);
    if !unknown.is_empty() {
        log::warn!(
            "settings: {} has keys Teto does not know, which are ignored: {}",
            path.display(),
            unknown.join(", ")
        );
    }
}

/// The interval of a frame rate cap, none for 0.
fn frame_interval(rate: u32) -> Option<Duration> {
    (rate > 0).then(|| Duration::from_secs(1) / rate.max(MIN_FRAME_RATE))
}

/// Reads a frame rate cap, taking the `off`, `light`, `medium` and `strong` steps `battery_saver`
/// was saved as before it took a number.
fn read_frame_rate<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(match value.as_str() {
        Some("light") => 90,
        Some("medium") => 60,
        Some("strong") => 30,
        Some(_) => 0,
        None => value.as_f64().map_or(0, |rate| match rate == 0. {
            true => 0,
            false => rate.clamp(MIN_FRAME_RATE as f64, u32::MAX as f64) as u32,
        }),
    })
}

/// The id a shortcut goes by now. An older settings file may still name seven of them otherwise,
/// and a key set there keeps working.
fn shortcut_id(id: &str) -> &str {
    match id {
        "song-previous" => "episode-previous",
        "song-next" => "episode-next",
        "open-songs" => "open-anime",
        "open-albums" => "open-studios",
        "open-artists" => "open-tags",
        "toggle-queue" => "toggle-members",
        "toggle-lyrics" => "toggle-voices",
        _ => id,
    }
}

/// Reads the `keybinds` map leniently: a shortcut saved as one string counts as a list of one, and
/// any other value is dropped with a warning, so a hand edit never makes the file unreadable.
fn read_keybinds<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<BTreeMap<String, Vec<String>>, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    let Some(entries) = value.as_object() else {
        log::warn!("settings: keybinds {value} is not an object, keeping the default shortcuts");
        return Ok(BTreeMap::new());
    };
    Ok(entries
        .iter()
        .filter_map(|(id, keys)| {
            let parsed = match keys {
                serde_json::Value::String(key) => Some(vec![key.clone()]),
                serde_json::Value::Array(list) => list
                    .iter()
                    .map(|key| key.as_str().map(str::to_owned))
                    .collect::<Option<Vec<_>>>(),
                _ => None,
            };
            if parsed.is_none() {
                log::warn!("settings: keybind {id} is {keys}, keeping its default keys");
            }
            parsed.map(|parsed| (shortcut_id(id).to_owned(), parsed))
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_width_defaults_to_centered_when_no_setting_is_stored() {
        let values: Values = serde_json::from_str("{}").unwrap();
        assert_eq!(
            PageWidth::from_id(&values.appearance.page_width),
            PageWidth::Centered
        );

        let root = tempfile::tempdir().unwrap();
        let store = StateStore::at(root.path().join("state.json"));
        let settings = AppSettings::load_from(root.path().join("settings.toml"), store);
        assert_eq!(settings.page_width(), PageWidth::Centered);
    }

    #[test]
    fn closing_is_asked_about_until_it_was_chosen_or_turned_off_before() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.toml");
        let read = |text: &str| {
            fs::write(&path, text).unwrap();
            let store = StateStore::at(root.path().join("state.json"));
            AppSettings::load_from(path.clone(), store).closing()
        };
        assert_eq!(read(""), Closing::Ask);
        assert_eq!(read("[general]\nask_on_close = false\n"), Closing::Stay);
        // Turned off before the question existed.
        assert_eq!(read("[general]\nclose_to_tray = false\n"), Closing::Quit);
    }

    #[test]
    fn page_width_wide_loads_from_settings_and_unknown_ids_read_as_centered() {
        assert_eq!(PageWidth::from_id("wide"), PageWidth::Wide);
        assert_eq!(PageWidth::from_id("bogus"), PageWidth::Centered);

        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.toml");
        fs::write(&path, "[appearance]\npage_width = \"wide\"\n").unwrap();
        let store = StateStore::at(root.path().join("state.json"));
        let settings = AppSettings::load_from(path, store);
        assert_eq!(settings.page_width(), PageWidth::Wide);
    }

    #[test]
    fn page_width_survives_a_restart() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("settings.toml");
        fs::write(&path, "[appearance]\npage_width = \"wide\"\n").unwrap();
        let store = StateStore::at(root.path().join("state.json"));
        let before = AppSettings::load_from(path.clone(), store);
        assert_eq!(before.page_width(), PageWidth::Wide);

        // Write what a save would write, then load again as a fresh launch does.
        fs::write(&path, file::write(&before.values, "").unwrap()).unwrap();
        let store = StateStore::at(root.path().join("state.json"));
        let after = AppSettings::load_from(path, store);
        assert_eq!(after.page_width(), PageWidth::Wide);
    }

    #[test]
    fn runtime_state_round_trips_through_the_state_file() {
        let root = tempfile::tempdir().unwrap();
        let path = root.path().join("state.json");
        let store = StateStore::at(path);
        let state = StateValues {
            sidebar_width: 210.,
            sidebar_right_open: true,
            sidebar_right_tab: SideTab::Voices,
            ..StateValues::default()
        };

        store.save(&state).expect("state saves");
        let loaded = store.load().expect("state loads").expect("state exists");

        assert_eq!(loaded.sidebar_width, 210.);
        assert!(loaded.sidebar_right_open);
        assert_eq!(loaded.sidebar_right_tab, SideTab::Voices);
    }

    #[test]
    fn the_runtime_state_of_an_older_version_still_loads() {
        for (stored, tab) in [
            ("queue", SideTab::Members),
            ("comments", SideTab::Members),
            ("lyrics", SideTab::Voices),
            ("voices", SideTab::Voices),
        ] {
            let text = format!(
                r#"{{"volume":0.4,"repeat":"Off","picks":[],"resume":null,"sidebar_width":210.0,
                "fullscreen_tab":"lyrics","sidebar_right_tab":"{stored}"}}"#
            );
            let state: StateValues = serde_json::from_str(&text).expect("the old state reads");
            assert_eq!(state.sidebar_right_tab, tab);
            assert_eq!(state.sidebar_width, 210.);
        }
    }

    #[test]
    fn frame_rate_reads_numbers_and_the_old_steps() {
        let read =
            |json: &str| read_frame_rate(&mut serde_json::Deserializer::from_str(json)).unwrap();
        assert_eq!(read("120"), 120);
        assert_eq!(read("\"medium\""), 60);
        assert_eq!(read("\"off\""), 0);
        assert_eq!(read("-5"), MIN_FRAME_RATE);
        assert_eq!(read("16.5"), 16);
        assert_eq!(read("0.5"), MIN_FRAME_RATE);
        assert_eq!(read("-5.5"), MIN_FRAME_RATE);
        assert_eq!(read("0"), 0);
        assert_eq!(frame_interval(0), None);
        assert_eq!(frame_interval(5), Some(Duration::from_secs(1) / 15));
    }
}
