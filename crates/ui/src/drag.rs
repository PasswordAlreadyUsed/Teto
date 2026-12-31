use gpui::prelude::*;
use gpui::{App, Svg, svg};

use crate::metrics::Text;
use crate::theme::ActiveTheme as _;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Above,
    Below,
}

/// The dotted handle at the start of a row that can be dragged to a new place. It only marks the
/// row, so the caller wires the drag itself.
pub fn grip(cx: &App) -> Svg {
    let theme = cx.theme();

    svg()
        .path(icons::path("icons/grip-vertical.svg"))
        .flex_none()
        .size(theme.text(Text::Body))
        .text_color(theme.muted_foreground)
}
