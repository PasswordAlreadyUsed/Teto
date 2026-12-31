use std::collections::HashSet;

use gpui::accesskit::{Role, Toggled};
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, Global, Render, SharedString, Window, div};
use i18n::t;
use state::{
    Entry, EntryError, Fate, Hub, ImportError, ImportFormat, ImportPreview, ImportReport,
    LineError, Planned,
};
use ui::{ActiveTheme as _, Button, Checkbox, ClippedText, Label, Modal, ModalFocus, Text};

use crate::shared::local::pick_path;
use crate::shared::overlay::Overlay;
use crate::shared::report_rows::{SHOWN, line, more, section};
use crate::shared::watchlist_editor::{progress_label, score_label, status_key};

/// The key of the dialog, which also names its scroll position.
const DIALOG: &str = "watchlist-import";
/// How wide the dialog is, in covers.
const WIDTH: f32 = 3.6;

/// Where an import stands.
enum Step {
    Reading,
    Refused(ImportError),
    Preview(ImportPreview),
    Writing,
    Done {
        report: ImportReport,
        /// The lines of the file that could not be read, counted with what failed.
        unread: usize,
    },
    Failed(String),
}

/// The dialog that imports a list from a file: it shows what the file would change, lets the
/// user choose which of their entries it may replace, and reports what was done. It is one
/// window-wide entity, drawn by the root over whichever shell is up.
pub(crate) struct WatchlistImport {
    step: Option<Step>,
    /// The rows of the preview whose entry in the list the file may replace, none at first.
    replace: HashSet<usize>,
    focus: ModalFocus,
}

struct Installed(Entity<WatchlistImport>);

impl Global for Installed {}

