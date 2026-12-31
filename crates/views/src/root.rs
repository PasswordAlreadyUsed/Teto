use gpui::{AnyView, Context, Entity, MouseButton, NavigationDirection, Render, Task};
use gpui::{App, Font, FontFallbacks, SharedString, StyleRefinement, font, prelude::*};
use gpui::{Window, deferred, div};
use input::{
    CloseWindow, MinimizeWindow, NavigateBack, NavigateForward, OpenAnime, OpenFilter, OpenHistory,
    OpenHome, OpenSearch, OpenSettings, OpenStudios, OpenTags, Refresh, ShowMembers, ShowVoices,
    Throttle as _, ToggleMembers, TogglePowerbar, ToggleSidebar, ToggleVoices,
    ToggleWindowFullscreen, ZoomWindow,
};
use router::{Destination, NavigationEvent, back, forward, navigate};
use state::{Hub, SYSTEM_FONT, SideTab};
#[cfg(any(target_os = "linux", target_os = "freebsd"))]
use ui::WindowFrame;
use ui::{
    ActiveTheme as _, Dismiss, INPUT_CONTEXT, Look, Stillness, Theme, ThemeKind, clear_listing,
};

use crate::chrome::panels::go_home;
use crate::chrome::{
    Busy, TitleBar, TitleBarEvent, TitleBarOptions, ToastStack, TogetherInvite, TogetherJoin,
    TogetherStart, Toolbar, Tooled, Wallpaper,
};
use crate::screens::anime::{AnimeView, Browse};
use crate::screens::customize::{self, CustomizeView};
use crate::screens::history::HistoryView;
use crate::screens::home::HomeView;
use crate::screens::search::{SearchEvent, SearchView};
use crate::screens::settings::{SettingsHeader, SettingsView};
use crate::screens::watchlist::WatchlistView;
use crate::shared::confirm::Confirm;
use crate::shared::dress::Dress;
use crate::shared::overlay::Overlays;
use crate::shared::powerbar::{Powerbar, PowerbarEvent};
use crate::shared::sync_report::SyncDialog;
use crate::shared::watchlist_editor::WatchlistEditor;
use crate::shared::watchlist_formats::WatchlistFormats;
use crate::shared::watchlist_import::WatchlistImport;
use crate::shells::Shell as _;
use crate::shells::workspace::Workspace;

/// The paint layer toasts take. Dialogs paint at 0 and menus at 1, so a toast shows over an
/// open dialog and a menu opened after it still shows over the toast.
const TOAST_LAYER: usize = 1;

struct Screens {
    home: Entity<HomeView>,
    history: Entity<HistoryView>,
    customize: Entity<CustomizeView>,
    watchlist: Entity<WatchlistView>,
    anime: Entity<AnimeView>,
    studios: Entity<AnimeView>,
    tags: Entity<AnimeView>,
    /// The page of one studio or of one tag.
    group: Entity<AnimeView>,
    search: Entity<SearchView>,
    /// The settings pages' view, whose search the settings header draws.
    settings: Entity<SettingsView>,
    /// The search field and page tabs floating over every settings page.
    settings_header: Entity<SettingsHeader>,
    /// Whether a settings destination was on show after the last move, so the settings view
    /// hears when settings open and close.
    settings_open: bool,
}

/// The dialogs an anime, a session or an account raises, drawn over the workspace.
struct Dialogs {
    watchlist_editor: Entity<WatchlistEditor>,
    watchlist_import: Entity<WatchlistImport>,
    watchlist_formats: Entity<WatchlistFormats>,
    sync: Entity<SyncDialog>,
    confirm: Entity<Confirm>,
    together_start: Entity<TogetherStart>,
    together_join: Entity<TogetherJoin>,
    together_link: Entity<TogetherInvite>,
}

impl Dialogs {
    fn new(cx: &mut App) -> Self {
        Self {
            watchlist_editor: WatchlistEditor::entity(cx),
            watchlist_import: WatchlistImport::entity(cx),
            watchlist_formats: WatchlistFormats::entity(cx),
            sync: SyncDialog::entity(cx),
            confirm: Confirm::entity(cx),
            together_start: cx.new(TogetherStart::new),
            together_join: cx.new(TogetherJoin::new),
            together_link: cx.new(TogetherInvite::new),
        }
    }

