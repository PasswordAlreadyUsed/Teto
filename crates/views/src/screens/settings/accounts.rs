use std::time::Duration;

use gpui::accesskit::{Role, Toggled};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, ClickEvent, Context, Div, ElementId, Entity, FontWeight, Hsla, MouseButton,
    Pixels, SharedString, StyleRefinement, Window, div, px, relative, svg,
};
use i18n::t;
use router::{Destination, SettingsPage, navigate};
use state::{
    Hold, Hub, ListService, Outcome, ScanScope, Toast, Toasts, UploadPause, WatchlistState,
    sign_in_kind,
};
use ui::{
    ActiveTheme as _, Button, ClippedText, Field, Form, HoverFade, Initials, LEADING, Label, Modal,
    Perch, Room, Switch, Text, Tipped as _, mix,
};

use super::rows::DashedOutline;
use super::trackers::{TRACKERS, page_button};
use super::{Group, Row, SettingsView, Slot};
use crate::shared::confirm::{Confirm, Kind};
use crate::shared::marks::ProviderMark;
use crate::shared::row_button::RowButton as _;
use crate::shared::sync_report::{SyncDialog, minutes};

/// How large the initial of the account draws over the cards.
const PROFILE: Pixels = px(64.);
/// How large a provider's mark draws on its card, and how long it takes to turn to its brand
/// colour under the pointer.
const MARK: Pixels = px(24.);
const MARK_FADE: Duration = Duration::from_millis(160);
/// How many list rows tall a provider's card stands, before an error adds to it.
const CARD_HEIGHT: f32 = 1.25;
/// How strongly the theme's primary colour takes the border of the provider in use.
const ACTIVE_EDGE: f32 = 0.55;
/// How faint the mark of a provider with no account stands on its card.
const FAINT_MARK: f32 = 0.45;
/// How large a service's mark draws in the row that opens the streaming services page, and
/// how faint it stands there while it has no account.
const STRIP_MARK: Pixels = px(16.);
const UNUSED_MARK: f32 = 0.3;
/// How many services have a card of their own on the tracking services page, before the ones of
/// [`super::trackers`].
const SERVICES: usize = 6;
/// What a row does when it is clicked.
pub(super) type Press = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// One Teto connection service, whose card opens its prompt.
#[derive(Clone, Copy)]
pub(super) enum TetoPrompt {
    Jellyfin,
    Mal,
    Anilist,
    Nautiljon,
    /// A service that is signed in to the way the later ones all are.
    Account(ListService),
}

/// One prompt's pieces: its modal id, title and detail, its fields
/// with their labels, and the save the form and button submit to.
type TetoPromptSpec = (
    &'static str,
    SharedString,
    SharedString,
    Vec<(Entity<ui::Input>, SharedString)>,
    fn(&mut SettingsView, &mut Context<SettingsView>),
);

impl SettingsView {
    pub(super) fn accounts_groups(&self) -> Vec<Group> {
        vec![Group::new("settings-group-library").rows([Slot::AccountsLink])]
    }

    /// The anime tracking services page: just the service cards.
    /// Connecting or editing a service happens in the prompt its
    /// card opens, as a streaming provider's sign-in prompt did.
    pub(super) fn accounts_page_groups(&self, _cx: &App) -> Vec<Group> {
        vec![
            Group::untitled()
                .cards(Slot::TetoCards)
                .rows([Slot::SyncMode]),
        ]
    }

