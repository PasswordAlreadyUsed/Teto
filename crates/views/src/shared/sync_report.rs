use std::time::Duration;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Div, Entity, FontWeight, Global, Render, SharedString, Stateful,
    Window, div,
};
use i18n::t;
use state::{
    Aside, Hold, Hub, ListService, Outcome, Queued, Removal, ServiceReport, Skipped, Status,
    SyncChange, SyncField, SyncRefusal, Synced, Toast, Toasts, Unsent, UploadPause, UploadProblem,
    UploadState, Uploaded, Watchlist, problem_key,
};
use ui::{ActiveTheme as _, Button, Label, Modal, ModalFocus};

use crate::shared::overlay::Overlay;
use crate::shared::report_rows::{SHOWN, line, more, section};
use crate::shared::watchlist_editor::status_key;
use crate::shared::watchlist_import::line_error;

/// The dialog's id, which also names its scroll position.
const DIALOG: &str = "sync-report";
/// How wide the dialog is, in covers.
const WIDTH: f32 = 3.6;

/// Follows the syncs of the local list: a toast names the service being read, the one that takes
/// its place says what changed, and its button opens this dialog with the whole report. What the
/// local list is ahead on is listed there, and nothing of it is sent before the user agrees. The
/// dialog also opens from a service's card, on that service alone. It is one window-wide
/// entity, drawn by the root over whichever shell is up.
pub(crate) struct SyncDialog {
    list: Entity<Watchlist>,
    open: bool,
    /// The only service it shows, when it was opened from its card.
    only: Option<ListService>,
    /// The toast of the sync that runs, and the service it names.
    running: Option<(usize, &'static str)>,
    focus: ModalFocus,
}

struct Installed(Entity<SyncDialog>);

impl Global for Installed {}

impl SyncDialog {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let list = Hub::global(cx).watchlist.clone();
            let dialog = cx.new(|cx| {
                cx.observe(&list, |this: &mut Self, _, cx| this.follow(cx))
                    .detach();
                cx.subscribe(&list, |this: &mut Self, _, event: &Synced, cx| {
                    this.ended(event, cx)
                })
                .detach();
                cx.subscribe(&list, |_, _, event: &Uploaded, cx| uploaded(*event, cx))
                    .detach();
                Self {
                    list,
                    open: false,
                    only: None,
                    running: None,
                    focus: ModalFocus::new(cx),
                }
            });
            cx.set_global(Installed(dialog));
        }
        cx.global::<Installed>().0.clone()
    }

    /// Names the service being read in a toast that stays until the sync ends.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let list = self.list.read(cx);
        // a sync that comes by itself says nothing while all is well
        let Some(service) = list.syncing().filter(|_| !list.is_quiet()) else {
            return;
        };
        if self.running.is_some_and(|(_, named)| named == service) {
            return;
        }
        let toast = Toast::new(Outcome::Loading, "toast-sync-running").name(service);
        self.running = Some((self.say(toast, cx), service));
    }

    /// Shows `toast` in the place of the one the sync has up, or as a new one when the user
    /// dismissed it.
    fn say(&self, toast: Toast, cx: &mut Context<Self>) -> usize {
        let up = self.running.map(|(id, _)| id).filter(|id| {
            let toasts = Toasts::entity(cx);
            toasts.read(cx).shown().iter().any(|shown| shown.id == *id)
        });
        match up {
            Some(id) => {
                Toasts::settle(id, toast, cx);
                id
            }
            None => Toasts::post(toast, cx),
        }
    }

    /// Says what the sync changed, with a button to the whole report. One that came by itself
    /// only speaks of what the user has to decide.
    fn ended(&mut self, event: &Synced, cx: &mut Context<Self>) {
        if event.quiet && !event.asks {
            return cx.notify();
        }
        let Some(report) = self.list.read(cx).synced() else {
            return;
        };
        let changed = report.added() + report.updated();
        let ahead = report.ahead();
        let toast = match (report.troubled(), ahead, changed) {
            // what went wrong, waits for an answer or changed stays up until it was seen
            (true, ..) => Toast::new(Outcome::Warning, "toast-sync-troubled").lasting(),
            (false, 1.., _) => Toast::new(Outcome::Info, "toast-sync-ahead")
                .count(ahead)
                .lasting(),
            (false, 0, 0) => Toast::new(Outcome::Done, "toast-sync-same"),
            (false, 0, count) => Toast::new(Outcome::Done, "toast-sync-done")
                .count(count)
                .lasting(),
        };
        let toast = toast.action("toast-sync-details", Self::review);
        self.say(toast, cx);
        self.running = None;
        // a dialog still open on the sync before this one starts the new report at its top
        Modal::rewind(DIALOG, cx);
        cx.notify();
    }

    /// Opens the dialog on the last sync, or only on what was and was not sent.
    pub fn review(cx: &mut App) {
        let dialog = Self::entity(cx);
        dialog.update(cx, |this, cx| this.show(None, cx));
    }

    /// Opens the dialog on what was read from and sent to `service`, and on nothing else.
    pub fn review_of(service: ListService, cx: &mut App) {
        let dialog = Self::entity(cx);
        dialog.update(cx, |this, cx| this.show(Some(service), cx));
    }

    /// Opens the dialog at the top of the last report, on `only` one service when it is given.
    fn show(&mut self, only: Option<ListService>, cx: &mut Context<Self>) {
        self.open = true;
        self.only = only;
        Modal::rewind(DIALOG, cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open = false;
        self.focus.release(window, cx);
        cx.notify();
    }

    /// Sends what the dialog lists as ahead: this is where the user agrees to it.
    fn send(&mut self, cx: &mut Context<Self>) {
        let only = self.only;
        self.list.update(cx, |list, cx| list.send_ahead(only, cx));
    }
}

