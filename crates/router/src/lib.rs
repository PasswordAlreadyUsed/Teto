mod link;
mod navigation;

pub use link::Link;
pub use navigation::{Navigation, NavigationEvent};

use gpui::{App, AppContext as _, Entity, Global, SharedString};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Home,
    Search,
    History,
    Watchlist,
    Anime,
    Studios,
    Tags,
}

impl Screen {
    pub const ALL: [Self; 7] = [
        Self::Home,
        Self::Watchlist,
        Self::Search,
        Self::Anime,
        Self::Studios,
        Self::Tags,
        Self::History,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Search => "search",
            Self::History => "history",
            Self::Watchlist => "watchlist",
            Self::Anime => "anime",
            Self::Studios => "studios",
            Self::Tags => "tags",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Home => "nav-home",
            Self::Search => "nav-search",
            Self::History => "nav-history",
            Self::Watchlist => "nav-watchlist",
            Self::Anime => "nav-anime",
            Self::Studios => "nav-studios",
            Self::Tags => "nav-tags",
        }
    }

    /// The screen a stored id names. A music page that gave way to one for anime opens that one.
    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "imported" | "songs" => Some(Self::Anime),
            "albums" => Some(Self::Studios),
            "artists" => Some(Self::Tags),
            id => Self::ALL.into_iter().find(|screen| screen.id() == id),
        }
    }

    pub fn destination(self) -> Destination {
        match self {
            Self::Home => Destination::Home,
            Self::Search => Destination::Search,
            Self::History => Destination::History,
            Self::Watchlist => Destination::Watchlist,
            Self::Anime => Destination::Anime,
            Self::Studios => Destination::Studios,
            Self::Tags => Destination::Tags,
        }
    }
}

/// One page of settings. All but the last are sections of the four tabs, each tab showing its
/// sections one after another on one scrolling page, and the last is a drill-in that opens from a
/// row on its parent page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsPage {
    Providers,
    /// How often what is watched is read, and what counts as watched.
    Detection,
    General,
    Appearance,
    PlayerBar,
    Discord,
    About,
    Keybinds,
    Accounts,
}

impl SettingsPage {
    /// Every page, the sections first and the drill-in after them.
    pub const ALL: [Self; 9] = [
        Self::Providers,
        Self::Detection,
        Self::General,
        Self::Appearance,
        Self::PlayerBar,
        Self::Discord,
        Self::About,
        Self::Keybinds,
        Self::Accounts,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Providers => "providers",
            Self::Detection => "detection",
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::PlayerBar => "player-bar",
            Self::Discord => "discord",
            Self::About => "about",
            Self::Keybinds => "keybinds",
            Self::Accounts => "accounts",
        }
    }

    /// The Fluent key of the page's name.
    pub fn key(self) -> &'static str {
        match self {
            Self::Providers => "settings-page-providers",
            Self::Detection => "settings-page-detection",
            Self::General => "settings-page-general",
            Self::Appearance => "settings-page-appearance",
            Self::PlayerBar => "settings-page-player-bar",
            Self::Discord => "settings-page-discord",
            Self::About => "settings-page-about",
            Self::Keybinds => "settings-page-keybinds",
            Self::Accounts => "settings-accounts",
        }
    }

    /// The page a drill-in returns to, or `None` for a section of a tab.
    pub fn parent(self) -> Option<Self> {
        match self {
            Self::Accounts => Some(Self::Providers),
            _ => None,
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|page| page.id() == id)
    }

    /// The tab the page shows in. A drill-in belongs to its parent's tab.
    pub fn tab(self) -> SettingsTab {
        match self {
            Self::Providers | Self::Detection | Self::Accounts | Self::General | Self::About => {
                SettingsTab::General
            }
            Self::Appearance | Self::PlayerBar => SettingsTab::Appearance,
            Self::Discord => SettingsTab::Integrations,
            Self::Keybinds => SettingsTab::Keybinds,
        }
    }
}

/// One tab of the settings header. A tab is one scrolling page of its sections, each a former
/// page under its own title.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettingsTab {
    General,
    Appearance,
    Integrations,
    Keybinds,
}

