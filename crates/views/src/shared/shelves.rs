use gpui::prelude::*;
use gpui::{
    App, Axis, ClickEvent, Div, ElementId, Pixels, SharedString, StyleRefinement, Window, div, px,
    svg,
};
use std::hash::{DefaultHasher, Hash, Hasher as _};

use i18n::t;
use router::{Destination, Link as _};
use ui::{ActiveTheme as _, Button, Card, Deck, Hold, Label, RailScroll, Text, snapped, tabular};

use crate::shared::anime::tile_height;
use crate::shared::card_grid::CardGrid;

const PLATE: Pixels = px(260.);
const LANES: usize = 5;
const STEADY: Pixels = px(0.5);
const RAIL_GAP: Pixels = px(16.);
pub(crate) const LANE_GAP: Pixels = px(8.);
const LEADING: f32 = 1.4;
const RAIL_STATE: SharedString = SharedString::new_static("rail-state");
/// The hover group of a shelf heading that opens a page, which lights its chevron.
const MORE: &str = "shelf-more";

/// How many columns a grid of plates `width` wide lays out.
pub(crate) fn lanes(width: Pixels) -> usize {
    ((width / PLATE).floor().max(1.) as usize).min(LANES)
}

/// How tall the line of a shelf or panel heading stands, measured the way gpui lays out the
/// heading's text, so paging arrows beside the heading can centre on it.
fn heading_line(window: &Window, cx: &App) -> Pixels {
    let size = cx.theme().text(Text::Title);
    window.pixel_snap(
        window
            .text_style()
            .line_height
            .to_pixels(size.into(), window.rem_size()),
    )
}

/// How far below the middle of a title's capitals the middle of its lowercase letters sits. A
/// glyph centred on the title's line moves down by this much to sit on the lowercase, which is
/// what the eye reads as the middle of a mostly lowercase title.
fn lowercase_drop(window: &Window, cx: &App) -> Pixels {
    let size = cx.theme().text(Text::Title);
    let text = window.text_system();
    let font = text.resolve_font(&window.text_style().font());
    window.pixel_snap((text.cap_height(font, size) - text.x_height(font, size)) / 2.)
}

/// How far a heading's count rises from the bottom of the title's line to stand on the title's
/// baseline. gpui lines text up by its line box and knows no baseline, and the baseline of the
/// count's smaller text lies nearer the bottom of its box than the title's does. Each line and
/// baseline is put on the pixel grid before the two are compared, as gpui draws them, so the
/// digits land on the very row the title's letters stand on.
fn count_lift(window: &Window, cx: &App) -> Pixels {
    let theme = cx.theme();
    let style = window.text_style();
    let text = window.text_system();
    let font = text.resolve_font(&style.font());
    let below = |size: Pixels| {
        let line = window.pixel_snap(style.line_height.to_pixels(size.into(), window.rem_size()));
        // a font's descent reads as a negative height, and a line stands its text in the middle
        // of what its ascent and descent leave of it
        let (ascent, descent) = (text.ascent(font, size), text.descent(font, size).abs());
        line - window.pixel_snap((line - ascent - descent) / 2. + ascent)
    };
    below(theme.text(Text::Title)) - below(theme.text(Text::Large))
}

fn head(window: &Window, cx: &App) -> Pixels {
    let theme = *cx.theme();

    snapped(theme.text(Text::Title) * LEADING, window).max(theme.metrics.control_small)
}

/// The gap between a rail's cards that makes `columns` of them, each `card` wide, span `width`
/// exactly. A rail of one column keeps the usual gap to the card after it.
fn row_gap(width: Pixels, card: Pixels, columns: usize) -> Pixels {
    match columns > 1 {
        true => (width - card * columns as f32) / (columns - 1) as f32,
        false => RAIL_GAP,
    }
}

/// How tall a tile `width` wide stands, with a poster or a square cover.
fn card_height(width: Pixels, posters: bool, window: &Window, cx: &App) -> Pixels {
    match posters {
        true => tile_height(width, window, cx),
        false => Card::tile_height(width, window, cx),
    }
}

/// Gives `card` the look of a plate in a grid, or of a flat tile `tile` wide.
pub(crate) fn dressed(card: Card, tile: Option<Pixels>, cx: &App) -> Card {
    match tile {
        Some(width) => card.tile(width).flat(),
        None => card.bg(cx.theme().secondary),
    }
}

/// Draws the card at a place in a rail once it scrolls into view, or nothing once what it
/// stood for is gone.
type DrawCard = Box<dyn Fn(usize, &mut Window, &mut App) -> Option<Card>>;
pub(crate) type PagingClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

