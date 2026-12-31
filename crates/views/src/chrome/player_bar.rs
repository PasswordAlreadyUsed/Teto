use std::time::Duration;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, MouseMoveEvent, Pixels, Render,
    SharedString, Stateful, Task, Window, div, px, relative, rems,
};
use i18n::t;
use state::{AppSettings, Hub, Item, PlayerBarIsland, PlayerBarLayout, Slot, Together, Variant};
use ui::{
    ActiveTheme as _, Artwork, ClippedText, Glass as _, Label, Perch, Room, Sprung, Tails as _,
};

use crate::chrome::Chrome;
use crate::chrome::panels;
use crate::chrome::sessions_button::SessionsButton;
use crate::chrome::timeline::Timeline;
use crate::shared::anime::{POSTER_ICON, POSTER_RATIO};
use crate::shared::transport::Transport;

const SEEK_MAX: f32 = 560.;
/// How wide a small icon button draws: `SMALL_INSET` on each side of a 16 px icon. Every button
/// on the classic bar's right side is one, the sessions picker included.
const ICON_BUTTON: f32 = 32.;
/// The icon inside one of those buttons.
const ICON_GLYPH: f32 = 16.;
/// The classic bar's spacing in rems: its `px_5` at either end, its `gap_4` between the three
/// columns and the `gap_1` between the panel buttons.
const BAR_PAD: f32 = 1.25;
const COLUMN_GAP: f32 = 1.;
const TOOL_GAP: f32 = 0.25;
/// The gap between the cover and the title in a now playing row, in rems.
const COVER_GAP: f32 = 0.75;
/// The width the classic bar's middle column holds while the sides have the room, and the least
/// it takes, about the transport's own width over a short seek bar.
const SEEK_KEEP: f32 = 300.;
const SEEK_FLOOR: f32 = 220.;
/// The room a side of the classic bar keeps for the episode's title, as a share of the cover
/// metric.
const TITLE_ROOM: f32 = 1.4;
/// The transport's `gap_2` between its buttons, and the centred bar's `gap_3` between its cover
/// and its transport, in rems.
const TRANSPORT_GAP: f32 = 0.5;
const WING_GAP: f32 = 0.75;
/// The minimal row's `gap_5` between its transport, its middle and its tools, in rems.
const MINIMAL_GAP: f32 = 1.25;
/// The least the minimal row's middle keeps for the cover and the title beside it, as a share
/// of the cover metric.
const MINIMAL_MIDDLE: f32 = 1.3;
/// How far below what stands over it the middle of the slim seek line stands, and as far again
/// the row's content runs on below it, in pads. The line's hit area reaches no higher, so it
/// never covers the title over it.
pub(super) const LINE_DROP: f32 = 0.5;
/// The space inside the minimal bar above its content and below it, in pads.
const MINIMAL_INSET: f32 = 1.;
/// How far the island keeps from the sheet's sides and the window's foot, in pads.
const ISLAND_CLEAR: f32 = 1.5;
/// The widest the island grows in every layout, so it stays a pill on a wide sheet rather than a
/// bar.
const ISLAND_MAX: f32 = 800.;
/// The width of the line drawn along the top of a see-through bar, which takes no room.
const EDGE: Pixels = px(1.);
/// How tall the seek bar's hit area stands, in pads, as `ui::Scrubber` lays it out. Its line
/// sits in the middle of it.
const SEEK_HIT: f32 = 3.;
/// How long the pointer rests on the slim seek line before the line opens.
const SEEK_DWELL: Duration = Duration::from_millis(40);
/// How long the spring that opens and shuts the seek line takes, with the cover and title fading
/// out and back as it goes, and how far it swells past open before it settles.
const SEEK_SPRING: Duration = Duration::from_millis(420);
const SEEK_BOUNCE: f32 = 0.2;
/// How close to open or shut the seek line's spring has to come to count as landed.
const SEEK_REST: f32 = 1e-3;

/// What a player bar lays out in every layout but the centred and the minimal one. `now_playing`
/// fills the room left of the controls and `tools`, the sessions and panel buttons, ends the bar.
struct BarParts {
    now_playing: AnyElement,
    transport: AnyElement,
    seek: AnyElement,
    tools: AnyElement,
}

