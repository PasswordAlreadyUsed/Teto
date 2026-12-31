use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, Pixels, SharedString, div, px};
use i18n::t;
use state::{
    Channel, Outcome, ScanScope, SiteError, SiteFailure, Teto, Toast, Toasts, try_mpv_rules,
};
use ui::{ActiveTheme as _, Button, Field, Form, Input, Label, Modal, Switch};

use super::SettingsView;
use super::accounts::{Offer, ProviderCard, switch_tool};
use super::rules::{RuleList, RuleOwner};
use crate::shared::anime::POSTER_ICON;

const PROMPT_WIDTH: Pixels = px(560.);

/// The prompt of the media players while it is open: what VLC asks for, and the user's own rules
/// for the names mpv shows.
pub(super) struct PlayersPrompt {
    password: Entity<Input>,
    port: Entity<Input>,
    /// Whether the port typed is not one.
    refused: bool,
    rules: RuleList,
}

impl PlayersPrompt {
    pub(super) fn rules_mut(&mut self) -> &mut RuleList {
        &mut self.rules
    }
}

impl SettingsView {
    fn open_players_prompt(&mut self, cx: &mut Context<Self>) {
        let (port, known) = self.teto.read(cx).vlc_access();
        let rules = self.teto.read(cx).mpv_rules().to_vec();
        let hint = match known {
            true => "settings-players-vlc-password-kept",
            false => "settings-players-vlc-password-hint",
        };
        let password = cx.new(|cx| Input::new(hint, cx).masked());
        let field = cx.new(|cx| Input::new("settings-players-vlc-port", cx));
        field.update(cx, |input, cx| input.set_text(port.to_string(), cx));
        self.players_prompt = Some(PlayersPrompt {
            password,
            port: field,
            refused: false,
            rules: RuleList::new(RuleOwner::Mpv, &rules, cx),
        });
        cx.notify();
    }

    fn close_players_prompt(&mut self, cx: &mut Context<Self>) {
        self.players_prompt = None;
        cx.notify();
    }

    /// Keeps what VLC asks for. A password left empty keeps the one already saved.
    fn save_players_prompt(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = &mut self.players_prompt else {
            return;
        };
        let port = prompt.port.read(cx).text().trim().parse::<u16>();
        let Some(port) = port.ok().filter(|port| *port > 0) else {
            prompt.refused = true;
            return cx.notify();
        };
        let typed = prompt.password.read(cx).text().to_owned();
        let password = (!typed.is_empty()).then_some(typed);
        let rules = prompt.rules.rules(cx);
        let ruled = self
            .teto
            .update(cx, |teto, cx| teto.save_mpv_rules(rules, cx));
        match ruled {
            Ok(()) => {}
            Err(SiteFailure::Draft(SiteError::Rule(at, error))) => {
                if let Some(prompt) = &mut self.players_prompt {
                    prompt.rules.error = Some((at, error));
                }
                return cx.notify();
            }
            Err(SiteFailure::Draft(_)) => return,
            Err(SiteFailure::Storage(error)) => return not_saved(error, cx),
        }
        let saved = self
            .teto
            .update(cx, |teto, cx| teto.save_vlc(port, password.as_deref(), cx));
        match saved {
            Ok(()) => {
                Toasts::show(Outcome::Done, "toast-players-saved", cx);
                self.players_prompt = None;
            }
            Err(error) => not_saved(error, cx),
        }
        cx.notify();
    }

    fn forget_vlc(&mut self, cx: &mut Context<Self>) {
        let port = self.teto.read(cx).vlc_access().0;
        let saved = self
            .teto
            .update(cx, |teto, cx| teto.save_vlc(port, Some(""), cx));
        match saved {
            Ok(()) => self.open_players_prompt(cx),
            Err(error) => not_saved(error, cx),
        }
    }

    /// The media players of this computer as one service: its switch turns their detection on or
    /// off, and its click opens what each player needs to be controlled.
    pub(super) fn players_card(&self, place: (usize, usize), cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let teto = self.teto.read(cx);
        let enabled = teto.players_enabled();
        let names: Vec<&str> = teto
            .running_players()
            .iter()
            .map(|player| player.name.as_str())
            .collect();
        let status = match (enabled, names.is_empty()) {
            (false, _) => t!("settings-site-paused"),
            (true, true) => t!("settings-provider-current"),
            (true, false) => t!("settings-players-running", names = names.join(", ")),
        };
        let switch = Switch::new("teto-players-on", enabled)
            .name(t!("settings-players"))
            .on_click(cx.listener(move |this, _, _, cx| {
                let saved = this
                    .teto
                    .update(cx, |teto, cx| teto.set_players_enabled(!enabled, cx));
                if let Err(error) = saved {
                    not_saved(error, cx);
                }
            }));
        ProviderCard {
            id: "teto-players".into(),
            logo: Some(POSTER_ICON),
            brand: theme.primary,
            active: enabled,
            lit: false,
            stored: true,
            name: t!("settings-players"),
            status: Some(status),
            alert: false,
            offer: Offer::Choice {
                tools: vec![
                    self.scan_button(ScanScope::Players, cx),
                    switch_tool(switch, None),
                ],
                leave: None,
            },
            press: Some(Box::new(
                cx.listener(|this, _, _, cx| this.open_players_prompt(cx)),
            )),
            place,
        }
        .into_any_element()
    }

