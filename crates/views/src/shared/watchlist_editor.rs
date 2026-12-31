use gpui::prelude::*;
use gpui::{App, Context, Div, Entity, Focusable as _, Global, Render, SharedString, Window, div};
use i18n::t;
use state::{
    Added, AnimeChoice, AnimeIds, Entry, EntryDraft, EntryError, Hub, ListService, Outcome, SCORE,
    SaveRefusal, Status, Toast, Toasts, nautiljon_address, nautiljon_slug, read_anilist_id,
    read_mal_id,
};
use ui::{
    ActiveTheme as _, Button, Checkbox, Field, Form, Input, Label, MenuItem, Modal, ModalFocus,
    Picker, Popovers,
};

use crate::shared::overlay::Overlay;

/// The key of the menu that picks a status.
const STATUS: &str = "watchlist-entry-status";
/// How wide the dialog is, in covers.
const WIDTH: f32 = 3.6;
/// What a score out of ten counts for in the hundred the list keeps.
const SCORE_STEP: f32 = 10.;

/// What the dialog is open for.
#[derive(Clone)]
pub(crate) enum EntryEdit {
    Create,
    /// An anime of the offline database, whose title and ids are filled in.
    Propose(AnimeChoice),
    Change(Entry),
    Delete(Entry),
}

/// Which field holds what is wrong.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Wrong {
    Title,
    Progress,
    Total,
    Score,
    Started,
    Finished,
    Mal,
    AniList,
    Page,
}

/// The dialog that adds an anime to the local list, changes one or asks before removing it. It
/// is one window-wide entity, drawn by the root over whichever shell is up.
pub(crate) struct WatchlistEditor {
    edit: Option<EntryEdit>,
    status: Status,
    /// Whether the user chose the status, or it is only the one the dialog opened with.
    chosen: bool,
    /// The services an anime can also be removed from, and whether the user wants that. Never
    /// before they say so: it cannot be undone there.
    offers: Vec<(ListService, bool)>,
    title: Entity<Input>,
    progress: Entity<Input>,
    total: Entity<Input>,
    score: Entity<Input>,
    started: Entity<Input>,
    finished: Entity<Input>,
    mal: Entity<Input>,
    anilist: Entity<Input>,
    /// The address of the anime on Nautiljon, which has no id anyone else knows.
    page: Entity<Input>,
    notes: Entity<Input>,
    popovers: Popovers,
    /// What stopped the last save, on the field it is about when there is one.
    error: Option<(Option<Wrong>, SharedString)>,
    saving: bool,
    focus: ModalFocus,
}

struct Installed(Entity<WatchlistEditor>);

impl Global for Installed {}