pub(crate) struct PlayerBar {
    settings: Entity<AppSettings>,
    /// The session, whose episode the bar shows and whose buttons it holds.
    together: Entity<Together>,
    sessions: Entity<SessionsButton>,
    /// The clocks and the seek bar, which follow the position without redrawing the bar.
    timeline: Entity<Timeline>,
    /// How far the slim seek line has opened on its spring, 0 shut and 1 open with a
    /// little swing past either end, and whether it is headed for open. It opens once the pointer
    /// has rested on the line and shuts when it leaves.
    seek_open: Sprung,
    opening: bool,
    /// The wait before the line opens, kept so the pointer leaving the line drops it.
    dwell: Option<Task<()>>,
    /// How wide the workspace stands the island this frame, clear space included, while the bar
    /// floats as one.
    span: Option<Pixels>,
    /// Whether the pointer rests on the bar, which holds a floating island where it stands.
    held: bool,
}

/// Says that the pointer came to rest on the bar or left it. The workspace holds a floating
/// island still while the pointer is on it, so its buttons stay under the pointer as a sidebar
/// comes or goes, and lets it move on once the pointer leaves.
pub(crate) struct Held;

impl EventEmitter<Held> for PlayerBar {}

impl PlayerBar {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = Hub::global(cx).settings.clone();
        let together = Hub::global(cx).together.clone();
        cx.observe(&together, |_, _, cx| cx.notify()).detach();
        // the posters of the list come with the offline database
        let catalog = Hub::global(cx).catalog.clone();
        cx.observe(&catalog, |_, _, cx| cx.notify()).detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        // The bar's buttons turn into tiles while the customize page shows.
        cx.observe(&router::trail(cx), |_, _, cx| cx.notify())
            .detach();

        let sessions = cx.new(SessionsButton::new);
        let timeline = cx.new(Timeline::new);