impl WatchlistImport {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let import = cx.new(|cx| Self {
                step: None,
                replace: HashSet::new(),
                focus: ModalFocus::new(cx),
            });
            cx.set_global(Installed(import));
        }
        cx.global::<Installed>().0.clone()
    }

    /// Asks for a file, then opens the dialog on what it holds.
    pub fn open(cx: &mut App) {
        let import = Self::entity(cx);
        pick_path(
            false,
            "watchlist",
            move |path, cx| {
                import.update(cx, |this, cx| {
                    this.step = Some(Step::Reading);
                    this.replace.clear();
                    Modal::rewind(DIALOG, cx);
                    cx.notify();
                });
                let list = Hub::global(cx).watchlist.clone();
                list.update(cx, |list, cx| {
                    let done = move |result, cx: &mut App| {
                        import.update(cx, |this, cx| this.read(result, cx));
                    };
                    list.preview_import(path, done, cx);
                });
            },
            cx,
        );
    }

    /// Shows what reading the file gave.
    fn read(&mut self, result: Result<ImportPreview, ImportError>, cx: &mut Context<Self>) {
        // the dialog may have been closed while the file was read
        if !matches!(self.step, Some(Step::Reading)) {
            return;
        }
        self.step = Some(match result {
            Ok(preview) => Step::Preview(preview),
            Err(error) => Step::Refused(error),
        });
        Modal::rewind(DIALOG, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.step = None;
        self.replace.clear();
        self.focus.release(window, cx);
        cx.notify();
    }

    fn toggle(&mut self, place: usize, cx: &mut Context<Self>) {
        if !self.replace.remove(&place) {
            self.replace.insert(place);
        }
        cx.notify();
    }

    /// Marks every entry that differs to be replaced, or none.
    fn mark_all(&mut self, marked: bool, cx: &mut Context<Self>) {
        self.replace.clear();
        if let Some(Step::Preview(preview)) = &self.step
            && marked
        {
            self.replace.extend(conflicts(preview).map(|(at, ..)| at));
        }
        cx.notify();
    }

    /// How many anime the preview would write, or `None` when no preview is shown.
    fn ready(&self) -> Option<usize> {
        let Some(Step::Preview(preview)) = &self.step else {
            return None;
        };
        let new = preview.rows.iter().filter(|row| row.fate == Fate::New);
        Some(new.count() + self.replace.len())
    }

    /// Writes what the preview shows, with the replacements the user marked.
    fn apply(&mut self, cx: &mut Context<Self>) {
        // Enter reaches this in every step, and outside a preview the step must stay
        if self.ready().is_none_or(|ready| ready == 0) {
            return;
        }
        let Some(Step::Preview(preview)) = self.step.take() else {
            return;
        };
        self.step = Some(Step::Writing);
        let unread = preview.refused.len();
        let import = cx.entity();
        let done = move |result: Result<ImportReport, String>, cx: &mut App| {
            import.update(cx, |this, cx| {
                this.step = Some(match result {
                    Ok(report) => Step::Done { report, unread },
                    Err(error) => Step::Failed(error),
                });
                Modal::rewind(DIALOG, cx);
                cx.notify();
            });
        };
        let replace = std::mem::take(&mut self.replace);
        let list = Hub::global(cx).watchlist.clone();
        list.update(cx, |list, cx| list.import(preview.rows, replace, done, cx));
        cx.notify();
    }

    /// The body of the preview: the counts, the entries that differ with their marks, the new
    /// ones, and the lines that could not be read.
    fn preview(&self, preview: &ImportPreview, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let count =
            |wanted: fn(&Fate) -> bool| preview.rows.iter().filter(|row| wanted(&row.fate)).count();
        let new = count(|fate| *fate == Fate::New);
        let same = count(|fate| matches!(fate, Fate::Same | Fate::Repeated));
        let differ = count(|fate| matches!(fate, Fate::Conflict(_)));
        let all = differ > 0 && self.replace.len() == differ;

        let conflicts = conflicts(preview)
            .take(SHOWN)
            .enumerate()
            .map(|(position, (place, row, known))| {
                self.conflict(place, (position, differ), row, known, cx)
            })
            .collect::<Vec<_>>();
        let fresh = preview
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.fate == Fate::New)
            .take(SHOWN)
            .enumerate()
            .map(|(position, (place, row))| {
                line(
                    ("import-new", place),
                    (position, new),
                    &row.entry.title,
                    summary(&row.entry),
                    cx,
                )
            });
        let refused = preview
            .refused
            .iter()
            .enumerate()
            .take(SHOWN)
            .map(|(place, refused)| {
                line(
                    ("import-refused", place),
                    (place, preview.refused.len()),
                    &refused.label,
                    line_error(&refused.reason),
                    cx,
                )
            });

        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                Label::new(t!(
                    "watchlist-import-counts",
                    new = new,
                    differ = differ,
                    same = same,
                    refused = preview.refused.len(),
                ))
                .spoken("import-counts"),
            )
            .when(differ > 0, |body| {
                body.child(
                    section(
                        "import-differ",
                        Role::Group,
                        t!("watchlist-import-differ", count = differ),
                    )
                    .child(
                        Label::new(t!("watchlist-import-differ-note"))
                            .spoken("import-differ-note")
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div().flex().child(
                            Button::new("import-mark-all")
                                .outline()
                                .small()
                                .label(match all {
                                    true => t!("watchlist-import-keep-all"),
                                    false => t!("watchlist-import-replace-all"),
                                })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.mark_all(!all, cx);
                                })),
                        ),
                    )
                    .children(conflicts)
                    .children(more("import-differ-more", differ, cx)),
                )
            })
            .when(new > 0, |body| {
                body.child(
                    section(
                        "import-new",
                        Role::List,
                        t!("watchlist-import-new", count = new),
                    )
                    .children(fresh)
                    .children(more("import-new-more", new, cx)),
                )
            })
            .when(!preview.refused.is_empty(), |body| {
                let count = preview.refused.len();
                body.child(
                    section(
                        "import-refused",
                        Role::List,
                        t!("watchlist-import-refused", count = count),
                    )
                    .children(refused)
                    .children(more("import-refused-more", count, cx)),
                )
            })
            .into_any_element()
    }

    /// One entry of the list the file has other values for. The whole row is the mark that
    /// lets the file replace them, so it reports the choice and its box stays silent.
    fn conflict(
        &self,
        place: usize,
        (position, count): (usize, usize),
        row: &Planned,
        known: &Entry,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let marked = self.replace.contains(&place);
        let title = SharedString::from(known.title.clone());
        let mine = t!("watchlist-import-mine", values = summary(known).to_string());
        let theirs = t!(
            "watchlist-import-theirs",
            values = summary(&row.entry).to_string()
        );
        div()
            .id(("import-conflict", place))
            .role(Role::CheckBox)
            .aria_label(t!("watchlist-import-replace", title = known.title.as_str()))
            .aria_description(SharedString::from(format!("{mine}. {theirs}")))
            .aria_toggled(Toggled::from(marked))
            .aria_position_in_set(position + 1)
            .aria_size_of_set(count)
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .px_2()
            .py_1()
            .rounded(theme.radius)
            .cursor_pointer()
            .hover(|this| this.bg(theme.secondary_hover))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(place, cx)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .child(div().truncate().child(ClippedText::new("title", title)))
                    .children([mine, theirs].map(|values| {
                        div()
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground)
                            .child(values)
                    })),
            )
            .child(Checkbox::new(("import-mark", place), marked).silent())
            .into_any_element()
    }

    /// What the import did, then the anime it could not write.
    fn report(&self, report: &ImportReport, unread: usize, cx: &App) -> AnyElement {
        let count = report.failed.len();
        let failed =
            report
                .failed
                .iter()
                .enumerate()
                .take(SHOWN)
                .map(|(place, (title, reason))| {
                    line(
                        ("import-failed", place),
                        (place, count),
                        title,
                        SharedString::from(reason.clone()),
                        cx,
                    )
                });
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(
                Label::new(t!(
                    "watchlist-import-done",
                    added = report.added,
                    replaced = report.replaced,
                    skipped = report.skipped,
                    failed = count + unread,
                ))
                .status("import-report"),
            )
            .when(count > 0, |body| {
                body.child(
                    section(
                        "import-failed",
                        Role::List,
                        t!("watchlist-import-failures", count = count),
                    )
                    .children(failed)
                    .children(more("import-failed-more", count, cx)),
                )
            })
            .into_any_element()
    }
}