impl WatchlistEditor {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let editor = cx.new(|cx| {
                // the hints are examples, so each field takes its label as its name
                let field = |name: &'static str, hint: &'static str, cx: &mut Context<Self>| {
                    let input = cx.new(|cx| Input::new(hint, cx).name(name));
                    // what was wrong may be right once a field changes, which its cursor and its
                    // focus ring do not count as
                    let mut before = String::new();
                    cx.observe(&input, move |this: &mut Self, input, cx| {
                        let text = input.read(cx).text();
                        if text != before {
                            before = text.to_owned();
                            this.error = None;
                            cx.notify();
                        }
                    })
                    .detach();
                    input
                };
                Self {
                    edit: None,
                    status: Status::default(),
                    chosen: false,
                    offers: Vec::new(),
                    title: field("column-title", "watchlist-title-hint", cx),
                    progress: field("watchlist-progress", "watchlist-progress-hint", cx),
                    total: field("watchlist-total", "watchlist-total-hint", cx),
                    score: field("watchlist-score", "watchlist-score-hint", cx),
                    started: field("watchlist-started", "watchlist-date-hint", cx),
                    finished: field("watchlist-finished", "watchlist-date-hint", cx),
                    mal: field("home-detection-fix-mal", "watchlist-mal-hint", cx),
                    anilist: field("home-detection-fix-anilist", "watchlist-anilist-hint", cx),
                    page: field("home-detection-fix-nautiljon", "watchlist-page-hint", cx),
                    notes: field("watchlist-notes", "watchlist-notes-hint", cx),
                    popovers: Popovers::default(),
                    error: None,
                    saving: false,
                    focus: ModalFocus::new(cx),
                }
            });
            cx.set_global(Installed(editor));
        }
        cx.global::<Installed>().0.clone()
    }

    pub fn open(edit: EntryEdit, window: &mut Window, cx: &mut App) {
        let editor = Self::entity(cx);
        editor.update(cx, |this, cx| this.show(edit, window, cx));
    }

    fn show(&mut self, edit: EntryEdit, window: &mut Window, cx: &mut Context<Self>) {
        let entry = match &edit {
            EntryEdit::Change(entry) => entry.clone(),
            EntryEdit::Propose(choice) => Entry {
                title: choice.title.clone(),
                total: choice.episodes.filter(|count| *count > 0),
                ids: choice.ids(),
                ..Entry::default()
            },
            _ => Entry::default(),
        };
        let number = |value: Option<u32>| value.map(|n| n.to_string()).unwrap_or_default();
        for (input, text) in [
            (&self.title, entry.title),
            (
                &self.progress,
                number(Some(entry.progress).filter(|seen| *seen > 0)),
            ),
            (&self.total, number(entry.total)),
            (
                &self.score,
                entry.score.map(score_label).unwrap_or_default(),
            ),
            (
                &self.started,
                entry
                    .started_on
                    .map(|day| day.to_string())
                    .unwrap_or_default(),
            ),
            (
                &self.finished,
                entry
                    .finished_on
                    .map(|day| day.to_string())
                    .unwrap_or_default(),
            ),
            (&self.mal, number(entry.ids.mal)),
            (&self.anilist, number(entry.ids.anilist)),
            (
                &self.page,
                entry
                    .ids
                    .nautiljon
                    .as_deref()
                    .map(nautiljon_address)
                    .unwrap_or_default(),
            ),
            (&self.notes, entry.notes),
        ] {
            input.update(cx, |input, cx| input.set_text(text, cx));
        }
        self.status = entry.status;
        self.chosen = false;
        self.offers = match &edit {
            EntryEdit::Delete(entry) => {
                let list = Hub::global(cx).watchlist.read(cx);
                let services = list.removable_from(entry, cx).into_iter();
                services.map(|service| (service, false)).collect()
            }
            _ => Vec::new(),
        };
        self.error = None;
        self.saving = false;
        match edit {
            EntryEdit::Delete(_) => self.focus.take_own(window, cx),
            _ => {
                let target = self.title.read(cx).focus_handle(cx);
                self.focus.take(&target, window, cx);
            }
        }
        self.edit = Some(edit);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.edit = None;
        self.popovers.close();
        self.focus.release(window, cx);
        cx.notify();
    }

    /// What the fields say, or the first one that cannot be read.
    fn draft(&self, cx: &App) -> Result<EntryDraft, (Wrong, SharedString)> {
        let text = |input: &Entity<Input>| input.read(cx).text().trim().to_owned();
        let number = |input: &Entity<Input>, wrong: Wrong| match text(input) {
            text if text.is_empty() => Ok(None),
            text => text
                .parse::<u32>()
                .map(Some)
                .map_err(|_| (wrong, t!("watchlist-number-wrong"))),
        };
        let id = |input: &Entity<Input>, read: fn(&str) -> Option<u32>, wrong: Wrong| match text(
            input,
        ) {
            text if text.is_empty() => Ok(None),
            text => read(&text)
                .map(Some)
                .ok_or_else(|| (wrong, t!("watchlist-id-wrong"))),
        };
        let day = |input: &Entity<Input>, wrong: Wrong| match text(input) {
            text if text.is_empty() => Ok(None),
            // No anime is that old: a year cut short or mistyped would be sent to the services.
            text => text
                .parse::<jiff::civil::Date>()
                .ok()
                .filter(|day| day.year() >= 1900)
                .map(Some)
                .ok_or_else(|| (wrong, t!("watchlist-date-wrong"))),
        };
        let score = match text(&self.score) {
            text if text.is_empty() => None,
            text => {
                Some(read_score(&text).ok_or_else(|| (Wrong::Score, t!("watchlist-score-wrong")))?)
            }
        };
        let page = match text(&self.page) {
            text if text.is_empty() => None,
            text => Some(
                nautiljon_slug(&text).ok_or_else(|| (Wrong::Page, t!("watchlist-page-wrong")))?,
            ),
        };
        Ok(EntryDraft {
            title: text(&self.title),
            status: self.chosen.then_some(self.status),
            progress: number(&self.progress, Wrong::Progress)?,
            total: number(&self.total, Wrong::Total)?,
            score,
            started_on: day(&self.started, Wrong::Started)?,
            finished_on: day(&self.finished, Wrong::Finished)?,
            notes: text(&self.notes),
            ids: AnimeIds {
                mal: id(&self.mal, read_mal_id, Wrong::Mal)?,
                anilist: id(&self.anilist, read_anilist_id, Wrong::AniList)?,
                anidb: None,
                nautiljon: page,
            },
        })
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = Hub::global(cx).watchlist.clone();
        let base = match self.edit.clone() {
            None => return,
            Some(EntryEdit::Delete(entry)) => {
                let wanted = self.offers.iter().filter(|(_, wanted)| *wanted);
                let from = wanted.map(|(service, _)| *service).collect();
                list.update(cx, |list, cx| list.remove(entry, from, cx));
                return self.close(window, cx);
            }
            Some(EntryEdit::Change(entry)) => Some(entry),
            Some(EntryEdit::Create | EntryEdit::Propose(_)) => None,
        };
        if self.saving {
            return;
        }
        let draft = match self.draft(cx) {
            Ok(draft) => draft,
            Err((wrong, text)) => return self.reject(Some(wrong), text, window, cx),
        };
        self.saving = true;
        let (editor, handle) = (cx.entity().downgrade(), window.window_handle());
        let saved = move |result: Result<Option<Added>, SaveRefusal>, cx: &mut App| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = editor.update(cx, |this, cx| this.saved(result, window, cx));
            });
        };
        list.update(cx, |list, cx| match base {
            Some(base) => {
                let entry = changed(base, draft, self.status);
                list.save(
                    entry,
                    move |result, cx| saved(result.map(|()| None), cx),
                    cx,
                );
            }
            None => list.add(draft, move |result, cx| saved(result.map(Some), cx), cx),
        });
        cx.notify();
    }

    /// Closes on a saved entry, or stays open on what stopped it.
    fn saved(
        &mut self,
        result: Result<Option<Added>, SaveRefusal>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.saving = false;
        match result {
            Ok(added) => {
                if let Some(added) = added {
                    Toasts::post(told(added), cx);
                }
                return self.close(window, cx);
            }
            Err(SaveRefusal::Nameless) => {
                let text = t!("watchlist-nameless");
                return self.reject(Some(Wrong::Title), text, window, cx);
            }
            Err(SaveRefusal::Untitled) => {
                let text = t!("watchlist-untitled");
                return self.reject(Some(Wrong::Title), text, window, cx);
            }
            Err(SaveRefusal::TwoAnime) => {
                let text = t!("watchlist-two-anime");
                return self.reject(Some(Wrong::AniList), text, window, cx);
            }
            Err(SaveRefusal::Invalid(error)) => {
                let (wrong, text) = refusal(error);
                return self.reject(wrong, text, window, cx);
            }
            Err(SaveRefusal::Duplicate(title)) => {
                let text = t!("watchlist-duplicate", title = title.as_str());
                return self.reject(None, text, window, cx);
            }
            Err(SaveRefusal::Failed(error)) => {
                Toasts::post(
                    Toast::new(Outcome::Failed, "toast-watchlist-failed").detail(error),
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// Says what stopped the save and puts the focus in the field it is about.
    fn reject(
        &mut self,
        wrong: Option<Wrong>,
        text: SharedString,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = wrong.map(|wrong| match wrong {
            Wrong::Title => &self.title,
            Wrong::Progress => &self.progress,
            Wrong::Total => &self.total,
            Wrong::Score => &self.score,
            Wrong::Started => &self.started,
            Wrong::Finished => &self.finished,
            Wrong::Mal => &self.mal,
            Wrong::AniList => &self.anilist,
            Wrong::Page => &self.page,
        });
        if let Some(input) = input {
            input.update(cx, |input, cx| input.focus(window, cx));
        }
        self.error = Some((wrong, text));
        cx.notify();
    }

    fn form(&self, cx: &mut Context<Self>) -> Form {
        let error = |wrong: Wrong| match &self.error {
            Some((Some(at), text)) if *at == wrong => Some(text.clone()),
            _ => None,
        };
        let status = Picker::new(
            STATUS,
            &self.popovers,
            i18n::lookup(status_key(self.status), None),
        )
        .name(t!("watchlist-status"))
        .items(Status::ALL.map(|status| {
            MenuItem::new(status.id(), i18n::lookup(status_key(status), None))
                .selected(status == self.status)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.status = status;
                    this.chosen = true;
                    this.error = None;
                    this.popovers.close();
                    cx.notify();
                }))
        }));

        Form::new("watchlist-form")
            .field(
                Field::new(&self.title, cx)
                    .label(t!("column-title"))
                    .aside(
                        div()
                            .flex()
                            .items_center()
                            .gap_2()
                            .child(
                                Label::new(t!("watchlist-status"))
                                    .text_color(cx.theme().muted_foreground),
                            )
                            .child(status),
                    )
                    .error(error(Wrong::Title)),
            )
            .row([
                Field::new(&self.progress, cx)
                    .label(t!("watchlist-progress"))
                    .error(error(Wrong::Progress)),
                Field::new(&self.total, cx)
                    .label(t!("watchlist-total"))
                    .error(error(Wrong::Total)),
                Field::new(&self.score, cx)
                    .label(t!("watchlist-score"))
                    .error(error(Wrong::Score)),
            ])
            .row([
                Field::new(&self.started, cx)
                    .label(match self.status {
                        Status::Planned => t!("watchlist-added-on"),
                        _ => t!("watchlist-started"),
                    })
                    .error(error(Wrong::Started)),
                Field::new(&self.finished, cx)
                    .label(t!("watchlist-finished"))
                    .error(error(Wrong::Finished)),
            ])
            .row([
                Field::new(&self.mal, cx)
                    .label(t!("home-detection-fix-mal"))
                    .error(error(Wrong::Mal)),
                Field::new(&self.anilist, cx)
                    .label(t!("home-detection-fix-anilist"))
                    .error(error(Wrong::AniList)),
            ])
            .field(
                Field::new(&self.page, cx)
                    .label(t!("home-detection-fix-nautiljon"))
                    .error(error(Wrong::Page)),
            )
            .field(Field::new(&self.notes, cx).label(t!("watchlist-notes")))
    }
}