        Self {
            settings,
            together,
            sessions,
            timeline,
            seek_open: Sprung::at(0.),
            opening: false,
            dwell: None,
            span: None,
            held: false,
        }
    }

    /// Whether the pointer rests on the bar.
    pub(crate) fn held(&self) -> bool {
        self.held
    }

    /// Follows the pointer onto the bar and off it. Leaving shuts the slim seek line
    /// and drops the seek bar's hover. Only a floating island is held, so a bar along the
    /// window's foot never stirs the workspace.
    fn hovered(&mut self, hovered: bool, window: &Window, cx: &mut Context<Self>) {
        if !hovered {
            self.aim_seek(false, cx);
            self.timeline.update(cx, |timeline, _| timeline.leave());
        }
        let held = hovered && Self::floating(window, cx);
        if self.held != held {
            self.held = held;
            cx.emit(Held);
        }
    }

    /// Hears how wide the workspace stands the island this frame, clear space included, or that
    /// the bar runs along the window's foot. The classic layout splits the island's row by it.
    pub(crate) fn stand(&mut self, span: Option<Pixels>, cx: &mut Context<Self>) {
        if self.span != span {
            self.span = span;
            cx.notify();
        }
    }

    /// Opens the slim seek line once the pointer has rested on it for `SEEK_DWELL`, and shuts
    /// it as soon as the pointer is off it.
    fn aim_seek(&mut self, on_seek: bool, cx: &mut Context<Self>) {
        if on_seek {
            if self.opening || self.dwell.is_some() {
                return;
            }
            self.dwell = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEEK_DWELL).await;
                this.update(cx, |this, cx| {
                    this.dwell = None;
                    this.opening = true;
                    cx.notify();
                })
                .ok();
            }));
            return;
        }
        self.dwell = None;
        if self.opening {
            self.opening = false;
            cx.notify();
        }
    }

    fn hover(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.timeline
            .update(cx, |timeline, cx| timeline.hover(event.position, cx));
        let on_seek = Self::slim(window, cx) && self.timeline.read(cx).over_seek();
        self.aim_seek(on_seek, cx);
    }

    /// The buttons the player bar's slot holds, or its tiles while the bars
    /// are arranged.
    fn items(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let base = div()
            .id("player-items")
            .flex()
            .flex_none()
            .items_center()
            .gap(panels::spacing(window));
        if panels::tiled(cx) {
            let tiles = panels::tiles(Slot::Player, Variant::Compact, window, cx);
            return panels::frame(Slot::Player, base, window, cx)
                .children(tiles)
                .into_any_element();
        }
        let drawn = panels::items(Slot::Player, cx)
            .into_iter()
            .map(|item| {
                let element = match item {
                    Item::Sessions => panels::present(item, window, cx)
                        .then(|| self.sessions.clone().into_any_element()),
                    item => panels::control(item, Slot::Player, Variant::Compact, window, cx),
                };
                (item, element)
            })
            .collect();
        base.children(panels::lay_out(Slot::Player, drawn, cx))
            .into_any_element()
    }

    /// What the user watches, by its title and its season and episode.
    fn watched(&self, cx: &App) -> Option<(SharedString, Option<SharedString>)> {
        let watching = self.together.read(cx).watching()?;
        let episode = &watching.own.moment.episode;
        let title = episode
            .title()
            .map_or_else(|| t!("together-untitled"), |title| title.to_owned().into());
        let place = (!episode.is_movie()).then(|| {
            t!(
                "player-episode",
                season = episode.season().to_string(),
                episode = episode.number().to_string()
            )
        });
        Some((title, place))
    }

    fn now_playing(&self, room: bool, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let label = match self.watched(cx) {
            Some((title, Some(place))) => SharedString::from(format!("{title}, {place}")),
            Some((title, None)) => title,
            None => t!("player-nothing-playing"),
        };
        div()
            .id("now-playing")
            .role(Role::Group)
            .aria_label(label)
            .flex()
            .items_center()
            .gap(rems(COVER_GAP))
            .flex_1()
            .min_w_0()
            .child(self.artwork(window, cx))
            .when(room, |this| this.child(self.details(false, cx)))
    }

    /// The title of the anime over the episode, beside the cover, or centred over the seek bar.
    fn details(&self, centered: bool, cx: &App) -> Div {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let line = || {
            div()
                .w_full()
                .min_w_0()
                .truncate()
                .tails()
                .when(centered, |this| this.text_center())
        };
        let lines = div()
            .flex()
            .flex_col()
            .line_height(relative(ui::STACKED_LEADING))
            .gap_1p5()
            .justify_center()
            .flex_1()
            .min_w_0();
        let Some((title, place)) = self.watched(cx) else {
            let nothing = Label::new(t!("player-nothing-playing"))
                .status("now-playing-nothing")
                .text_color(muted);
            return lines.child(line().child(nothing));
        };
        lines
            .child(line().child(ClippedText::new("title", title).perch(Perch::Above)))
            .children(place.map(|place| {
                line()
                    .text_size(theme.text(ui::Text::Small))
                    .text_color(muted)
                    .child(place)
            }))
    }

    /// The poster of what is watched, from the list or from what was detected.
    fn poster(&self, cx: &App) -> Option<String> {
        let watching = self.together.read(cx).watching()?;
        let ids = watching.own.moment.episode.ids();
        let hub = Hub::global(cx);
        let listed = hub.catalog.read(cx).poster_of(&ids);
        listed.map(str::to_owned).or_else(|| {
            let now = &hub.teto.read(cx).shown()?.now;
            let same = (ids.anilist.is_some() && ids.anilist == now.anilist_id)
                || (ids.mal.is_some() && ids.mal == now.mal_id);
            now.poster_url.clone().filter(|_| same)
        })
    }

    fn artwork(&self, window: &Window, cx: &App) -> Stateful<Div> {
        let (width, height) = Self::poster_size(window, cx);
        div()
            .id("now-playing-artwork")
            .relative()
            .flex_none()
            .child(
                Artwork::new(self.poster(cx))
                    .size(width)
                    .wide(height)
                    .fallback(POSTER_ICON),
            )
    }
}

impl PlayerBar {
    /// How wide the seek bar's column in the middle of the classic bar is, in a row `row` wide
    /// inside the bar's padding. The two sides always share what is left evenly, so the middle
    /// stays centred. While there is `SEEK_KEEP` for it the row splits in even thirds. Narrower,
    /// it gives the title `TITLE_ROOM`, down to `SEEK_FLOOR`. `tools` counts the icon buttons at
    /// the end of the bar.
    fn classic(row: Pixels, window: &Window, tools: usize, cx: &gpui::App) -> Pixels {
        let title = cx.theme().metrics.cover * TITLE_ROOM;
        let rem = window.rem_size();
        let row = row - rem * COLUMN_GAP * 2.;
        let side = Self::side(tools, window);
        let keep = (row / 3.).max(px(SEEK_KEEP)).min(px(SEEK_MAX));
        if (row - keep) / 2. >= side.max(title) {
            return keep;
        }
        (row - title * 2.)
            .max(px(SEEK_FLOOR))
            .min(keep)
            .min(row - side * 2.)
    }

    /// How wide `tools` icon buttons stand, `TOOL_GAP` apart.
    fn side(tools: usize, window: &Window) -> Pixels {
        let rem = window.rem_size();
        let button = px(ICON_BUTTON);
        let gaps = rem * TOOL_GAP * tools.saturating_sub(1) as f32;
        button * tools as f32 + gaps
    }

