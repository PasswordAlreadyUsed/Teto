//! Rows that stand for one person in a list, as voice actors are.

use gpui::prelude::*;
use gpui::{App, Div, ElementId, Stateful, div};
use ui::ActiveTheme as _;

/// An empty row for one person, keyed `id`, laid out as one line and padded for the light it
/// takes under the pointer. The caller adds the face, the name and anything else in order, and
/// steps the list out by the theme's pad so the row's text lines up with what stands above it.
pub(crate) fn person_row(id: impl Into<ElementId>, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    div()
        .id(id)
        .flex()
        .items_center()
        .min_w_0()
        .gap_3()
        .px(theme.metrics.pad)
        .py(theme.metrics.pad / 2.)
        .rounded(theme.radius)
}
