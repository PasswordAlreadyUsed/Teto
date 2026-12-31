use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

use gpui::prelude::*;
use gpui::{AnyElement, Context, div};
use i18n::t;
use ui::{ActiveTheme as _, Button, Label, Text};

use super::rows::Row;
use super::{Group, SettingsView, Slot};
use crate::shared::row_button::RowButton as _;

const LICENSE_URL: &str = "https://www.gnu.org/licenses/gpl-3.0.html";

impl SettingsView {
    pub(super) fn about_groups(&self) -> Vec<Group> {
        vec![Group::new("settings-group-project").rows([
            Slot::Version,
            Slot::Source,
            Slot::Report,
            Slot::Log,
            Slot::License,
        ])]
    }

    /// The version row: the build running. It never looks for another one.
    pub(super) fn version_row(&self, cx: &Context<Self>) -> AnyElement {
        let version = Label::new(state::version())
            .spoken("settings-version-value")
            .text_color(cx.theme().muted_foreground);
        Row::new(t!("settings-version"), version).into_any_element()
    }

    /// The row that opens a copy of the current log file in whatever the system reads text
    /// with. It is disabled when the platform names no state or cache folder to log into.
    pub(super) fn log_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let path = state::log_file();

        Button::new("open-log")
            .label(t!("settings-log-open"))
            .outward(cx)
            .disabled(path.is_none())
            .on_click(move |_, _, _| {
                let Some(path) = &path else { return };
                if let Err(error) = snapshot(path).and_then(open::that_detached) {
                    log::warn!(
                        "settings: cannot open a copy of {}: {error}",
                        path.display()
                    );
                }
            })
            .into_any_element()
    }

    /// The row that opens Teto's page, where its source is.
    pub(super) fn source_row(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("source")
            .label(t!("settings-source"))
            .detail("GitHub")
            .outward(cx)
            .on_click(|_, _, cx| cx.open_url(state::REPOSITORY))
            .into_any_element()
    }

    /// The row that opens the page where problems are told. Nothing is sent from here.
    pub(super) fn report_row(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("report")
            .label(t!("settings-report"))
            .detail("GitHub")
            .outward(cx)
            .on_click(|_, _, cx| cx.open_url(&format!("{}/issues", state::REPOSITORY)))
            .into_any_element()
    }

    pub(super) fn license_row(&self, cx: &mut Context<Self>) -> AnyElement {
        Button::new("license")
            .label(t!("settings-license"))
            .detail(t!("settings-license-short"))
            .outward(cx)
            .on_click(|_, _, cx| cx.open_url(LICENSE_URL))
            .into_any_element()
    }

    /// Opens About with the app name alone, without icon or team.
    pub(super) fn mark(&self, _cx: &Context<Self>) -> impl IntoElement {
        div().flex().items_center().child(
            Label::new(t!("common-teto"))
                .title()
                .heading("settings-about-name", 2),
        )
    }

    pub(super) fn notice(&self, cx: &Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();

        div()
            .id("settings-notice")
            .role(gpui::accesskit::Role::Paragraph)
            .aria_label(t!("settings-notice"))
            .text_color(theme.muted_foreground)
            .text_size(theme.text(Text::Small))
            .child(t!("settings-notice"))
    }
}

/// Notepad on Windows refuses a file that Teto still writes to, so the button opens a copy.
/// `File::open` shares write access, and `fs::copy` documents no share mode.
fn snapshot(log: &Path) -> io::Result<PathBuf> {
    let copy = log.with_file_name("teto.copy.log");
    io::copy(&mut File::open(log)?, &mut File::create(&copy)?)?;
    Ok(copy)
}
