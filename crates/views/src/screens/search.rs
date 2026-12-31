//! The search for an anime: those of the list first, then those of the offline database that can
//! be added to it.

use std::ops::Range;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, MouseDownEvent, Pixels, Render, ScrollHandle,
    SharedString, Window, div,
};
use i18n::t;
use input::SEARCH_CONTEXT;
use router::Destination;
use state::{AppSettings, Finder, Found, Hub, Slot};
use ui::{
    ActiveTheme as _, Button, Card, Input, Label, Scrollbar, SelectNext, SelectPrevious, Submit,
};

use crate::chrome::panels::{self, Look};
use crate::chrome::{Chrome, Sides};
use crate::shared::anime::{OpenedMenu, RowLook, anime_row, opened_menu, resumable};
use crate::shared::found::{found_card, open_found};
use crate::shared::page::Page;
use crate::shared::shelves::PagedHead;

/// What the search asks of the window around it.
pub(crate) enum SearchEvent {
    /// Something was typed in the field of the title bar while another page was on show.
    Opened,
}

pub(crate) struct SearchView {
    input: Entity<Input>,
    finder: Entity<Finder>,
    scrollbar: Entity<Scrollbar>,
    /// The result the arrow keys rest on, which Enter opens. The first until they are used.
    cursor: Option<usize>,
    menu: OpenedMenu,
}

impl EventEmitter<SearchEvent> for SearchView {}

impl SearchView {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let hub = Hub::global(cx);
        let (settings, catalog) = (hub.settings.clone(), hub.catalog.clone());
        let (list, teto) = (hub.watchlist.clone(), hub.teto.clone());
        let finder = cx.new(|cx| Finder::new(list, teto, cx));

        let input = cx.new(|cx| {
            let input = Input::new("search-placeholder", cx)
                .name("common-search")
                .icon("icons/search.svg")
                .clearable();
            match search_in_bar(settings.read(cx)) {
                true => input.compact(),
                false => input,
            }
        });
        cx.observe(&settings, |this, settings, cx| {
            let compact = search_in_bar(settings.read(cx));
            this.input
                .update(cx, |input, cx| input.set_compact(compact, cx));
            cx.notify();
        })
        .detach();
        cx.observe(&input, |this, input, cx| {
            let query = input.read(cx).text().trim().to_owned();
            if this.finder.read(cx).query() == query {
                return;
            }
            this.cursor = None;
            this.scrollbar.update(cx, |bar, _| bar.place(Pixels::ZERO));
            this.finder.update(cx, |finder, cx| finder.ask(&query, cx));
            if !query.is_empty() && !on_search_page(cx) {
                cx.emit(SearchEvent::Opened);
            }
            cx.notify();
        })
        .detach();
        cx.observe(&finder, |_, _, cx| cx.notify()).detach();
        // The posters of the list's anime come with the offline database.
        cx.observe(&catalog, |_, _, cx| cx.notify()).detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();

