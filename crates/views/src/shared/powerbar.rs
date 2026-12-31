use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Global, MouseButton, Pixels,
    Render, ScrollHandle, SharedString, SpringConfig, Window, anchored, deferred, div, point, px,
};
use i18n::t;
use input::POWERBAR_CONTEXT;
use state::{Finder, Found, Hub};
use ui::{
    ActiveTheme as _, Cascade, Dismiss, Input, Kbd, Label, Scrollbar, Scroller, SelectNext,
    SelectPrevious, Spinner, Sprung, Submit, Text, Unfold, blurring, corners, effects,
    popover_fill, snapped,
};

use crate::shared::anime::POSTER_RATIO;
use crate::shared::found::{found_card, open_found};
use crate::shared::overlay::Overlay;

/// How many results the powerbar lists, those of the list first.
const MAX_HITS: usize = 8;
/// How far down the room under the title bar the panel hangs, as a share of that room.
const PERCH: f32 = 0.14;
/// How wide the panel is, in covers.
const WIDTH: f32 = 4.6;
/// How tall the results may grow, as a share of the room under the title bar, before they scroll.
const REACH: f32 = 0.56;
/// The panel dropping into place. The little bounce makes it land rather than stop.
const ARRIVE: SpringConfig = ui::spring(0.3, 0.12);
/// The panel lifting away, quicker than it came and with no bounce.
const LEAVE: SpringConfig = ui::spring(0.16, 0.);
/// How far above its place the panel starts its drop.
const DROP: Pixels = px(28.);
/// How small the panel starts, as a share of its size.
const ZOOM: f32 = 0.92;
/// How hard the panel blurs as it starts to arrive.
const BLUR: Pixels = px(18.);
/// How hard the window behind the scrim blurs once the panel is open.
const SCRIM_BLUR: Pixels = px(12.);
/// How much of the page colour the scrim lays over the window.
const SCRIM: f32 = 0.42;
/// How hard the frost under the panel blurs what it covers.
const FROST: Pixels = px(24.);
/// Below this a blur is not worth a layer of its own.
const BLUR_LEAST: Pixels = px(0.05);
/// How close the panel's spring has to come to count as landed.
const REST: f32 = 0.001;
/// How tall the band grows along the top of the results where rows fade out as they scroll away.
const FADE: Pixels = px(24.);

/// A floating quick search over the whole window. It drops in from above with the window
/// blurring away behind it, and its results surface one after another as they arrive.
pub(crate) struct Powerbar {
    open: bool,
    input: Entity<Input>,
    finder: Entity<Finder>,
    hits: Vec<Found>,
    cursor: Cursor,
    restore: Option<FocusHandle>,
    scroll: ScrollHandle,
    /// The results' scrollbar, which drives `scroll`.
    scrollbar: Entity<Scrollbar>,
    /// How far the panel has arrived, 0 gone and 1 in place. The panel stays drawn while this
    /// springs back to 0 after a close.
    shown: Sprung,
    /// The results' box, stretching to fit as they come and go.
    unfold: Unfold,
    /// The results surfacing one after another as they arrive.
    cascade: Cascade,
}

/// Where the keyboard cursor rests, which is what Enter acts on.
#[derive(Clone, Copy)]
enum Cursor {
    /// On whichever result is first, as the list fills and reorders. Every new query starts here.
    First,
    /// On a result the arrow keys moved to, following it as the list reorders.
    On(usize),
    /// Off the list and in the field, where Enter opens the search page for what is typed.
    Field,
}

/// What the quick search asks of the window around it.
pub(crate) enum PowerbarEvent {
    /// Open the search page with the full results for this query, or as it was left when the
    /// query is empty.
    Search(String),
}

struct Installed(Entity<Powerbar>);
impl Global for Installed {}

impl EventEmitter<PowerbarEvent> for Powerbar {}

