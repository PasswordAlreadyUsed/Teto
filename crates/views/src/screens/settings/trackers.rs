//! The cards of the services that came after the first ones, which are all signed in to the same
//! way.

use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, SharedString, div, px};
use i18n::t;
use state::{
    Hub, ListService, Outcome, SignInKind, Toast, Toasts, open_page, sign_in_address, sign_in_kind,
    sign_in_page,
};
use ui::{Button, Field, Form, Input, Modal};

use super::SettingsView;
use super::accounts::{Offer, ProviderCard, TetoPrompt, upload_status, upload_tools};
use crate::shared::marks::ProviderMark;

/// How many services have a card here.
pub(super) const TRACKERS: usize = accounts().len();

/// The services signed in to with what is typed here, in the order of their cards.
const fn accounts() -> [ListService; 5] {
    [
        ListService::AniSearch,
        ListService::Shikimori,
        ListService::Annict,
        ListService::Hikka,
        ListService::Bangumi,
    ]
}

/// What the prompt of an account asks for. The secrets start empty, and an empty one keeps what
/// is stored.
pub(super) struct AccountFields {
    client: Entity<Input>,
    secret: Entity<Input>,
    token: Entity<Input>,
}

impl AccountFields {
    pub(super) fn new(cx: &mut Context<SettingsView>) -> Self {
        let fields = Self {
            client: cx.new(|cx| Input::new("settings-account-id", cx)),
            secret: cx.new(|cx| Input::new("settings-teto-anilist-secret-hint", cx).masked()),
            token: cx.new(|cx| Input::new("settings-account-token-hint", cx).masked()),
        };
        for field in [&fields.client, &fields.secret, &fields.token] {
            cx.observe(field, |_, _, cx| cx.notify()).detach();
        }
        fields
    }

    /// Fills them for `service`.
    pub(super) fn fill(&self, client: String, cx: &mut Context<SettingsView>) {
        let texts = [
            (&self.client, client),
            (&self.secret, String::new()),
            (&self.token, String::new()),
        ];
        for (field, text) in texts {
            field.update(cx, |input, cx| input.set_text(text, cx));
        }
    }
}

/// The button to the page of `service` where its user registers the application or makes the token.
pub(super) fn page_button(service: ListService) -> Option<Button> {
    let page = sign_in_page(service)?;
    let button = Button::new("teto-prompt-page").outline().large().w_full();
    let label = t!("settings-account-page", service = service.name());
    Some(
        button
            .label(label)
            .on_click(move |_, _, _| open_page(page, false)),
    )
}

impl SettingsView {
    /// The cards of this module, the first one at `first` of `count`.
    pub(super) fn tracker_cards(
        &self,
        first: usize,
        count: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let mut cards = Vec::with_capacity(TRACKERS);
        for service in accounts() {
            cards.push(self.account_card(service, (first + cards.len(), count), cx));
        }
        cards
    }

    fn account_card(
        &self,
        service: ListService,
        place: (usize, usize),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mark = ProviderMark::Account(service);
        let teto = self.teto.read(cx);
        let (signed_in, pending) = (teto.configured(service), teto.signing_in() == Some(service));
        let (status, alert) = match teto.token_ends_in(service).filter(|_| signed_in) {
            Some(0) => (Some(t!("settings-account-token-over")), true),
            Some(days) => (Some(t!("settings-account-token-ends", days = days)), true),
            None => upload_status(service, signed_in, cx),
        };
        let prompt = TetoPrompt::Account(service);
        let offer = match (pending, signed_in) {
            (true, _) => Offer::Cancel(self.teto_cancel_button(service.id(), cx)),
            (false, true) => Offer::Choice {
                tools: upload_tools(service, cx),
                leave: Some(self.teto_disconnect_button(service.id(), prompt, cx)),
            },
            (false, false) => Offer::SignIn(t!("settings-provider-sign-in")),
        };
        ProviderCard {
            id: format!("teto-{}", service.id()).into(),
            logo: Some(mark.logo()),
            brand: mark.brand(cx),
            active: false,
            lit: signed_in,
            stored: signed_in,
            name: mark.name(),
            status,
            alert,
            offer,
            press: (!pending).then(|| -> super::accounts::Press {
                Box::new(cx.listener(move |this, _, _, cx| this.open_teto_prompt(prompt, cx)))
            }),
            place,
        }
        .into_any_element()
    }