    /// The dialogs open now, in the order they stack. See [`Overlays`].
    fn mount(&self, overlays: &mut Overlays, window: &Window, cx: &App) -> Vec<AnyView> {
        [
            overlays.mount(&self.watchlist_editor, window, cx),
            overlays.mount(&self.watchlist_import, window, cx),
            overlays.mount(&self.watchlist_formats, window, cx),
            overlays.mount(&self.sync, window, cx),
            overlays.mount(&self.confirm, window, cx),
            overlays.mount(&self.together_start, window, cx),
            overlays.mount(&self.together_join, window, cx),
            overlays.mount(&self.together_link, window, cx),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

enum Focus {
    Search,
    Workspace,
}

pub struct Root {
    title_bar: Entity<TitleBar>,
    /// The question before a linked theme is installed.
    /// The quick search.
    powerbar: Entity<Powerbar>,
    dialogs: Dialogs,
    /// Which of the dialogs, prompts and menus over the workspace are mounted.
    overlays: Overlays,
    /// The toasts, hung above the player bar.
    toasts: Entity<ToastStack>,
    workspace: Entity<Workspace>,
    toolbar: Option<Entity<Toolbar>>,
    pending: Option<Focus>,
    navigation_transition: Option<Task<()>>,
    screens: Screens,
    /// Keeps the theme in step with the settings.
    _dress: Entity<Dress>,
    background: Option<gpui::WindowBackgroundAppearance>,
    /// The image laid behind the window, when the settings name one.
    pub(crate) wallpaper: Wallpaper,
    /// The font the window is set in and the name it was built from, rebuilt only when the
    /// chosen font changes since the root renders every frame anything below it animates.
    font: Option<(String, Font)>,
    #[cfg(target_os = "windows")]
    rounded: Option<ui::Rounding>,
    /// The corners and traffic-light position last handed to AppKit, with the zoom gpui scaled
    /// that position by.
    #[cfg(target_os = "macos")]
    framed: Option<(ui::Rounding, gpui::Point<gpui::Pixels>, f32)>,
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    decorations: gpui::WindowDecorations,
}

impl Root {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let navigation = router::trail(cx);

        cx.subscribe(&navigation, |this, _, event, cx| {
            let NavigationEvent::Moved(destination) = event;
            this.transition_to(destination.clone(), cx);
        })
        .detach();

        let home = cx.new(HomeView::new);
        let history = cx.new(|cx| HistoryView::new(window, cx));
        let watchlist = cx.new(|cx| WatchlistView::new(window, cx));
        let browse = |browse, cx: &mut Context<Self>| cx.new(|cx| AnimeView::new(browse, cx));
        let anime = browse(Browse::Anime, cx);
        let studios = browse(Browse::Studios, cx);
        let tags = browse(Browse::Tags, cx);
        let group = browse(Browse::Tag(SharedString::default()), cx);
        let customize = cx.new(CustomizeView::new);

        let powerbar = Powerbar::entity(cx);
        cx.subscribe(&powerbar, |this, _, event, cx| match event {
            PowerbarEvent::Search(query) => this.search_for(query, cx),
        })
        .detach();
        let search = cx.new(SearchView::new);
        cx.subscribe(&search, |this, _, event, cx| match event {
            SearchEvent::Opened => this.open_search(cx),
        })
        .detach();

        let settings = cx.new(SettingsView::new);
        let settings_header = cx.new(|cx| SettingsHeader::new(settings.clone(), cx));

        let start = navigation.read(cx).current();
        let workspace = cx.new(|cx| Workspace::new(home.clone().into(), cx));
        let title_bar = cx.new(|cx| TitleBar::new(search.clone(), cx));
        cx.subscribe(&title_bar, |this, _, event, cx| match event {
            TitleBarEvent::ToggleSidebarRight => this
                .workspace
                .update(cx, |workspace, cx| workspace.toggle_sidebar_right(cx)),
        })
        .detach();

        // Re-read the system preference when the window becomes active instead of keeping a
        // long-lived portal listener alive. This picks up changes after the user returns from
        // the desktop accessibility settings.
        cx.observe_window_activation(window, |_, window, cx| {
            if !window.is_window_active() {
                return;
            }
            ui::refresh_primary_paste(cx);
            let settings = Hub::global(cx).settings.clone();
            let (stillness, pace) = {
                let settings = settings.read(cx);
                (settings.stillness(), settings.pace())
            };
            if stillness != Stillness::System {
                return;
            }
            ui::motion::apply(stillness, pace, cx);
        })
        .detach();

        // A focused element that leaves the page takes the focus with it, and the shell takes it
        // up again.
        cx.on_focus_lost(window, |_, window, cx| {
            if let Some(fallback) = ui::FocusFallback::get(cx) {
                window.focus(&fallback, cx);
            }
        })
        .detach();

        ui::WindowBlur::update(window, cx);
        window
            .observe_window_appearance(|window, cx| {
                ui::WindowBlur::update(window, cx);
                let settings = Hub::global(cx).settings.clone();
                let reported = ThemeKind::reported(cx);
                let changed = ThemeKind::assumed() != Some(reported);
                if changed {
                    ThemeKind::assume(reported);
                    settings.update(cx, |settings, cx| settings.set_system_theme(reported, cx));
                }
                if ThemeKind::from_id(settings.read(cx).theme()) != ThemeKind::System || !changed {
                    return;
                }
                let settings = settings.read(cx);
                let look = Look {
                    tint: cx.theme().tint,
                    ..settings.look()
                };
                let overrides = settings.theme_overrides();
                Theme::fade(look, &overrides, cx);
            })
            .detach();

        let dress = cx.new(Dress::new);

        let mut root = Self {
            title_bar,
            workspace,
            toolbar: None,
            pending: None,
            navigation_transition: None,
            screens: Screens {
                home,
                history,
                customize,
                watchlist,
                anime,
                studios,
                tags,
                group,
                search,
                settings,
                settings_header,
                settings_open: false,
            },
            _dress: dress,
            powerbar,
            dialogs: Dialogs::new(cx),
            overlays: Overlays::default(),
            toasts: cx.new(ToastStack::new),
            background: None,
            wallpaper: Wallpaper::default(),
            font: None,
            #[cfg(target_os = "windows")]
            rounded: None,
            #[cfg(target_os = "macos")]
            framed: None,
            #[cfg(any(target_os = "linux", target_os = "freebsd"))]
            decorations: Hub::global(cx).settings.read(cx).window_decorations(),
        };
        root.show(start, cx);
        root
    }

    /// Opens the search page with the keyboard in its field. The shortcut and the sidebar's
    /// Search entry come here, and nothing else focuses the field on its own.
    fn open_search(&mut self, cx: &mut Context<Self>) {
        navigate(Destination::Search, cx);
        self.pending = Some(Focus::Search);
        cx.notify();
    }

    /// Opens the search page with the full results for `query`. An empty query opens the page as
    /// it was left.
    fn search_for(&mut self, query: &str, cx: &mut Context<Self>) {
        if !query.is_empty() {
            self.screens
                .search
                .update(cx, |search, cx| search.search_for(query, cx));
        }
        self.open_search(cx);
    }

    /// Focuses the filter of the page on show. In settings that is the settings search.
    fn open_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = router::trail(cx).read(cx).current();
        if current.in_settings() {
            let search = self.screens.settings.read(cx).search();
            search.update(cx, |search, cx| search.focus(window, cx));
            return;
        }
        let Some(toolbar) = self.toolbar.clone() else {
            return;
        };
        toolbar.update(cx, |toolbar, cx| toolbar.focus(window, cx));
    }

    fn show_side(&self, tab: SideTab, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| workspace.show_side(tab, cx));
    }

