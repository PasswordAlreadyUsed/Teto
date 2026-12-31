use std::cmp::Ordering;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, MouseButton, MouseDownEvent, Pixels, Point, Render,
    ScrollHandle, SharedString, TextAlign, Window, div,
};
use i18n::t;
use input::ShowVoices;
use state::{Entry, ExportFormat, Hub, Status, Watchlist, WatchlistState};
use ui::rank::{ESSENTIAL, HANDY, NICE, USEFUL};
use ui::{
    ActiveTheme as _, Button, Cell, ColumnSpec, Label, Listing as _, Menu, MenuItem, Picker,
    Popovers, Popup, Scrollbar, Sort, SubmenuState, TabBar, TableDelegate, TableEvent, TableSource,
    TableState, Width,
};

use crate::chrome::{Chrome, Searchable, Tool, Toolbar, Tooled};
use crate::shared::anime::{entry_pages, page_items};
use crate::shared::cells::{DATE, IndexCell, NUMBER, TRAILING, TextCell};
use crate::shared::format;
use crate::shared::hero::{HeroMetaStrip, PageHero};
use crate::shared::local::save_path;
use crate::shared::menus::{item_menu, sections};
use crate::shared::page::Page;
use crate::shared::stage::Stage;
use crate::shared::text::{folded, holds};
use crate::shared::watchlist_editor::{
    EntryEdit, WatchlistEditor, progress_label, score_label, status_key,
};
use crate::shared::watchlist_formats::WatchlistFormats;
use crate::shared::watchlist_import::WatchlistImport;

/// The mark of the page and of the Offline service.
pub(crate) const WATCHLIST_ICON: &str = "icons/list.svg";
/// The key of the menu that picks an export format.
const EXPORT: &str = "watchlist-export";
/// The file an export is named after, before its extension.
const EXPORT_NAME: &str = "watchlist";

#[derive(Clone, Copy, PartialEq, Eq)]
enum EntryField {
    Index,
    Title,
    Status,
    Progress,
    Score,
    Started,
    Modified,
}

const COLUMN: ColumnSpec<EntryField> = ColumnSpec::filling(EntryField::Index);

const COLUMNS: &[ColumnSpec<EntryField>] = &[
    ColumnSpec::numbering(EntryField::Index, NUMBER),
    ColumnSpec {
        field: EntryField::Title,
        key: "title",
        header: "column-title",
        width: Width::Fill(2.),
        rank: ESSENTIAL,
        ..COLUMN
    },
    ColumnSpec {
        field: EntryField::Status,
        key: "status",
        header: "watchlist-status",
        rank: USEFUL,
        ..COLUMN
    },
    ColumnSpec {
        field: EntryField::Progress,
        key: "progress",
        header: "watchlist-progress",
        width: Width::Fixed(DATE),
        align: TextAlign::Right,
        rank: ESSENTIAL,
        first: Sort::Descending,
        ..COLUMN
    },
    ColumnSpec {
        field: EntryField::Score,
        key: "score",
        header: "watchlist-score",
        width: Width::Fixed(TRAILING),
        align: TextAlign::Right,
        rank: HANDY,
        first: Sort::Descending,
        ..COLUMN
    },
    ColumnSpec {
        field: EntryField::Started,
        key: "started",
        header: "watchlist-begun",
        width: Width::Fixed(DATE),
        rank: HANDY,
        first: Sort::Descending,
        ..COLUMN
    },
    ColumnSpec {
        field: EntryField::Modified,
        key: "modified",
        header: "column-modified",
        width: Width::Fixed(DATE),
        rank: NICE,
        first: Sort::Descending,
        ..COLUMN
    },
];

/// The list as the table reads it, kept to one status when the page asks for one.
struct EntrySource {
    list: Entity<Watchlist>,
    status: Option<Status>,
}

impl EntrySource {
    fn entries(&self, cx: &App) -> Rc<Vec<Entry>> {
        self.list.read(cx).entries()
    }