    /// The layout the settings pick for the bar.
    fn layout(cx: &App) -> PlayerBarLayout {
        Hub::global(cx).settings.read(cx).player_bar_layout()
    }

    /// The narrowest window `layout` lays out in one row. Centered and minimal need room for all
    /// their controls in it, and below its room every control stays reachable in the shared
    /// stacked layout.
    fn one_row(layout: PlayerBarLayout) -> Room {
        match layout {
            PlayerBarLayout::Centered | PlayerBarLayout::Minimal => Room::Wide,
            PlayerBarLayout::Classic | PlayerBarLayout::Compact => Room::Roomy,
        }
    }

    /// Whether `layout` stacks into two rows at this width. Only the whole window's width
    /// determines the choice.
    fn stacked(window: &Window, layout: PlayerBarLayout) -> bool {
        !Chrome::window_room(window).fits(Self::one_row(layout))
    }

    /// Whether the bar draws the slim seek line, which opens under the pointer with its clocks
    /// over it: in the island whatever its layout, and in the minimal row along the window's
    /// foot.
    fn slim(window: &Window, cx: &App) -> bool {
        let layout = Self::layout(cx);
        Self::floating(window, cx)
            || (layout == PlayerBarLayout::Minimal && !Self::stacked(window, layout))
    }

    /// How tall `layout` stands in one row along the window's foot.
    fn row_height(layout: PlayerBarLayout, cx: &App) -> Pixels {
        let metrics = cx.theme().metrics;
        match layout {
            PlayerBarLayout::Classic | PlayerBarLayout::Centered => metrics.player_bar,
            PlayerBarLayout::Compact => metrics.row + metrics.pad * 2.,
            PlayerBarLayout::Minimal => Self::slim_height(cx),
        }
    }

    /// How tall a row stands that holds a thumbnail or the title and episode lines, whichever is
    /// taller, with the slim seek line under it and no more: the minimal row along the window's
    /// foot, and the island's pill in every layout.
    fn slim_height(cx: &App) -> Pixels {
        let theme = cx.theme();
        let metrics = theme.metrics;
        let lines = (theme.text(ui::Text::Body) + theme.text(ui::Text::Small)) * ui::LEADING;
        metrics.thumb.max(lines) + metrics.pad * (LINE_DROP + MINIMAL_INSET) * 2.
    }

    /// How wide the row of the bar along the window's foot is inside its padding.
    fn strip_row(window: &Window) -> Pixels {
        window.viewport_size().width - window.rem_size() * BAR_PAD * 2.
    }

    /// The clear space the island keeps around its pill, above and below as on the sheet's
    /// sides.
    pub(crate) fn clear(cx: &App) -> Pixels {
        cx.theme().metrics.pad * ISLAND_CLEAR
    }

    /// The narrowest the island's pill draws around `layout`. The minimal row counts every
    /// control, sized the way the classic bar sizes its right side, around a middle that keeps
    /// `MINIMAL_MIDDLE` for the cover and the title. The centred layout takes as much as the
    /// narrowest window it lays out in one row. The classic row takes that too, and never less
    /// than its transport needs between two sides as wide as its right one, which grows with
    /// every panel button.
    fn island_least(layout: PlayerBarLayout, window: &Window, cx: &App) -> Pixels {
        let pill = Self::slim_height(cx);
        let rem = window.rem_size();
        match layout {
            PlayerBarLayout::Minimal => {
                Self::island_pad(pill, cx) * 2.
                    + Self::transport_width(window)
                    + rem * MINIMAL_GAP * 2.
                    + cx.theme().metrics.cover * MINIMAL_MIDDLE
                    + Self::right_side(window, cx)
            }
            PlayerBarLayout::Centered => Self::one_row(layout).least(),
            PlayerBarLayout::Classic | PlayerBarLayout::Compact => {
                let row = Self::island_lead(pill, cx)
                    + Self::island_pad(pill, cx)
                    + rem * COLUMN_GAP * 2.
                    + Self::transport_width(window)
                    + Self::right_side(window, cx) * 2.;
                Self::one_row(layout).least().max(row)
            }
        }
    }

    /// How wide the small transport stands: three icon buttons `TRANSPORT_GAP` apart.
    fn transport_width(window: &Window) -> Pixels {
        px(ICON_BUTTON) * 3. + window.rem_size() * TRANSPORT_GAP * 2.
    }

    /// How wide the bar's right side stands.
    fn right_side(window: &Window, cx: &App) -> Pixels {
        Self::side(Self::tool_count(window, cx), window)
    }