    /// Shows or hides the left sidebar, from the shortcut or the title bar.
    fn toggle_sidebar(&self, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| workspace.toggle_sidebar(cx));
    }

    /// Opens the right sidebar on `tab`, leaving it be when it already shows there.
    fn reveal_side(&self, tab: SideTab, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| workspace.reveal_side(tab, cx));
    }

    /// Points the keyboard's fallback at the workspace. Without focus, every shortcut and every
    /// action a button dispatches stops at the window's root and never reaches the handlers on
    /// this view.
    fn follow_focus_fallback(&self, cx: &mut App) {
        let fallback = Some(self.workspace.read(cx).focus_handle());
        ui::FocusFallback::set(fallback, cx);
    }

    /// Escape that nothing on the page took. A focused text field lets go of the keyboard first,
    /// on any screen. Otherwise, on a settings page, it closes an open menu or dialog, then clears
    /// the search. It never leaves settings.
    fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typing = window
            .context_stack()
            .iter()
            .any(|context| context.contains(INPUT_CONTEXT));
        if typing {
            self.workspace
                .update(cx, |workspace, cx| workspace.focus(window, cx));
            return;
        }
        match router::trail(cx).read(cx).current() {
            Destination::Settings(_) => {
                self.screens.settings.update(cx, |view, cx| view.escape(cx));
            }
            Destination::Customize => customize::done(cx),
            _ => {}
        }
    }

    fn options(&self, cx: &Context<Self>) -> TitleBarOptions {
        let content = self.toolbar.clone().map(Into::into);

        self.workspace.read(cx).title_bar(content, cx)
    }

    /// Opens settings on the page they last showed, inside the workspace.
    fn open_settings(&mut self, cx: &mut Context<Self>) {
        router::open_settings(cx);
    }

    /// Drops what the current page shows and fetches it again from its provider, so the page
    /// sits in its loading state until the new data lands. Ctrl/Cmd+R, the menu and the
    /// title-bar button all land here while a window is open, and pages with nothing to reload
    /// ignore it. A page still loading ignores it too, so a held key or repeated presses cannot
    /// keep restarting the load. The title-bar button turns until the page has its data.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let destination = router::trail(cx).read(cx).current();
        let Some(busy) = self.loading(&destination) else {
            return;
        };
        if busy(cx) {
            return;
        }
        self.reload_page(destination, cx);
        self.title_bar
            .update(cx, |bar, cx| bar.refreshing(busy, cx));
    }

    /// How to tell whether `destination` is still loading, or `None` for a page with nothing
    /// to reload.
    fn loading(&self, destination: &Destination) -> Option<Busy> {
        Some(match destination {
            Destination::Home
            | Destination::Watchlist
            | Destination::History
            | Destination::Anime
            | Destination::Studios
            | Destination::Studio(_)
            | Destination::Tags
            | Destination::Tag(_) => {
                let watchlist = self.screens.watchlist.clone();
                Box::new(move |cx| watchlist.read(cx).is_loading(cx))
            }
            Destination::Search | Destination::Settings(_) | Destination::Customize => return None,
        })
    }

    /// Drops what `destination` shows and asks its provider for it again, past the caches.
    fn reload_page(&mut self, destination: Destination, cx: &mut Context<Self>) {
        match destination {
            Destination::Home
            | Destination::Watchlist
            | Destination::History
            | Destination::Anime
            | Destination::Studios
            | Destination::Studio(_)
            | Destination::Tags
            | Destination::Tag(_) => self
                .screens
                .watchlist
                .update(cx, |watchlist, cx| watchlist.reload(cx)),
            Destination::Search | Destination::Settings(_) | Destination::Customize => {}
        }
    }

    /// Moves to `destination`, whose page plays its entrance unless motion is reduced.
    fn transition_to(&mut self, destination: Destination, cx: &mut Context<Self>) {
        self.navigation_transition = None;
        if cx.reduce_motion() {
            self.workspace
                .update(cx, |workspace, cx| workspace.finish_transition(cx));
            self.show(destination, cx);
            return;
        }

        self.show(destination, cx);
        let enter = self
            .workspace
            .update(cx, |workspace, cx| workspace.reveal_content(cx));
        self.navigation_transition = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(enter).await;
            this.update(cx, |this, cx| {
                this.navigation_transition = None;
                this.workspace
                    .update(cx, |workspace, cx| workspace.finish_transition(cx));
            })
            .ok();
        }));
    }

    /// The font the window is set in, built again only once a different font is chosen or Persian
    /// is turned on or off, since Persian swaps the bundled interface font.
    fn font(&mut self, cx: &App) -> Font {
        let chosen = Hub::global(cx).settings.read(cx).font();
        let persian = i18n::language() == i18n::Language::Persian;
        let key = match persian {
            true => format!("{chosen}:fa"),
            false => chosen.to_owned(),
        };
        match &self.font {
            Some((name, font)) if *name == key => font.clone(),
            _ => {
                let font = ui_font(chosen, persian);
                self.font = Some((key, font.clone()));
                font
            }
        }
    }

    /// Tells the settings view about a move, settings or not, so it hears when they open and
    /// close.
    fn follow_settings(&mut self, destination: &Destination, cx: &mut Context<Self>) {
        let open = destination.in_settings();
        if open != self.screens.settings_open {
            self.screens.settings_open = open;
            self.screens
                .settings
                .update(cx, |view, cx| view.set_open(open, cx));
        }
        if let Destination::Settings(page) = destination {
            let page = *page;
            self.screens
                .settings
                .update(cx, |view, cx| view.select(page, cx));
        }
    }

    fn show(&mut self, destination: Destination, cx: &mut Context<Self>) {
        clear_listing(cx);
        self.follow_settings(&destination, cx);
        // Only `open_search` hands the search field the keyboard, so coming back to the page through
        // history leaves the field alone.
        self.pending = Some(match (&destination, self.pending.take()) {
            (Destination::Search, Some(Focus::Search)) => Focus::Search,
            _ => Focus::Workspace,
        });

        let mut toolbar = None;
        let mut header = None;

        let content: AnyView = match destination {
            Destination::Home => self.screens.home.clone().into(),
            Destination::History => {
                let history = self.screens.history.clone();
                toolbar = Some(history.read(cx).toolbar());
                history.into()
            }
            Destination::Watchlist => {
                let watchlist = self.screens.watchlist.clone();
                toolbar = Some(watchlist.read(cx).toolbar());
                watchlist.into()
            }
            destination @ (Destination::Anime
            | Destination::Studios
            | Destination::Studio(_)
            | Destination::Tags
            | Destination::Tag(_)) => {
                let one = |browse, cx: &mut Context<Self>| {
                    let group = self.screens.group.clone();
                    group.update(cx, |view, cx| view.open(browse, cx));
                    group
                };
                let view = match destination {
                    Destination::Studios => self.screens.studios.clone(),
                    Destination::Tags => self.screens.tags.clone(),
                    Destination::Studio(key) => one(Browse::Studio(key), cx),
                    Destination::Tag(key) => one(Browse::Tag(key), cx),
                    _ => self.screens.anime.clone(),
                };
                toolbar = Some(view.read(cx).toolbar());
                view.into()
            }
            Destination::Search => self.screens.search.clone().into(),
            Destination::Settings(_) => {
                header = Some(self.screens.settings_header.clone().into());
                self.screens.settings.clone().into()
            }
            Destination::Customize => self.screens.customize.clone().into(),
        };

        if let Some(toolbar) = toolbar
            .as_ref()
            .filter(|toolbar| self.toolbar.as_ref() != Some(toolbar))
        {
            toolbar.update(cx, |toolbar, cx| toolbar.rest(cx));
        }
        self.toolbar = toolbar;

        self.workspace.update(cx, |workspace, cx| {
            workspace.set_content(content, header, cx)
        });
        cx.notify();
    }
}