    fn at(&self, row: usize, cx: &App) -> Option<Entry> {
        self.entries(cx).get(row).cloned()
    }
}

impl TableSource for EntrySource {
    type Field = EntryField;

    fn columns(&self) -> &'static [ColumnSpec<EntryField>] {
        COLUMNS
    }

    fn rows(&self, cx: &App) -> usize {
        self.entries(cx).len()
    }

    fn matches(&self, row: usize, query: &str, cx: &App) -> bool {
        self.entries(cx).get(row).is_some_and(|entry| {
            self.status.is_none_or(|status| entry.status == status)
                && (holds(&entry.title, query) || holds(&entry.notes, query))
        })
    }

    fn filtered(&self, _cx: &App) -> bool {
        self.status.is_some()
    }

    fn is_loading(&self, cx: &App) -> bool {
        *self.list.read(cx).state() == WatchlistState::Loading
    }

    fn picking(&self) -> bool {
        true
    }

    fn row_key(&self, row: usize, cx: &App) -> Option<SharedString> {
        Some(self.at(row, cx)?.id.to_string().into())
    }

    fn name(&self, row: usize, cx: &App) -> Option<SharedString> {
        let entry = self.at(row, cx)?;
        let status = i18n::lookup(status_key(entry.status), None);
        Some(t!(
            "watchlist-row",
            title = entry.title.as_str(),
            status = status.as_ref(),
            progress = progress_label(&entry),
        ))
    }

    fn context_menu(&self, rows: &[usize], _visible: &[EntryField], cx: &App) -> Option<Menu> {
        let entry = self.at(*rows.first()?, cx)?;
        Some(entry_menu(entry, self.list.clone()))
    }

    fn cell(&self, cell: Cell<EntryField>, cx: &mut App) -> AnyElement {
        let theme = *cx.theme();
        let Some(entry) = self.at(cell.row, cx) else {
            return cell.frame().into_any_element();
        };
        let muted = |text: SharedString| {
            TextCell::new(&cell, text)
                .text_color(theme.muted_foreground)
                .into_any_element()
        };
        match cell.field {
            EntryField::Index => IndexCell::new(&cell).into_any_element(),
            EntryField::Title => {
                let catalog = Hub::global(cx).catalog.read(cx);
                let poster = catalog.poster(&entry).map(str::to_owned);
                TextCell::new(&cell, entry.title)
                    .poster(poster)
                    .text_color(theme.foreground)
                    .into_any_element()
            }
            EntryField::Status => muted(i18n::lookup(status_key(entry.status), None)),
            EntryField::Progress => muted(progress_label(&entry).into()),
            EntryField::Score => muted(entry.score.map(score_label).unwrap_or_default().into()),
            // The day it was added, for an anime that was not begun.
            EntryField::Started => muted(format::day(entry.started_on)),
            EntryField::Modified => muted(format::stamp(modified(&entry))),
        }
    }

    fn compare(&self, field: EntryField, a: usize, b: usize, cx: &App) -> Ordering {
        let entries = self.entries(cx);
        let (Some(first), Some(second)) = (entries.get(a), entries.get(b)) else {
            return a.cmp(&b);
        };
        let place = |status| Status::ALL.iter().position(|known| *known == status);
        match field {
            EntryField::Index => a.cmp(&b),
            EntryField::Title => folded(&first.title, &second.title),
            EntryField::Status => place(first.status).cmp(&place(second.status)),
            EntryField::Progress => first.progress.cmp(&second.progress),
            EntryField::Score => first.score.cmp(&second.score),
            EntryField::Started => first.started_on.cmp(&second.started_on),
            EntryField::Modified => first.updated_at.cmp(&second.updated_at),
        }
    }
}