    /// Whether the lists are kept in sync on their own or only when asked.
    pub(super) fn sync_mode_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let list = Hub::global(cx).watchlist.clone();
        let automatic = list.read(cx).is_automatic(cx);
        let choices = ui::TabBar::segmented(
            "sync-mode",
            [
                (true, t!("settings-sync-automatic")),
                (false, t!("settings-sync-manual")),
            ],
            automatic,
            cx.listener(move |_, automatic: &bool, _, cx| {
                let automatic = *automatic;
                list.update(cx, |list, cx| list.set_automatic(automatic, cx));
                cx.notify();
            }),
        )
        .flex_none();
        Row::tabs(t!("settings-sync-mode"), choices)
            .detail(match automatic {
                true => t!("settings-sync-automatic-detail"),
                false => t!("settings-sync-manual-detail"),
            })
            .into_any_element()
    }

    fn validate_teto_mal(&mut self, cx: &mut Context<Self>) {
        let validation = self.teto.read(cx).mal_validation();
        cx.spawn(async move |_, cx| {
            let outcome = cx
                .background_executor()
                .spawn(async move { validation() })
                .await;
            cx.update(|cx| match outcome {
                Ok(name) => Toasts::post(
                    Toast::new(Outcome::Done, "toast-teto-validate-ok").name(name),
                    cx,
                ),
                Err(error) => Toasts::post(
                    Toast::new(Outcome::Failed, "toast-teto-validate-failed").detail(error),
                    cx,
                ),
            })
        })
        .detach();
    }

    fn validate_teto_anilist(&mut self, cx: &mut Context<Self>) {
        let Some(token) = self
            .teto
            .read(cx)
            .secret(teto_core::services::anilist::ACCESS_TOKEN_SECRET)
        else {
            Toasts::post(
                Toast::new(Outcome::Failed, "toast-teto-validate-failed")
                    .detail(t!("settings-teto-anilist-missing")),
                cx,
            );
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { teto_core::services::anilist::validate(&token) })
                .await;
            let _ = this.update(cx, |_, cx| match result {
                Ok(name) => Toasts::post(
                    Toast::new(Outcome::Done, "toast-teto-validate-ok").name(name),
                    cx,
                ),
                Err(error) => Toasts::post(
                    Toast::new(Outcome::Failed, "toast-teto-validate-failed")
                        .detail(error.to_string()),
                    cx,
                ),
            });
        })
        .detach();
    }

    fn validate_teto_nautiljon(&mut self, cx: &mut Context<Self>) {
        let teto = self.teto.read(cx);
        let username = teto.secret(teto_core::services::nautiljon::USERNAME_SECRET);
        let password = teto.secret(teto_core::services::nautiljon::PASSWORD_SECRET);
        let cookies = teto.secret(teto_core::services::nautiljon::COOKIES_SECRET);
        let (Some(username), Some(password)) = (username, password) else {
            Toasts::post(
                Toast::new(Outcome::Failed, "toast-teto-validate-failed")
                    .detail(t!("settings-teto-nautiljon-missing")),
                cx,
            );
            return;
        };
        let teto_entity = self.teto.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    // asked for by hand, even after the site refused something
                    teto_core::services::nautiljon::resume();
                    teto_core::services::nautiljon::restore_or_login(
                        cookies.as_deref(),
                        &username,
                        &password,
                    )
                })
                .await;
            let _ = this.update(cx, |_, cx| match result {
                Ok((user, jar)) => {
                    teto_entity.update(cx, |teto, _cx| {
                        let _ =
                            teto.store_secret(teto_core::services::nautiljon::COOKIES_SECRET, &jar);
                    });
                    Toasts::post(
                        Toast::new(Outcome::Done, "toast-teto-validate-ok").name(user),
                        cx,
                    );
                }
                Err(error) => {
                    Toasts::post(
                        Toast::new(Outcome::Failed, "toast-teto-validate-failed")
                            .detail(error.to_string()),
                        cx,
                    );
                }
            });
        })
        .detach();
    }

    /// Opens one service's connection prompt, prefilled from the
    /// vault and settings as the page fields are: addresses and
    /// client ids filled, secrets blank so an empty save keeps them.
    pub(super) fn open_teto_prompt(&mut self, service: TetoPrompt, cx: &mut Context<Self>) {
        let set = |field: &Entity<ui::Input>, text: String, cx: &mut Context<Self>| {
            field.update(cx, |input, cx| input.set_text(text, cx));
        };
        match service {
            TetoPrompt::Jellyfin => {
                let settings = self.teto.read(cx).jellyfin_settings().clone();
                set(&self.teto_prompt_url, settings.server_url, cx);
                set(&self.teto_prompt_user, settings.user_filter, cx);
                set(&self.teto_prompt_key, String::new(), cx);
            }
            TetoPrompt::Mal => {
                set(&self.teto_prompt_mal_secret, String::new(), cx);
                let teto = self.teto.read(cx);
                set(
                    &self.teto_prompt_mal_id,
                    teto.secret(teto_core::services::mal::CLIENT_ID_SECRET)
                        .unwrap_or_default(),
                    cx,
                );
                set(&self.teto_prompt_mal_token, String::new(), cx);
            }
            TetoPrompt::Anilist => {
                let teto = self.teto.read(cx);
                set(
                    &self.teto_prompt_anilist_id,
                    teto.secret(teto_core::services::anilist::CLIENT_ID_SECRET)
                        .unwrap_or_default(),
                    cx,
                );
                set(&self.teto_prompt_anilist_secret, String::new(), cx);
                set(&self.teto_prompt_anilist_token, String::new(), cx);
            }
            TetoPrompt::Nautiljon => {
                let teto = self.teto.read(cx);
                set(
                    &self.teto_prompt_naut_user,
                    teto.secret(teto_core::services::nautiljon::USERNAME_SECRET)
                        .unwrap_or_default(),
                    cx,
                );
                set(&self.teto_prompt_naut_pass, String::new(), cx);
            }
            TetoPrompt::Account(service) => {
                let client = self.teto.read(cx).account_client(service);
                self.account_fields.fill(client.unwrap_or_default(), cx);
            }
        }
        self.teto_prompt = Some(service);
        cx.notify();
    }

    /// Closes the Teto connection prompt without saving.
    pub(super) fn close_teto_prompt(&mut self, cx: &mut Context<Self>) {
        self.teto_prompt = None;
        cx.notify();
    }

    /// The service cards, then the user's own tracking sites and the card that adds one.
    ///
    /// One card per Teto connection service, drawn like a streaming
    /// provider's card was, with its two states: no connection, and
    /// no status text, while it is signed out; "Signed in" once its
    /// credentials are stored, or "In use" for Jellyfin while it
    /// polls (no server address). The offer at the end is Sign in while signed out, and
    /// the disconnect button on hover once signed in. Pressing a
    /// card opens that service's connection prompt, as a provider
    /// card opened its sign-in prompt.
    pub(super) fn teto_service_cards(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let pending = self.teto.read(cx).signing_in();
        let (jellyfin_ready, jellyfin_status, mal, anilist, nautiljon) = {
            let teto = self.teto.read(cx);
            let ready = teto.jellyfin_ready();
            // No status while unconfigured, as a provider card with
            // no account shows none: just its name and Sign in. While
            // connected it reads "In use", without the server address.
            let status = ready.then(|| t!("settings-provider-current"));
            (
                ready,
                status,
                teto.mal_configured(),
                teto.anilist_configured(),
                teto.nautiljon_configured(),
            )
        };
        let own = SERVICES + TRACKERS;
        let count = own + self.teto.read(cx).sites().len();
        let trackers = self.tracker_cards(SERVICES, count, cx);
        let sites = self.site_cards(own, count, cx);
        let offline = self.offline_card((5, count), cx);
        let players = self.players_card((1, count), cx);
        let mal_upload = upload_tools(ListService::MyAnimeList, cx);
        let anilist_upload = upload_tools(ListService::AniList, cx);
        let nautiljon_upload = upload_tools(ListService::Nautiljon, cx);
        let nautiljon_pace = self.pace_button(cx);
        let (mal_status, mal_alert) = upload_status(ListService::MyAnimeList, mal, cx);
        let (anilist_status, anilist_alert) = upload_status(ListService::AniList, anilist, cx);
        let (nautiljon_status, nautiljon_alert) =
            upload_status(ListService::Nautiljon, nautiljon, cx);
        // it detects what is watched, as the media players do: the others only hold lists
        let jellyfin_scan = self.scan_button(ScanScope::Jellyfin, cx);
        let jellyfin_leave = self.teto_disconnect_button("jellyfin", TetoPrompt::Jellyfin, cx);
        let mal_leave = self.teto_disconnect_button("mal", TetoPrompt::Mal, cx);
        let anilist_leave = self.teto_disconnect_button("anilist", TetoPrompt::Anilist, cx);
        let nautiljon_leave = self.teto_disconnect_button("nautiljon", TetoPrompt::Nautiljon, cx);
        // built ahead of `open`, which holds `cx` for as long as the cards are offered
        let mal_cancel =
            (pending == Some(ListService::MyAnimeList)).then(|| self.teto_cancel_button("mal", cx));
        let anilist_cancel =
            (pending == Some(ListService::AniList)).then(|| self.teto_cancel_button("anilist", cx));
        let open = |service: TetoPrompt| -> Press {
            Box::new(cx.listener(move |this, _, _, cx| this.open_teto_prompt(service, cx)))
        };
        let card_offer =
            |configured: bool, leave: AnyElement, service: TetoPrompt| -> (Offer, Option<Press>) {
                match configured {
                    true => (
                        Offer::Choice {
                            tools: Vec::new(),
                            leave: Some(leave),
                        },
                        Some(open(service)),
                    ),
                    false => (
                        Offer::SignIn(t!("settings-provider-sign-in")),
                        Some(open(service)),
                    ),
                }
            };

        let (mut jellyfin_offer, jellyfin_press) =
            card_offer(jellyfin_ready, jellyfin_leave, TetoPrompt::Jellyfin);
        if let Offer::Choice { tools, .. } = &mut jellyfin_offer {
            tools.push(jellyfin_scan);
        }
        let jellyfin = ProviderCard {
            id: "teto-jellyfin".into(),
            logo: Some(ProviderMark::Jellyfin.logo()),
            brand: ProviderMark::Jellyfin.brand(cx),
            active: jellyfin_ready,
            lit: false,
            stored: jellyfin_ready,
            name: t!("settings-teto-jellyfin"),
            status: jellyfin_status,
            alert: false,
            offer: jellyfin_offer,
            press: jellyfin_press,
            place: (0, count),
        };
        let (mut mal_offer, mal_press) = match mal_cancel {
            Some(cancel) => (Offer::Cancel(cancel), None),
            None => card_offer(mal, mal_leave, TetoPrompt::Mal),
        };
        if let Offer::Choice { tools, .. } = &mut mal_offer {
            tools.extend(mal_upload);
        }
        let myanimelist = ProviderCard {
            id: "teto-mal".into(),
            logo: Some(ProviderMark::MyAnimeList.logo()),
            brand: ProviderMark::MyAnimeList.brand(cx),
            active: false,
            lit: mal,
            stored: mal,
            name: t!("settings-teto-mal"),
            status: mal_status,
            alert: mal_alert,
            offer: mal_offer,
            press: mal_press,
            place: (2, count),
        };
        let (mut anilist_offer, anilist_press) = match anilist_cancel {
            Some(cancel) => (Offer::Cancel(cancel), None),
            None => card_offer(anilist, anilist_leave, TetoPrompt::Anilist),
        };
        if let Offer::Choice { tools, .. } = &mut anilist_offer {
            tools.extend(anilist_upload);
        }
        let anilist = ProviderCard {
            id: "teto-anilist".into(),
            logo: Some(ProviderMark::AniList.logo()),
            brand: ProviderMark::AniList.brand(cx),
            active: false,
            lit: anilist,
            stored: anilist,
            name: t!("settings-teto-anilist"),
            status: anilist_status,
            alert: anilist_alert,
            offer: anilist_offer,
            press: anilist_press,
            place: (3, count),
        };
        let (mut nautiljon_offer, nautiljon_press) =
            card_offer(nautiljon, nautiljon_leave, TetoPrompt::Nautiljon);
        if let Offer::Choice { tools, .. } = &mut nautiljon_offer {
            tools.push(nautiljon_pace);
            tools.extend(nautiljon_upload);
        }
        let nautiljon = ProviderCard {
            id: "teto-nautiljon".into(),
            logo: Some("icons/nautiljon.svg"),
            brand: theme.primary,
            active: false,
            lit: nautiljon,
            stored: nautiljon,
            name: t!("settings-teto-nautiljon"),
            status: nautiljon_status,
            alert: nautiljon_alert,
            offer: nautiljon_offer,
            press: nautiljon_press,
            place: (4, count),
        };

        let columns = match super::Layout::of(window, cx).room() {
            Room::Tight => 1,
            _ => 2,
        };
        div()
            .grid()
            .grid_cols(columns)
            .gap_2()
            .children([
                jellyfin.into_any_element(),
                players,
                myanimelist.into_any_element(),
                anilist.into_any_element(),
                nautiljon.into_any_element(),
                offline,
            ])
            .children(trackers)
            .children(sites)
            .into_any_element()
    }

    /// The Offline service: the list kept on this computer, always there since it needs no
    /// account. Its click opens the list, and its switch chooses whether watched episodes move
    /// it forward.
    fn offline_card(&self, place: (usize, usize), cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let list = Hub::global(cx).watchlist.clone();
        let read = list.read(cx);
        let recording = read.recording();
        let failed = matches!(read.state(), WatchlistState::Failed(_));
        let status = match failed {
            true => t!("watchlist-not-loaded"),
            false => t!("count-anime", count = read.entries().len()),
        };
        let switch = Switch::new("teto-offline-recording", recording)
            .name(t!("settings-offline-recording"))
            .on_click(move |_, _, cx| {
                list.update(cx, |list, cx| list.set_recording(!recording, cx));
            });
        ProviderCard {
            id: "teto-offline".into(),
            logo: Some(crate::screens::watchlist::WATCHLIST_ICON),
            brand: theme.primary,
            active: recording && !failed,
            lit: false,
            stored: true,
            name: t!("settings-offline"),
            status: Some(status),
            alert: failed,
            offer: Offer::Choice {
                tools: vec![switch_tool(switch, Some("settings-offline-recording"))],
                leave: None,
            },
            press: Some(Box::new(|_, _, cx| navigate(Destination::Watchlist, cx))),
            place,
        }
        .into_any_element()
    }

    /// Saves the Jellyfin prompt into `state::Teto`, like the page
    /// fields do, then closes the prompt on success.
    fn save_teto_prompt_jellyfin(&mut self, cx: &mut Context<Self>) {
        let url = self.teto_prompt_url.read(cx).text().trim().to_owned();
        let user = self.teto_prompt_user.read(cx).text().trim().to_owned();
        let key = self.teto_prompt_key.read(cx).text().trim().to_owned();
        let teto = self.teto.clone();
        let saved = teto.update(cx, |teto, cx| {
            let mut settings = teto.jellyfin_settings().clone();
            settings.enabled = true;
            settings.server_url = url;
            settings.user_filter = user;
            let key = (!key.is_empty()).then_some(key.as_str());
            teto.save_jellyfin(settings, key, cx)
        });
        match saved {
            Ok(()) => {
                Toasts::show(Outcome::Done, "toast-teto-jellyfin-saved", cx);
                self.teto_prompt = None;
            }
            Err(error) => {
                Toasts::post(
                    Toast::new(Outcome::Failed, "toast-teto-validate-failed").detail(error),
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// Writes the credential prompt's typed values to the vault (blank
    /// fields keep the stored value) and says whether there was any.
    fn store_teto_prompt_fields(&mut self, cx: &mut Context<Self>) -> Result<bool, String> {
        if let Some(TetoPrompt::Account(service)) = self.teto_prompt {
            return self.store_account(service, cx);
        }
        let pairs: Vec<(Entity<ui::Input>, &'static str)> = match self.teto_prompt {
            Some(TetoPrompt::Mal) => vec![
                (
                    self.teto_prompt_mal_id.clone(),
                    teto_core::services::mal::CLIENT_ID_SECRET,
                ),
                (
                    self.teto_prompt_mal_secret.clone(),
                    teto_core::services::mal::CLIENT_SECRET_SECRET,
                ),
                (
                    self.teto_prompt_mal_token.clone(),
                    teto_core::services::mal::ACCESS_TOKEN_SECRET,
                ),
            ],
            Some(TetoPrompt::Anilist) => vec![
                (
                    self.teto_prompt_anilist_id.clone(),
                    teto_core::services::anilist::CLIENT_ID_SECRET,
                ),
                (
                    self.teto_prompt_anilist_secret.clone(),
                    teto_core::services::anilist::CLIENT_SECRET_SECRET,
                ),
                (
                    self.teto_prompt_anilist_token.clone(),
                    teto_core::services::anilist::ACCESS_TOKEN_SECRET,
                ),
            ],
            Some(TetoPrompt::Nautiljon) => vec![
                (
                    self.teto_prompt_naut_user.clone(),
                    teto_core::services::nautiljon::USERNAME_SECRET,
                ),
                (
                    self.teto_prompt_naut_pass.clone(),
                    teto_core::services::nautiljon::PASSWORD_SECRET,
                ),
            ],
            _ => Vec::new(),
        };
        let teto = self.teto.read(cx);
        let mut stored_any = false;
        for (field, key) in pairs {
            let value = field.read(cx).text().trim().to_owned();
            if value.is_empty() {
                continue;
            }
            teto.store_secret(key, &value)?;
            // a pasted token replaces the whole set a sign-in kept
            if key == teto_core::services::mal::ACCESS_TOKEN_SECRET {
                teto.store_secret(teto_core::services::mal::REFRESH_TOKEN_SECRET, "")?;
                teto.store_secret(teto_core::services::mal::EXPIRES_AT_SECRET, "")?;
            }
            // and the session of an account does not go with the name of another
            if key == teto_core::services::nautiljon::USERNAME_SECRET {
                teto.store_secret(teto_core::services::nautiljon::COOKIES_SECRET, "")?;
            }
            stored_any = true;
        }
        Ok(stored_any)
    }

    /// Saves the credential prompt, then closes it on success.
    pub(super) fn save_teto_prompt_credentials(&mut self, cx: &mut Context<Self>) {
        match self.store_teto_prompt_fields(cx) {
            Ok(stored) => {
                match stored {
                    true => Toasts::show(Outcome::Done, "toast-teto-secret-saved", cx),
                    false => Toasts::show(Outcome::Info, "toast-teto-secret-kept", cx),
                }
                self.teto_prompt = None;
                self.teto.update(cx, |_, cx| cx.notify());
            }
            Err(error) => {
                Toasts::post(
                    Toast::new(Outcome::Failed, "toast-teto-validate-failed").detail(error),
                    cx,
                );
            }
        }
        cx.notify();
    }

    /// The prompt's Sign in: keeps what was typed, closes the prompt and
    /// hands over to the browser. The card offers Cancel until it returns.
    pub(super) fn sign_in_from_prompt(&mut self, cx: &mut Context<Self>) {
        let service = match self.teto_prompt {
            Some(TetoPrompt::Mal) => ListService::MyAnimeList,
            Some(TetoPrompt::Anilist) => ListService::AniList,
            Some(TetoPrompt::Account(service)) => service,
            _ => return,
        };
        if let Err(error) = self.store_teto_prompt_fields(cx) {
            Toasts::post(
                Toast::new(Outcome::Failed, "toast-teto-signin-failed").detail(error),
                cx,
            );
            return;
        }
        self.teto_prompt = None;
        self.teto.update(cx, |teto, cx| teto.sign_in(service, cx));
        Toasts::show(Outcome::Info, "toast-teto-signin-opened", cx);
        cx.notify();
    }

    /// The connection prompt one service's card opens: its fields in
    /// a form, a primary Save, and its secondary actions (Authorize
    /// for AniList, Validate/Restore for the tracking services).
    pub(super) fn teto_prompt_modal(
        &self,
        service: TetoPrompt,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (id, title, detail, fields, save): TetoPromptSpec = match service {
            TetoPrompt::Jellyfin => (
                "teto-prompt-jellyfin",
                t!("settings-teto-jellyfin"),
                t!("settings-teto-jellyfin-url-detail"),
                vec![
                    (
                        self.teto_prompt_url.clone(),
                        t!("settings-teto-jellyfin-url"),
                    ),
                    (
                        self.teto_prompt_user.clone(),
                        t!("settings-teto-jellyfin-user"),
                    ),
                    (
                        self.teto_prompt_key.clone(),
                        t!("settings-teto-jellyfin-key"),
                    ),
                ],
                SettingsView::save_teto_prompt_jellyfin,
            ),
            TetoPrompt::Mal => (
                "teto-prompt-mal",
                t!("settings-teto-mal"),
                t!("settings-teto-mal-id-detail"),
                vec![
                    (self.teto_prompt_mal_id.clone(), t!("settings-teto-mal-id")),
                    (
                        self.teto_prompt_mal_secret.clone(),
                        t!("settings-teto-mal-secret"),
                    ),
                    (
                        self.teto_prompt_mal_token.clone(),
                        t!("settings-teto-mal-token"),
                    ),
                ],
                SettingsView::sign_in_from_prompt,
            ),
            TetoPrompt::Anilist => (
                "teto-prompt-anilist",
                t!("settings-teto-anilist"),
                t!("settings-teto-anilist-id-detail"),
                vec![
                    (
                        self.teto_prompt_anilist_id.clone(),
                        t!("settings-teto-anilist-id"),
                    ),
                    (
                        self.teto_prompt_anilist_secret.clone(),
                        t!("settings-teto-anilist-secret"),
                    ),
                    (
                        self.teto_prompt_anilist_token.clone(),
                        t!("settings-teto-anilist-token"),
                    ),
                ],
                SettingsView::sign_in_from_prompt,
            ),
            TetoPrompt::Nautiljon => (
                "teto-prompt-nautiljon",
                t!("settings-teto-nautiljon"),
                t!("settings-teto-nautiljon-user-detail"),
                vec![
                    (
                        self.teto_prompt_naut_user.clone(),
                        t!("settings-teto-nautiljon-user"),
                    ),
                    (
                        self.teto_prompt_naut_pass.clone(),
                        t!("settings-teto-nautiljon-pass"),
                    ),
                ],
                SettingsView::save_teto_prompt_credentials,
            ),
            TetoPrompt::Account(service) => return self.account_modal(service, cx),
        };

        let mut form = Form::new("teto-prompt-form");
        for (field, label) in fields {
            form = form.field(Field::new(&field, cx).label(label));
        }
        let form = form.on_submit(cx.listener(move |this, _, _, cx| save(this, cx)));

        let browser = matches!(service, TetoPrompt::Mal | TetoPrompt::Anilist);
        let mut actions = div().flex().flex_col().gap_3().pt_2().child(
            Button::new("teto-prompt-submit")
                .primary()
                .large()
                .w_full()
                .label(match browser {
                    true => t!("settings-provider-sign-in"),
                    false => t!("common-save"),
                })
                .on_click(cx.listener(move |this, _, _, cx| save(this, cx))),
        );
        let page = match service {
            TetoPrompt::Mal => Some(ListService::MyAnimeList),
            TetoPrompt::Anilist => Some(ListService::AniList),
            _ => None,
        };
        actions = actions.children(page.and_then(page_button));
        if browser {
            actions = actions.child(
                Button::new("teto-prompt-save")
                    .outline()
                    .large()
                    .w_full()
                    .label(t!("common-save"))
                    .on_click(cx.listener(|this, _, _, cx| this.save_teto_prompt_credentials(cx))),
            );
        }
        actions = match service {
            TetoPrompt::Jellyfin | TetoPrompt::Account(_) => actions,
            TetoPrompt::Mal => actions.child(
                Button::new("teto-prompt-validate-mal")
                    .outline()
                    .large()
                    .w_full()
                    .label(t!("settings-teto-validate-mal"))
                    .on_click(cx.listener(|this, _, _, cx| this.validate_teto_mal(cx))),
            ),
            TetoPrompt::Anilist => actions.child(
                Button::new("teto-prompt-validate-anilist")
                    .outline()
                    .large()
                    .w_full()
                    .label(t!("settings-teto-validate-anilist"))
                    .on_click(cx.listener(|this, _, _, cx| this.validate_teto_anilist(cx))),
            ),
            TetoPrompt::Nautiljon => actions.child(
                Button::new("teto-prompt-validate-nautiljon")
                    .outline()
                    .large()
                    .w_full()
                    .label(t!("settings-teto-validate-nautiljon"))
                    .on_click(cx.listener(|this, _, _, cx| this.validate_teto_nautiljon(cx))),
            ),
        };

        Modal::new(id, title)
            .w(px(420.))
            .close_button()
            .detail(detail)
            .child(form)
            .child(actions)
            .on_dismiss(cx.listener(|this, _, _, cx| this.close_teto_prompt(cx)))
            .into_any_element()
    }

    /// The button that disconnects one Teto service, drawn like a
    /// provider card's sign-out button: a quiet arrow at the card's
    /// end, shown on hover (and always on the active card).
    pub(super) fn teto_disconnect_button(
        &self,
        id: &'static str,
        service: TetoPrompt,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();

        Button::new(SharedString::from(format!("teto-disconnect-{id}")))
            .ghost()
            .icon("icons/log-out.svg")
            .tooltip("settings-teto-disconnect")
            .tint(theme.muted_foreground)
            .size(theme.metrics.control_small)
            .px_0()
            .on_click(cx.listener(move |this, _, _, cx| this.disconnect_teto_service(service, cx)))
            .into_any_element()
    }

    /// A pending card's Cancel, like a provider card's while its sign-in runs.
    pub(super) fn teto_cancel_button(
        &self,
        id: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        Button::new(SharedString::from(format!("teto-cancel-{id}")))
            .label(t!("common-cancel"))
            .small()
            .outline()
            .on_click(cx.listener(|this, _, _, cx| {
                this.teto.update(cx, |teto, cx| teto.cancel_sign_in(cx));
                cx.notify();
            }))
            .into_any_element()
    }

    /// Disconnects one service: Jellyfin is disabled and its key forgotten, the
    /// tracking services lose every vault secret they kept.
    fn disconnect_teto_service(&mut self, service: TetoPrompt, cx: &mut Context<Self>) {
        match service {
            TetoPrompt::Jellyfin => {
                let teto = self.teto.clone();
                let saved = teto.update(cx, |teto, cx| {
                    let mut settings = teto.jellyfin_settings().clone();
                    settings.enabled = false;
                    teto.save_jellyfin(settings, Some(""), cx)
                });
                match saved {
                    Ok(()) => Toasts::show(Outcome::Done, "toast-teto-disconnected", cx),
                    Err(error) => {
                        Toasts::post(
                            Toast::new(Outcome::Failed, "toast-teto-validate-failed").detail(error),
                            cx,
                        );
                    }
                }
            }
            TetoPrompt::Account(service) => self.leave_account(service, cx),
            TetoPrompt::Mal | TetoPrompt::Anilist | TetoPrompt::Nautiljon => {
                let keys: &[&str] = match service {
                    TetoPrompt::Mal => &[
                        teto_core::services::mal::CLIENT_ID_SECRET,
                        teto_core::services::mal::CLIENT_SECRET_SECRET,
                        teto_core::services::mal::ACCESS_TOKEN_SECRET,
                        teto_core::services::mal::REFRESH_TOKEN_SECRET,
                        teto_core::services::mal::EXPIRES_AT_SECRET,
                    ],
                    TetoPrompt::Anilist => &[
                        teto_core::services::anilist::CLIENT_ID_SECRET,
                        teto_core::services::anilist::CLIENT_SECRET_SECRET,
                        teto_core::services::anilist::ACCESS_TOKEN_SECRET,
                    ],
                    TetoPrompt::Nautiljon => &[
                        teto_core::services::nautiljon::USERNAME_SECRET,
                        teto_core::services::nautiljon::PASSWORD_SECRET,
                        teto_core::services::nautiljon::COOKIES_SECRET,
                    ],
                    TetoPrompt::Jellyfin | TetoPrompt::Account(_) => &[],
                };
                // what waited was for this account, and the next one may be someone else's
                let uploads = match service {
                    TetoPrompt::Mal => Some(ListService::MyAnimeList),
                    TetoPrompt::Anilist => Some(ListService::AniList),
                    TetoPrompt::Nautiljon => Some(ListService::Nautiljon),
                    TetoPrompt::Jellyfin | TetoPrompt::Account(_) => None,
                };
                if let Some(service) = uploads {
                    let list = Hub::global(cx).watchlist.clone();
                    list.update(cx, |list, cx| list.sign_out(service, cx));
                }
                let teto = self.teto.read(cx);
                for key in keys {
                    let _ = teto.store_secret(key, "");
                }
                Toasts::show(Outcome::Done, "toast-teto-disconnected", cx);
            }
        }
        self.teto.update(cx, |_, cx| cx.notify());
        cx.notify();
    }

    /// The row that opens the anime tracking services page. It ends in the mark of every
    /// Teto connection: configured services in the foreground, the rest faint. The services with
    /// a [`ProviderMark::Account`] only show once they have an account. Screen
    /// readers hear what is watched now, or that nothing is detected yet.
    pub(super) fn accounts_link_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let teto = self.teto.read(cx);
        let faint = theme.muted_foreground.opacity(UNUSED_MARK);
        let services = [
            ("icons/jellyfin.svg", teto.jellyfin_ready()),
            ("icons/mal.svg", teto.mal_configured()),
            ("icons/anilist.svg", teto.anilist_configured()),
            ("icons/nautiljon.svg", teto.nautiljon_configured()),
        ];
        let accounts = ListService::ALL
            .into_iter()
            .filter(|service| sign_in_kind(*service).is_some() && teto.configured(*service))
            .map(|service| (ProviderMark::Account(service).logo(), true));
        let marks = services
            .into_iter()
            .chain(accounts)
            .map(|(logo, configured)| {
                svg()
                    .path(icons::path(logo))
                    .size(STRIP_MARK)
                    .flex_none()
                    .text_color(match configured {
                        true => theme.foreground,
                        false => faint,
                    })
            })
            .collect::<Vec<_>>();
        let current = match teto.now_watching() {
            Some(seen) => t!(
                "settings-teto-now",
                series = seen.now.series.as_str(),
                season = seen.now.season,
                episode = seen.now.episode,
            ),
            None => t!("settings-teto-nothing"),
        };

        Button::new("accounts")
            .label(t!("settings-accounts"))
            .drill(cx)
            .aside(div().flex().items_center().gap_2().children(marks))
            .aria_description(current)
            .on_click(|_, _, cx| navigate(Destination::Settings(SettingsPage::Accounts), cx))
            .into_any_element()
    }

    /// Who is watched, over how many services are connected.
    pub(super) fn profile(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        let (connected, account) = self.teto.read(cx).connections();
        let name = account.map_or_else(|| t!("account-local"), SharedString::from);
        let services = match connected.is_empty() {
            true => t!("settings-profile-offline"),
            false => connected
                .iter()
                .filter_map(|slug| ProviderMark::of(slug))
                .map(|mark| mark.name().to_string())
                .collect::<Vec<_>>()
                .join(", ")
                .into(),
        };

        div()
            .flex()
            .items_center()
            .gap_4()
            .child(Initials::new(name.clone(), PROFILE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .min_w_0()
                    .child(
                        Label::new(name)
                            .spoken("settings-profile-name")
                            .text_size(theme.text(Text::Large))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        div()
                            .id("settings-profile-account")
                            .role(Role::Label)
                            .aria_value(services.clone())
                            .child(ClippedText::new("account", services))
                            .min_w_0()
                            .truncate()
                            .text_color(theme.muted_foreground)
                            .text_size(theme.text(Text::Small)),
                    ),
            )
    }

    /// Closes the dialog that is up, the way clicking outside it does. Returns false when no
    /// dialog was up.
    pub(super) fn close_dialog(&mut self, cx: &mut Context<Self>) -> bool {
        if self.deleting_theme.is_some() {
            self.close_theme_delete(cx);
            return true;
        }
        let closed = self.teto_prompt.take().is_some()
            || self.site_prompt.take().is_some()
            || self.removing_site.take().is_some()
            || self.scan_prompt.take().is_some()
            || self.players_prompt.take().is_some()
            || std::mem::take(&mut self.pace_prompt);
        if closed {
            cx.notify();
        }
        closed
    }
}

/// What a service card ends with.
pub(super) enum Offer {
    /// The card is a choice between accounts. The sign out button shows on hover when there is
    /// an account to leave, and the `tools` after it always show, at the card's very end.
    Choice {
        tools: Vec<AnyElement>,
        leave: Option<AnyElement>,
    },
    /// A quiet word, as "Sign in", for a service with no account yet. The card's own click
    /// answers it.
    SignIn(SharedString),
    /// The button that stops a sign-in in flight.
    Cancel(AnyElement),
}

/// One service as a card: its mark when it has one, the name over a muted status, and the
/// `offer` at the end. The service in use
/// (`active`) has its mark in its `brand` colour, and its status and border in the theme's
/// primary colour. One with an account (`stored`) shares its secondary fill with a muted mark,
/// and one without has only a dashed outline and a faint mark. Under the pointer the mark warms to its colour and the fill
/// lightens. The sign out button keeps a slot of its own, shown on hover and always on the
/// active card, so nothing moves as it comes and goes. A status that reports trouble (`alert`) is
/// red. Screen readers hear the
/// card as one node named after the service, a radio button for an account to switch to, a
/// button for one to sign in to and a group around controls of its own, with the status and
/// hint as its description.
#[derive(IntoElement)]
pub(super) struct ProviderCard {
    pub(super) id: SharedString,
    pub(super) logo: Option<&'static str>,
    pub(super) brand: Hsla,
    pub(super) active: bool,
    /// Whether the mark shows in its `brand` colour without the service being the one in use,
    /// as a connected tracker's does.
    pub(super) lit: bool,
    pub(super) stored: bool,
    pub(super) name: SharedString,
    pub(super) status: Option<SharedString>,
    pub(super) alert: bool,
    pub(super) offer: Offer,
    pub(super) press: Option<Press>,
    /// The card's index in the list and the list's length.
    pub(super) place: (usize, usize),
}

impl RenderOnce for ProviderCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ProviderCard {
            id,
            logo,
            brand,
            active,
            lit,
            stored,
            name,
            status,
            alert,
            offer,
            press,
            place: (position, count),
        } = self;
        let theme = *cx.theme();
        let role = match offer {
            Offer::Choice { ref tools, .. } if tools.is_empty() => Role::RadioButton,
            Offer::Choice { .. } => Role::Group,
            Offer::SignIn(_) => Role::Button,
            Offer::Cancel(_) => Role::Group,
        };
        let hint = match &offer {
            Offer::SignIn(hint) => Some(hint.clone()),
            _ => None,
        };
        let description = status
            .iter()
            .chain(hint.iter())
            .map(|part| part.to_string())
            .collect::<Vec<_>>()
            .join(", ");
        let fade = window.use_keyed_state((ElementId::from(id.clone()), "mark"), cx, |_, _| {
            HoverFade::new(MARK_FADE)
        });
        let hover = fade.update(cx, |fade, cx| fade.level(window, cx));
        let hover = match press.is_some() {
            true => hover,
            false => 0.,
        };
        let rest = match stored {
            true => theme.muted_foreground,
            false => theme.muted_foreground.opacity(FAINT_MARK),
        };
        let mark = match active || lit {
            true => brand,
            false => mix(rest, brand, hover),
        };
        let (fill, edge) = match (active, stored) {
            (true, _) => (theme.secondary, theme.primary.opacity(ACTIVE_EDGE)),
            (false, true) => (mix(theme.secondary, theme.muted, hover), theme.border),
            (false, false) => (theme.secondary.opacity(hover), theme.border),
        };
        let trailing = match offer {
            Offer::Choice { tools, leave } => div()
                .flex()
                .items_center()
                .child(
                    div()
                        .flex()
                        .justify_center()
                        .w(theme.metrics.control_small)
                        .opacity(match active {
                            true => 1.,
                            false => hover,
                        })
                        .children(leave.filter(|_| active || hover > 0.)),
                )
                .children(tools)
                .into_any_element(),
            Offer::SignIn(hint) => div()
                .text_size(theme.text(Text::Label))
                .text_color(mix(theme.muted_foreground, theme.foreground, hover))
                .child(hint)
                .into_any_element(),
            Offer::Cancel(control) => control,
        };

        div()
            .id(id)
            .role(role)
            .aria_label(name.clone())
            .when(role == Role::RadioButton, |this| {
                this.aria_toggled(Toggled::from(active))
            })
            .when(!description.is_empty(), |this| {
                this.aria_description(description)
            })
            .aria_position_in_set(position + 1)
            .aria_size_of_set(count)
            .flex()
            .flex_col()
            .justify_center()
            .min_h(theme.metrics.list_row * CARD_HEIGHT)
            .px_5()
            .relative()
            .rounded(theme.radius)
            // a card with no account keeps its border's room, drawn as an outline of long
            // dashes instead
            .border_1()
            .border_color(match stored {
                true => edge,
                false => edge.opacity(0.),
            })
            .when(!stored, |this| {
                this.child(DashedOutline::new(edge, theme.radius))
            })
            .bg(fill)
            .on_hover(move |hovered, window, cx| {
                fade.update(cx, |fade, _| fade.set(*hovered));
                window.refresh();
            })
            .when_some(press, |this, press| {
                this.cursor_pointer()
                    .on_click(move |event, window, cx| press(event, window, cx))
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .children(logo.map(|logo| {
                        svg()
                            .path(icons::path(logo))
                            .flex_none()
                            .size(MARK)
                            .text_color(mark)
                    }))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .line_height(relative(LEADING))
                                    .text_size(theme.text(Text::Body))
                                    .font_weight(FontWeight::MEDIUM)
                                    .when(!stored && !active, |this| {
                                        this.text_color(mix(
                                            theme.muted_foreground,
                                            theme.foreground,
                                            hover,
                                        ))
                                    })
                                    .child(ClippedText::new("name", name)),
                            )
                            .children(status.map(|status| {
                                div()
                                    .truncate()
                                    .line_height(relative(LEADING))
                                    .text_size(theme.text(Text::Small))
                                    .text_color(match (alert, active) {
                                        (true, _) => theme.status_error,
                                        (false, true) => theme.primary,
                                        (false, false) => theme.muted_foreground,
                                    })
                                    .child(ClippedText::new("status", status))
                            })),
                    )
                    .child(div().flex().flex_none().items_center().child(trailing)),
            )
    }
}

