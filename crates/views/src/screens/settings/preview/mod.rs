//! The previews of the pages where seeing a setting beats reading it. Each page with one has a
//! file here holding the preview's own state and what draws it, framed by `framed`.
//! The tab lays it across its column, under the page's title and above its first group.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, EdgesRefinement, Pixels, Task, Window, div};
use state::Hub;
use ui::ActiveTheme as _;

use super::SettingsView;

pub(super) mod discord;

/// How far past a frame its corner ring reaches, as a share of the radius. It has to pass
/// the square root of two less one for the ring to cover the corners.
const CORNER_REACH: f32 = 0.5;
/// How much of a preview shows while the feature it pictures is turned off.
const DIMMED: f32 = 0.4;

/// The state every preview keeps between frames, one field per preview, each owned by its file.
pub(super) struct Previews {
    pub(super) discord: discord::DiscordPreview,
}

/// A redraw asked for after a wait, at most one at a time, for a preview that moves slower than
/// the display refreshes.
#[derive(Default)]
pub(super) struct Tick {
    pending: Rc<Cell<bool>>,
    task: RefCell<Option<Task<()>>>,
}

impl Previews {
    pub(super) fn new() -> Self {
        Self {
            discord: discord::DiscordPreview::new(),
        }
    }

    /// Settings opened, so the Discord card counts from a new start.
    pub(super) fn opened(&self) {
        self.discord.opened();
    }
}

impl Tick {
    /// Redraws the settings view `wait` from now, or later while the window is in the
    /// background and battery saving caps its frames. A redraw already on its way stands.
    pub(super) fn after(&self, wait: Duration, window: &Window, cx: &mut Context<SettingsView>) {
        if self.pending.get() {
            return;
        }
        let saved = match window.is_window_active() {
            true => None,
            false => Hub::global(cx).settings.read(cx).battery_saver(),
        };
        let wait = wait.max(saved.unwrap_or_default());
        self.pending.set(true);
        let pending = self.pending.clone();
        self.task.replace(Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            pending.set(false);
            this.update(cx, |_, cx| cx.notify()).ok();
        })));
    }
}

/// Frames a preview in the theme's radius with the border around it. GPUI clips only to a
/// rectangle, so a ring in the page colour, reaching a little past the frame, hides whatever
/// `content` paints into the corners outside the rounding. The ring paints over the frame's
/// neighbours by `CORNER_REACH` of the radius, which only ever lands on empty page.
#[derive(IntoElement)]
pub(super) struct PreviewFrame {
    content: AnyElement,
}

impl PreviewFrame {
    pub(super) fn new(content: impl IntoElement) -> Self {
        Self {
            content: content.into_any_element(),
        }
    }
}

impl RenderOnce for PreviewFrame {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let content = self.content;
        let theme = cx.theme();
        // a ring whose inner edge is the frame's rounded outline covers each corner once its outer
        // corner, rounded by the radius plus the reach, starts past the frame's own corner
        let reach = theme.radius * CORNER_REACH;
        let mut ring = div()
            .absolute()
            .top(-reach)
            .left(-reach)
            .right(-reach)
            .bottom(-reach)
            .rounded(theme.radius + reach)
            .border_color(theme.background);
        ring.style().border_widths = EdgesRefinement {
            top: Some(reach.into()),
            right: Some(reach.into()),
            bottom: Some(reach.into()),
            left: Some(reach.into()),
        };

        div()
            .relative()
            .w_full()
            .child(
                div()
                    .w_full()
                    .overflow_hidden()
                    .rounded(theme.radius)
                    .child(content),
            )
            .when(reach > Pixels::ZERO, |this| this.child(ring))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .rounded(theme.radius)
                    .border_1()
                    .border_color(theme.border),
            )
    }
}