impl WatchlistEditor {
    /// The services the anime can be removed from as well, each with its own box, over what
    /// ticking one means.
    fn offers(&self, cx: &mut Context<Self>) -> Div {
        let boxes = self.offers.iter().map(|(service, wanted)| {
            let service = *service;
            let id = SharedString::from(format!("remove-from-{}", service.id()));
            Checkbox::new(id, *wanted)
                .label(t!("watchlist-remove-from", service = service.name()))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let mut offers = this.offers.iter_mut();
                    if let Some((_, wanted)) = offers.find(|(offered, _)| *offered == service) {
                        *wanted = !*wanted;
                    }
                    cx.notify();
                }))
        });
        div().flex().flex_col().gap_2().children(boxes).child(
            Label::new(t!("watchlist-remove-from-note"))
                .spoken("watchlist-remove-from-note")
                .text_color(cx.theme().muted_foreground),
        )
    }
}

impl Overlay for WatchlistEditor {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.edit.is_some()
    }
}

impl Render for WatchlistEditor {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(edit) = self.edit.clone() else {
            return div().into_any_element();
        };
        let theme = *cx.theme();
        let deleting = matches!(edit, EntryEdit::Delete(_));
        let title = match &edit {
            EntryEdit::Create | EntryEdit::Propose(_) => t!("watchlist-add-title"),
            EntryEdit::Change(_) => t!("watchlist-edit-title"),
            EntryEdit::Delete(_) => t!("watchlist-remove-title"),
        };
        let detail = match &edit {
            EntryEdit::Delete(entry) => Some(match self.offers.is_empty() {
                true => t!("watchlist-remove-detail", name = &entry.title),
                false => t!("watchlist-remove-detail-services", name = &entry.title),
            }),
            _ => None,
        };
        let general = match &self.error {
            Some((None, text)) => Some(text.clone()),
            _ => None,
        };

