//! The titled groups of rows a dialog about the list reports with, as the import and the sync do.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyElement, App, Div, ElementId, SharedString, Stateful, div};
use i18n::t;
use ui::{ActiveTheme as _, ClippedText, Label, Text};

/// How many rows of one group a dialog draws. The rest is counted under them.
pub(crate) const SHOWN: usize = 100;

/// A titled group of rows, which screen readers hear under its title.
pub(crate) fn section(id: impl Into<ElementId>, role: Role, title: SharedString) -> Stateful<Div> {
    div()
        .id(id)
        .role(role)
        .aria_label(title.clone())
        .flex()
        .flex_col()
        .gap_1()
        .child(Label::new(title).eyebrow())
}

/// One title with what goes with it under it, at `position` among the `count` of its group. An
/// empty `detail` takes no line.
pub(crate) fn line(
    id: impl Into<ElementId>,
    (position, count): (usize, usize),
    title: &str,
    detail: SharedString,
    cx: &App,
) -> AnyElement {
    let theme = *cx.theme();
    let title = SharedString::from(title.to_owned());
    div()
        .id(id)
        .role(Role::ListItem)
        .aria_label(title.clone())
        .aria_position_in_set(position + 1)
        .aria_size_of_set(count)
        .flex()
        .flex_col()
        .px_2()
        .child(div().truncate().child(ClippedText::new("title", title)))
        .when(!detail.is_empty(), |row| {
            row.aria_description(detail.clone()).child(
                div()
                    .text_size(theme.text(Text::Small))
                    .text_color(theme.muted_foreground)
                    .child(detail),
            )
        })
        .into_any_element()
}

/// How many rows are left out of a group of `count`, when there are any.
pub(crate) fn more(id: impl Into<ElementId>, count: usize, cx: &App) -> Option<AnyElement> {
    let left = count.checked_sub(SHOWN).filter(|left| *left > 0)?;
    let theme = *cx.theme();
    Some(
        Label::new(t!("report-more", count = left))
            .spoken(id)
            .px_2()
            .text_color(theme.muted_foreground)
            .into_any_element(),
    )
}