impl Powerbar {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let bar = cx.new(|cx| {
                let hub = Hub::global(cx);
                let (list, teto) = (hub.watchlist.clone(), hub.teto.clone());
                // It asks on its own, so typing in it leaves the search page as it was.
                let finder = cx.new(|cx| Finder::new(list, teto, cx));

                let input = cx.new(|cx| {
                    Input::new("search-placeholder", cx)
                        .name("powerbar-title")
                        .icon("icons/search.svg")
                        .bare()
                        .clearable()
                });
                cx.observe(&input, |this: &mut Powerbar, input, cx| {
                    let query = input.read(cx).text().to_owned();
                    // A new query starts the keyboard cursor over, while a caret move or a
                    // selection in the field leaves it where it was.
                    if this.finder.read(cx).query() == query.trim() {
                        return;
                    }
                    this.cursor = Cursor::First;
                    this.scrollbar.update(cx, |bar, _| bar.place(Pixels::ZERO));
                    this.finder.update(cx, |finder, cx| finder.ask(&query, cx));
                    cx.notify();
                })
                .detach();

                cx.observe(&finder, |this: &mut Powerbar, _, cx| {
                    this.rebuild_items(cx);
                })
                .detach();

                // The panel goes away with any move to another page. Focus stays with the new page.
                cx.observe(&router::trail(cx), |this: &mut Powerbar, _, cx| {
                    if this.open {
                        this.open = false;
                        this.restore = None;
                        cx.notify();
                    }
                })
                .detach();

                let scroll = ScrollHandle::new();
                let me = cx.entity_id();
                let scrollbar = cx.new(|_| Scrollbar::new(scroll.clone()).watching(me));

                Self {
                    open: false,
                    input,
                    finder,
                    hits: Vec::new(),
                    cursor: Cursor::First,
                    restore: None,
                    scroll,
                    scrollbar,
                    shown: Sprung::at(0.),
                    unfold: Unfold::default(),
                    cascade: Cascade::default(),
                }
            });
            cx.set_global(Installed(bar));
        }
        cx.global::<Installed>().0.clone()
    }

    pub fn toggle(window: &mut Window, cx: &mut App) {
        let Some(bar) = cx.try_global::<Installed>().map(|i| i.0.clone()) else {
            return;
        };
        bar.update(cx, |this, cx| {
            if this.open {
                this.close(window, cx);
            } else {
                this.show(window, cx);
            }
        });
    }

    /// Opens the panel on an empty query. The previous query is
    /// cleared here rather than on close, so the results stay put while the panel lifts away.
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.restore = window.focused(cx);
        self.open = true;
        self.cursor = Cursor::First;
        // Results from the last time stay only for the lift away.
        self.hits.clear();
        self.cascade.clear();
        self.unfold.reset();
        self.scrollbar.update(cx, |bar, _| bar.place(Pixels::ZERO));
        self.input.update(cx, |input, cx| {
            input.set_text("", cx);
            input.focus(window, cx);
        });
        self.finder.update(cx, |finder, cx| finder.ask("", cx));
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.open {
            return;
        }
        self.open = false;
        if let Some(focus) = self.restore.take() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn rebuild_items(&mut self, cx: &mut Context<Self>) {
        // A closing panel keeps showing what it had, so an answer that lands as it lifts away
        // does not reshuffle it.
        if !self.open {
            return;
        }
        let found = self.finder.read(cx).found();
        let hits: Vec<Found> = found.iter().take(MAX_HITS).cloned().collect();

        // A result the arrow keys moved to keeps the cursor as a new answer reorders the list,
        // and its place does when that result is gone.
        if let Cursor::On(idx) = self.cursor {
            let picked = self.hits.get(idx).map(Found::key);
            let found = picked.and_then(|key| hits.iter().position(|hit| hit.key() == key));
            let kept = found.or_else(|| hits.len().checked_sub(1).map(|last| idx.min(last)));
            self.cursor = kept.map_or(Cursor::First, Cursor::On);
            if let Some(idx) = kept {
                self.scroll.scroll_to_item(idx);
            }
        }
        self.hits = hits;
        cx.notify();
    }

    /// The row under the keyboard cursor, if there is one.
    fn selected(&self) -> Option<usize> {
        match self.cursor {
            Cursor::First => (!self.hits.is_empty()).then_some(0),
            Cursor::On(idx) => Some(idx),
            Cursor::Field => None,
        }
    }

    /// Moves the keyboard cursor to the result at `idx` and scrolls it into view. The keyboard
    /// itself stays in the field, so typing goes on refining the query.
    fn choose(&mut self, idx: usize, cx: &mut Context<Self>) {
        self.cursor = Cursor::On(idx);
        self.scroll.scroll_to_item(idx);
        cx.notify();
    }

    fn select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        let total = self.hits.len();
        if total == 0 {
            return;
        }
        let idx = match self.selected() {
            None => 0,
            Some(i) => (i + 1).min(total - 1),
        };
        self.choose(idx, cx);
    }

    fn select_previous(
        &mut self,
        _: &SelectPrevious,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(current) = self.selected() else {
            return;
        };
        // Up from the first result lets go of the list, the keyboard staying in the field.
        match current.checked_sub(1) {
            Some(idx) => self.choose(idx, cx),
            None => {
                self.cursor = Cursor::Field;
                cx.notify();
            }
        }
    }

    /// Enter: opens the chosen anime. With none chosen it opens the search page for what is
    /// typed.
    fn activate(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        let target = self.target();
        self.close(window, cx);
        match target {
            Some(found) => open_found(&found, window, cx),
            None => {
                let query = self.input.read(cx).text().trim().to_owned();
                cx.emit(PowerbarEvent::Search(query));
            }
        }
    }

    /// The result the keys act on, the one under the keyboard cursor.
    fn target(&self) -> Option<Found> {
        self.selected().and_then(|idx| self.hits.get(idx)).cloned()
    }

    /// One row per result, the anime of the list first, each wrapped in its entrance. The one
    /// under the keyboard cursor is marked.
    fn results(&self, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let total = self.hits.len();
        let metrics = cx.theme().metrics;
        let row = snapped(metrics.list_row, window);
        let art = snapped((row - metrics.pad * 2.) / POSTER_RATIO, window);
        self.hits
            .iter()
            .enumerate()
            .map(|(place, found)| {
                let shown = self.cascade.level(&found.key(), window, cx);
                let chosen = self.selected() == Some(place);
                let (opened, me) = (found.clone(), cx.entity());
                let card = found_card(found, cx)
                    .art(art)
                    .h(row)
                    .chosen(chosen)
                    .aria_position_in_set(place + 1)
                    .aria_size_of_set(total)
                    .when(chosen, |card| {
                        card.aria_selected(true).aria_active_descendant()
                    })
                    .press(move |_, window, cx| {
                        me.update(cx, |this, cx| this.close(window, cx));
                        open_found(&opened, window, cx);
                    });
                Cascade::surface(card, shown).into_any_element()
            })
            .collect()
    }

    /// What shows under the field while there is a query and nothing to list for it: a spinner
    /// while the database is searched, and that nothing matches once it answered.
    fn quiet(&self, cx: &App) -> Option<AnyElement> {
        let finder = self.finder.read(cx);
        if finder.query().is_empty() || !self.hits.is_empty() {
            return None;
        }
        if finder.is_searching() {
            return Some(
                div()
                    .flex()
                    .justify_center()
                    .p(cx.theme().metrics.pad * 2.)
                    .child(Spinner::new("powerbar-loading"))
                    .into_any_element(),
            );
        }
        let text = match finder.is_waiting() {
            true => t!("search-list-only"),
            false => t!("search-no-matches"),
        };
        Some(
            Label::new(text)
                .vacant()
                .spoken("powerbar-empty")
                .into_any_element(),
        )
    }

    /// The key hint along the foot of the panel, which names what Enter does to the anime it
    /// would act on, or says it searches when the cursor is in the field.
    fn hints(&self, cx: &App) -> impl IntoElement {
        let theme = cx.theme();
        let enter = match self.target() {
            Some(Found::Listed(_)) => t!("powerbar-open"),
            Some(Found::Known { .. }) => t!("search-add"),
            None => t!("search-submit"),
        };
        let hint = |id: &'static str, keystroke: &'static str, label: SharedString| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_1p5()
                .child(Kbd::new(keystroke).spoken(id))
                .child(label)
        };

        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x_4()
            .gap_y_1()
            .px(theme.metrics.pad * 2.)
            .py(theme.metrics.pad)
            .border_t_1()
            .border_color(theme.border)
            .text_size(theme.text(Text::Small))
            .text_color(theme.muted_foreground)
            .child(hint("powerbar-hint-enter", "enter", enter))
    }
}