impl Overlay for SyncDialog {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.open
    }
}

impl Render for SyncDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !Overlay::open(self, window, cx) {
            self.focus.leave(window, cx);
            return div().into_any_element();
        }
        self.focus.enter(window, cx);
        let theme = *cx.theme();
        let list = self.list.read(cx);
        let ahead = shown(list, self.only)
            .map(|report| report.ahead.len())
            .sum();
        // the services are asked about, written to or left alone, and the dialog says which
        let detail = match (list.synced(), ahead) {
            (Some(_), 1..) if self.only.is_some() => t!("sync-detail-one-ahead"),
            _ if self.only.is_some() => t!("sync-detail-one"),
            (None, _) => t!("sync-detail-uploads"),
            (Some(_), 1..) => t!("sync-detail-ahead"),
            (Some(_), 0) if list.sent().is_empty() && list.queued().is_empty() => {
                t!("sync-detail")
            }
            (Some(_), 0) => t!("sync-detail-sent"),
        };
        let title = match (self.only, list.synced()) {
            (Some(service), _) => SharedString::from(service.name()),
            (None, Some(_)) => t!("sync-title"),
            (None, None) => t!("sync-title-uploads"),
        };
        let body = body(&self.list, self.only, cx);

        Modal::new(DIALOG, title)
            .focus(self.focus.handle())
            .w(theme.metrics.cover * WIDTH)
            .detail(detail)
            .child(body)
            .action(
                Button::new("close-sync-report")
                    .ghost()
                    .label(t!("common-dismiss"))
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            )
            .when(ahead > 0, |modal| {
                modal.action(
                    Button::new("send-ahead")
                        .primary()
                        .label(t!("sync-send", count = ahead))
                        .on_click(cx.listener(|this, _, _, cx| this.send(cx))),
                )
            })
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element()
    }
}

/// Says how the anime the user agreed to send went, once the last one is settled.
fn uploaded(event: Uploaded, cx: &mut App) {
    let toast = match event.stopped {
        0 => Toast::new(Outcome::Done, "toast-upload-done").count(event.sent),
        count => Toast::new(Outcome::Warning, "toast-upload-troubled")
            .count(count)
            .lasting(),
    };
    Toasts::post(toast.action("toast-sync-details", SyncDialog::review), cx);
}

/// What the last sync did on each service, or on `only` one of them.
fn shown(list: &Watchlist, only: Option<ListService>) -> impl Iterator<Item = &ServiceReport> {
    let services = list
        .synced()
        .into_iter()
        .flat_map(|report| &report.services);
    services.filter(move |report| only.is_none() || report.service == only)
}