const UI_FONT: &str = "Inter";
/// The embedded Hangul-only font that draws Korean. It has no Latin, so it is never offered as
/// the interface font.
pub(crate) const HANGUL_FONT: &str = "Teto Hangul";

/// The embedded font that takes over from Inter while Persian is active. Persian text that falls
/// back from Inter keeps Inter's line metrics and sits too low in buttons.
const VAZIRMATN: &str = "Vazirmatn";

const SCRIPTS: [&str; 20] = [
    HANGUL_FONT,
    "Source Han Sans",
    "Noto Sans CJK JP",
    "Noto Sans CJK SC",
    "Noto Sans CJK TC",
    "Noto Sans CJK KR",
    "Noto Sans Arabic",
    VAZIRMATN,
    "Noto Sans Hebrew",
    "Noto Sans Thai",
    "Noto Sans Devanagari",
    "Hiragino Sans",
    "PingFang SC",
    "Apple SD Gothic Neo",
    "Yu Gothic UI",
    "Microsoft YaHei UI",
    "Malgun Gothic",
    "Noto Color Emoji",
    "Apple Color Emoji",
    "Segoe UI Emoji",
];

fn ui_font(chosen: &str, persian: bool) -> Font {
    match chosen == SYSTEM_FONT {
        true => Font {
            fallbacks: Some(scripts(false).clone()),
            ..font(match persian {
                true => VAZIRMATN,
                false => UI_FONT,
            })
        },
        false => Font {
            fallbacks: Some(scripts(true).clone()),
            ..font(SharedString::from(chosen.to_owned()))
        },
    }
}