        Modal::new("watchlist-editor", title)
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .when_some(detail, Modal::detail)
            .when(!deleting, |modal| modal.child(self.form(cx)))
            .when(!self.offers.is_empty(), |modal| {
                modal.child(self.offers(cx))
            })
            .when_some(general, |modal, text| {
                modal.child(
                    Label::new(text)
                        .status("watchlist-editor-error")
                        .text_color(theme.danger),
                )
            })
            .action(
                Button::new("cancel-watchlist-edit")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .action(
                Button::new("apply-watchlist-edit")
                    .when_else(
                        deleting,
                        |button| button.destructive(),
                        |button| button.primary(),
                    )
                    .label(match deleting {
                        true => t!("watchlist-remove-confirm"),
                        false => t!("common-save"),
                    })
                    .disabled(self.saving)
                    .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx))),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.apply(window, cx)))
            .into_any_element()
    }
}

/// The entry being changed, as the fields now describe it. What the dialog does not show is kept.
fn changed(base: Entry, draft: EntryDraft, status: Status) -> Entry {
    Entry {
        title: draft.title,
        status,
        progress: draft.progress.unwrap_or(0),
        total: draft.total,
        score: draft.score,
        started_on: draft.started_on,
        finished_on: draft.finished_on,
        notes: draft.notes,
        ids: AnimeIds {
            anidb: base.ids.anidb,
            ..draft.ids
        },
        ..base
    }
}