/// The Offline service's page: the anime list kept on this computer, to read, change and export.
pub(crate) struct WatchlistView {
    list: Entity<Watchlist>,
    scrollbar: Entity<Scrollbar>,
    table: Entity<TableState<EntrySource>>,
    toolbar: Entity<Toolbar>,
    popovers: Popovers,
    /// The one status the list is kept to, or every one.
    status: Option<Status>,
    /// Where the page's own menu was opened, on the space around the list.
    background: Option<Point<Pixels>>,
    /// The export submenu of the page's own menu.
    exports: SubmenuState,
}

impl WatchlistView {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let list = Hub::global(cx).watchlist.clone();
        let width = Page::table_width(window, cx);
        let id = cx.entity_id();
        let scrollbar = cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(id));
        let source = EntrySource {
            list: list.clone(),
            status: None,
        };
        let table = cx.new(|cx| {
            TableState::new(TableDelegate::new(source, width, cx), cx).follow(&scrollbar, cx)
        });
        cx.observe(&list, |this, _, cx| {
            this.table.rebuild(cx);
            cx.notify();
        })
        .detach();
        // the posters land there, some time after the list
        let catalog = Hub::global(cx).catalog.clone();
        cx.observe(&catalog, |this, _, cx| {
            this.table.update(cx, |_, cx| cx.notify());
        })
        .detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        cx.subscribe_in(&table, window, |this, _, event, window, cx| {
            if let TableEvent::DoubleClicked(display) | TableEvent::Activated(display) = event {
                this.edit(*display, window, cx);
            }
        })
        .detach();

        Self {
            list,
            scrollbar,
            table,
            toolbar: Toolbar::searchable(&cx.entity(), cx),
            popovers: Popovers::default(),
            status: None,
            background: None,
            exports: SubmenuState::default(),
        }
    }

    /// Reads the list from its file again, for Refresh.
    pub(crate) fn reload(&mut self, cx: &mut Context<Self>) {
        self.list.update(cx, |list, cx| list.reload(cx));
    }

    pub(crate) fn is_loading(&self, cx: &App) -> bool {
        *self.list.read(cx).state() == WatchlistState::Loading
    }

    /// Opens the editor on the anime drawn at `display`.
    fn edit(&mut self, display: usize, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.table.read(cx).delegate().row(display);
        if let Some(entry) = self.list.read(cx).entries().get(row).cloned() {
            WatchlistEditor::open(EntryEdit::Change(entry), window, cx);
        }
    }

    fn keep_to(&mut self, status: Option<Status>, cx: &mut Context<Self>) {
        self.status = status;
        self.table.update(cx, |table, cx| {
            table.delegate_mut().source_mut().status = status;
            cx.notify();
        });
        self.table.rebuild(cx);
        cx.notify();
    }

    fn header(&self, cx: &mut Context<Self>) -> PageHero {
        let entries = self.list.read(cx).entries();
        let seen: u32 = entries.iter().map(|entry| entry.progress).sum();
        PageHero::new("watchlist-hero", t!("nav-watchlist"))
            .fallback(WATCHLIST_ICON)
            .accent()
            .when(Stage::shown(cx), PageHero::shadowed)
            .meta(
                HeroMetaStrip::new()
                    .text(t!("count-anime", count = entries.len()))
                    .text(t!("count-episodes-seen", count = seen)),
            )
            .action(
                Button::new("watchlist-add")
                    .outline()
                    .icon("icons/plus.svg")
                    .label(t!("watchlist-add"))
                    .on_click(|_, window, cx| WatchlistEditor::open(EntryEdit::Create, window, cx)),
            )
            .action(
                Button::new("watchlist-import")
                    .outline()
                    .icon("icons/download.svg")
                    .label(t!("watchlist-import"))
                    .on_click(|_, _, cx| WatchlistImport::open(cx)),
            )
            .action(
                Button::new("watchlist-formats")
                    .ghost()
                    .icon("icons/info.svg")
                    .tooltip("watchlist-formats-open")
                    .name(t!("watchlist-formats-open"))
                    .on_click(|_, _, cx| WatchlistFormats::open(cx)),
            )
            .when(!entries.is_empty(), |hero| {
                hero.action(self.export_picker())
            })
    }

    /// The button that asks for a format, then for where to save the list.
    fn export_picker(&self) -> Picker {
        Picker::icon(EXPORT, &self.popovers, "icons/upload.svg")
            .outline()
            .large()
            .left()
            .tooltip("watchlist-export")
            .name(t!("watchlist-export"))
            .items(format_items())
    }

    /// The statuses, each keeping the list to its own anime.
    fn statuses(&self, cx: &mut Context<Self>) -> TabBar {
        let options = std::iter::once((None, t!("watchlist-status-all"))).chain(
            Status::ALL.map(|status| (Some(status), i18n::lookup(status_key(status), None))),
        );
        let pick = cx.listener(|this, status: &Option<Status>, _, cx| this.keep_to(*status, cx));
        TabBar::segmented("watchlist-statuses", options, self.status, pick)
            .name(t!("watchlist-status"))
    }

    /// What stands in for the list when it has nothing to show.
    fn note(&self, cx: &App) -> Option<SharedString> {
        let list = self.list.read(cx);
        match list.state() {
            WatchlistState::Loading => None,
            WatchlistState::Failed(_) => Some(t!("watchlist-not-loaded")),
            WatchlistState::Ready if self.table.row_count(cx) > 0 => None,
            WatchlistState::Ready if !list.entries().is_empty() => Some(t!("library-no-matches")),
            WatchlistState::Ready => Some(t!("watchlist-empty")),
        }
    }
}