    /// Whether the whole island fits on a sheet `sheet_width` wide. One that does not widens over
    /// the sidebars and stands centred on the window instead.
    pub(crate) fn island_fits(sheet_width: Pixels, window: &Window, cx: &App) -> bool {
        let layout = Self::layout(cx);
        (sheet_width - Self::clear(cx) * 2.).min(px(ISLAND_MAX))
            >= Self::island_least(layout, window, cx)
    }

    /// Where the island's bar stands across the window, as its left edge and its width, clear
    /// space included, for a sheet starting at `sheet_left` and `sheet_width` wide. The pill
    /// takes the sheet's width up to `ISLAND_MAX`, and never less than every control needs nor
    /// more than the window has. `shift` runs from 0, centred on the sheet, to 1,
    /// centred on the window, so the pill can glide between the two as
    /// [`island_fits`](Self::island_fits) turns.
    pub(crate) fn island_span(
        sheet_left: Pixels,
        sheet_width: Pixels,
        shift: f32,
        window: &Window,
        cx: &App,
    ) -> (Pixels, Pixels) {
        let layout = Self::layout(cx);
        let clear = Self::clear(cx);
        let viewport = window.viewport_size().width;
        let room = (viewport - clear * 2.).max(Pixels::ZERO);
        let width = (sheet_width - clear * 2.)
            .min(px(ISLAND_MAX))
            .max(Self::island_least(layout, window, cx))
            .min(room);
        let on_sheet = sheet_left + sheet_width / 2.;
        let centre = on_sheet + (viewport / 2. - on_sheet) * shift;
        (centre - width / 2. - clear, width + clear * 2.)
    }

    /// Whether the bar floats over the page as an island: the settings ask for one at this
    /// width, the layout lays out in one row here and the window has room for its pill. The
    /// workspace then stands it over the page's sheet where [`island_span`](Self::island_span)
    /// puts it, and lets the page run under it to the window's foot whatever the bar's
    /// transparency.
    pub(crate) fn floating(window: &Window, cx: &App) -> bool {
        let settings = Hub::global(cx).settings.read(cx);
        let layout = settings.player_bar_layout();
        let wanted = match settings.player_bar_island() {
            PlayerBarIsland::Off => false,
            PlayerBarIsland::Wide => Chrome::window_room(window).fits(Room::Grand),
            PlayerBarIsland::Fits => true,
        };
        let room = window.viewport_size().width - Self::clear(cx) * 2.;
        wanted && !Self::stacked(window, layout) && room >= Self::island_least(layout, window, cx)
    }

    /// The padding inside the island's round ends, which centres a control's height on the curve
    /// so the first and last buttons sit as far from the edge as from the top and bottom.
    fn island_pad(pill: Pixels, cx: &App) -> Pixels {
        (pill - cx.theme().metrics.control) / 2.
    }

    /// The padding before a cover that starts the island's pill: as far in as the icon of the
    /// button that ends the pill, so the two ends mirror each other. On a round end that also
    /// leaves the cover's corner nearly as much room along the curve as above and below it.
    fn island_lead(pill: Pixels, cx: &App) -> Pixels {
        Self::island_pad(pill, cx) + px(ICON_BUTTON - ICON_GLYPH) / 2.
    }

    /// The height the workspace reserves, shared by the overlay's bottom scroll clearance: the
    /// island's pill with the clear space around it while the bar floats, and the bar's own
    /// height otherwise.
    pub(crate) fn height(window: &Window, cx: &gpui::App) -> Pixels {
        match Self::floating(window, cx) {
            true => ui::snapped(Self::slim_height(cx) + Self::clear(cx) * 2., window),
            false => Self::strip_height(window, cx),
        }
    }

    /// How far above the window's foot the bar's own surface reaches, which toasts slide out
    /// from under: the top of the island's pill while it floats, centred in the clear space
    /// around it, and the top of the bar along the foot otherwise.
    pub(crate) fn top(window: &Window, cx: &gpui::App) -> Pixels {
        match Self::floating(window, cx) {
            true => {
                let pill = ui::snapped(Self::slim_height(cx), window);
                (Self::height(window, cx) + pill) / 2.
            }
            false => Self::strip_height(window, cx),
        }
    }

    /// The height of a bar along the window's foot in the layout it has at this width.
    fn strip_height(window: &Window, cx: &gpui::App) -> Pixels {
        let theme = *cx.theme();
        let layout = Self::layout(cx);
        let height = match Self::stacked(window, layout) {
            true => theme.metrics.player_bar + theme.metrics.pad * 3.,
            false => Self::row_height(layout, cx),
        };
        ui::snapped(height, window)
    }