/// The card that adds one more to a list of service cards: a plus in the middle of a card with
/// no account, which draws no words and so speaks its `name` to screen readers.
#[derive(IntoElement)]
pub(super) struct AddCard {
    base: Div,
    id: SharedString,
    name: SharedString,
    press: Option<Press>,
}

impl AddCard {
    pub(super) fn new(id: impl Into<SharedString>, name: impl Into<SharedString>) -> Self {
        Self {
            base: div(),
            id: id.into(),
            name: name.into(),
            press: None,
        }
    }

    pub(super) fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.press = Some(Box::new(handler));
        self
    }
}

impl Styled for AddCard {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl RenderOnce for AddCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self {
            mut base,
            id,
            name,
            press,
        } = self;
        let overrides = std::mem::take(base.style());
        let theme = *cx.theme();
        let fade = window.use_keyed_state((ElementId::from(id.clone()), "mark"), cx, |_, _| {
            HoverFade::new(MARK_FADE)
        });
        let hover = fade.update(cx, |fade, cx| fade.level(window, cx));

        let mut card = base
            .id(id)
            .role(Role::Button)
            .aria_label(name)
            .flex()
            .items_center()
            .justify_center()
            .min_h(theme.metrics.list_row * CARD_HEIGHT)
            .relative()
            .rounded(theme.radius)
            // the outline of dashes takes the place of a border, whose room is kept
            .border_1()
            .border_color(theme.border.opacity(0.))
            .child(DashedOutline::new(theme.border, theme.radius))
            .bg(theme.secondary.opacity(hover))
            .on_hover(move |hovered, window, cx| {
                fade.update(cx, |fade, _| fade.set(*hovered));
                window.refresh();
            })
            .when_some(press, |this, press| {
                this.cursor_pointer()
                    .on_click(move |event, window, cx| press(event, window, cx))
            })
            .child(
                svg()
                    .path(icons::path("icons/plus.svg"))
                    .flex_none()
                    .size(MARK)
                    .text_color(mix(theme.muted_foreground, theme.foreground, hover)),
            );
        card.style().refine(&overrides);
        card
    }
}

