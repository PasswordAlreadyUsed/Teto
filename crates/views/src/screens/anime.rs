use std::cmp::Ordering;
use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, FontWeight, MouseDownEvent, Pixels, Render, ScrollHandle,
    SharedString, WeakEntity, Window, div,
};
use i18n::t;
use router::{Destination, navigate};
use state::{Anime, Catalog, Group, Hub, WatchlistState};
use ui::{
    ActiveTheme as _, Card, Deck, Label, Popovers, Scrollbar, Sort, SortAxis, Steady, snapped,
};

use crate::chrome::{Chrome, Searchable, Tool, Toolbar, Tooled, tools};
use crate::shared::anime::{
    OpenedMenu, POSTER_ICON, POSTER_RATIO, anime_tile, opened_menu, share, tile_height,
};
use crate::shared::card_grid::CardGrid;
use crate::shared::hero::{HeroMetaStrip, PageHero};
use crate::shared::page::Page;
use crate::shared::shelves::{LANE_GAP, dressed, lanes};
use crate::shared::stage::Stage;
use crate::shared::text::{folded, holds};

/// The marks of the three pages.
pub(crate) const ANIME_ICON: &str = "icons/layout-grid.svg";
pub(crate) const STUDIOS_ICON: &str = "icons/palette.svg";
pub(crate) const TAGS_ICON: &str = "icons/library-big.svg";

/// The room between two rows of posters, in rems.
const ROW_GAP: f32 = 1.5;

/// What the page browses among the anime something was watched of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Browse {
    /// The anime themselves.
    Anime,
    Studios,
    Tags,
    /// The anime of one studio or of one tag, by its key.
    Studio(SharedString),
    Tag(SharedString),
}

impl Browse {
    fn icon(&self) -> &'static str {
        match self {
            Self::Anime => ANIME_ICON,
            Self::Studios | Self::Studio(_) => STUDIOS_ICON,
            Self::Tags | Self::Tag(_) => TAGS_ICON,
        }
    }

    /// Whether the page lists studios or tags rather than anime.
    fn lists_groups(&self) -> bool {
        matches!(self, Self::Studios | Self::Tags)
    }
}

/// What the page is sorted by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Viewed,
    Title,
    Progress,
    Score,
    /// How many anime a studio or a tag has.
    Count,
}

impl Axis {
    const ANIME: &[Self] = &[Self::Viewed, Self::Title, Self::Progress, Self::Score];
    const GROUPS: &[Self] = &[Self::Count, Self::Title];

    fn key(self) -> &'static str {
        match self {
            Self::Viewed => "anime-sort-viewed",
            Self::Title => "anime-sort-title",
            Self::Progress => "anime-sort-progress",
            Self::Score => "anime-sort-score",
            Self::Count => "anime-sort-count",
        }
    }

    /// The way it is sorted when it is picked: names from A, and the rest from the most.
    fn first(self) -> Sort {
        match self {
            Self::Title => Sort::Ascending,
            _ => Sort::Descending,
        }
    }
}

/// The page of the anime something was watched of, of their studios or of their tags, all as one
/// grid with the same search and the same sorting.
pub(crate) struct AnimeView {
    browse: Browse,
    catalog: Entity<Catalog>,
    scrollbar: Entity<Scrollbar>,
    toolbar: Entity<Toolbar>,
    popovers: Popovers,
    query: String,
    sort: (Axis, Sort),
    /// What the search keeps, in the order of the sort, until something changes it.
    order: Option<Rc<Vec<usize>>>,
    width: Steady,
    menu: OpenedMenu,
    me: WeakEntity<Self>,
}