/// One horizontal card rail: its title with paging arrows centred on it, over a sideways
/// scroller whose cards spread so a full row spans the content exactly and an arrow press moves
/// one row. The scroller reaches past the content by the page inset on either side and fades its
/// cards out across that inset, so at rest the fades lie over empty room. The rail sizes each card
/// as a flat tile and gives it its place in the set. A rail given no cards stands in for them
/// with skeleton tiles while they are on their way.
#[derive(IntoElement)]
pub(crate) struct CardRail {
    tag: &'static str,
    place: usize,
    title: SharedString,
    /// The width of the content the cards span, which decides how wide each stands and how many
    /// fit across.
    width: Pixels,
    cards: Option<(usize, DrawCard)>,
    /// A hash of what the rail recommends from, so it starts over at its first card for
    /// another one.
    subject: u64,
    /// Whether the rail holds featured picks, which stand larger and wear an eyebrow.
    featured: bool,
    /// Whether its cards stand their covers as posters, which makes them taller.
    posters: bool,
    /// The page the rail is the first row of, which its title opens.
    more: Option<Destination>,
}

/// A section title with optional previous and next paging arrows centred on its line.
#[derive(IntoElement)]
pub(crate) struct PagedHead {
    tag: &'static str,
    place: Option<usize>,
    title: SharedString,
    base: Div,
    action: Option<Button>,
    arrows: Option<[(bool, Option<PagingClick>); 2]>,
    /// The page the section is the first row of. With one, the title and a chevron after it
    /// are the link that opens it.
    more: Option<Destination>,
    /// How many things the section is about, set quietly after the title.
    count: Option<SharedString>,
}

impl CardRail {
    /// A rail under `title`, unique on its page by `tag` and `place`, laid out across content
    /// `width` wide. It fills its parent, which reaches past the content by the page inset on
    /// either side.
    pub(crate) fn new(tag: &'static str, place: usize, title: SharedString, width: Pixels) -> Self {
        Self {
            tag,
            place,
            title,
            width,
            cards: None,
            subject: 0,
            featured: false,
            posters: false,
            more: None,
        }
    }

    /// Keeps room for cards that stand their covers as posters.
    pub(crate) fn posters(mut self, posters: bool) -> Self {
        self.posters = posters;
        self
    }

    /// Fills the rail with `count` cards, each drawn by `draw` once it scrolls into view.
    pub(crate) fn cards(
        mut self,
        count: usize,
        draw: impl Fn(usize, &mut Window, &mut App) -> Option<Card> + 'static,
    ) -> Self {
        self.cards = Some((count, Box::new(draw)));
        self
    }
}

impl RenderOnce for CardRail {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            tag,
            place,
            title,
            width,
            cards,
            subject,
            featured,
            posters,
            more,
        } = self;
        let layout = CardGrid::layout(width, window, cx);
        let (card, columns) = match featured {
            true => {
                let columns = (layout.columns * 2 / 3).max(1);
                let card = (width - RAIL_GAP * (columns - 1) as f32) / columns as f32;
                (card, columns)
            }
            false => (layout.card, layout.columns),
        };
        let tall = card_height(card, posters, window, cx)
            + match featured {
                true => Card::eyebrow_height(window, cx),
                false => Pixels::ZERO,
            };
        let inset = cx.theme().metrics.inset;
        let rail = div().flex().flex_col().gap_3();
        let head = PagedHead::new(tag, title)
            .place(place)
            .more(more)
            .px(inset)
            .h(head(window, cx));
        let Some((count, draw)) = cards else {
            let pending = skeletons(width, card, columns, inset, |place| ("rail-pending", place));
            return rail
                .child(head)
                .child(pending.w_full().h(tall))
                .into_any_element();
        };

        let page = window.current_view();
        let key = ElementId::NamedInteger(RAIL_STATE, keyed(tag, place, subject));
        let scroll = RailScroll::open(key, window, cx);
        // The gap spreads the room the cards leave exactly, unlike the grid's whole-pixel gap,
        // so a full row ends on the content's right edge and an arrow press moves one row.
        let gap = row_gap(width, card, columns);
        let row = (card + gap) * columns as f32;
        let step = |forward: bool| -> PagingClick {
            let scroll = scroll.clone();
            Box::new(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                scroll.slide(forward, row, window);
                cx.notify(page);
            })
        };
        let head = head.when(count > columns, |head| {
            let at = scroll.goal();
            let reach = scroll.handle().max_offset().x;
            head.arrows(
                (at >= -STEADY, Some(step(false))),
                (
                    reach > Pixels::ZERO && at <= STEADY - reach,
                    Some(step(true)),
                ),
            )
        });

        rail.child(head)
            .child(Hold::new(
                (tag, place),
                Axis::Horizontal,
                scroll.handle(),
                scroll
                    .surface(div(), (tag, place), inset)
                    .w_full()
                    .px(inset)
                    .h(tall)
                    .child(
                        Deck::new(part(tag, "rail", Some(place)))
                            .across()
                            .hold()
                            .rows(std::iter::repeat_n(card, count))
                            .gap(gap)
                            .draw(move |index, window, cx| match draw(index, window, cx) {
                                Some(drawn) => drawn
                                    .tile(card)
                                    .flat()
                                    .aria_position_in_set(index + 1)
                                    .aria_size_of_set(count)
                                    .into_any_element(),
                                None => div().into_any_element(),
                            }),
                    ),
            ))
            .into_any_element()
    }
}