impl Overlay for WatchlistImport {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.step.is_some()
    }
}

impl Render for WatchlistImport {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(step) = &self.step else {
            self.focus.leave(window, cx);
            return div().into_any_element();
        };
        let theme = *cx.theme();
        let detail = match step {
            Step::Preview(preview) => Some(t!(
                "watchlist-import-detail",
                format = format_name(preview.format).to_string(),
                count = preview.rows.len(),
            )),
            _ => None,
        };
        let ready = self.ready();
        let told = |text: SharedString, wrong: bool| {
            Label::new(text)
                .status("import-status")
                .when(wrong, |label| label.text_color(theme.danger))
                .into_any_element()
        };
        let body = match step {
            Step::Reading => told(t!("watchlist-import-reading"), false),
            Step::Writing => told(t!("watchlist-import-writing"), false),
            Step::Refused(error) => told(file_error(error), true),
            Step::Failed(error) => {
                told(t!("watchlist-import-failed", reason = error.as_str()), true)
            }
            Step::Preview(preview) => self.preview(preview, cx),
            Step::Done { report, unread } => self.report(report, *unread, cx),
        };
        self.focus.enter(window, cx);

        Modal::new(DIALOG, t!("watchlist-import-title"))
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .when_some(detail, Modal::detail)
            .child(body)
            .action(
                Button::new("close-watchlist-import")
                    .ghost()
                    .label(match ready {
                        Some(_) => t!("common-cancel"),
                        None => t!("common-dismiss"),
                    })
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .when_some(ready, |modal, ready| {
                modal.action(
                    Button::new("apply-watchlist-import")
                        .primary()
                        .label(t!("watchlist-import-apply", count = ready))
                        .disabled(ready == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                )
            })
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, _, cx| this.apply(cx)))
            .into_any_element()
    }
}

/// The rows the list has other values for, with their place and the entry they differ from.
fn conflicts(preview: &ImportPreview) -> impl Iterator<Item = (usize, &Planned, &Entry)> {
    preview
        .rows
        .iter()
        .enumerate()
        .filter_map(|(place, row)| match &row.fate {
            Fate::Conflict(known) => Some((place, row, known.as_ref())),
            _ => None,
        })
}

/// What an entry says, in one line: its status, its episodes and its score.
fn summary(entry: &Entry) -> SharedString {
    let status = i18n::lookup(status_key(entry.status), None);
    let mut parts = vec![status.to_string(), progress_label(entry)];
    parts.extend(
        entry
            .score
            .map(|score| format!("{} / 10", score_label(score))),
    );
    parts.join(" · ").into()
}

/// The name of the format a file was read as.
pub(crate) fn format_name(format: ImportFormat) -> SharedString {
    let key = match format {
        ImportFormat::Csv => "watchlist-format-csv",
        ImportFormat::Json => "watchlist-format-json",
        ImportFormat::Sqlite => "watchlist-format-sqlite",
        ImportFormat::MyAnimeList => "watchlist-format-mal",
        ImportFormat::AniList => "watchlist-format-anilist",
        ImportFormat::Nautiljon => "settings-teto-nautiljon",
        ImportFormat::Account(service) => return service.name().into(),
    };
    i18n::lookup(key, None)
}

/// Why a whole file was refused, in words.
fn file_error(error: &ImportError) -> SharedString {
    match error {
        ImportError::File(reason) => t!("watchlist-import-file", reason = reason.as_str()),
        ImportError::TooLarge => t!("watchlist-import-large"),
        ImportError::Unknown => t!("watchlist-import-unknown"),
        ImportError::Broken(format, reason) => t!(
            "watchlist-import-broken",
            format = format_name(*format).to_string(),
            reason = reason.as_str(),
        ),
        ImportError::TooNew => t!("watchlist-import-new-version"),
        ImportError::Manga => t!("watchlist-import-manga"),
    }
}

/// Why one line of a file could not be read, in words.
pub(crate) fn line_error(error: &LineError) -> SharedString {
    match error {
        LineError::Invalid(EntryError::Title) => t!("watchlist-title-wrong"),
        LineError::Invalid(EntryError::Progress) => t!("watchlist-progress-wrong"),
        LineError::Invalid(EntryError::Total) => t!("watchlist-number-wrong"),
        LineError::Invalid(EntryError::Score) => t!("watchlist-score-wrong"),
        LineError::Invalid(EntryError::Dates) => t!("watchlist-dates-wrong"),
        LineError::Invalid(EntryError::Notes) => t!("watchlist-notes-wrong"),
        LineError::Status(status) => t!("watchlist-import-status", status = status.as_str()),
        LineError::Value(column) => t!("watchlist-import-value", column = column.as_str()),
    }
}
