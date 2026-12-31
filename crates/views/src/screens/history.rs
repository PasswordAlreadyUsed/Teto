//! The episodes watched, the latest first. They are kept from one session to the next, beside
//! the list, until the user clears them.

use std::cmp::Ordering;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, Render, ScrollHandle, SharedString, Window, div};
use i18n::t;
use state::{Hub, Recent, Watchlist, WatchlistState};
use ui::rank::ESSENTIAL;
use ui::{
    ActiveTheme as _, Button, Cell, ColumnSpec, Label, Listing as _, Menu, Modal, Scrollbar, Sort,
    TableDelegate, TableEvent, TableSource, TableState, Width,
};

use crate::chrome::{Chrome, Searchable, Tool, Toolbar, Tooled};
use crate::screens::watchlist::entry_menu;
use crate::shared::cells::{IndexCell, NUMBER, TextCell};
use crate::shared::format;
use crate::shared::hero::{HeroMetaStrip, PageHero};
use crate::shared::page::Page;
use crate::shared::stage::Stage;
use crate::shared::text::{folded, holds};
use crate::shared::watchlist_editor::{EntryEdit, WatchlistEditor};

#[derive(Clone, Copy, PartialEq, Eq)]
enum RecentField {
    Index,
    Anime,
    Episode,
    Seen,
}

const COLUMN: ColumnSpec<RecentField> = ColumnSpec::filling(RecentField::Index);

const COLUMNS: &[ColumnSpec<RecentField>] = &[
    ColumnSpec::numbering(RecentField::Index, NUMBER),
    ColumnSpec {
        field: RecentField::Anime,
        key: "anime",
        header: "history-anime",
        width: Width::Fill(3.),
        rank: ESSENTIAL,
        ..COLUMN
    },
    ColumnSpec {
        field: RecentField::Episode,
        key: "episode",
        header: "history-episode",
        rank: ESSENTIAL,
        ..COLUMN
    },
    ColumnSpec {
        field: RecentField::Seen,
        key: "seen",
        header: "history-seen",
        rank: ESSENTIAL,
        first: Sort::Descending,
        ..COLUMN
    },
];

/// The episodes watched, as the table reads them.
struct Recents(Entity<Watchlist>);

impl Recents {
    fn rows(&self, cx: &App) -> Rc<Vec<Recent>> {
        self.0.read(cx).recents()
    }

    fn at(&self, row: usize, cx: &App) -> Option<Recent> {
        self.rows(cx).get(row).cloned()
    }
}

impl TableSource for Recents {
    type Field = RecentField;

    fn columns(&self) -> &'static [ColumnSpec<RecentField>] {
        COLUMNS
    }

    fn rows(&self, cx: &App) -> usize {
        self.rows(cx).len()
    }

    fn matches(&self, row: usize, query: &str, cx: &App) -> bool {
        let rows = self.rows(cx);
        rows.get(row)
            .is_some_and(|recent| holds(&recent.entry.title, query))
    }

    fn is_loading(&self, cx: &App) -> bool {
        *self.0.read(cx).state() == WatchlistState::Loading
    }

    fn picking(&self) -> bool {
        true
    }

    fn row_key(&self, row: usize, cx: &App) -> Option<SharedString> {
        Some(self.at(row, cx)?.id.to_string().into())
    }

    fn name(&self, row: usize, cx: &App) -> Option<SharedString> {
        let recent = self.at(row, cx)?;
        Some(SharedString::from(format!(
            "{}, {}, {}",
            recent.entry.title,
            episodes(&recent),
            format::relative_stamp(Some(recent.at)),
        )))
    }

    fn context_menu(&self, rows: &[usize], _: &[RecentField], cx: &App) -> Option<Menu> {
        let recent = self.at(*rows.first()?, cx)?;
        Some(entry_menu(recent.entry, self.0.clone()))
    }

    fn cell(&self, cell: Cell<RecentField>, cx: &mut App) -> AnyElement {
        let theme = *cx.theme();
        let Some(recent) = self.at(cell.row, cx) else {
            return cell.frame().into_any_element();
        };
        let muted = |text: SharedString| {
            TextCell::new(&cell, text)
                .text_color(theme.muted_foreground)
                .into_any_element()
        };
        match cell.field {
            RecentField::Index => IndexCell::new(&cell).into_any_element(),
            RecentField::Anime => {
                let catalog = Hub::global(cx).catalog.read(cx);
                let poster = catalog.poster(&recent.entry).map(str::to_owned);
                TextCell::new(&cell, recent.entry.title)
                    .poster(poster)
                    .text_color(theme.foreground)
                    .into_any_element()
            }
            RecentField::Episode => muted(episodes(&recent)),
            RecentField::Seen => muted(format::relative_stamp(Some(recent.at))),
        }
    }

    fn compare(&self, field: RecentField, a: usize, b: usize, cx: &App) -> Ordering {
        let rows = self.rows(cx);
        let (Some(first), Some(second)) = (rows.get(a), rows.get(b)) else {
            return a.cmp(&b);
        };
        match field {
            RecentField::Index => a.cmp(&b),
            RecentField::Anime => folded(&first.entry.title, &second.entry.title),
            RecentField::Episode => first.last.cmp(&second.last),
            RecentField::Seen => first.at.cmp(&second.at),
        }
    }
}