    /// How many icon buttons stand at the bar's end: the items of the bar's slot that have
    /// something to show, or room for its tiles and two at least while the bars are arranged.
    fn tool_count(window: &Window, cx: &App) -> usize {
        match panels::tiled(cx) {
            true => panels::shown(Slot::Player, cx).max(2),
            false => panels::items(Slot::Player, cx)
                .into_iter()
                .filter(|item| panels::present(*item, window, cx))
                .count(),
        }
    }

    /// How big the playing cover draws in a bar along the window's foot at this width: a
    /// thumbnail in an unstacked compact or minimal bar, which leave no height for more, and a
    /// row's height everywhere else.
    fn cover_side(window: &Window, cx: &App) -> Pixels {
        let theme = cx.theme();
        let layout = Self::layout(cx);
        let small = matches!(layout, PlayerBarLayout::Compact | PlayerBarLayout::Minimal);
        let side = match small && !Self::stacked(window, layout) {
            true => theme.metrics.thumb,
            false => theme.metrics.row,
        };
        ui::snapped(side, window)
    }

    /// How wide and how tall the poster of what is watched draws: a poster's own shape, as tall
    /// as the bar leaves room for. The island's pill leaves a thumbnail in any layout.
    fn poster_size(window: &Window, cx: &App) -> (Pixels, Pixels) {
        let metrics = cx.theme().metrics;
        let layout = Self::layout(cx);
        let roomy = matches!(layout, PlayerBarLayout::Classic | PlayerBarLayout::Centered);
        let tall = match Self::floating(window, cx) {
            true => metrics.thumb,
            false if roomy && !Self::stacked(window, layout) => {
                metrics.player_bar - metrics.pad * 2.
            }
            false => Self::cover_side(window, cx),
        };
        let tall = ui::snapped(tall, window);
        (ui::snapped(tall / POSTER_RATIO, window), tall)
    }

    /// Whether the title and episode show beside the cover, which needs a window from
    /// `Room::Snug` up.
    fn shows_title(window: &Window) -> bool {
        Chrome::window_room(window).fits(Room::Snug)
    }

