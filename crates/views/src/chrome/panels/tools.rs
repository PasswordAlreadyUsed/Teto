//! What each panel item is and does. Every [`Item`] has one [`Tool`], so a new item is a new
//! implementation here and one line in [`tool`], and the bars, the customize page and the drag
//! that arranges them ask the tool rather than knowing the item.

use gpui::{App, Window};
use input::{OpenSearch, ToggleMembers, TogglePowerbar, ToggleVoices};
use router::{Destination, Screen, SettingsPage, navigate, open_settings};
use state::{Hub, Item, SideTab, Slot};

use crate::chrome::{SidebarRight, together};
use crate::screens::anime;
use crate::screens::watchlist::WATCHLIST_ICON;

/// How an item draws in a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Look {
    /// The button every slot draws its items as, in the slot's own variant.
    Button,
    /// A field showing the Fluent key `hint` until something is typed in it. The bar that holds
    /// it draws the working field and arranging draws it still, at the same size.
    Field { hint: &'static str },
}

/// One kind of item a bar can hold. A page item only names its page and the rest follows from
/// it, while an item that does something else says what a press does and when it is lit.
pub(crate) trait Tool {
    /// The Fluent key naming the item.
    fn label(&self) -> &'static str;

    /// The icon standing for the item.
    fn icon(&self) -> &'static str;

    /// The page the item opens, if it opens one.
    fn route(&self) -> Option<Destination> {
        None
    }

    /// Whether the item has anything to show now. One without it stays in its slot but draws
    /// nothing outside the customize page.
    fn present(&self, _window: &Window, _cx: &App) -> bool {
        true
    }

    /// Whether what the item opens is on show, or `None` for an item that opens nothing to
    /// light it by.
    fn on(&self, cx: &App) -> Option<bool> {
        let destination = self.route()?;
        Some(destination.same_section(&router::trail(cx).read(cx).current()))
    }

    /// Whether a lit item takes the selected look along a bar, rather than only full ink.
    fn selects(&self) -> bool {
        true
    }

    /// Whether a press does anything now.
    fn enabled(&self, _cx: &App) -> bool {
        true
    }

    /// Whether the bars draw the working item through [`Tool::press`]. A separator is a rule,
    /// and an item with state of its own is drawn by its bar.
    fn pressable(&self) -> bool {
        true
    }

    /// How the item draws in `slot`. An item that looks other than the slot's own buttons there
    /// says so here, and the bars, their tiles and the drag that arranges them all follow it.
    fn look(&self, _slot: Slot) -> Look {
        Look::Button
    }

    /// What a press does. A page item opens its page.
    fn press(&self, _window: &mut Window, cx: &mut App) {
        if let Some(destination) = self.route() {
            navigate(destination, cx);
        }
    }
}

/// The tool of `item`.
pub(crate) fn tool(item: Item) -> &'static dyn Tool {
    match item {
        Item::Home => &Home,
        Item::Search => &Search,
        Item::History => &Page(Screen::History, "icons/rotate-ccw-clock.svg"),
        Item::Settings => &Settings,
        Item::Anime => &Page(Screen::Anime, anime::ANIME_ICON),
        Item::Studios => &Page(Screen::Studios, anime::STUDIOS_ICON),
        Item::Tags => &Page(Screen::Tags, anime::TAGS_ICON),
        Item::Watchlist => &Page(Screen::Watchlist, WATCHLIST_ICON),
        Item::Back => &Back,
        Item::Forward => &Forward,
        Item::Refresh => &Refresh,
        Item::Voices => &Side(SideTab::Voices),
        Item::Members => &Side(SideTab::Members),
        Item::Sessions => &Sessions,
        Item::QuickSearch => &QuickSearch,
        Item::Separator => &Separator,
    }
}

struct Home;

impl Tool for Home {
    fn label(&self) -> &'static str {
        Screen::Home.key()
    }

    fn icon(&self) -> &'static str {
        "icons/house.svg"
    }

    fn route(&self) -> Option<Destination> {
        Some(Destination::Home)
    }

    /// Home shows the list as it was when it was last pressed, so a press takes it again.
    fn press(&self, _window: &mut Window, cx: &mut App) {
        go_home(cx);
    }
}

/// Opens Home and has it take the anime list again, unless it just did.
pub(crate) fn go_home(cx: &mut App) {
    let catalog = Hub::global(cx).catalog.clone();
    catalog.update(cx, |catalog, cx| catalog.open_home(cx));
    navigate(Destination::Home, cx);
}

/// The search page, which opens with its field focused. In the middle of the title bar it is the
/// search field itself.
struct Search;