/// Says what adding an anime did, since the app may have found its title or the anime itself.
fn told(added: Added) -> Toast {
    let (outcome, key, title) = match added {
        Added::New {
            title,
            recognized: true,
        } => (Outcome::Done, "toast-watchlist-added", title),
        Added::New {
            title,
            recognized: false,
        } => (Outcome::Warning, "toast-watchlist-added-unknown", title),
        Added::Known {
            title,
            changed: true,
        } => (Outcome::Done, "toast-watchlist-completed", title),
        Added::Known {
            title,
            changed: false,
        } => (Outcome::Info, "toast-watchlist-known", title),
    };
    Toast::new(outcome, key).name(title)
}

/// The Fluent key naming a status.
pub(crate) fn status_key(status: Status) -> &'static str {
    match status {
        Status::Watching => "watchlist-status-watching",
        Status::Rewatching => "watchlist-status-rewatching",
        Status::Completed => "watchlist-status-completed",
        Status::OnHold => "watchlist-status-on-hold",
        Status::Dropped => "watchlist-status-dropped",
        Status::Planned => "watchlist-status-planned",
    }
}

/// The episodes seen, over how many there are when that is known.
pub(crate) fn progress_label(entry: &Entry) -> String {
    match entry.total {
        Some(total) => format!("{} / {total}", entry.progress),
        None => entry.progress.to_string(),
    }
}

/// A score as the lists show it: out of ten, with a decimal only when it has one.
pub(crate) fn score_label(score: u8) -> String {
    match score % 10 {
        0 => (score / 10).to_string(),
        rest => format!("{}.{rest}", score / 10),
    }
}

/// Reads a score out of ten, with a point or a comma, as the list keeps it.
fn read_score(text: &str) -> Option<u8> {
    let value: f32 = text.replace(',', ".").parse().ok()?;
    let score = (value * SCORE_STEP).round();
    let bounds = f32::from(*SCORE.start())..=f32::from(*SCORE.end());
    bounds.contains(&score).then_some(score as u8)
}

/// What the list refused, on the field it is about.
fn refusal(error: EntryError) -> (Option<Wrong>, SharedString) {
    match error {
        EntryError::Title => (Some(Wrong::Title), t!("watchlist-title-wrong")),
        EntryError::Progress => (Some(Wrong::Progress), t!("watchlist-progress-wrong")),
        EntryError::Total => (Some(Wrong::Total), t!("watchlist-number-wrong")),
        EntryError::Score => (Some(Wrong::Score), t!("watchlist-score-wrong")),
        EntryError::Dates => (Some(Wrong::Finished), t!("watchlist-dates-wrong")),
        EntryError::Notes => (None, t!("watchlist-notes-wrong")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_score_reads_back_as_it_is_shown() {
        for score in [1, 75, 80, 100] {
            assert_eq!(read_score(&score_label(score)), Some(score));
        }
        assert_eq!(read_score("7,5"), Some(75));
        for wrong in ["0", "10.1", "-3", "abc", ""] {
            assert_eq!(read_score(wrong), None, "{wrong}");
        }
    }
}