    /// Gives `base` the bar's ground: the frosted surface or the secondary colour the settings
    /// pick, the border along its top and the window's bottom corners. A floating
    /// island is a raised pill instead, edged all round, shadowed and clear of the
    /// window's corners. Under square corners it keeps square corners too.
    fn surface(base: Stateful<Div>, window: &Window, cx: &App) -> Stateful<Div> {
        let theme = *cx.theme();
        let transparent = Hub::global(cx).settings.read(cx).player_bar_translucent();
        let island = Self::floating(window, cx);
        #[cfg(any(target_os = "linux", target_os = "freebsd"))]
        let radius = crate::chrome::window_radius(Hub::global(cx).settings.read(cx), cx, window);
        #[cfg(not(any(target_os = "linux", target_os = "freebsd")))]
        let radius: Option<Pixels> = {
            let _ = window;
            None
        };
        base.when_some(radius.filter(|_| !island), |this, radius| {
            this.rounded_b(radius)
        })
        .when_else(
            transparent,
            |this| this.bar_surface(cx).text_color(theme.popover_foreground),
            |this| match island {
                true => this.bg(theme.popover).text_color(theme.popover_foreground),
                false => this.bg(theme.sidebar),
            },
        )
        // Glass over the page needs an edge, while an opaque bar is chrome that the sheet's own
        // edge already parts from the page. The line is a child drawn before the bar's content
        // rather than a border, since gpui paints a border over children. It takes no room, so the
        // bar's content sits where it does on an opaque bar.
        .when(transparent && !island, |this| {
            this.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(EDGE)
                    .bg(theme.border),
            )
        })
        .when(island, |this| {
            this.when_else(
                theme.radius == px(0.),
                |this| this.rounded_none(),
                |this| this.rounded_full(),
            )
            .border_1()
            .border_color(theme.border)
            .shadow_md()
        })
    }

    /// Gives `base` the height and padding of a bar along the window's foot in the layout it has
    /// at this width.
    fn frame(base: Stateful<Div>, window: &Window, cx: &App) -> Stateful<Div> {
        let layout = Self::layout(cx);
        base.flex()
            .w_full()
            .h(Self::strip_height(window, cx))
            .flex_none()
            .px_5()
            .when(Self::stacked(window, layout), |this| this.py_2())
    }

    /// Lays `parts` out in `base`, already sized and padded with `row` across inside, the way
    /// the layout lays them out at this width. `slim` is how far the island's slim seek line has
    /// opened, which the classic middle sets under its transport, and `None` along the window's
    /// foot.
    fn lay_out(
        base: Stateful<Div>,
        parts: BarParts,
        row: Pixels,
        slim: Option<f32>,
        window: &Window,
        cx: &App,
    ) -> Stateful<Div> {
        let theme = *cx.theme();
        let layout = Self::layout(cx);
        let BarParts {
            now_playing,
            transport,
            seek,
            tools,
        } = parts;
        let now_playing = div().flex().flex_1().min_w_0().child(now_playing);
        match (Self::stacked(window, layout), layout) {
            (true, _) => base
                .flex_col()
                .justify_center()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .w_full()
                        .child(now_playing)
                        .child(transport),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_3()
                        .w_full()
                        .child(div().flex_1().min_w_0().child(seek))
                        .child(tools),
                ),
            (false, PlayerBarLayout::Compact) => base
                .items_center()
                .gap_3()
                .child(now_playing.max_w(theme.metrics.cover * 1.6))
                .child(transport)
                // The compact row never floats, since the settings lay it out as classic while
                // the bar may, so its seek bar is always the full one.
                .child(div().flex_1().min_w_0().child(seek))
                .child(tools),
            // The two sides share what the middle leaves them evenly, so the transport and the
            // seek bar stay centred. `classic` works out how wide the middle is.
            _ => {
                let middle = Self::classic(row, window, Self::tool_count(window, cx), cx);
                let column = div().flex().flex_col().items_center().flex_none().w(middle);
                let column = match slim {
                    // In the island the transport stands in the middle of the room over the
                    // slim line rather than right on it, clear of the line and the pill's top
                    // alike.
                    Some(_) => column
                        .h_full()
                        .pb(theme.metrics.pad * MINIMAL_INSET)
                        .child(under_line(
                            div().flex().flex_1().items_center().child(transport),
                            slim,
                        ))
                        .child(Self::slim_line(seek, cx)),
                    None => column.gap_1().child(transport).child(seek),
                };
                base.items_center()
                    .gap_4()
                    .child(now_playing)
                    .child(column)
                    .child(
                        div()
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .items_center()
                            .justify_end()
                            .gap_2()
                            .child(tools),
                    )
            }
        }
    }

    /// Sets the slim seek line under what stands over it. The seek bar's hit area reaches only
    /// `LINE_DROP` above the line's middle but further below it, where it overlaps the bar's
    /// inset, so in the flow it takes `LINE_DROP` on either side of the line's middle.
    fn slim_line(seek: impl IntoElement, cx: &App) -> Div {
        let overlap = cx.theme().metrics.pad * (SEEK_HIT / 2. - LINE_DROP);
        div().flex_none().w_full().mb(-overlap).child(seek)
    }
}