impl Overlay for Powerbar {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.open || !self.shown.resting()
    }
}

impl Render for Powerbar {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (target, config) = match self.open {
            true => (1., ARRIVE),
            false => (0., LEAVE),
        };
        let shown = self.shown.follow(target, config, REST, window, cx);
        if !self.open && self.shown.resting() {
            return div().into_any_element();
        }

        let theme = *cx.theme();
        let frosted = blurring(cx) && effects();
        let fade = shown.clamp(0., 1.);
        let gone = 1. - fade;

        let chrome = snapped(theme.metrics.title_bar, window);
        let viewport = window.viewport_size();
        let room = viewport.height - chrome;
        let width = (theme.metrics.cover * WIDTH).min(viewport.width - theme.metrics.inset * 2.);
        let radius = corners(theme.radius);
        let reach = room * REACH;
        let tall = snapped(theme.metrics.list_row, window) * self.hits.len() as f32
            + snapped(theme.metrics.pad, window) * 2.;

        self.cascade
            .show(self.hits.iter().map(|hit| SharedString::from(hit.key())));
        let results = self.results(window, cx);
        let quiet = self.quiet(cx);
        let empty = results.is_empty() && quiet.is_none();

        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .map(|this| match quiet {
                Some(quiet) => this.child(quiet),
                // The results stand as tall as their rows up to the reach, a definite height the
                // scroller can fill, and scroll from there.
                None => this.child(
                    div()
                        .id("powerbar-results")
                        .role(Role::ListBox)
                        .aria_label(t!("search-results"))
                        .flex()
                        .flex_col()
                        .w_full()
                        .h(tall.min(reach))
                        .child(
                            Scroller::new("powerbar-scroll", &self.scrollbar)
                                .fade_scrolled(FADE)
                                .flex()
                                .flex_col()
                                .p(theme.metrics.pad)
                                .children(results),
                        ),
                ),
            })
            // The key hints only make sense with something to act on, so they arrive with the
            // first results and ride the same growing height.
            .when(!self.hits.is_empty(), |this| this.child(self.hints(cx)));
        let body = self.unfold.wrap(body, empty, window, cx);
        let height = self.unfold.height();

