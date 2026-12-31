use gpui::prelude::*;
use gpui::{AnyElement, App, Context, SharedString, Window, div};
use i18n::t;
use state::{ApplicationId, DiscordReach, Hub, IdProblem, Outcome, Toasts};
use ui::{ActiveTheme as _, Button, Field, Form, Picker, Switch};

use super::Row;
use super::accounts::switch_tool;
use super::{Group, SettingsView, Slot};
use crate::shared::row_button::RowButton as _;

impl SettingsView {
    /// The Discord page: the status drawn as Discord shows it, the choices about it as chips
    /// while it is on, then the application of their own a user may put it under. The switch that
    /// turns the status on stands at the page's title.
    pub(super) fn discord_groups(&self, cx: &App) -> Vec<Group> {
        let on = self.settings.read(cx).discord_presence();
        vec![
            Group::untitled()
                .rows([Slot::Discord])
                .rows(on.then_some(Slot::DiscordOptions)),
            Group::new("settings-group-discord-application").rows([Slot::DiscordApplication]),
        ]
    }

    /// The switch at the Discord page's title that puts what is watched on the profile.
    pub(super) fn discord_switch(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.settings.read(cx);
        let on = settings.discord_presence();
        let switch = Switch::new("discord", on)
            .name(t!("settings-discord"))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_discord_presence(!on, cx));
            }));

        switch_tool(switch, None)
    }

    /// The status card, with a line under it saying where the status stands.
    pub(super) fn discord_card(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        super::preview::discord::preview(&self.previews.discord, self, window, cx)
    }

    /// What the line under the card says: why nothing is on the profile, or that something is.
    pub(super) fn discord_standing(&self, cx: &App) -> SharedString {
        let settings = self.settings.read(cx);
        let discord = Hub::global(cx).discord.read(cx);
        if !settings.discord_presence() {
            return t!("settings-discord-off");
        }
        if discord.presence().is_none() {
            return t!("settings-discord-nothing");
        }
        if discord.held() {
            return t!("settings-discord-paused");
        }
        match discord.reach() {
            DiscordReach::Off => t!("settings-discord-sending"),
            DiscordReach::Shown => t!("settings-discord-shown"),
            DiscordReach::Waiting => t!("settings-discord-waiting"),
            DiscordReach::Refused if settings.discord_application().is_some() => {
                t!("settings-discord-refused")
            }
            DiscordReach::Refused => t!("settings-discord-refused-teto"),
        }
    }

    /// The choices about the status, one chip each: whether it stays while the episode is paused,
    /// and the pages it leads to.
    pub(super) fn discord_options(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.settings.read(cx);
        let paused = settings.discord_show_paused();
        let mal = settings.discord_mal_button();
        let anilist = settings.discord_anilist_button();
        let teto = settings.discord_teto_link();

        let option = |id: &'static str, icon: &'static str, key: &'static str, on: bool| {
            Button::new(id)
                .icon(icon)
                .chip(i18n::lookup(key, None), None, on, cx)
                .tooltip(format!("{key}-detail"))
        };
        let chips = [
            option(
                "discord-show-paused",
                "icons/pause.svg",
                "settings-discord-show-paused",
                paused,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.update(cx, |settings, cx| {
                    settings.set_discord_show_paused(!paused, cx)
                });
            })),
            option(
                "discord-mal-button",
                "icons/mal.svg",
                "settings-discord-mal-button",
                mal,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_discord_mal_button(!mal, cx));
            })),
            option(
                "discord-anilist-button",
                "icons/anilist.svg",
                "settings-discord-anilist-button",
                anilist,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings.update(cx, |settings, cx| {
                    settings.set_discord_anilist_button(!anilist, cx)
                });
            })),
            option(
                "discord-teto-link",
                "icons/link.svg",
                "settings-discord-teto-link",
                teto,
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_discord_teto_link(!teto, cx));
            })),
        ];

        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_wrap()
            .pt(cx.theme().metrics.pad)
            .children(chips)
            .into_any_element()
    }

    /// The field for the application's id and the button that saves it. An id that cannot be one
    /// is not kept, and the field says what is wrong with it.
    pub(super) fn discord_application_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let save = Button::new("discord-application-save")
            .flex_none()
            .secondary()
            .small()
            .label(t!("common-save"))
            .on_click(cx.listener(|this, _, _, cx| this.save_discord_application(cx)));
        let problem = self.discord_problem.as_ref().map(|(_, why)| match why {
            IdProblem::NotDigits => t!("settings-discord-application-digits"),
            IdProblem::Length => t!("settings-discord-application-length"),
        });

        Row::new(
            t!("settings-discord-application"),
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .justify_end()
                .py(cx.theme().metrics.pad)
                .child(
                    Form::new("settings-discord-application-form")
                        .flex_1()
                        .min_w_0()
                        .max_w(Picker::WIDE)
                        .field(
                            Field::new(&self.discord_application, cx)
                                .error(problem)
                                .end(save),
                        )
                        .on_submit(cx.listener(|this, _, _, cx| this.save_discord_application(cx))),
                ),
        )
        .detail(t!("settings-discord-application-detail"))
        .yielding()
        .into_any_element()
    }

    /// Keeps the id typed in the field, or forgets the one kept when the field is empty.
    fn save_discord_application(&mut self, cx: &mut Context<Self>) {
        let typed = self.discord_application.read(cx).text().to_owned();
        let read = match typed.trim().is_empty() {
            true => Ok(None),
            false => ApplicationId::read(&typed).map(Some),
        };
        match read {
            Ok(id) => {
                let toast = match id {
                    Some(_) => "toast-discord-application-saved",
                    None => "toast-discord-application-removed",
                };
                self.settings
                    .update(cx, |settings, cx| settings.set_discord_application(id, cx));
                Toasts::show(Outcome::Done, toast, cx);
            }
            Err(why) => self.discord_problem = Some((typed, why)),
        }
        self.remeasure(cx);
    }
}