pub(crate) struct HistoryView {
    list: Entity<Watchlist>,
    scrollbar: Entity<Scrollbar>,
    table: Entity<TableState<Recents>>,
    toolbar: Entity<Toolbar>,
    clearing: bool,
}

impl HistoryView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = Hub::global(cx).watchlist.clone();
        let width = Page::table_width(window, cx);
        let id = cx.entity_id();
        let scrollbar = cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(id));
        let source = Recents(list.clone());
        let table = cx.new(|cx| {
            TableState::new(TableDelegate::new(source, width, cx), cx).follow(&scrollbar, cx)
        });

        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        cx.observe(&list, |this, _, cx| {
            this.table.rebuild(cx);
            cx.notify();
        })
        .detach();
        // The posters come with the offline database.
        let catalog = Hub::global(cx).catalog.clone();
        cx.observe(&catalog, |this, _, cx| {
            this.table.refresh(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe_in(&table, window, |this, _, event, window, cx| {
            if let TableEvent::DoubleClicked(display) | TableEvent::Activated(display) = event {
                this.edit(*display, window, cx);
            }
        })
        .detach();

        let toolbar = Toolbar::searchable(&cx.entity(), cx);
        Self {
            list,
            scrollbar,
            table,
            toolbar,
            clearing: false,
        }
    }

    /// Opens the editor on the anime of the row drawn at `display`.
    fn edit(&mut self, display: usize, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.table.read(cx).delegate().row(display);
        if let Some(recent) = self.list.read(cx).recents().get(row).cloned() {
            WatchlistEditor::open(EntryEdit::Change(recent.entry), window, cx);
        }
    }

    fn note(&self, cx: &App) -> Option<SharedString> {
        match self.list.read(cx).state() {
            WatchlistState::Loading => None,
            WatchlistState::Failed(_) => Some(t!("watchlist-not-loaded")),
            WatchlistState::Ready if self.table.row_count(cx) > 0 => None,
            WatchlistState::Ready if self.table.filtering(cx) => Some(t!("library-no-matches")),
            WatchlistState::Ready => Some(t!("history-empty")),
        }
    }

    fn header(&self, cx: &mut Context<Self>) -> PageHero {
        let recents = self.list.read(cx).recents();
        let count: u32 = recents
            .iter()
            .map(|recent| recent.last.saturating_sub(recent.first) + 1)
            .sum();
        PageHero::new("history-hero", t!("nav-history"))
            .fallback("icons/rotate-ccw-clock.svg")
            .accent()
            .when(Stage::shown(cx), PageHero::shadowed)
            .meta(HeroMetaStrip::new().text(t!("count-episodes-seen", count = count)))
            .action(
                Button::new("clear-history")
                    .outline()
                    .icon("icons/trash-2.svg")
                    .label(t!("history-clear"))
                    .disabled(count == 0)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.clearing = true;
                        cx.notify();
                    })),
            )
    }

    fn confirmation(&self, cx: &mut Context<Self>) -> impl IntoElement {
        Modal::new("clear-history", t!("history-clear-title"))
            .detail(t!("history-clear-confirm"))
            .action(
                Button::new("cancel-clear-history")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.dismiss(cx))),
            )
            .action(
                Button::new("apply-clear-history")
                    .destructive()
                    .label(t!("common-delete"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.list.update(cx, |list, cx| list.clear_recents(cx));
                        this.dismiss(cx);
                    })),
            )
            .on_dismiss(cx.listener(|this, _, _, cx| this.dismiss(cx)))
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.clearing = false;
        cx.notify();
    }
}

/// The episode of a row, or the ones marked at once.
fn episodes(recent: &Recent) -> SharedString {
    match recent.first < recent.last {
        true => t!("history-episodes", first = recent.first, last = recent.last),
        false => t!("history-episode-number", episode = recent.last),
    }
}

impl Render for HistoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = cx.theme().metrics.inset;
        let note = self.note(cx);
        let page = Page::new("history-page", &self.scrollbar)
            .pt(inset)
            .pb(inset)
            .sticky_header(
                Stage::backdrop(&self.scrollbar),
                self.header(cx),
                window,
                cx,
            )
            .table(&self.table)
            .when_some(note, |this, note| {
                this.child(Label::new(note).vacant().status("history-empty"))
            });

        div()
            .size_full()
            .child(page)
            .when(self.clearing, |this| this.child(self.confirmation(cx)))
    }
}

impl Searchable for HistoryView {
    fn search(&mut self, query: &str, cx: &mut Context<Self>) {
        self.table.set_query(query, cx);
        cx.notify();
    }

    fn hint() -> SharedString {
        "filter-history".into()
    }
}

impl Tooled for HistoryView {
    fn toolbar(&self) -> Entity<Toolbar> {
        self.toolbar.clone()
    }

    fn tools(&self, _cx: &App) -> Vec<Tool> {
        Vec::new()
    }
}