fn scripts(custom: bool) -> &'static FontFallbacks {
    static BUNDLED: std::sync::OnceLock<FontFallbacks> = std::sync::OnceLock::new();
    static CHOSEN: std::sync::OnceLock<FontFallbacks> = std::sync::OnceLock::new();
    let named = || SCRIPTS.iter().map(|name| (*name).to_owned());
    match custom {
        true => CHOSEN.get_or_init(|| {
            FontFallbacks::from_fonts(std::iter::once(UI_FONT.to_owned()).chain(named()).collect())
        }),
        false => BUNDLED.get_or_init(|| FontFallbacks::from_fonts(named().collect())),
    }
}

impl Render for Root {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.follow_focus_fallback(cx);

        match self.pending.take() {
            Some(Focus::Search) => self
                .screens
                .search
                .update(cx, |search, cx| search.focus(window, cx)),
            Some(Focus::Workspace) => self
                .workspace
                .update(cx, |workspace, cx| workspace.focus(window, cx)),
            None => {}
        }

        let options = self.options(cx);
        self.title_bar
            .update(cx, |bar, cx| bar.set_options(options, cx));

        let theme = *cx.theme();
        window.set_rem_size(theme.font_size);
        window.set_zoom(Hub::global(cx).settings.read(cx).interface_scale(), cx);
        // An image behind the window covers it whole, so the desktop never shows through and
        // the window is opaque to it however thin its fills are.
        let backed = self.wallpaper.follow(window, cx);
        ui::Backed::set(backed, cx);
        let appearance = ui::backdrop(theme.blur_window, theme.transparent && !backed);
        if self.background != Some(appearance) {
            self.background = Some(appearance);
            window.set_background_appearance(appearance);
        }

