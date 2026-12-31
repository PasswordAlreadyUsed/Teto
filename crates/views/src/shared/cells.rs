use std::panic::Location;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Div, ElementId, Pixels, SharedString, StyleRefinement, Window, div, px,
};
use ui::{ActiveTheme as _, Artwork, Cell, ClippedText};

use crate::shared::anime::POSTER_RATIO;

pub(crate) const NUMBER: Pixels = px(44.);
pub(crate) const TRAILING: Pixels = px(72.);
pub(crate) const DATE: Pixels = px(120.);

/// The number at the head of a row, which counts the rows.
#[derive(IntoElement)]
pub(crate) struct IndexCell {
    base: Div,
    place: usize,
}

impl IndexCell {
    pub(crate) fn new<F>(cell: &Cell<F>) -> Self {
        Self {
            base: cell.frame(),
            place: cell.place,
        }
    }
}

impl RenderOnce for IndexCell {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let number = SharedString::from((self.place + 1).to_string());
        self.base
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(cx.theme().muted_foreground)
            .child(number)
    }
}

/// A line of plain text, which screen readers reach by its value. Empty text stays out of the
/// tree. The node is keyed to the call site, so each column that makes one from a line of its
/// own gets its own node.
#[derive(IntoElement)]
pub(crate) struct TextCell {
    base: Div,
    row: usize,
    tipped: bool,
    id: ElementId,
    value: SharedString,
    poster: Option<String>,
}

impl TextCell {
    #[track_caller]
    pub(crate) fn new<F>(cell: &Cell<F>, value: impl Into<SharedString>) -> Self {
        Self {
            base: cell.frame(),
            row: cell.row,
            tipped: cell.tipped,
            id: Location::caller().into(),
            value: value.into(),
            poster: None,
        }
    }

    /// Puts the poster at `url` before the text, as tall as the picture of a row. A poster that
    /// is not known, still loads or cannot be loaded takes no room.
    pub(crate) fn poster(mut self, url: Option<String>) -> Self {
        self.poster = url;
        self
    }
}

impl Styled for TextCell {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for TextCell {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            base,
            row,
            tipped,
            id,
            value,
            poster,
        } = self;
        let tall = cx.theme().metrics.table_thumb;
        let wide = tall / POSTER_RATIO;
        let ready = |url: &String| Artwork::ready(url, wide, tall, window, cx);
        if let Some(url) = poster.filter(ready) {
            return base
                .flex()
                .items_center()
                .gap_2()
                .child(
                    Artwork::new(Some(url))
                        .id(("poster", row))
                        .size(wide)
                        .wide(tall)
                        .flex_none(),
                )
                .child(said(div().min_w_0().truncate(), id, value, tipped))
                .into_any_element();
        }
        said(base, id, value, tipped)
    }
}

/// Puts `value` in `frame` and exposes it to screen readers as a label. Empty text stays out of
/// the tree.
fn said(frame: Div, id: impl Into<ElementId>, value: SharedString, tipped: bool) -> AnyElement {
    let frame = frame.child(ClippedText::new("text", value.clone()).quiet(tipped));
    match value.is_empty() {
        true => frame.into_any_element(),
        false => frame
            .id(id)
            .role(Role::Label)
            .aria_value(value)
            .into_any_element(),
    }
}
