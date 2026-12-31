use gpui::prelude::*;
use gpui::{AnyWindowHandle, App, Context, Entity, Global, Render, Window, div};
use i18n::t;
use state::{Closing, Hub, MpvOffer, Teto};
use ui::{Button, Modal, ModalFocus};

use crate::shared::overlay::Overlay;

/// An action that asks first, because it cannot be taken back, leaves the app for the browser or
/// does something the user has to know about. A removal that its toast can undo runs straight
/// away and never comes through here.
#[derive(Clone)]
pub(crate) enum Kind {
    /// Reading and changing the list of a site that offers no official way to do it.
    Unofficial,
    /// Adding to mpv's configuration what lets the app control it.
    Mpv(MpvOffer),
    /// Closing the window, which can leave the app running or not.
    Closing,
}

impl Kind {
    fn title(&self) -> gpui::SharedString {
        match self {
            Self::Unofficial => t!("confirm-unofficial-title"),
            Self::Mpv(_) => t!("confirm-mpv-title"),
            Self::Closing => t!("confirm-closing-title"),
        }
    }

    fn detail(&self) -> gpui::SharedString {
        match self {
            Self::Unofficial => t!("confirm-unofficial"),
            Self::Mpv(offer) => t!(
                "confirm-mpv",
                line = offer.line.as_str(),
                file = offer.file.display().to_string()
            ),
            Self::Closing => t!("confirm-closing"),
        }
    }

    fn action(&self) -> gpui::SharedString {
        match self {
            Self::Unofficial => t!("confirm-unofficial-apply"),
            Self::Mpv(_) => t!("confirm-mpv-apply"),
            Self::Closing => closing_label(Closing::Stay),
        }
    }

    /// What the other button says, which does nothing unless the question has two answers.
    fn refusal(&self) -> gpui::SharedString {
        match self {
            Self::Mpv(_) => t!("confirm-mpv-refuse"),
            Self::Unofficial => t!("common-cancel"),
            Self::Closing => closing_label(Closing::Quit),
        }
    }
}

type Apply = Box<dyn FnOnce(&mut App)>;

struct Pending {
    kind: Kind,
    apply: Apply,
    /// What a no does, for a question whose no is an answer too.
    refuse: Option<Apply>,
    /// What the other button does, when leaving the question unanswered is something else.
    other: Option<Apply>,
}

/// The one confirmation dialog of the app, drawn over every screen while an action waits for an
/// answer.
pub(crate) struct Confirm {
    pending: Option<Pending>,
    focus: ModalFocus,
}

struct Installed(Entity<Confirm>);

impl Global for Installed {}

impl Confirm {
    pub fn entity(cx: &mut App) -> Entity<Self> {
        if cx.try_global::<Installed>().is_none() {
            let confirm = cx.new(|cx| Self {
                pending: None,
                focus: ModalFocus::new(cx),
            });
            cx.set_global(Installed(confirm));
            let teto = Hub::global(cx).teto.clone();
            cx.observe(&teto, |teto, cx| Self::offer_mpv(&teto, cx))
                .detach();
        }
        cx.global::<Installed>().0.clone()
    }

    pub fn ask(kind: Kind, apply: impl FnOnce(&mut App) + 'static, cx: &mut App) {
        let confirm = Self::entity(cx);
        confirm.update(cx, |this, cx| {
            this.pending = Some(Pending {
                kind,
                apply: Box::new(apply),
                refuse: None,
                other: None,
            });
            cx.notify();
        });
    }

    /// Asks about the line mpv lacks, once there is one and nothing else is being asked.
    fn offer_mpv(teto: &Entity<Teto>, cx: &mut App) {
        let Some(offer) = teto.read(cx).mpv_offer().cloned() else {
            return;
        };
        let confirm = Self::entity(cx);
        if confirm.read(cx).pending.is_some() {
            return;
        }
        let (accepted, refused) = (teto.clone(), teto.clone());
        confirm.update(cx, |this, cx| {
            this.pending = Some(Pending {
                kind: Kind::Mpv(offer),
                apply: Box::new(move |cx| accepted.update(cx, |teto, cx| teto.accept_mpv(cx))),
                refuse: Some(Box::new(move |cx| {
                    refused.update(cx, |teto, cx| teto.refuse_mpv(cx));
                })),
                other: None,
            });
            cx.notify();
        });
    }

    /// Asks whether the app goes on once `window` is closed. Left unanswered, it stays open.
    fn ask_closing(window: AnyWindowHandle, cx: &mut App) {
        let choose = |closing: Closing| -> Apply {
            Box::new(move |cx| {
                let settings = Hub::global(cx).settings.clone();
                settings.update(cx, |settings, cx| settings.set_closing(closing, cx));
                // The window is busy with the click that chose.
                cx.defer(move |cx| {
                    window
                        .update(cx, |_, window, _| window.remove_window())
                        .ok();
                });
            })
        };
        Self::entity(cx).update(cx, |this, cx| {
            this.pending = Some(Pending {
                kind: Kind::Closing,
                apply: choose(Closing::Stay),
                refuse: None,
                other: Some(choose(Closing::Quit)),
            });
            cx.notify();
        });
    }

    /// Runs what the button beside the main one does.
    fn decline(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let other = self
            .pending
            .as_mut()
            .and_then(|pending| pending.other.take());
        self.close(window, cx);
        if let Some(other) = other {
            other(cx);
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pending = self.pending.take();
        self.focus.release(window, cx);
        if let Some(refuse) = pending.and_then(|pending| pending.refuse) {
            refuse(cx);
        }
        cx.notify();
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        self.focus.release(window, cx);
        (pending.apply)(cx);
        cx.notify();
    }
}

/// Asks what closing the window does, until the user has chosen. For an app a tray can bring back.
pub fn ask_before_closing(cx: &mut App) {
    ui::on_close(may_close, cx);
}

fn may_close(window: &mut Window, cx: &mut App) -> bool {
    let settings = Hub::global(cx).settings.read(cx);
    // Without its icon there is nothing to choose: closing quits.
    if settings.closing() != Closing::Ask || !settings.tray_icon() {
        return true;
    }
    // Closed from the taskbar, it may be minimized or behind others.
    window.activate_window();
    Confirm::ask_closing(window.window_handle(), cx);
    false
}

/// What a way to close the window is called, in the question and in the settings.
pub(crate) fn closing_label(closing: Closing) -> gpui::SharedString {
    match closing {
        Closing::Ask => t!("settings-closing-ask"),
        Closing::Stay => t!("settings-close-to-tray"),
        Closing::Quit => t!("settings-closing-quit"),
    }
}

impl Overlay for Confirm {
    fn open(&self, _: &Window, _: &App) -> bool {
        self.pending.is_some()
    }
}

impl Render for Confirm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(pending) = self.pending.as_ref() else {
            return div().into_any_element();
        };
        self.focus.enter(window, cx);

        let title = pending.kind.title();
        let detail = pending.kind.detail();
        let action = pending.kind.action();
        let refusal = pending.kind.refusal();

        Modal::new("confirm-remove", title)
            .focus(self.focus.handle())
            .detail(detail)
            .action(
                Button::new("cancel-confirm")
                    .ghost()
                    .label(refusal)
                    .on_click(cx.listener(|this, _, window, cx| this.decline(window, cx))),
            )
            .action(
                Button::new("apply-confirm")
                    .primary()
                    .label(action)
                    .on_click(cx.listener(|this, _, window, cx| this.apply(window, cx))),
            )
            .on_dismiss(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .on_submit(cx.listener(|this, _, window, cx| this.apply(window, cx)))
            .into_any_element()
    }
}