impl AnimeView {
    pub(crate) fn new(browse: Browse, cx: &mut Context<Self>) -> Self {
        let catalog = Hub::global(cx).catalog.clone();
        cx.observe(&catalog, |this, _, cx| this.rearrange(cx))
            .detach();
        let list = Hub::global(cx).watchlist.clone();
        cx.observe(&list, |_, _, cx| cx.notify()).detach();
        let chrome = Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        let me = cx.entity();
        let id = cx.entity_id();
        Self {
            sort: start(&browse),
            browse,
            catalog,
            scrollbar: cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(id)),
            toolbar: Toolbar::searchable(&me, cx),
            popovers: Popovers::default(),
            query: String::new(),
            order: None,
            width: Steady::default(),
            menu: None,
            me: me.downgrade(),
        }
    }

    /// Shows another studio or tag, from its top.
    pub(crate) fn open(&mut self, browse: Browse, cx: &mut Context<Self>) {
        if self.browse == browse {
            return;
        }
        self.browse = browse;
        self.menu = None;
        let me = cx.entity_id();
        self.scrollbar = cx.new(|_| Scrollbar::new(ScrollHandle::new()).watching(me));
        self.rearrange(cx);
    }

    fn rearrange(&mut self, cx: &mut Context<Self>) {
        self.order = None;
        cx.notify();
    }

    /// Sorts by the axis named `key`, the other way round when it already was.
    fn rank(&mut self, key: &'static str, cx: &mut Context<Self>) {
        let axes = Axis::GROUPS.iter().chain(Axis::ANIME);
        let Some(axis) = axes.copied().find(|axis| axis.key() == key) else {
            return;
        };
        let turned = match self.sort {
            (known, Sort::Ascending) if known == axis => Sort::Descending,
            (known, Sort::Descending) if known == axis => Sort::Ascending,
            _ => axis.first(),
        };
        self.sort = (axis, turned);
        self.rearrange(cx);
    }

    /// The studios or the tags the page is about, one of which it may be the page of.
    fn groups(&self, cx: &App) -> Rc<Vec<Group>> {
        let catalog = self.catalog.read(cx);
        match self.browse {
            Browse::Studios | Browse::Studio(_) => catalog.studios(),
            Browse::Tags | Browse::Tag(_) => catalog.tags(),
            Browse::Anime => Rc::default(),
        }
    }

    /// The studio or the tag the page shows the anime of, unless none has it any more.
    fn group(&self, cx: &App) -> Option<Group> {
        let (Browse::Studio(key) | Browse::Tag(key)) = &self.browse else {
            return None;
        };
        let groups = self.groups(cx);
        groups.iter().find(|group| *group.key == **key).cloned()
    }

    /// The places of what the page shows, in order: among the groups on a page that lists them,
    /// and among the anime watched on the others.
    fn order(&mut self, cx: &App) -> Rc<Vec<usize>> {
        if let Some(order) = &self.order {
            return order.clone();
        }
        let (axis, direction) = self.sort;
        let turned = |order: Ordering| match direction {
            Sort::Ascending => order,
            Sort::Descending => order.reverse(),
        };
        let mut order: Vec<usize> = match self.browse.lists_groups() {
            true => {
                let groups = self.groups(cx);
                let mut order: Vec<usize> = (0..groups.len())
                    .filter(|place| holds(&groups[*place].name, &self.query))
                    .collect();
                if axis == Axis::Count {
                    let count = |place: &usize| groups[*place].members.len();
                    order.sort_by(|a, b| turned(count(a).cmp(&count(b))));
                } else if direction == Sort::Descending {
                    order.reverse();
                }
                order
            }
            false => {
                let animes = self.catalog.read(cx).watched();
                let mut order: Vec<usize> = match self.browse {
                    Browse::Anime => (0..animes.len()).collect(),
                    _ => self
                        .group(cx)
                        .map(|group| group.members)
                        .unwrap_or_default(),
                };
                order.retain(|place| {
                    let anime = animes.get(*place);
                    anime.is_some_and(|anime| holds(&anime.entry.title, &self.query))
                });
                order.sort_by(|a, b| turned(compare(axis, &animes[*a], &animes[*b])));
                order
            }
        };
        order.shrink_to_fit();
        let order = Rc::new(order);
        self.order = Some(order.clone());
        order
    }

    fn header(&self, shown: usize, cx: &App) -> PageHero {
        let group = self.group(cx);
        let (title, eyebrow) = match &self.browse {
            Browse::Anime => (t!("nav-anime"), None),
            Browse::Studios => (t!("nav-studios"), None),
            Browse::Tags => (t!("nav-tags"), None),
            Browse::Studio(_) => (named(group), Some(t!("anime-studio"))),
            Browse::Tag(_) => (named(group), Some(t!("anime-tag"))),
        };
        let count = match self.browse {
            Browse::Studios => t!("count-studios", count = shown),
            Browse::Tags => t!("count-tags", count = shown),
            _ => t!("count-anime", count = shown),
        };
        PageHero::new("anime-hero", title)
            .fallback(self.browse.icon())
            .accent()
            .when_some(eyebrow, PageHero::eyebrow)
            .when(Stage::shown(cx), PageHero::shadowed)
            .meta(HeroMetaStrip::new().text(count))
    }

    /// What stands in for the grid when it has nothing to show.
    fn note(&self, cx: &App) -> SharedString {
        let list = Hub::global(cx).watchlist.read(cx);
        let catalog = self.catalog.read(cx);
        match list.state() {
            WatchlistState::Loading => t!("anime-reading"),
            WatchlistState::Failed(_) => t!("watchlist-not-loaded"),
            WatchlistState::Ready if catalog.watched().is_empty() => t!("anime-none-watched"),
            WatchlistState::Ready if !self.query.is_empty() => t!("library-no-matches"),
            WatchlistState::Ready if catalog.is_reading() => t!("anime-reading"),
            WatchlistState::Ready => t!("anime-no-details"),
        }
    }

    /// The posters of the anime at the places `order` gives.
    fn posters(&self, order: Rc<Vec<usize>>, window: &Window, cx: &App) -> AnyElement {
        let animes = self.catalog.read(cx).watched();
        let me = self.me.clone();
        self.tiles("anime-posters", order.len(), window, cx, {
            move |seat, width, cx| {
                let anime = animes.get(order[seat])?;
                let (entry, me) = (anime.entry.clone(), me.clone());
                let menu = move |event: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                    let opened = Some((entry.clone(), event.position));
                    let _ = me.update(cx, |this, cx| {
                        this.menu = opened;
                        cx.notify();
                    });
                };
                let id = SharedString::from(format!("anime-{}", anime.entry.id));
                Some(anime_tile(id, anime, width, menu, cx))
            }
        })
    }

    /// The studios at the places `order` gives, each under a poster of its anime watched last.
    fn studios(&self, order: Rc<Vec<usize>>, window: &Window, cx: &App) -> AnyElement {
        let groups = self.groups(cx);
        let catalog = self.catalog.clone();
        self.tiles("anime-studios", order.len(), window, cx, {
            move |seat, width, cx| {
                let group = groups.get(order[seat])?;
                let catalog = catalog.read(cx);
                let animes = catalog.watched();
                let mut members = group.members.iter().filter_map(|place| animes.get(*place));
                let poster = members.find_map(|anime| catalog.poster(&anime.entry));
                let count = t!("count-anime", count = group.members.len());
                let to = Destination::Studio(group.key.clone().into());
                let id = SharedString::from(format!("studio-{}", group.key));
                Some(
                    Card::new(id, SharedString::from(group.name.clone()))
                        .aria_description(count.clone())
                        .cover(poster.map(str::to_owned))
                        .fallback(POSTER_ICON)
                        .portrait(POSTER_RATIO)
                        .weight(FontWeight::SEMIBOLD)
                        .meta(ui::ClippedText::new("meta", count))
                        .press(move |_, _, cx| navigate(to.clone(), cx))
                        .tile(width)
                        .flat(),
                )
            }
        })
    }

    /// `count` posters in rows that fill the page, of which only the ones in view are built.
    fn tiles(
        &self,
        id: &'static str,
        count: usize,
        window: &Window,
        cx: &App,
        tile: impl Fn(usize, Pixels, &App) -> Option<Card> + 'static,
    ) -> AnyElement {
        let grid = CardGrid::layout(self.width.get(), window, cx);
        let columns = grid.columns.max(1);
        let rows = count.div_ceil(columns);
        Deck::new(id)
            .hold_items((0..rows).map(|row| row * columns))
            .rows(std::iter::repeat_n(
                tile_height(grid.card, window, cx),
                rows,
            ))
            .gap(snapped(window.rem_size() * ROW_GAP, window))
            .draw(move |row, _, cx| {
                let first = row * columns;
                let tiles = (first..(first + columns).min(count)).filter_map(|seat| {
                    Some(
                        tile(seat, grid.card, cx)?
                            .aria_position_in_set(seat + 1)
                            .aria_size_of_set(count)
                            .into_any_element(),
                    )
                });
                CardGrid::new(grid)
                    .children(tiles.collect::<Vec<_>>())
                    .into_any_element()
            })
            .into_any_element()
    }

    /// The tags at the places `order` gives, as plates led by how many anime have each.
    fn tags(&self, order: Rc<Vec<usize>>, window: &Window, cx: &App) -> AnyElement {
        let groups = self.groups(cx);
        let lanes = lanes(self.width.get());
        let count = order.len();
        let rows = count.div_ceil(lanes);
        let height = snapped(cx.theme().metrics.list_row, window);
        Deck::new("anime-tags")
            .hold_items((0..rows).map(|row| row * lanes))
            .rows(std::iter::repeat_n(height, rows))
            .gap(LANE_GAP)
            .draw(move |row, _, cx| {
                let first = row * lanes;
                let plates = (first..first + lanes).map(|seat| {
                    // A short last row keeps the width of the others.
                    let cell = div().flex().flex_col().flex_1().min_w_0();
                    let Some(group) = order.get(seat).and_then(|place| groups.get(*place)) else {
                        return cell;
                    };
                    let animes = t!("count-anime", count = group.members.len());
                    let to = Destination::Tag(group.key.clone().into());
                    let id = SharedString::from(format!("tag-{}", group.key));
                    let plate = Card::new(id, SharedString::from(group.name.clone()))
                        .aria_description(animes)
                        .number(group.members.len().to_string())
                        .weight(FontWeight::SEMIBOLD)
                        .press(move |_, _, cx| navigate(to.clone(), cx))
                        .aria_position_in_set(seat + 1)
                        .aria_size_of_set(count);
                    cell.child(dressed(plate, None, cx))
                });
                div()
                    .flex()
                    .w_full()
                    .gap(LANE_GAP)
                    .children(plates)
                    .into_any_element()
            })
            .into_any_element()
    }
}