        let panel = div()
            .id("powerbar-panel")
            .role(Role::Dialog)
            .aria_label(t!("powerbar-title"))
            .relative()
            .occlude()
            .w_full()
            .flex()
            .flex_col()
            .rounded(radius)
            .border_1()
            .border_color(theme.border)
            .bg(popover_fill(cx))
            .text_color(theme.popover_foreground)
            .shadow_lg()
            .overflow_hidden()
            .child(
                div()
                    .px(theme.metrics.pad)
                    .text_size(theme.text(Text::Large))
                    .child(self.input.clone()),
            )
            .child(body.when(height > Pixels::ZERO, |this| {
                this.border_t_1().border_color(theme.border)
            }))
            // The arrival is a paint filter, so the frost cannot ride it and fades in on its own
            // underneath instead.
            .when(shown != 1., |this| {
                this.opacity(fade)
                    .layer_translate(point(px(0.), -DROP * (1. - shown)))
                    .layer_scale(1. - (1. - ZOOM) * (1. - shown))
                    .layer_scale_origin(point(0.5, 0.))
            })
            .map(|this| match BLUR * gone {
                blur if blur > BLUR_LEAST && effects() => this.blur(blur),
                _ => this,
            });

        let scrim = div()
            .id("powerbar-scrim")
            .absolute()
            .inset_0()
            .bg(theme.background.opacity(SCRIM * fade))
            .when(frosted && SCRIM_BLUR * fade > BLUR_LEAST, |this| {
                this.backdrop_blur(SCRIM_BLUR * fade)
            })
            .when(self.open, |this| {
                this.occlude()
                    .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            cx.stop_propagation();
                            this.close(window, cx);
                        }),
                    )
            });

        let column = div()
            .absolute()
            .top(chrome + room * PERCH)
            .left((viewport.width - width) / 2.)
            .w(width)
            .when(frosted, |this| {
                this.child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(radius)
                        .backdrop_blur(FROST)
                        .opacity(fade * fade),
                )
            })
            .child(panel);

        let frame = div()
            .relative()
            .w(viewport.width)
            .h(viewport.height)
            .when(self.open, |this| {
                this.key_context(POWERBAR_CONTEXT)
                    .on_action(cx.listener(Self::select_next))
                    .on_action(cx.listener(Self::select_previous))
                    .on_action(cx.listener(Self::activate))
                    .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                        cx.stop_propagation();
                        this.close(window, cx);
                    }))
            })
            .child(scrim)
            .child(column);

        deferred(
            anchored()
                .position(point(Pixels::ZERO, Pixels::ZERO))
                .child(frame),
        )
        .into_any_element()
    }
}