    /// Keeps what was typed for `service`, and says whether there was any.
    pub(super) fn store_account(
        &mut self,
        service: ListService,
        cx: &mut Context<Self>,
    ) -> Result<bool, String> {
        let read = |field: &Entity<Input>| field.read(cx).text().trim().to_owned();
        let fields = &self.account_fields;
        let (client, secret, token) = (
            read(&fields.client),
            read(&fields.secret),
            read(&fields.token),
        );
        self.teto.update(cx, |teto, cx| {
            teto.save_account(service, &client, &secret, &token, cx)
        })
    }

    fn check_account(&mut self, service: ListService, cx: &mut Context<Self>) {
        let check = self.teto.read(cx).account_check(service);
        cx.spawn(async move |_, cx| {
            let outcome = cx.background_executor().spawn(async move { check() }).await;
            cx.update(|cx| {
                let toast = match outcome {
                    Ok(name) => Toast::new(Outcome::Done, "toast-teto-validate-ok").name(name),
                    Err(key) => Toast::new(Outcome::Failed, "toast-teto-validate-failed").note(key),
                };
                Toasts::post(toast, cx);
            })
        })
        .detach();
    }

    /// The prompt the card of an account opens: how to get what it asks for, the fields, and what
    /// to do with them.
    pub(super) fn account_modal(&self, service: ListService, cx: &mut Context<Self>) -> AnyElement {
        let fields = &self.account_fields;
        let browser = sign_in_kind(service) == Some(SignInKind::Browser);
        let address = sign_in_address(service).unwrap_or_default();
        let name = service.name();
        let detail = match service {
            ListService::Hikka => t!("settings-account-hikka-detail", url = address),
            ListService::Bangumi => t!("settings-account-bangumi-detail"),
            ListService::Shikimori => t!("settings-account-shikimori-detail", url = address),
            _ if browser => t!("settings-account-app-detail", service = name, url = address),
            _ => t!("settings-account-token-detail", service = name),
        };
        let asked = match browser {
            true => vec![
                (&fields.client, t!("settings-account-id")),
                (&fields.secret, t!("settings-account-secret")),
            ],
            false => vec![(&fields.token, t!("settings-account-token"))],
        };
        let submit = move |this: &mut Self, cx: &mut Context<Self>| match browser {
            true => this.sign_in_from_prompt(cx),
            false => this.save_teto_prompt_credentials(cx),
        };
        let form = asked
            .into_iter()
            .fold(Form::new("teto-prompt-form"), |form, (field, label)| {
                form.field(Field::new(field, cx).label(label))
            })
            .on_submit(cx.listener(move |this, _, _, cx| submit(this, cx)));
        let second = |id: &'static str, label: SharedString| {
            Button::new(id).outline().large().w_full().label(label)
        };
        let actions =
            div()
                .flex()
                .flex_col()
                .gap_3()
                .pt_2()
                .child(
                    Button::new("teto-prompt-submit")
                        .primary()
                        .large()
                        .w_full()
                        .label(match browser {
                            true => t!("settings-provider-sign-in"),
                            false => t!("common-save"),
                        })
                        .on_click(cx.listener(move |this, _, _, cx| submit(this, cx))),
                )
                .children(page_button(service))
                .when(browser, |this| {
                    this.child(second("teto-prompt-save", t!("common-save")).on_click(
                        cx.listener(|this, _, _, cx| this.save_teto_prompt_credentials(cx)),
                    ))
                })
                .when(self.teto.read(cx).configured(service), |this| {
                    this.child(
                        second("teto-prompt-validate", t!("settings-account-check")).on_click(
                            cx.listener(move |this, _, _, cx| this.check_account(service, cx)),
                        ),
                    )
                });
        Modal::new(
            SharedString::from(format!("teto-prompt-{}", service.id())),
            name,
        )
        .w(px(420.))
        .close_button()
        .detail(detail)
        .child(form)
        .child(actions)
        .on_dismiss(cx.listener(|this, _, _, cx| this.close_teto_prompt(cx)))
        .into_any_element()
    }

    /// Forgets the account of `service`, with what waited to be sent to it: the next one may be
    /// someone else's.
    pub(super) fn leave_account(&mut self, service: ListService, cx: &mut Context<Self>) {
        let list = Hub::global(cx).watchlist.clone();
        list.update(cx, |list, cx| list.sign_out(service, cx));
        self.teto
            .update(cx, |teto, cx| teto.forget_account(service, cx));
        Toasts::show(Outcome::Done, "toast-teto-disconnected", cx);
    }
}