/// What a service's card says under its name: whether it is signed in, and where what is sent to
/// it stands. True beside it when the user has something to do about it.
pub(super) fn upload_status(
    service: ListService,
    signed_in: bool,
    cx: &App,
) -> (Option<SharedString>, bool) {
    if !signed_in {
        return (None, false);
    }
    let list = Hub::global(cx).watchlist.read(cx);
    let state = list.upload_state(service, cx);
    let (status, alert) = match state {
        // Only the first read tells whether the site takes the name and password.
        state if !state.is_active() && service.is_unofficial() => {
            (t!("settings-upload-saved"), false)
        }
        state if !state.is_active() => (t!("settings-provider-signed-in"), false),
        state if state.signed_out => (t!("settings-upload-sign-in"), true),
        state if state.paused == Some(UploadPause::User) => (t!("settings-upload-paused"), false),
        state if state.paused.is_some() => (t!("settings-upload-refused"), true),
        state if state.stopped > 0 => (t!("settings-upload-stopped", count = state.stopped), true),
        state if state.waiting > 0 => {
            let rest = state.hold.as_ref().and_then(Hold::rest).map(minutes);
            let status = match rest {
                Some(minutes) => t!("settings-upload-next", minutes = minutes),
                None => t!("settings-upload-waiting", count = state.waiting),
            };
            (status, false)
        }
        _ => (t!("settings-upload-on"), false),
    };
    (Some(status), alert)
}