impl Render for AnimeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let inset = cx.theme().metrics.inset;
        self.width
            .follow(Page::content_width(window, inset * 2., cx));
        let order = self.order(cx);
        let header = Stage::new(self.header(order.len(), cx), &self.scrollbar).pb(inset);
        let content = match (order.is_empty(), &self.browse) {
            (true, _) => Label::new(self.note(cx))
                .vacant()
                .status("anime-note")
                .into_any_element(),
            (false, Browse::Studios) => self.studios(order, window, cx),
            (false, Browse::Tags) => self.tags(order, window, cx),
            (false, _) => self.posters(order, window, cx),
        };
        let list = Hub::global(cx).watchlist.clone();
        let me = self.me.clone();
        let close = move |_: &mut Window, cx: &mut App| {
            let _ = me.update(cx, |this, cx| {
                this.menu = None;
                cx.notify();
            });
        };
        let menu = opened_menu(&self.menu, &list, close);
        div()
            .size_full()
            .child(
                Page::new("anime-page", &self.scrollbar)
                    .hold()
                    .py(inset)
                    .child(header)
                    .child(div().px(inset).child(content)),
            )
            .children(menu)
    }
}

impl Searchable for AnimeView {
    fn search(&mut self, query: &str, cx: &mut Context<Self>) {
        self.query = query.to_owned();
        self.rearrange(cx);
    }

