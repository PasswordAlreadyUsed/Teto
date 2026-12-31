use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, MouseButton, MouseDownEvent, Pixels, Render,
    ScrollHandle, SharedString, Window, div, px,
};
use router::NavigationEvent;
use state::{AppSettings, Hub, Slot, Variant};
use ui::{ActiveTheme as _, Label, Panel, SNUG, Scroller, Shield, Side};

use crate::chrome::panels;

const MIN_WIDTH: Pixels = px(160.);
const MAX_WIDTH: Pixels = px(400.);
/// The rail's side padding in rem.
const RAIL_INSET: f32 = 0.5;
const BORDER: Pixels = px(1.);
/// How far the scrollbar's thumb stands in from the sidebar's edge, which sets it about midway
/// between the rows and the sheet's edge.
const BAR_INSET: Pixels = px(2.);
/// The side padding of a navigation row, which the library heading lines up with. It matches
/// the regular `ui::Button`.
const ROW_INSET: Pixels = px(12.);

pub(crate) struct SidebarLeft {
    settings: Entity<AppSettings>,
    width: Pixels,
    open: bool,
    /// Whether the user folded the sidebar down to the rail.
    rail: bool,
    /// Whether the bars are being arranged, which opens the sidebar so items can go into it.
    arranging: bool,
    rail_width: Pixels,
    /// Whether the window leaves too little room for the full width, so only the rail fits.
    narrow: bool,
    cramped: bool,
    forced: Option<bool>,
    resize: super::SidebarResize,
    scrollbar: Entity<ui::Scrollbar>,
}