impl Render for WatchlistView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = cx.theme().metrics.inset;
        let note = self.note(cx);
        let statuses = self.statuses(cx);
        let header = Stage::new(self.header(cx), &self.scrollbar).pb(inset);
        let menu = self
            .background
            .map(|at| (page_menu(&self.list, self.exports.clone(), cx), at));
        let page = Page::new("watchlist-page", &self.scrollbar)
            .pt(inset)
            .pb(inset)
            .child(header)
            // a column would stretch the bar to its full width
            .child(
                div()
                    .flex()
                    .px(inset)
                    .pb(inset)
                    .child(statuses.max_w_full()),
            )
            .table(&self.table)
            .when_some(note, |this, note| {
                this.child(Label::new(note).vacant().status("watchlist-empty"))
            });
        div()
            .size_full()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    window.prevent_default();
                    this.exports.reset();
                    this.background = Some(event.position);
                    cx.notify();
                }),
            )
            .child(page)
            .when_some(menu, |this, (menu, at)| {
                this.child(Popup::new(at, menu).on_close(cx.listener(|this, _, _, cx| {
                    this.background = None;
                    cx.notify();
                })))
            })
    }
}

impl Searchable for WatchlistView {
    fn search(&mut self, query: &str, cx: &mut Context<Self>) {
        self.table.set_query(query, cx);
        cx.notify();
    }

    fn hint() -> SharedString {
        "filter-watchlist".into()
    }
}

impl Tooled for WatchlistView {
    fn toolbar(&self) -> Entity<Toolbar> {
        self.toolbar.clone()
    }

    fn tools(&self, _cx: &App) -> Vec<Tool> {
        vec![Tool::new(
            "watchlist-new",
            Button::new("watchlist-new")
                .icon("icons/plus.svg")
                .tooltip("watchlist-add")
                .small()
                .ghost()
                .on_click(|_, window, cx| WatchlistEditor::open(EntryEdit::Create, window, cx)),
        )]
    }
}

/// The menu of one anime: one more episode, its voice actors, then change or remove it.
pub(crate) fn entry_menu(entry: Entry, list: Entity<Watchlist>) -> Menu {
    sections(
        item_menu("watchlist-menu"),
        vec![
            watch_items(&entry, list),
            page_items(entry_pages(&entry.ids)),
            change_items(&entry),
        ],
    )
}