        // Windows can only round a window's corners while it's opaque (DWM never rounds a
        // per-pixel-alpha window), so this only takes effect once `backdrop` above lands on
        // `Opaque`; Linux/FreeBSD round their own chrome directly instead, below.
        #[cfg(target_os = "windows")]
        {
            let rounding = match window.is_fullscreen() {
                true => ui::Rounding::Square,
                false => Hub::global(cx).settings.read(cx).window_rounding(),
            };
            if self.rounded != Some(rounding) {
                self.rounded = Some(rounding);
                state::apply_window_rounding(window, rounding, cx);
            }
        }

        // AppKit lays the window out again while its toolbar changes and calls back into it, so
        // the change waits until this frame has drawn. Fullscreen has no corners to pick, and
        // AppKit keeps a fullscreen window's toolbar as a bar above the content, so the toolbar
        // goes on the way in and the frame is picked again on the way out.
        #[cfg(target_os = "macos")]
        match window.is_fullscreen() {
            true => {
                if self.framed.take().is_some() {
                    window.defer(cx, |window, cx| {
                        state::apply_window_rounding(window, ui::Rounding::Square, cx);
                    });
                }
            }
            false => {
                let settings = Hub::global(cx).settings.read(cx);
                let framed = (
                    settings.window_rounding(),
                    crate::chrome::traffic_lights(
                        settings,
                        ui::snapped(theme.metrics.title_bar, window),
                        window.zoom(),
                    ),
                    window.zoom(),
                );
                if self.framed != Some(framed) {
                    self.framed = Some(framed);
                    window.defer(cx, move |window, cx| {
                        state::apply_window_rounding(window, framed.0, cx);
                        window.set_traffic_light_position(framed.1);
                    });
                }
            }
        }

        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        {
            let decorations = Hub::global(cx).settings.read(cx).window_decorations();
            if self.decorations != decorations {
                self.decorations = decorations;
                window.request_decorations(decorations);
            }
        }

        // GPUI can't clip a subtree to a rounded parent (its content mask is a plain
        // rectangle), so on Linux/FreeBSD each edge of the chrome that actually touches a
        // corner rounds itself to match — see `chrome::window_radius`, and `TitleBar` /
        // `PlayerBar` for the top and bottom edges. Rounding the root too keeps its own
        // background quad correct and costs nothing.
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let radius = crate::chrome::window_radius(Hub::global(cx).settings.read(cx), cx, window);
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        window.set_client_corner_radii(gpui::Corners::all(radius.unwrap_or_default()));
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let radius: Option<gpui::Pixels> = None;

