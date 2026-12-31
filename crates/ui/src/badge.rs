use crate::theme::ActiveTheme as _;
use gpui::prelude::*;
use gpui::{
    App, Div, IntoElement, RenderOnce, SharedString, StyleRefinement, Window, div, rems, svg,
};

/// The badge's side, in rems.
const SIDE: f32 = 1.;
/// How much of the side its glyph takes, which leaves it a margin.
const GLYPH: f32 = 0.75;

/// A small filled square beside a title that marks what the item is with a glyph from the active
/// icon pack. It carries no name of its own, so the caller wraps it in a node that announces it.
#[derive(IntoElement)]
pub struct Badge {
    base: Div,
    icon: SharedString,
}

impl Badge {
    /// A badge showing `icon`, spelled `"icons/<name>.svg"`.
    pub fn icon(icon: impl Into<SharedString>) -> Self {
        Self {
            base: div(),
            icon: icon.into(),
        }
    }
}

impl Styled for Badge {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for Badge {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { mut base, icon } = self;
        let theme = *cx.theme();
        let overrides = std::mem::take(base.style());

        let mut badge = base
            .size(rems(SIDE))
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .bg(theme.muted)
            .rounded_xs()
            .child(
                svg()
                    .path(icons::path(&icon))
                    .size(rems(GLYPH))
                    .text_color(theme.muted_foreground),
            );
        badge.style().refine(&overrides);
        badge
    }
}