    fn hint() -> SharedString {
        "filter-anime".into()
    }
}

impl Tooled for AnimeView {
    fn toolbar(&self) -> Entity<Toolbar> {
        self.toolbar.clone()
    }

    fn tools(&self, cx: &App) -> Vec<Tool> {
        let axes = match self.browse.lists_groups() {
            true => Axis::GROUPS,
            false => Axis::ANIME,
        };
        let (sorted, direction) = self.sort;
        let axes = axes
            .iter()
            .map(|axis| SortAxis {
                key: axis.key(),
                label: i18n::lookup(axis.key(), None),
                order: (*axis == sorted).then_some(direction),
                directed: true,
            })
            .collect();
        let me = self.me.clone();
        let rank = move |key: &'static str, cx: &mut App| {
            let _ = me.update(cx, |this, cx| this.rank(key, cx));
        };
        vec![tools::sorts(&self.popovers, axes, rank, cx)]
    }
}

/// How a page is sorted until the user picks.
fn start(browse: &Browse) -> (Axis, Sort) {
    let axis = match browse.lists_groups() {
        true => Axis::Count,
        false => Axis::Viewed,
    };
    (axis, axis.first())
}

/// The name of a studio or a tag, which is gone once nothing of the list has it.
fn named(group: Option<Group>) -> SharedString {
    group.map_or_else(SharedString::default, |group| group.name.into())
}

fn compare(axis: Axis, a: &Anime, b: &Anime) -> Ordering {
    match axis {
        Axis::Viewed => a.viewed.cmp(&b.viewed),
        Axis::Title => folded(&a.entry.title, &b.entry.title),
        Axis::Score => a.entry.score.cmp(&b.entry.score),
        // An anime with no known end is before any other, since nothing says how far it is.
        Axis::Progress => share(&a.entry)
            .partial_cmp(&share(&b.entry))
            .unwrap_or(Ordering::Equal),
        Axis::Count => Ordering::Equal,
    }
}