        let viewport = window.viewport_size();
        let footing = self.workspace.read(cx).footing(window, cx);
        self.toasts
            .update(cx, |toasts, cx| toasts.stand(footing, cx));
        // The workspace replays while something else in the window redraws alone.
        let shell = div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                self.workspace
                    .clone()
                    .cached(StyleRefinement::default().flex_1().min_h_0().w_full()),
            )
            // Deferred above the dialogs, which are deferred too, so a toast raised while one is
            // open shows over it and its backdrop.
            .child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .child(deferred(self.toasts.clone()).with_priority(TOAST_LAYER)),
            )
            .children(self.dialogs.mount(&mut self.overlays, window, cx))
            .children(self.overlays.mount(&self.powerbar, window, cx));

        // A see-through workspace paints its chrome and its sheet itself, each once, and the page
        // colour under them would stack a second alpha beneath both.
        let paged = !theme.transparent;
        let root = div()
            .relative()
            .flex()
            .font(self.font(cx))
            .flex_col()
            // Under a fractional scale a whole number of logical pixels can end between two
            // device pixels. Laying the root out on the device grid keeps everything hung from
            // the window's foot on it too, so the player bar draws the same at every height.
            .w(ui::snapped(viewport.width, window))
            .h(ui::snapped(viewport.height, window))
            .when_some(radius, |this, radius| {
                this.rounded(radius).overflow_hidden()
            })
            .when(paged && !backed, |this| this.bg(theme.background))
            .text_color(theme.foreground)
            .capture_any_mouse_down(|_, window, cx| {
                if ui::MiddleScroll::cancel(cx) {
                    window.refresh();
                    cx.stop_propagation();
                }
            })
            .capture_any_mouse_up(|event, window, cx| {
                if event.button == MouseButton::Middle
                    && ui::MiddleScroll::release(event.position, cx)
                {
                    window.refresh();
                }
            })
            .on_mouse_up_out(MouseButton::Middle, |event, window, cx| {
                if ui::MiddleScroll::release(event.position, cx) {
                    window.refresh();
                }
            })
            .capture_key_down(|event, window, cx| {
                if event.keystroke.key == "escape" && ui::MiddleScroll::cancel(cx) {
                    window.refresh();
                    cx.stop_propagation();
                }
            })
            .on_mouse_move(|event, window, cx| {
                ui::MiddleScroll::follow(event.position, window, cx);
            })
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                |_, _, cx| back(cx),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                |_, _, cx| forward(cx),
            )
            // A held toggle key would open and close its screen on every repeat.
            .throttle_toggles()
            .on_action(cx.listener(|_, _: &NavigateBack, _, cx| back(cx)))
            .on_action(cx.listener(|_, _: &NavigateForward, _, cx| forward(cx)))
            .on_action(cx.listener(|this, _: &OpenFilter, window, cx| this.open_filter(window, cx)))
            .on_action(cx.listener(|this, _: &OpenSearch, _, cx| this.open_search(cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.open_settings(cx)))
            .on_action(|_: &OpenHome, _, cx| go_home(cx))
            .on_action(|_: &OpenHistory, _, cx| navigate(Destination::History, cx))
            .on_action(|_: &OpenAnime, _, cx| navigate(Destination::Anime, cx))
            .on_action(|_: &OpenStudios, _, cx| navigate(Destination::Studios, cx))
            .on_action(|_: &OpenTags, _, cx| navigate(Destination::Tags, cx))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(|_: &CloseWindow, window, cx| ui::close_window(window, cx))
            .on_action(|_: &MinimizeWindow, window, _| window.minimize_window())
            .on_action(|_: &ZoomWindow, window, _| window.zoom_window())
            .on_action(|_: &ToggleWindowFullscreen, window, _| window.toggle_fullscreen())
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.dismiss(window, cx)))
            .on_action(
                cx.listener(|this, _: &ToggleMembers, _, cx| this.show_side(SideTab::Members, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ToggleVoices, _, cx| this.show_side(SideTab::Voices, cx)),
            )
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(|_: &TogglePowerbar, window, cx| Powerbar::toggle(window, cx))
            .on_action(
                cx.listener(|this, _: &ShowMembers, _, cx| this.reveal_side(SideTab::Members, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowVoices, _, cx| this.reveal_side(SideTab::Voices, cx)),
            )
            // The background image lies under all of it and takes the page colour over itself.
            .when(backed, |this| {
                this.child(
                    self.wallpaper
                        .layer(radius, paged.then_some(theme.background), cx),
                )
            })
            // The bar only changes when it is told to, so a frame drawn for the progress bar
            // replays it rather than building it again.
            .child(
                self.title_bar.clone().cached(
                    StyleRefinement::default()
                        .w_full()
                        .h(ui::snapped(theme.metrics.title_bar, window))
                        .flex_none(),
                ),
            )
            .child(shell);
        // A closed menu or dialog fades out here, over everything else in the window.
        let root = root.child(ui::lingers());
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let root = root.child(WindowFrame::new());
        root
    }
}
