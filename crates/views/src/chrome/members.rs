//! The Members panel of the right sidebar: who is watching together. `state::Together` answers
//! everything, and this only draws it.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{App, Context, Div, Entity, Render, SharedString, Stateful, Window, div};
use i18n::t;
use state::{Hub, Together};
use ui::{ActiveTheme as _, Button, Label, Text, snapped};

use crate::chrome::{faces, together};

/// How many faces the summary shows before it counts the rest.
const FACES: usize = 6;

pub(crate) struct Members {
    together: Entity<Together>,
}

impl Members {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let together = Hub::global(cx).together.clone();
        cx.observe(&together, |_, _, cx| cx.notify()).detach();
        let chrome = super::Chrome::entity(cx);
        cx.observe(&chrome, |_, _, cx| cx.notify()).detach();
        Self { together }
    }
}

impl Render for Members {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let header = div()
            .flex()
            .flex_none()
            .items_center()
            .h(snapped(theme.metrics.header, window))
            .pl_4()
            .pr_2()
            .child(Label::new(t!("members-title")).eyebrow());
        let root = div()
            .id("members")
            .role(Role::Complementary)
            .aria_label(t!("members-title"))
            .flex()
            .flex_col()
            .size_full()
            .min_h_0()
            .min_w_0()
            .child(header);

        match together::panel(&self.together, window, cx) {
            Some(panel) => root.children(panel),
            None => root.child(
                Label::new(t!("together-empty"))
                    .vacant()
                    .spoken("together-empty")
                    .flex_1(),
            ),
        }
    }
}

/// The head of the panel: the first faces, what is going on, and what can be done about it.
pub(crate) fn summary(
    people: &[SharedString],
    status: SharedString,
    actions: Vec<Button>,
    window: &Window,
    cx: &App,
) -> impl IntoElement {
    let theme = *cx.theme();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .gap_2()
        .p_3()
        .border_b_1()
        .border_color(theme.border)
        .child(
            div()
                .id("members-faces")
                .role(Role::Label)
                .aria_value(status.clone())
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .max_w_full()
                .child(faces::faces(
                    people,
                    FACES,
                    theme.metrics.control,
                    window,
                    &theme,
                ))
                .child(
                    div()
                        .max_w_full()
                        .text_center()
                        .text_size(theme.text(Text::Small))
                        .text_color(theme.muted_foreground)
                        .child(status),
                ),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap_1()
                .children(actions),
        )
}

/// The list of the panel, which scrolls under its head and ends above the player bar.
pub(crate) fn roster(rows: Vec<impl IntoElement>, cx: &App) -> Stateful<Div> {
    div()
        .id("members-list")
        .role(Role::List)
        .aria_label(t!("members-title"))
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .p_2()
        .children(rows)
        .child(div().flex_none().h(super::Chrome::sidebar_bottom(cx)))
}