    /// What each player needs before it can be paused and moved. Every player of the list is
    /// followed without it.
    pub(super) fn players_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.players_prompt.as_ref()?;
        let theme = *cx.theme();
        let known = self.teto.read(cx).vlc_access().1;
        let line = |id: &'static str, text: SharedString| {
            Label::new(text)
                .spoken(id)
                .text_color(theme.muted_foreground)
        };
        let running = self
            .teto
            .read(cx)
            .running_players()
            .iter()
            .enumerate()
            .map(|(at, player)| {
                let name = player.name.as_str();
                let text = match (player.controlled, player.offers) {
                    (true, _) => t!("settings-players-controlled", name = name),
                    (false, Some(Channel::Mpv)) => t!("settings-players-needs-line", name = name),
                    (false, Some(_)) => t!("settings-players-needs-setup", name = name),
                    (false, None) => t!("settings-players-followed", name = name),
                };
                Label::new(text).spoken(SharedString::from(format!("teto-player-{at}")))
            })
            .collect::<Vec<_>>();
        let mpv = Button::new("teto-players-mpv")
            .small()
            .outline()
            .label(t!("settings-players-mpv-setup"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.close_players_prompt(cx);
                this.teto.update(cx, |teto, cx| teto.look_for_mpv(cx));
            }));
        let setup = Teto::VLC_NEEDS_SETUP;
        let vlc = match setup {
            true => t!("settings-players-vlc"),
            false => t!("settings-players-vlc-system"),
        };
        let forget = (known && setup).then(|| {
            Button::new("teto-players-vlc-forget")
                .small()
                .ghost()
                .label(t!("settings-players-vlc-forget"))
                .on_click(cx.listener(|this, _, _, cx| this.forget_vlc(cx)))
        });
        let rules = Form::new("teto-mpv-form")
            .on_submit(cx.listener(|this, _, _, cx| this.save_players_prompt(cx)))
            .on_dismiss(cx.listener(|this, _, _, cx| this.close_players_prompt(cx)));
        let rules = prompt.rules.fill(rules, 0, try_mpv_rules, cx);
        let form = Form::new("teto-players-form")
            .row([
                Field::new(&prompt.password, cx).label(t!("settings-players-vlc-password")),
                Field::new(&prompt.port, cx)
                    .label(t!("settings-players-vlc-port"))
                    .error(
                        prompt
                            .refused
                            .then(|| t!("settings-players-vlc-port-invalid")),
                    ),
            ])
            .on_submit(cx.listener(|this, _, _, cx| this.save_players_prompt(cx)))
            .on_dismiss(cx.listener(|this, _, _, cx| this.close_players_prompt(cx)));

        Some(
            Modal::new("teto-players-prompt", t!("settings-players"))
                .w(PROMPT_WIDTH)
                .close_button()
                .detail(t!("settings-players-detail"))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .children(running)
                        .child(line("teto-players-mpv-help", t!("settings-players-mpv")))
                        .child(div().flex().child(mpv))
                        .child(line("teto-mpv-rules-help", t!("settings-mpv-rules")))
                        .child(rules)
                        .child(line("teto-players-vlc-help", vlc))
                        .children(setup.then_some(form))
                        .children(forget.map(|forget| div().flex().child(forget)))
                        .child(line("teto-players-others", t!("settings-players-others"))),
                )
                .action(
                    Button::new("teto-players-cancel")
                        .ghost()
                        .label(t!("common-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_players_prompt(cx))),
                )
                .action(
                    Button::new("teto-players-save")
                        .primary()
                        .label(t!("common-save"))
                        .on_click(cx.listener(|this, _, _, cx| this.save_players_prompt(cx))),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| this.close_players_prompt(cx)))
                .into_any_element(),
        )
    }
}

fn not_saved(error: String, cx: &mut Context<SettingsView>) {
    Toasts::post(
        Toast::new(Outcome::Failed, "toast-settings-save-failed").detail(error),
        cx,
    );
}