/// Every service of the last sync, then the ones something was sent to without a sync. With
/// `only`, that service alone, whose name is then the dialog's title.
fn body(entity: &Entity<Watchlist>, only: Option<ListService>, cx: &App) -> AnyElement {
    let list = entity.read(cx);
    let read: Vec<_> = shown(list, only).collect();
    let named = only.is_none();
    let only_sent = ListService::ALL.into_iter().filter(|service| {
        (only.is_none() || only == Some(*service))
            && !read.iter().any(|report| report.service == Some(*service))
            && (standing(&list.upload_state(*service, cx)).is_some()
                || list.queued().iter().any(|row| row.service == *service)
                || !list.aside(*service).is_empty()
                || list.sent().iter().any(|(sent, _)| sent == service))
    });
    let only_sent: Vec<AnyElement> = only_sent
        .map(|service| {
            heading(service.name(), named)
                .children(controls(service, entity, cx))
                .children(uploads(service, None, list, cx))
                .into_any_element()
        })
        .collect();
    let nothing = read.is_empty() && only_sent.is_empty();
    div()
        .flex()
        .flex_col()
        .gap_8()
        .children(read.iter().map(|service| {
            let sent = service.service.into_iter();
            part(service, named, cx)
                .children(service.service.and_then(|to| controls(to, entity, cx)))
                .children(sent.flat_map(|sent| uploads(sent, Some(service), list, cx)))
                .into_any_element()
        }))
        .children(only_sent)
        .when(nothing, |body| {
            body.child(Label::new(t!("sync-nothing-sent")).status("sync-nothing-sent"))
        })
        .into_any_element()
}

/// The group of one service, under its name when it is `named`.
fn heading(name: &'static str, named: bool) -> Stateful<Div> {
    let id = |what: &str| SharedString::from(format!("sync-{name}-{what}"));
    div()
        .id(id("service"))
        .role(Role::Group)
        .aria_label(name)
        .flex()
        .flex_col()
        .gap_4()
        // under the dialog's title and over the eyebrows of its groups
        .when(named, |group| {
            group.child(
                Label::new(name)
                    .font_weight(FontWeight::SEMIBOLD)
                    .heading(id("name"), 2),
            )
        })
}

/// What the uploads of a service are doing, in a line or two. `None` when there is nothing to say.
fn standing(state: &UploadState) -> Option<SharedString> {
    if !state.is_active() {
        return None;
    }
    let lines = [
        state.paused.as_ref().map(|pause| match pause {
            UploadPause::User => t!("sync-paused-user"),
            UploadPause::Problem(why) => t!("sync-paused", reason = problem(why).to_string()),
        }),
        state
            .sending
            .as_ref()
            .map(|title| t!("sync-sending", title = title.as_str())),
        state.signed_out.then(|| problem(&UploadProblem::SignIn)),
        (state.waiting > 0).then(|| t!("sync-waiting", count = state.waiting)),
        state.hold.as_ref().map(held),
        // for one anime the line above has said it all
        state
            .left
            .filter(|_| state.waiting > 1 || state.hold.is_none())
            .map(about),
    ];
    let lines: Vec<String> = lines
        .into_iter()
        .flatten()
        .map(|line| line.to_string())
        .collect();
    (!lines.is_empty() || state.stopped > 0).then(|| lines.join("\n").into())
}

/// Why the next anime does not leave now, and in about how many minutes it does.
fn held(hold: &Hold) -> SharedString {
    let count = hold.rest().map(minutes).unwrap_or_default();
    match hold {
        Hold::Pace(_) => t!("sync-hold-pace", count = count),
        Hold::Hourly(_) => t!("sync-hold-hourly", count = count),
        Hold::Retry(_, None) => t!("sync-hold-retry", count = count),
        Hold::Retry(_, Some(why)) => {
            format!("{} {}", problem(why), t!("sync-hold-retry", count = count)).into()
        }
        Hold::Base => t!("sync-hold-base"),
    }
}

