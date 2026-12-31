use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{App, Context, Entity, Global, Render, SharedString, Window, div};
use i18n::t;
use state::ImportFormat;
use state::examples::{FORMATS, example};
use ui::{ActiveTheme as _, Button, Label, Modal, ModalFocus, TabBar, Text};

use crate::shared::copy_text;
use crate::shared::overlay::Overlay;
use crate::shared::watchlist_import::format_name;

/// The key of the dialog, which also names its scroll position.
const DIALOG: &str = "watchlist-formats";
/// How wide the dialog is, in covers.
const WIDTH: f32 = 4.4;
/// The font of an example, whose lines stand under one another.
const FONT: &str = match cfg!(target_os = "macos") {
    true => "Menlo",
    false => match cfg!(windows) {
        true => "Consolas",
        false => "monospace",
    },
};

/// The dialog that shows an example of each file a list is imported from or exported to, one at
/// a time, with what it must hold. It is one window-wide entity, drawn by the root.
pub(crate) struct WatchlistFormats {
    open: bool,
    format: ImportFormat,
    focus: ModalFocus,
}

struct Installed(Entity<WatchlistFormats>);

impl Global for Installed {}

impl WatchlistFormats {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let formats = cx.new(|cx| Self {
                open: false,
                format: FORMATS[0],
                focus: ModalFocus::new(cx),
            });
            cx.set_global(Installed(formats));
        }
        cx.global::<Installed>().0.clone()
    }

    pub fn open(cx: &mut App) {
        Self::entity(cx).update(cx, |this, cx| {
            this.open = true;
            Modal::rewind(DIALOG, cx);
            cx.notify();
        });
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        self.focus.release(window, cx);
        cx.notify();
    }

    fn show(&mut self, format: ImportFormat, cx: &mut Context<Self>) {
        self.format = format;
        Modal::rewind(DIALOG, cx);
        cx.notify();
    }
}

impl Overlay for WatchlistFormats {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.open
    }
}

impl Render for WatchlistFormats {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            self.focus.leave(window, cx);
            return div().into_any_element();
        }
        self.focus.enter(window, cx);
        let theme = *cx.theme();
        let format = self.format;
        let options = FORMATS.map(|format| (format, format_name(format)));
        let pick = cx.listener(|this, format: &ImportFormat, _, cx| this.show(*format, cx));
        let text = SharedString::new_static(example(format).trim_end());

        Modal::new(DIALOG, t!("watchlist-formats-title"))
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .detail(t!("watchlist-formats-detail"))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    // a column would stretch the bar to its full width
                    .child(
                        div().flex().child(
                            TabBar::segmented("watchlist-format", options, format, pick)
                                .name(t!("watchlist-formats-title"))
                                .max_w_full(),
                        ),
                    )
                    .child(Label::new(i18n::lookup(note_key(format), None)).status("format-note"))
                    .child(
                        div()
                            .id("format-example")
                            .role(Role::Paragraph)
                            .aria_label(text.clone())
                            .p_3()
                            .rounded(theme.radius)
                            .bg(theme.secondary)
                            .font_family(FONT)
                            .text_size(theme.text(Text::Small))
                            .child(text),
                    ),
            )
            .action(
                Button::new("close-watchlist-formats")
                    .ghost()
                    .label(t!("common-dismiss"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .action(
                Button::new("copy-watchlist-format")
                    .primary()
                    .icon("icons/copy.svg")
                    .label(t!("watchlist-formats-copy"))
                    .on_click(move |_, _, cx| {
                        copy_text(example(format), "toast-example-copied", cx)
                    }),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element()
    }
}

/// The Fluent key of what a file of `format` must hold.
fn note_key(format: ImportFormat) -> &'static str {
    match format {
        ImportFormat::Csv => "watchlist-formats-csv",
        ImportFormat::Json => "watchlist-formats-json",
        ImportFormat::MyAnimeList => "watchlist-formats-mal",
        ImportFormat::AniList | ImportFormat::Nautiljon | ImportFormat::Account(_) => {
            "watchlist-formats-anilist"
        }
        ImportFormat::Sqlite => "watchlist-formats-sqlite",
    }
}