impl Tool for Search {
    fn label(&self) -> &'static str {
        Screen::Search.key()
    }

    fn icon(&self) -> &'static str {
        "icons/search.svg"
    }

    fn route(&self) -> Option<Destination> {
        Some(Destination::Search)
    }

    fn press(&self, window: &mut Window, cx: &mut App) {
        window.dispatch_action(Box::new(OpenSearch), cx);
    }

    fn look(&self, slot: Slot) -> Look {
        match slot {
            Slot::TitleCenter => Look::Field {
                hint: "search-placeholder",
            },
            _ => Look::Button,
        }
    }
}

/// A page with nothing to it but its icon.
struct Page(Screen, &'static str);

impl Tool for Page {
    fn label(&self) -> &'static str {
        self.0.key()
    }

    fn icon(&self) -> &'static str {
        self.1
    }

    fn route(&self) -> Option<Destination> {
        Some(self.0.destination())
    }
}

/// Settings, which opens on the page last visited rather than on the one it is lit by.
struct Settings;

impl Tool for Settings {
    fn label(&self) -> &'static str {
        "nav-settings"
    }

    fn icon(&self) -> &'static str {
        "icons/settings.svg"
    }

    fn route(&self) -> Option<Destination> {
        Some(Destination::Settings(SettingsPage::Providers))
    }

    fn press(&self, _window: &mut Window, cx: &mut App) {
        open_settings(cx);
    }
}

struct Back;

impl Tool for Back {
    fn label(&self) -> &'static str {
        "nav-back"
    }

    fn icon(&self) -> &'static str {
        "icons/chevron-left.svg"
    }

    fn enabled(&self, cx: &App) -> bool {
        router::trail(cx).read(cx).can_go_back()
    }

    fn press(&self, _window: &mut Window, cx: &mut App) {
        router::back(cx);
    }
}

struct Forward;

impl Tool for Forward {
    fn label(&self) -> &'static str {
        "nav-forward"
    }

    fn icon(&self) -> &'static str {
        "icons/chevron-right.svg"
    }

    fn enabled(&self, cx: &App) -> bool {
        router::trail(cx).read(cx).can_go_forward()
    }

    fn press(&self, _window: &mut Window, cx: &mut App) {
        router::forward(cx);
    }
}

/// Syncs the local list with the connected services. The title bar draws it, since it turns while
/// a sync runs.
struct Refresh;

impl Tool for Refresh {
    fn label(&self) -> &'static str {
        "app-sync"
    }

    fn icon(&self) -> &'static str {
        "icons/refresh-cw.svg"
    }

    fn pressable(&self) -> bool {
        false
    }
}

/// A tab of the right panel, shown only while the window has room for the panel.
struct Side(SideTab);

impl Tool for Side {
    fn label(&self) -> &'static str {
        match self.0 {
            SideTab::Members => "members-title",
            SideTab::Voices => "voices-title",
        }
    }

    fn icon(&self) -> &'static str {
        match self.0 {
            SideTab::Voices => "icons/mic-vocal.svg",
            SideTab::Members => "icons/users-round-collaboration.svg",
        }
    }

    fn present(&self, window: &Window, _cx: &App) -> bool {
        SidebarRight::available(window)
    }

    fn on(&self, cx: &App) -> Option<bool> {
        let settings = Hub::global(cx).settings.read(cx);
        Some(settings.sidebar_right_open() && settings.sidebar_right_tab() == self.0)
    }

    fn press(&self, window: &mut Window, cx: &mut App) {
        match self.0 {
            SideTab::Members => window.dispatch_action(Box::new(ToggleMembers), cx),
            SideTab::Voices => window.dispatch_action(Box::new(ToggleVoices), cx),
        }
    }
}

/// The button for watching together, which the player bar draws itself. It is lit while a session
/// is on.
struct Sessions;

impl Tool for Sessions {
    fn label(&self) -> &'static str {
        together::TITLE
    }

    fn icon(&self) -> &'static str {
        together::ICON
    }

    fn on(&self, cx: &App) -> Option<bool> {
        Some(Hub::global(cx).together.read(cx).party().is_some())
    }

    fn selects(&self) -> bool {
        false
    }

    fn pressable(&self) -> bool {
        false
    }
}

struct QuickSearch;

impl Tool for QuickSearch {
    fn label(&self) -> &'static str {
        "powerbar-title"
    }

    fn icon(&self) -> &'static str {
        "icons/rectangle-ellipsis.svg"
    }

    fn press(&self, window: &mut Window, cx: &mut App) {
        window.dispatch_action(Box::new(TogglePowerbar), cx);
    }
}

/// A rule between two items, which a slot draws as a line rather than a button.
struct Separator;

impl Tool for Separator {
    fn label(&self) -> &'static str {
        "panels-separator"
    }

    fn icon(&self) -> &'static str {
        "icons/minus.svg"
    }

    fn pressable(&self) -> bool {
        false
    }
}