impl PagedHead {
    pub(crate) fn new(tag: &'static str, title: impl Into<SharedString>) -> Self {
        Self {
            tag,
            place: None,
            title: title.into(),
            base: div(),
            action: None,
            arrows: None,
            more: None,
            count: None,
        }
    }

    /// Suffixes the heading and arrow element ids with `place` so stacked shelves stay distinct.
    pub(crate) fn place(mut self, place: usize) -> Self {
        self.place = Some(place);
        self
    }

    /// Makes the title the link to `more`, the page the section is the first row of.
    pub(crate) fn more(mut self, more: Option<Destination>) -> Self {
        self.more = more;
        self
    }

    /// Shows the previous and next paging arrows, each with its disabled flag and click handler.
    pub(crate) fn arrows(
        mut self,
        previous: (bool, Option<PagingClick>),
        next: (bool, Option<PagingClick>),
    ) -> Self {
        self.arrows = Some([previous, next]);
        self
    }
}

impl Styled for PagedHead {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for PagedHead {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            tag,
            place,
            title,
            mut base,
            action,
            arrows,
            more,
            count,
        } = self;
        let overrides = std::mem::take(base.style());
        let theme = *cx.theme();
        let heading = Label::new(title.clone())
            .title()
            .heading(part(tag, "heading", place), 2);
        let heading = match count {
            None => heading.into_any_element(),
            Some(count) => div()
                .flex()
                .items_end()
                .gap_2()
                .min_w_0()
                .child(heading)
                .child(
                    div()
                        .flex_none()
                        .relative()
                        .bottom(count_lift(window, cx))
                        .text_size(theme.text(Text::Large))
                        .text_color(theme.muted_foreground)
                        .font_features(tabular())
                        .child(count),
                )
                .into_any_element(),
        };
        let heading = match more {
            None => heading,
            Some(more) => div()
                .id(part(tag, "more", place))
                .group(MORE)
                .flex()
                .items_center()
                .gap_1()
                .min_w_0()
                .link(more)
                .aria_label(t!("common-open-named", name = title.as_ref()))
                .child(heading)
                .child(
                    svg()
                        .path(icons::path("icons/chevron-right.svg"))
                        .size(theme.text(Text::Large))
                        .flex_none()
                        .relative()
                        .top(lowercase_drop(window, cx))
                        .text_color(theme.muted_foreground)
                        .group_hover(MORE, move |style| style.text_color(theme.foreground)),
                )
                .into_any_element(),
        };
        let mut head = base
            .flex()
            .items_end()
            .justify_between()
            .gap_4()
            .child(heading)
            .when_some(action, |head, action| {
                head.child(action.ml_auto().flex_shrink(1.).min_w_0().self_center())
            })
            .when_some(arrows, |head, [back, forward]| {
                head.child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_1()
                        .h(heading_line(window, cx))
                        .child(arrow(part(tag, "previous", place), false, back))
                        .child(arrow(part(tag, "next", place), true, forward)),
                )
            });
        head.style().refine(&overrides);
        head
    }
}

fn arrow(
    id: SharedString,
    forward: bool,
    (disabled, on_click): (bool, Option<PagingClick>),
) -> Button {
    Button::new(id)
        .small()
        .outline()
        .icon(match forward {
            true => "icons/chevron-right.svg",
            false => "icons/chevron-left.svg",
        })
        .tooltip(match forward {
            true => "common-next",
            false => "common-previous",
        })
        .disabled(disabled)
        .when_some(on_click, Button::on_click)
}

fn part(tag: &str, kind: &str, place: Option<usize>) -> SharedString {
    match place {
        Some(place) => SharedString::from(format!("{tag}-{kind}-{place}")),
        None => SharedString::from(format!("{tag}-{kind}")),
    }
}

/// A row of skeleton tiles standing in for a rail's cards, spaced the way the cards will be.
fn skeletons<I: Into<ElementId>>(
    width: Pixels,
    card: Pixels,
    columns: usize,
    inset: Pixels,
    id: impl Fn(usize) -> I,
) -> Div {
    div()
        .flex()
        .px(inset)
        .gap(row_gap(width, card, columns))
        .overflow_hidden()
        .children((0..=columns).map(|place| Card::skeleton(id(place)).tile(card)))
}

/// The key of a rail's scroll state, which changes with the rail's subject.
fn keyed(tag: &str, place: usize, subject: u64) -> u64 {
    let mut hasher = DefaultHasher::new();
    (tag, place, subject).hash(&mut hasher);
    hasher.finish()
}