/// `rest` in minutes, which is never none while there is something to wait for.
pub(crate) fn minutes(rest: Duration) -> u64 {
    rest.as_secs().div_ceil(60).max(1)
}

/// About how long is left, no finer than it can be known.
fn about(left: Duration) -> SharedString {
    match left.as_secs().div_ceil(60) {
        0 | 1 => t!("sync-left-moment"),
        minutes @ 2..=90 => t!("sync-left-minutes", count = minutes),
        minutes => t!("sync-left-hours", count = (minutes + 30) / 60),
    }
}

/// Where the uploads to `service` stand, over what the user can do about them.
fn controls(service: ListService, entity: &Entity<Watchlist>, cx: &App) -> Option<AnyElement> {
    let theme = *cx.theme();
    let state = entity.read(cx).upload_state(service, cx);
    let text = standing(&state)?;
    let id = |what: &str| SharedString::from(format!("sync-{}-{what}", service.name()));
    let refused = matches!(state.paused, Some(UploadPause::Problem(_)));
    let button = |what: &str,
                  icon: &'static str,
                  label: SharedString,
                  act: fn(&mut Watchlist, ListService, &mut Context<Watchlist>)| {
        let list = entity.clone();
        // each service has the same buttons, told apart by its name
        let name = t!(
            "sync-control",
            action = label.to_string(),
            service = service.name()
        );
        Button::new(id(what))
            .small()
            .outline()
            .icon(icon)
            .label(label)
            .name(name)
            .on_click(move |_, _, cx| list.update(cx, |list, cx| act(list, service, cx)))
    };
    let paused = match state.paused.is_some() {
        true => button(
            "resume",
            "icons/play.svg",
            t!("sync-resume"),
            Watchlist::resume_uploads,
        ),
        false => button(
            "pause",
            "icons/pause.svg",
            t!("sync-pause"),
            Watchlist::pause_uploads,
        ),
    };
    let retry = (state.stopped > 0).then(|| {
        button(
            "retry",
            "icons/refresh-cw.svg",
            t!("trouble-retry"),
            Watchlist::retry_uploads,
        )
    });
    let skip = entity.read(cx).blocked(service).map(|title| {
        button(
            "skip",
            "icons/skip-forward.svg",
            t!("sync-skip"),
            Watchlist::skip_blocked,
        )
        .tooltip_above(t!("sync-skip-detail", title = title))
    });
    let clear = (state.waiting + state.stopped > 0).then(|| {
        button(
            "clear",
            "icons/trash-2.svg",
            t!("sync-clear"),
            Watchlist::clear_uploads,
        )
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .when(!text.is_empty(), |part| {
                part.child(
                    Label::new(text)
                        .status(id("standing"))
                        .text_color(match refused {
                            true => theme.danger,
                            false => theme.muted_foreground,
                        }),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_2()
                    .child(paused)
                    .children(retry)
                    .children(skip)
                    .children(clear),
            )
            .into_any_element(),
    )
}

/// What could be sent to `service`, what waits, what was and what was not, with why.
fn uploads(
    service: ListService,
    report: Option<&ServiceReport>,
    list: &Watchlist,
    cx: &App,
) -> Vec<AnyElement> {
    let id = |what: &str| SharedString::from(format!("sync-{}-{what}", service.name()));
    let ahead: &[Unsent] = report.map(|report| report.ahead.as_slice()).unwrap_or(&[]);
    let could = ahead.iter().map(|unsent| {
        let change = &unsent.change;
        let detail = match (unsent.gone, unsent.added) {
            (true, _) => t!("sync-ahead-gone", stand = stand(change.to)),
            (false, true) => t!("sync-ahead-new", stand = stand(change.to)),
            (false, false) => moved(change),
        };
        (change.title.as_str(), detail)
    });
    let sent: Vec<_> = list
        .sent()
        .iter()
        .filter(|(to, _)| *to == service)
        .map(|(_, change)| (change.title.as_str(), moved(change)))
        .collect();
    let rows = || list.queued().iter().filter(|row| row.service == service);
    let removals = || list.removals().iter().filter(|row| row.service == service);
    let unremoved = |row: &Removal| {
        let reason = row.problem.as_ref().map(problem).unwrap_or_default();
        t!("sync-removal-stopped", reason = reason.to_string())
    };
    let unsendable = report.map(|report| report.unsendable.as_slice());
    let skipped = |row: &&Queued| row.problem == Some(UploadProblem::Skipped);
    let stopped: Vec<_> = rows()
        .filter(|row| !row.waiting && !skipped(row))
        .map(|row| {
            let reason = row.problem.as_ref().map(problem).unwrap_or_default();
            (row.title.as_str(), reason)
        })
        .chain(
            removals()
                .filter(|row| row.next_at.is_none())
                .map(|row| (row.title.as_str(), unremoved(row))),
        )
        .chain(
            unsendable
                .unwrap_or(&[])
                .iter()
                .map(|(title, reason)| (title.as_str(), problem(reason))),
        )
        .collect();
    let waiting: Vec<_> = rows()
        .filter(|row| row.waiting)
        .map(|row| {
            let reason = row.problem.as_ref().map(problem).unwrap_or_default();
            (row.title.as_str(), reason)
        })
        .chain(
            removals()
                .filter(|row| row.next_at.is_some())
                .map(|row| (row.title.as_str(), t!("sync-removal-waiting"))),
        )
        .collect();
    let aside = list.aside(service).into_iter().map(|(title, why)| {
        let why = match why {
            Aside::Kept(fields) => {
                t!("sync-aside-kept", fields = field_names(fields).to_string())
            }
            Aside::NoPlace => t!("sync-aside-no-place"),
            Aside::Unnamed => t!("sync-aside-unnamed"),
        };
        (title, why)
    });
    let skipped = rows().filter(skipped);
    let skipped = skipped.map(|row| (row.title.as_str(), problem(&UploadProblem::Skipped)));
    let aside: Vec<_> = skipped.chain(aside).collect();
    let to_send = t!("sync-ahead", count = ahead.len(), service = service.name());
    [
        group(id("ahead"), to_send, could, cx),
        group(
            id("waiting"),
            t!("sync-queued", count = waiting.len()),
            waiting.into_iter(),
            cx,
        ),
        group(
            id("sent"),
            t!("sync-sent", count = sent.len()),
            sent.into_iter(),
            cx,
        ),
        group(
            id("unsent"),
            t!("sync-unsent", count = stopped.len()),
            stopped.into_iter(),
            cx,
        ),
        group(
            id("aside"),
            t!("sync-aside", count = aside.len()),
            aside.into_iter(),
            cx,
        ),
    ]
    .into_iter()
    .flatten()
    .map(IntoElement::into_any_element)
    .collect()
}

/// Why an anime was not sent, in words.
fn problem(problem: &UploadProblem) -> SharedString {
    match problem {
        UploadProblem::Length { here, there } => {
            t!("sync-problem-length", here = *here, there = *there)
        }
        UploadProblem::Refused(code) => t!("sync-problem-refused", code = *code),
        UploadProblem::Differs(fields) => {
            t!(
                "sync-problem-differs",
                fields = field_names(fields).to_string()
            )
        }
        problem => i18n::lookup(problem_key(problem), None),
    }
}

/// One service: how many anime it holds, or why its list could not be read, then what was added,
/// moved forward, kept as it is here and refused.
fn part(service: &ServiceReport, named: bool, cx: &App) -> Stateful<Div> {
    let theme = *cx.theme();
    let name = service.name;
    let id = |what: &str| SharedString::from(format!("sync-{name}-{what}"));
    let part = heading(name, named);
    if let Some(skipped) = service.skipped {
        let why = match skipped {
            Skipped::Paused => t!("sync-skipped-paused"),
            Skipped::Recent => t!("sync-skipped-recent"),
        };
        return part.child(
            Label::new(why)
                .status(id("skipped"))
                .text_color(theme.muted_foreground),
        );
    }
    let unread = service.problem.as_ref().map(problem);
    if let Some(error) = service.error.clone().map(SharedString::from).or(unread) {
        return part.child(
            Label::new(t!("sync-failed", reason = error.to_string()))
                .status(id("error"))
                .text_color(theme.danger),
        );
    }
    let added = service
        .added
        .iter()
        .map(|title| (title.as_str(), SharedString::default()));
    let updated = service
        .updated
        .iter()
        .map(|change| (change.title.as_str(), moved(change)));
    let kept = service
        .kept
        .iter()
        .map(|change| (change.title.as_str(), fields(change)));
    let failed = service.failed.iter().map(|(title, reason)| {
        let reason = match reason {
            SyncRefusal::Line(error) => line_error(error),
            SyncRefusal::Write(error) => SharedString::from(error.clone()),
            SyncRefusal::Problem(why) => problem(why),
        };
        (title.as_str(), reason)
    });
    let quiet = service.added.is_empty() && service.updated.is_empty() && service.failed.is_empty();

    part.child(
        Label::new(match quiet {
            true => t!("sync-read-same", count = service.read),
            false => t!("sync-read", count = service.read),
        })
        .spoken(id("read"))
        .text_color(theme.muted_foreground),
    )
    .children(group(
        id("added"),
        t!("sync-added", count = added.len()),
        added,
        cx,
    ))
    .children(group(
        id("updated"),
        t!("sync-updated", count = updated.len()),
        updated,
        cx,
    ))
    .children(group(
        id("kept"),
        t!("sync-kept", count = kept.len()),
        kept,
        cx,
    ))
    .children(group(
        id("failed"),
        t!("sync-refused", count = failed.len()),
        failed,
        cx,
    ))
    .children(group(
        id("unrecognized"),
        t!("sync-unrecognized", count = service.unrecognized.len()),
        service
            .unrecognized
            .iter()
            .map(|title| (title.as_str(), SharedString::default())),
        cx,
    ))
    .when(!service.unrecognized.is_empty(), |part| {
        part.child(
            Label::new(t!("sync-unrecognized-hint"))
                .spoken(id("unrecognized-hint"))
                .text_color(theme.muted_foreground),
        )
    })
    .when(service.left_out > 0, |part| {
        part.child(
            Label::new(t!("sync-left-out", count = service.left_out))
                .spoken(id("left-out"))
                .text_color(theme.muted_foreground),
        )
    })
}

/// The list of one kind of change under `title`, or `None` when there is none. Only the rows it
/// draws are put in words.
fn group<'a>(
    id: SharedString,
    title: SharedString,
    lines: impl ExactSizeIterator<Item = (&'a str, SharedString)>,
    cx: &App,
) -> Option<Stateful<Div>> {
    let count = lines.len();
    if count == 0 {
        return None;
    }
    let rows = lines
        .take(SHOWN)
        .enumerate()
        .map(|(place, (title, detail))| {
            let row = SharedString::from(format!("{id}-{place}"));
            line(row, (place, count), title, detail, cx)
        });
    let left = SharedString::from(format!("{id}-more"));
    Some(
        section(id.clone(), Role::List, title)
            .children(rows)
            .children(more(left, count, cx)),
    )
}

/// Where an anime stood and where it stands now, or the fields that changed when it did not move.
fn moved(change: &SyncChange) -> SharedString {
    if change.from == change.to {
        return fields(change);
    }
    format!("{} → {}", stand(change.from), stand(change.to)).into()
}

/// A status and the episodes seen.
fn stand((status, progress): (Status, u32)) -> String {
    format!("{} · {progress}", i18n::lookup(status_key(status), None))
}

/// The names of the fields a change is about.
fn fields(change: &SyncChange) -> SharedString {
    field_names(&change.fields)
}

fn field_names(fields: &[SyncField]) -> SharedString {
    let names: Vec<String> = fields
        .iter()
        .filter_map(|field| {
            Some(match field {
                SyncField::Status => t!("watchlist-status"),
                SyncField::Progress => t!("watchlist-progress"),
                SyncField::Score => t!("watchlist-score"),
                SyncField::Dates => t!("sync-dates"),
                SyncField::Rewatches => t!("sync-rewatches"),
                SyncField::Notes => t!("watchlist-notes"),
                SyncField::Details => return None,
            })
        })
        .map(|name| name.to_string())
        .collect();
    names.join(", ").into()
}