        let me = cx.entity_id();
        Self {
            input,
            finder,
            scrollbar: cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(me)),
            cursor: None,
            menu: None,
        }
    }

    /// Puts the keyboard in the field.
    pub(crate) fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }

    /// Fills the field with `query`, as if it had been typed there. The quick search hands its
    /// query over this way.
    pub(crate) fn search_for(&mut self, query: &str, cx: &mut Context<Self>) {
        self.input
            .update(cx, |input, cx| input.set_text(query.to_owned(), cx));
    }

    /// The field as the title bar draws it.
    pub(crate) fn title_field(&self, width: Pixels, cx: &Context<Self>) -> AnyElement {
        self.keys(cx)
            .w(width)
            .min_w_0()
            .child(self.input.clone())
            .into_any_element()
    }

    /// The keys the field answers besides typing.
    fn keys(&self, cx: &Context<Self>) -> gpui::Div {
        div()
            .key_context(SEARCH_CONTEXT)
            .on_action(cx.listener(|this, _: &SelectNext, _, cx| this.walk(1, cx)))
            .on_action(cx.listener(|this, _: &SelectPrevious, _, cx| this.walk(-1, cx)))
            .on_action(cx.listener(|this, _: &Submit, window, cx| {
                let found = this.finder.read(cx).found();
                if let Some(chosen) = found.get(this.cursor.unwrap_or(0)) {
                    open_found(chosen, window, cx);
                }
            }))
    }

    fn walk(&mut self, step: isize, cx: &mut Context<Self>) {
        let count = self.finder.read(cx).found().len();
        let Some(last) = count.checked_sub(1) else {
            return;
        };
        let at = match self.cursor {
            None if step > 0 => 0,
            None => return,
            Some(at) => at.saturating_add_signed(step).min(last),
        };
        self.cursor = Some(at);
        cx.notify();
    }

    fn row(
        &self,
        place: usize,
        count: usize,
        found: &Found,
        look: RowLook,
        cx: &Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let dress = |card: Card| {
            card.chosen(self.cursor == Some(place))
                .aria_position_in_set(place + 1)
                .aria_size_of_set(count)
        };
        match found {
            Found::Listed(anime) => {
                let (entry, me) = (anime.entry.clone(), cx.entity().downgrade());
                let menu = move |event: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                    let opened = Some((entry.clone(), event.position));
                    let _ = me.update(cx, |this, cx| {
                        this.menu = opened;
                        cx.notify();
                    });
                };
                let id = SharedString::from(format!("search-{}", found.key()));
                let row = dress(anime_row(id, anime, look, menu, cx));
                resumable(anime, row, cx).into_any_element()
            }
            Found::Known { .. } => {
                let (pressed, added) = (found.clone(), found.clone());
                let add = Button::new(SharedString::from(format!("search-add-{}", found.key())))
                    .outline()
                    .small()
                    .icon("icons/plus.svg")
                    .label(t!("search-add"))
                    .on_click(move |_, window, cx| open_found(&added, window, cx));
                let row = dress(found_card(found, cx))
                    .art(look.poster)
                    .trailing(add)
                    .press(move |_, window, cx| open_found(&pressed, window, cx))
                    .w_full()
                    .py(theme.metrics.pad);
                // Its cover stands under those of the list, which follow a button.
                div()
                    .w_full()
                    .pl(theme.metrics.control + gpui::rems(0.25).to_pixels(theme.font_size))
                    .child(row)
                    .into_any_element()
            }
        }
    }

    /// The results under their two headings, or what stands in for them.
    fn results(&self, window: &Window, cx: &Context<Self>) -> AnyElement {
        let finder = self.finder.read(cx);
        let note = |text: SharedString| Label::new(text).vacant().status("search-note");
        if finder.query().is_empty() {
            return note(t!("search-hint")).into_any_element();
        }
        let found = finder.found();
        if found.is_empty() {
            let text = match finder.is_searching() {
                true => t!("search-running"),
                false if finder.is_waiting() => t!("search-list-only"),
                false => t!("search-no-matches"),
            };
            return note(text).into_any_element();
        }
        let theme = *cx.theme();
        let width = Page::content_width(window, theme.metrics.inset * 2., cx);
        let look = RowLook::within(width, window, cx);
        let split = found
            .iter()
            .take_while(|found| matches!(found, Found::Listed(_)))
            .count();
        let section = |id: &'static str, title: SharedString, places: Range<usize>| {
            (!places.is_empty()).then(|| {
                div()
                    .flex()
                    .flex_col()
                    .child(PagedHead::new(id, title).pb_3())
                    .children(
                        places.map(|place| self.row(place, found.len(), &found[place], look, cx)),
                    )
            })
        };
        div()
            .flex()
            .flex_col()
            .gap(theme.metrics.inset)
            .children(section("search-listed", t!("search-listed"), 0..split))
            .children(section(
                "search-known",
                t!("search-known"),
                split..found.len(),
            ))
            .into_any_element()
    }

    fn field(&self, gutter: Sides, cx: &Context<Self>) -> AnyElement {
        gutter
            .pad(self.keys(cx).flex_none())
            .child(self.input.clone())
            .into_any_element()
    }
}

impl Render for SearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = cx.theme().metrics.inset;
        let settings = Hub::global(cx).settings.read(cx);
        let in_title_bar = search_in_bar(settings);
        let gutter = Chrome::sides(inset, window, cx);
        let list = Hub::global(cx).watchlist.clone();
        let me = cx.entity().downgrade();
        let close = move |_: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| {
                this.menu = None;
                cx.notify();
            });
        };
        let menu = opened_menu(&self.menu, &list, close);
        div()
            .flex()
            .flex_col()
            .size_full()
            .when(!in_title_bar, |this| {
                this.pt(inset).child(self.field(gutter, cx))
            })
            .child(
                div().flex_1().min_h_0().child(
                    Page::new("search-page", &self.scrollbar)
                        .py(inset)
                        .child(div().px(inset).child(self.results(window, cx))),
                ),
            )
            .children(menu)
    }
}

/// Whether a bar holds Search where it draws as the search field, which then leaves the page.
fn search_in_bar(settings: &AppSettings) -> bool {
    let held = settings.panels();
    Slot::ALL.into_iter().any(|slot| {
        held.slot(slot).contains(&state::Item::Search)
            && panels::look(state::Item::Search, slot) != Look::Button
    })
}

fn on_search_page(cx: &App) -> bool {
    router::trail(cx).read(cx).current() == Destination::Search
}