/// The end of a service's card: the switch that allows sending it what is watched, after a
/// button to what waits or could not be sent when there is any. A service with no official way
/// in asks first, since the user has to know what it does instead.
pub(super) fn upload_tools(service: ListService, cx: &App) -> Vec<AnyElement> {
    let theme = *cx.theme();
    let list = Hub::global(cx).watchlist.clone();
    let state = list.read(cx).upload_state(service, cx);
    let refused = matches!(state.paused, Some(UploadPause::Problem(_)));
    let active = state.is_active();
    let trouble = active && (state.stopped > 0 || refused);
    let busy = active && (state.waiting > 0 || state.paused.is_some());
    let aside = state.on && state.aside > 0;
    let review = (trouble || busy || aside).then(|| {
        Button::new(SharedString::from(format!(
            "upload-review-{}",
            service.id()
        )))
        .ghost()
        .icon(match trouble {
            true => "icons/circle-alert.svg",
            false => "icons/clock.svg",
        })
        .tooltip(match busy && !trouble {
            true => "settings-upload-progress",
            false => "settings-upload-review",
        })
        .tint(match trouble {
            true => theme.status_error,
            false => theme.muted_foreground,
        })
        .size(theme.metrics.control_small)
        .px_0()
        .on_click(move |_, _, cx| SyncDialog::review_of(service, cx))
        .into_any_element()
    });
    let id = SharedString::from(format!("upload-{}", service.id()));
    let switch = Switch::new(id, state.on)
        .name(t!("settings-upload"))
        .on_click(move |_, _, cx| {
            let (list, on) = (list.clone(), !state.on);
            let set = move |cx: &mut App| {
                list.update(cx, |list, cx| list.set_upload(service, on, cx));
            };
            match on && service.is_unofficial() {
                true => Confirm::ask(Kind::Unofficial, set, cx),
                false => set(cx),
            }
        });
    let switch = switch_tool(switch, Some("settings-upload"));
    review.into_iter().chain([switch]).collect()
}

/// A switch at the end of a service's card, which answers its own click rather than the card
/// under it. With a `tooltip` key it also says what it does under the pointer.
pub(super) fn switch_tool(switch: Switch, tooltip: Option<&'static str>) -> AnyElement {
    let tool = div()
        .pl_2()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(switch);
    match tooltip {
        Some(key) => tool.id(key).tip(key, Perch::Below).into_any_element(),
        None => tool.into_any_element(),
    }
}