impl Render for PlayerBar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let layout = self.settings.read(cx).player_bar_layout();
        let stacked = Self::stacked(window, layout);
        let floating = Self::floating(window, cx);
        // A pill that is gone leaves no pointer resting on it.
        if !floating {
            self.held = false;
        }
        // Equal wings keep the title centered. In the island they hold the cover and the
        // transport, and along the window's foot they have more room.
        let centered_wing = match floating {
            true => {
                let left = Self::poster_size(window, cx).0
                    + window.rem_size() * WING_GAP
                    + Self::transport_width(window);
                left.max(Self::right_side(window, cx))
            }
            false => theme.metrics.control * 5. + theme.metrics.pad * 3.,
        };
        panels::animate(window, cx);
        let buttons = self.items(window, cx);

        // Only the slim seek line opens. A bar that draws the full seek bar starts it shut the
        // next time.
        let opened = match Self::slim(window, cx) {
            true => {
                let spring = ui::spring(ui::paced(SEEK_SPRING).as_secs_f32(), SEEK_BOUNCE);
                let target = f32::from(u8::from(self.opening));
                Some(self.seek_open.follow(target, spring, SEEK_REST, window, cx))
            }
            false => {
                self.opening = false;
                self.dwell = None;
                self.seek_open.jump(0.);
                None
            }
        };
        self.timeline
            .update(cx, |timeline, cx| timeline.spread(opened, cx));
        let seek = self.timeline.clone();

        let base = Self::surface(
            div()
                .id("player-bar")
                .role(Role::Toolbar)
                .aria_label(t!("settings-page-player-bar")),
            window,
            cx,
        )
        .occlude()
        .on_mouse_move(cx.listener(Self::hover))
        .on_hover(cx.listener(|this, hovered: &bool, window, cx| {
            this.hovered(*hovered, window, cx);
        }));

        // The island's pill takes its layout's own height and keeps the controls clear of its
        // round ends, with as much row inside as the workspace gives it. A bar runs along the
        // window's foot.
        let clear = Self::clear(cx);
        let (base, row) = match floating {
            true => {
                let pill = ui::snapped(Self::slim_height(cx), window);
                let pad = ui::snapped(Self::island_pad(pill, cx), window);
                // Every layout but the minimal row starts the pill with the cover.
                let lead = match layout == PlayerBarLayout::Minimal {
                    true => pad,
                    false => ui::snapped(Self::island_lead(pill, cx), window),
                };
                let span = self.span.unwrap_or_else(|| window.viewport_size().width);
                let base = base.flex().w_full().h(pill).flex_none().pl(lead).pr(pad);
                (base, span - clear * 2. - pad - lead)
            }
            false => (Self::frame(base, window, cx), Self::strip_row(window)),
        };

        let content = match (stacked, layout) {
            (false, PlayerBarLayout::Centered) => base
                .items_center()
                // The island's pill is only as tall as the slim line lets it be, with no room
                // for a bar's padding.
                .when(!floating, |this| this.py(theme.metrics.pad))
                .gap_3()
                .child(
                    div()
                        .flex_1()
                        .min_w(centered_wing)
                        .h_full()
                        .flex()
                        .items_center()
                        .gap_3()
                        .child(self.artwork(window, cx))
                        .child(Transport),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .max_w(px(SEEK_MAX))
                        .h_full()
                        .flex()
                        .flex_col()
                        // In the island the slim line keeps the inset under it that it has in
                        // the other layouts, and the title and episode stand on it.
                        .map(|this| match floating {
                            true => this.justify_end().pb(theme.metrics.pad * MINIMAL_INSET),
                            false => this.justify_center(),
                        })
                        .child({
                            let details = self.details(true, cx).w_full();
                            // Over the island's slim line the two lines stand flush and fade
                            // as it opens, its clocks taking their place.
                            match floating {
                                true => under_line(details.gap_0(), opened),
                                false => details,
                            }
                        })
                        .child(match floating {
                            true => Self::slim_line(seek, cx),
                            false => div().flex_none().w_full().child(seek),
                        }),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(centered_wing)
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_end()
                        .child(buttons),
                ),
            (false, PlayerBarLayout::Minimal) => {
                base.items_center()
                    .gap(rems(MINIMAL_GAP))
                    .child(div().flex_none().child(Transport))
                    .child(
                        // The seek bar runs under the cover and the title both. Opening
                        // it fades them out and puts its clocks in their place.
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .justify_end()
                            .pb(theme.metrics.pad * MINIMAL_INSET)
                            .child(
                                under_line(
                                    div().flex().items_center().gap(rems(COVER_GAP)),
                                    opened,
                                )
                                .child(self.artwork(window, cx))
                                .child(
                                    self.details(false, cx)
                                        // The two lines stand flush, so they read as one block
                                        // beside the row's small cover.
                                        .gap_0()
                                        .flex_1()
                                        .min_w_0(),
                                ),
                            )
                            .child(Self::slim_line(seek, cx)),
                    )
                    .child(buttons)
            }
            _ => {
                let parts = BarParts {
                    now_playing: self
                        .now_playing(Self::shows_title(window), window, cx)
                        .into_any_element(),
                    transport: Transport.into_any_element(),
                    seek: seek.into_any_element(),
                    tools: buttons,
                };
                let slim = opened.filter(|_| floating);
                Self::lay_out(base, parts, row, slim, window, cx)
            }
        };
        // The island's wrapper takes the whole bar's height and answers no pointer, so the page
        // shows and scrolls around the pill that floats in it.
        let content = match floating {
            true => div()
                .id("player-island")
                .flex()
                .w_full()
                .h(Self::height(window, cx))
                .flex_none()
                .items_center()
                .justify_center()
                .px(clear)
                .child(content),
            false => content,
        };

        content.relative()
    }
}

/// Fades what stands over the slim seek line as the line opens to `opened`, its clocks taking
/// its place. Opacity leaves it under the pointer, so once it has faded all the way it is hidden
/// for good measure and a click on the clocks cannot reach it.
fn under_line<E: Styled + FluentBuilder>(element: E, opened: Option<f32>) -> E {
    element
        .opacity((1. - opened.unwrap_or_default()).clamp(0., 1.))
        .when(opened.is_some_and(|open| open >= 1.), |this| {
            this.invisible()
        })
}