impl SidebarLeft {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = Hub::global(cx).settings.clone();
        let chrome = super::Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        let me = cx.entity_id();
        let scrollbar = cx.new(|_| {
            ui::Scrollbar::new(ScrollHandle::new())
                .passive()
                .edge_inset(BAR_INSET)
                .watching(me)
        });
        let width = sidebar_width(settings.read(cx));
        let open = settings.read(cx).sidebar_open();
        let rail = settings.read(cx).sidebar_rail();
        let trail = router::trail(cx);

        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        cx.observe(&trail, |this, _, cx| {
            this.arranging = panels::arranging(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe(&trail, |this, _, _: &NavigationEvent, cx| {
            this.dismiss(cx);
            cx.notify();
        })
        .detach();

        Self {
            settings,
            width,
            open,
            rail,
            arranging: panels::arranging(cx),
            rail_width: Pixels::ZERO,
            narrow: false,
            forced: None,
            cramped: false,
            resize: Default::default(),
            scrollbar,
        }
    }

    pub fn is_open(&self) -> bool {
        self.forced
            .unwrap_or((self.open || self.arranging) && !self.cramped)
    }

    pub fn overlays(&self) -> bool {
        self.cramped && (self.is_open() || self.resize.shown > Pixels::ZERO)
    }

    /// Whether the window has folded a full sidebar onto the rail by itself. An overlaid one
    /// floats over the content, so it keeps the user's own width.
    fn squeezed(&self) -> bool {
        self.narrow && !self.cramped
    }

    /// Whether the sidebar is drawn as the rail, which it is whenever its current width is
    /// below halfway between the rail and the minimum, partway through a slide or drag too.
    fn folded(&self) -> bool {
        self.breadth() < (self.rail_width + MIN_WIDTH) / 2.
    }

    /// Takes the width the workspace shows this frame, so the sidebar keeps drawing until a
    /// slide or drag is over.
    pub(crate) fn present(&mut self, shown: Pixels, target: Pixels, cx: &mut Context<Self>) {
        if self.resize.present(shown, target, self.rail_width) {
            cx.notify();
        }
    }

    pub fn slides(&self) -> usize {
        self.resize.slides
    }

    /// How wide the sidebar is when it shows, whether or not it shows now.
    pub fn breadth(&self) -> Pixels {
        self.resize.panel.unwrap_or_else(|| self.rest_width())
    }

    /// The width the sidebar settles at once no drag or slide moves it.
    fn rest_width(&self) -> Pixels {
        match self.rail || self.squeezed() {
            true => self.rail_width,
            false => self.width,
        }
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        if !(self.cramped && self.is_open()) {
            return;
        }
        self.resize.slides += 1;
        self.forced = Some(false);
        cx.notify();
    }

    pub fn occupied_width(&self) -> Pixels {
        match self.is_open() {
            true => self.resize.drag.unwrap_or_else(|| self.rest_width()),
            false => Pixels::ZERO,
        }
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        // Arranging panels holds a full sidebar open, so a toggle there would only flip the saved
        // state and hide it once the user is done.
        if self.arranging && !self.cramped {
            return;
        }
        self.resize.slides += 1;
        match self.cramped {
            true => self.forced = Some(!self.is_open()),
            false => {
                self.open = !self.open;
                self.persist(cx);
            }
        }
        cx.notify();
    }

    fn ceiling(&self, window: &Window, cx: &Context<Self>) -> Pixels {
        let reserved = match self.overlays() {
            true => Pixels::ZERO,
            // Held to the room that keeps it unfolded, so a drag never widens it onto the rail.
            false => SNUG + super::Chrome::reserved_right(cx),
        };

        super::cap(MIN_WIDTH, MAX_WIDTH, reserved, window)
    }

    /// Steps the sidebar down as the window narrows, from the room left once `right` pixels
    /// are held back for the right sidebar: a full sidebar folds onto the rail once it would
    /// leave the content less than `SNUG`, and either one goes cramped when even the rail
    /// leaves less than that. This runs inside a render, where a notify schedules nothing,
    /// so a flip asks for a full window refresh too. That effect lands once the draw is over.
    pub fn adapt(&mut self, right: Pixels, window: &Window, cx: &mut Context<Self>) {
        self.width = ui::snapped(self.width, window);
        self.rail_width = rail_width(window, cx);

        let room = window.viewport_size().width - right;
        let narrow = room - self.width < SNUG;
        let cramped = room - self.rail_width < SNUG;
        if narrow == self.narrow && cramped == self.cramped {
            return;
        }
        if cramped != self.cramped {
            self.forced = None;
        }
        self.narrow = narrow;
        self.cramped = cramped;
        cx.notify();
        cx.refresh_windows();
    }

    /// Ends an edge drag. One let go of at zero closes the sidebar and keeps the saved width and
    /// fold, so the toggle reopens it as it was. Runs inside a render, so it asks for a window
    /// refresh for the title bar's toggle to follow.
    pub(crate) fn settle(&mut self, cx: &mut Context<Self>) {
        let Some(width) = self.resize.drag.take() else {
            return;
        };
        if width == Pixels::ZERO {
            match self.cramped {
                true => self.forced = Some(false),
                false => self.open = false,
            }
        } else if !self.squeezed() {
            self.rail = width == self.rail_width;
            if !self.rail {
                self.width = width;
            }
        }
        self.persist(cx);
        cx.notify();
        cx.refresh_windows();
    }

    /// The sidebar's two slots of navigation rows, on the rail and in the full sidebar alike: the
    /// rows on top, then the library's under a heading, or a rule on the rail. While the bars are
    /// arranged both slots show as tiles, empty or not.
    fn navigation(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let folded = self.folded();
        let variant = match folded {
            true => Variant::Compact,
            false => Variant::Full,
        };
        let mut rows = Vec::new();
        if panels::tiled(cx) {
            for slot in [Slot::Sidebar, Slot::Library] {
                if slot == Slot::Library {
                    rows.push(match folded {
                        true => self.divider(cx),
                        false => self.section("sidebar-library", cx),
                    });
                }
                let tiles = panels::tiles(slot, variant, window, cx);
                let base = div().id(SharedString::from(format!("sidebar-{}", slot.id())));
                rows.push(
                    panels::frame(slot, base, window, cx)
                        .children(tiles)
                        .into_any_element(),
                );
            }
            return rows;
        }
        let draw = |slot: Slot, cx: &App| {
            let drawn = panels::items(slot, cx)
                .into_iter()
                .map(|item| (item, panels::control(item, slot, variant, window, cx)))
                .collect();
            panels::lay_out(slot, drawn, cx)
        };
        let top = draw(Slot::Sidebar, cx);
        let library = draw(Slot::Library, cx);
        let (some_top, some_library) = (!top.is_empty(), !library.is_empty());
        rows.extend(top);
        match folded {
            true if some_top && some_library => rows.push(self.divider(cx)),
            true => {}
            false if some_library => rows.push(self.section("sidebar-library", cx)),
            false => {}
        }
        rows.extend(library);
        rows
    }

    /// A heading over a group of entries, set like a settings group's heading. It starts where
    /// the glyphs of the rows below it start.
    fn section(&self, key: &'static str, cx: &App) -> AnyElement {
        let theme = cx.theme();

        div()
            .flex()
            .flex_none()
            .items_center()
            .h(theme.metrics.control_small)
            .pl(ROW_INSET)
            .mt(theme.metrics.pad)
            .child(
                Label::new(i18n::lookup(key, None))
                    .eyebrow()
                    .font_weight(FontWeight::MEDIUM),
            )
            .into_any_element()
    }

    /// A rule between two groups on the rail, where there is no room for a heading.
    fn divider(&self, cx: &App) -> AnyElement {
        let theme = cx.theme();

        div()
            .h(BORDER)
            .mx_2()
            .my_1()
            .bg(theme.sidebar_border)
            .into_any_element()
    }

    fn persist(&self, cx: &mut Context<Self>) {
        let width = self.width / px(1.);
        let open = self.open;
        let rail = self.rail;
        self.settings.update(cx, |settings, cx| {
            settings.set_sidebar(width, open, rail, cx)
        });
    }
}

impl Render for SidebarLeft {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let sidebar_bg = theme.sidebar;
        let sidebar_border = theme.sidebar_border;
        let foot = super::foot_radius(window, cx);

        self.adapt(super::Chrome::reserved_right(cx), window, cx);

        panels::animate(window, cx);
        let rows = self.navigation(window, cx);

        let overlaid = self.overlays();
        let rail = self.folded();
        let bottom = super::Chrome::bottom(cx);
        let perch = ui::return_top("sidebar-return-top", &self.scrollbar, cx);
        // Fade through the layout change using the spring's actual width, so reversing
        // the grip reverses the fade too.
        let fold = ((MIN_WIDTH - self.breadth()) / (MIN_WIDTH - self.rail_width)).clamp(0., 1.);
        let opacity = 0.25 + 0.75 * (1. - 2. * fold).abs();
        // The rail is too narrow to give the bar a strip of its own, so there it only marks
        // where the rows are while they scroll.
        self.scrollbar
            .update(cx, |scrollbar, cx| scrollbar.set_passive(rail, cx));
        // The edge drags past the rail to zero, so a drag can close the sidebar.
        let panel = Panel::new("sidebar-left", Side::Left, self.breadth())
            .limits(Pixels::ZERO, MAX_WIDTH)
            .reach(self.ceiling(window, cx))
            .grip_above(bottom)
            .clears_scrollbar(!rail)
            .on_resize(cx.listener(|this, width: &Pixels, _, cx| {
                let width = match this.squeezed() {
                    true => (*width).min(this.rail_width),
                    false => *width,
                };
                // Arranging the bars holds a full sidebar open, so a drag stops at the rail.
                let width = match this.arranging && !this.cramped {
                    true => width.max(this.rail_width),
                    false => width,
                };
                this.resize
                    .drag_to(width, this.rest_width(), this.rail_width, MIN_WIDTH);
                cx.notify();
            }))
            .when(
                !self.is_open() && self.resize.shown == Pixels::ZERO,
                |this| this.hidden(),
            )
            .bg(sidebar_bg)
            .rounded_bl(foot)
            // Beside the page the sheet's own edge parts them. An overlaid sidebar floats over
            // the page and keeps its own.
            .border_color(match overlaid {
                true => sidebar_border,
                false => gpui::transparent_black(),
            })
            .when(overlaid, |this| {
                this.occlude()
                    .absolute()
                    .left(self.resize.shown - self.breadth())
                    .top_0()
                    .bottom_0()
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(
                        Scroller::new("sidebar-left-rows", &self.scrollbar)
                            .bottom_inset(bottom)
                            // The rows start right under the title bar, so they fade out there
                            // as they scroll away instead of being cut off at its edge.
                            .fade_scrolled(theme.metrics.inset)
                            // Above an opaque player bar they end at its edge, so they fade out
                            // there too. A translucent one lets them pass under it instead.
                            .fade_remaining(match bottom > Pixels::ZERO {
                                true => Pixels::ZERO,
                                false => theme.metrics.inset,
                            })
                            // Under a floating island the page fades out at its foot, and the
                            // rows beside it fade there the way they do at the top.
                            .when(super::PlayerBar::floating(window, cx), |this| {
                                this.fade_bottom(theme.metrics.inset)
                            })
                            .size_full()
                            .child(
                                div()
                                    .id("sidebar-navigation")
                                    .role(Role::Navigation)
                                    .flex()
                                    .flex_col()
                                    .gap(panels::spacing(window))
                                    .w_full()
                                    // The first row keeps a little clear of the title bar.
                                    .pt(theme.metrics.pad)
                                    .pb_3()
                                    .map(|column| match rail {
                                        true => column.px(window.rem_size() * RAIL_INSET
                                            + (self.breadth() - self.rail_width) / 2.),
                                        false => column.px_3(),
                                    })
                                    // Leave the last row somewhere to go, clear of the
                                    // button that floats over the bottom.
                                    .pb(ui::perch_room(cx))
                                    .when(opacity < 1., |column| column.opacity(opacity))
                                    .children(rows),
                            ),
                    )
                    .children(perch.map(|perch| super::Chrome::sidebar_perch(perch, cx))),
            );

        match overlaid {
            false => panel.into_any_element(),
            true => div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bottom_0()
                .child(
                    Shield::new("sidebar-shield")
                        .absolute()
                        .top_0()
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _: &MouseDownEvent, _, cx| this.dismiss(cx)),
                        ),
                )
                .child(panel)
                .into_any_element(),
        }
    }
}

/// How wide the left sidebar stands from its saved width, which the settings rail matches.
pub(crate) fn sidebar_width(settings: &AppSettings) -> Pixels {
    px(settings.sidebar_width()).clamp(MIN_WIDTH, MAX_WIDTH)
}

/// One pinned cover's glance plus the rail's padding and border.
fn rail_width(window: &Window, cx: &App) -> Pixels {
    let glance = ui::Card::glance_size(window, cx);
    ui::snapped(
        glance + window.rem_size() * (RAIL_INSET * 2.) + BORDER,
        window,
    )
}