impl SettingsTab {
    /// Every tab, in the order the header shows them.
    pub const ALL: [Self; 4] = [
        Self::General,
        Self::Appearance,
        Self::Integrations,
        Self::Keybinds,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::General => "general",
            Self::Appearance => "appearance",
            Self::Integrations => "integrations",
            Self::Keybinds => "keybinds",
        }
    }

    /// The Fluent key of the tab's name.
    pub fn key(self) -> &'static str {
        match self {
            Self::General => "settings-page-general",
            Self::Appearance => "settings-page-appearance",
            Self::Integrations => "settings-tab-integrations",
            Self::Keybinds => "settings-page-keybinds",
        }
    }

    /// The icon before the tab's name in the header, and beside a search result found in it.
    pub fn icon(self) -> &'static str {
        match self {
            Self::General => "icons/settings.svg",
            Self::Appearance => "icons/palette.svg",
            Self::Integrations => "icons/link.svg",
            Self::Keybinds => "icons/keyboard.svg",
        }
    }

    /// The pages the tab shows, top to bottom. The first is the one the tab opens on.
    pub fn sections(self) -> &'static [SettingsPage] {
        match self {
            Self::General => &[
                SettingsPage::Providers,
                SettingsPage::Detection,
                SettingsPage::General,
                SettingsPage::About,
            ],
            Self::Appearance => &[SettingsPage::Appearance, SettingsPage::PlayerBar],
            Self::Integrations => &[SettingsPage::Discord],
            Self::Keybinds => &[SettingsPage::Keybinds],
        }
    }

    /// The page the tab opens on, at its top.
    pub fn lead(self) -> SettingsPage {
        self.sections()[0]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Home,
    History,
    /// The anime list kept on this computer.
    Watchlist,
    /// Every anime of the list something was watched of.
    Anime,
    /// The studios of those anime, and one studio's, by its key in the catalog.
    Studios,
    Studio(SharedString),
    /// The tags of those anime, and the anime of one tag, by its key in the catalog.
    Tags,
    Tag(SharedString),
    Search,
    Settings(SettingsPage),
    /// The page that arranges the title bar, the sidebar and the player bar. The bars stand
    /// ready to take and give up items for as long as it shows.
    Customize,
}

impl Destination {
    /// Whether the sidebar row leading to `self` is lit while `other` is open. Every settings page
    /// lights the one Settings row, a studio or a tag the row it was opened from, and every other
    /// row is lit only on its own page.
    pub fn same_section(&self, other: &Destination) -> bool {
        (self.in_settings() && other.in_settings())
            || self == other
            || matches!(
                (self, other),
                (Destination::Studios, Destination::Studio(_))
                    | (Destination::Tags, Destination::Tag(_))
            )
    }

    /// Whether this destination is a settings page.
    pub fn in_settings(&self) -> bool {
        matches!(self, Destination::Settings(_))
    }

    /// The settings page a drill-in's back button returns to. Only drill-ins have one.
    pub fn parent(&self) -> Option<Destination> {
        match self {
            Destination::Settings(page) => page.parent().map(Destination::Settings),
            _ => None,
        }
    }

    /// The tabbed page this destination belongs to: the page itself, or a drill-in's parent.
    pub fn settings_page(&self) -> Option<SettingsPage> {
        match self {
            Destination::Settings(page) => Some(page.parent().unwrap_or(*page)),
            _ => None,
        }
    }
}

#[derive(Clone)]
struct Router(Entity<Navigation>);

impl Global for Router {}

pub fn init(start: Destination, cx: &mut App) {
    let navigation = cx.new(|_| Navigation::new(start));
    cx.set_global(Router(navigation));
}

pub fn trail(cx: &App) -> Entity<Navigation> {
    cx.global::<Router>().0.clone()
}

pub fn navigate(destination: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.go(destination, cx));
}

/// Replaces the current destination so Back and Forward do not revisit a page that disappeared.
pub fn replace(destination: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.replace(destination, cx));
}

pub fn back(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.back(cx));
}

pub fn forward(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.forward(cx));
}

/// Steps up from a drill-in to `parent`, going back when it is the page before so the history
/// holds no loop, and replacing the drill-in otherwise.
pub fn up(parent: Destination, cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.up(parent, cx));
}

/// Opens settings on the page they last showed, or on General the first time.
pub fn open_settings(cx: &mut App) {
    trail(cx).update(cx, |navigation, cx| navigation.open_settings(cx));
}