/// What a menu offers about watching an anime of the list: marking its next episode, and its
/// voice actors.
pub(crate) fn watch_items(entry: &Entry, list: Entity<Watchlist>) -> Vec<MenuItem> {
    let next = entry.watched(entry.progress + 1, state::today());
    let watched = next.map(|next| {
        MenuItem::new("watchlist-next", t!("watchlist-next"))
            .icon("icons/check.svg")
            .on_click(move |_, _, cx| {
                list.update(cx, |list, cx| list.save(next.clone(), |_, _| {}, cx));
            })
    });
    let voiced = entry.clone();
    let voices = MenuItem::new("watchlist-voices", t!("watchlist-voices"))
        .icon("icons/mic-vocal.svg")
        .on_click(move |_, window, cx| {
            let voices = Hub::global(cx).voices.clone();
            voices.update(cx, |voices, cx| voices.choose(&voiced, cx));
            window.dispatch_action(Box::new(ShowVoices), cx);
        });
    watched.into_iter().chain([voices]).collect()
}

/// What a menu offers about the entry of an anime: editing it and taking it off the list.
pub(crate) fn change_items(entry: &Entry) -> Vec<MenuItem> {
    let (changed, removed) = (entry.clone(), entry.clone());
    vec![
        MenuItem::new("watchlist-edit", t!("watchlist-edit"))
            .icon("icons/pencil.svg")
            .on_click(move |_, window, cx| {
                WatchlistEditor::open(EntryEdit::Change(changed.clone()), window, cx);
            }),
        MenuItem::new("watchlist-remove", t!("watchlist-remove"))
            .icon("icons/trash-2.svg")
            .on_click(move |_, window, cx| {
                WatchlistEditor::open(EntryEdit::Delete(removed.clone()), window, cx);
            }),
    ]
}

/// The menu of the space around the list, which adds an anime, imports a list and exports the
/// list once it has any.
fn page_menu(list: &Entity<Watchlist>, exports: SubmenuState, cx: &App) -> Menu {
    let exportable = !list.read(cx).entries().is_empty();
    Menu::new("watchlist-background-menu")
        .item(
            MenuItem::new("create-watchlist-entry", t!("watchlist-add"))
                .icon("icons/plus.svg")
                .on_click(|_, window, cx| WatchlistEditor::open(EntryEdit::Create, window, cx)),
        )
        .item(
            MenuItem::new("import-watchlist", t!("watchlist-import"))
                .icon("icons/download.svg")
                .on_click(|_, _, cx| WatchlistImport::open(cx)),
        )
        .items(exportable.then(|| {
            MenuItem::new("export-watchlist", t!("watchlist-export"))
                .icon("icons/upload.svg")
                .submenu(
                    Menu::new("watchlist-export-formats").items(format_items()),
                    exports,
                )
        }))
}

/// One menu item per export format.
fn format_items() -> [MenuItem; ExportFormat::ALL.len()] {
    ExportFormat::ALL.map(|format| {
        MenuItem::new(format.extension(), i18n::lookup(format_key(format), None))
            .on_click(move |_, _, cx| export(format, cx))
    })
}

/// Asks where to save the list and writes it there in `format`.
fn export(format: ExportFormat, cx: &mut App) {
    let list = Hub::global(cx).watchlist.clone();
    save_path(
        &format!("{EXPORT_NAME}.{}", format.extension()),
        "watchlist",
        move |path, cx| list.update(cx, |list, cx| list.export(format, path, cx)),
        cx,
    );
}

fn format_key(format: ExportFormat) -> &'static str {
    match format {
        ExportFormat::Csv => "watchlist-format-csv",
        ExportFormat::Json => "watchlist-format-json",
        ExportFormat::Xml => "watchlist-format-mal",
        ExportFormat::Sqlite => "watchlist-format-sqlite",
    }
}

/// When an entry last changed, in seconds. A file imported without dates leaves it unknown.
fn modified(entry: &Entry) -> Option<i64> {
    Some(entry.updated_at / 1000).filter(|seconds| *seconds > 0)
}
