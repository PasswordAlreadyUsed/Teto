use gpui::prelude::*;
use gpui::{AnyElement, Context, SharedString};
use i18n::{Language, t};
use router::Screen;
use state::Closing;
use ui::{MenuItem, Picker, Switch};

use super::Row;
use super::{Group, LANGUAGES, SettingsView, Slot};
use crate::shared::confirm::closing_label;
use crate::shared::popups::matches_query;

const STARTUP: &str = "startup";
const CLOSING: &str = "closing";

impl SettingsView {
    /// The General page: what the app opens on, how its window lives on the desktop, and whether
    /// the player bar offers the Session. How things look is on the Appearance tab.
    pub(super) fn general_groups(&self) -> Vec<Group> {
        vec![
            Group::new("settings-group-startup").rows([Slot::Startup, Slot::Language]),
            Group::new("settings-group-window").rows([Slot::Tray, Slot::TrayIcon]),
            Group::new("together-title").rows([Slot::SessionsButton]),
        ]
    }

    pub(super) fn startup_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = Screen::from_id(self.settings.read(cx).startup()).unwrap_or(Screen::Home);
        let current = i18n::lookup(chosen.key(), None);

        let picker = Picker::new(STARTUP, &self.popovers, current)
            .width(Picker::NARROW)
            .items(Screen::ALL.map(|screen| {
                MenuItem::new(screen.id(), i18n::lookup(screen.key(), None))
                    .selected(screen == chosen)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings
                            .update(cx, |settings, cx| settings.set_startup(screen.id(), cx));
                        cx.notify();
                    }))
            }));

        Row::picker(t!("settings-startup"), picker).into_any_element()
    }

    pub(super) fn language_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.settings.read(cx).language().to_owned();
        let current = match Language::from_id(&chosen) {
            Some(language) => SharedString::from(language.label()),
            None => t!("settings-language-system"),
        };

        let asked = self.languages.query();
        let entries = std::iter::once((i18n::AUTO, t!("settings-language-system")))
            .chain(
                Language::ALL
                    .into_iter()
                    .map(|language| (language.id(), SharedString::from(language.label()))),
            )
            .filter(|(id, label)| matches_query(id, label, &asked))
            .collect::<Vec<_>>();
        let barren = entries.is_empty();
        let count = entries.len();
        let cursor = self.languages.cursor(count);
        let submitted = entries.clone();

        let picker = Picker::new(LANGUAGES, &self.popovers, current)
            .name(t!("settings-language"))
            .width(Picker::WIDE)
            .menu(self.languages.menu("languages-menu", Picker::WIDE))
            .items(entries.into_iter().enumerate().map(|(place, (id, label))| {
                MenuItem::new(id, label)
                    .highlighted(place == cursor)
                    .checked(chosen == id)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings
                            .update(cx, |settings, cx| settings.set_language(id, cx));
                        this.popovers.close();
                        cx.notify();
                    }))
            }))
            .when(barren, |picker| {
                picker
                    .item(MenuItem::new("language-empty", t!("settings-language-none")).disabled())
            });
        let picker = self.languages.controls(
            picker,
            count,
            move |this, place, _, cx| {
                let Some((id, _)) = submitted.get(place) else {
                    return;
                };
                this.settings
                    .update(cx, |settings, cx| settings.set_language(*id, cx));
                this.popovers.close();
                cx.notify();
            },
            cx,
        );

        Row::new(t!("settings-language"), picker).into_any_element()
    }

    pub(super) fn tray_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let settings = self.settings.read(cx);
        let (chosen, kept) = (settings.closing(), settings.tray_icon());
        let picker = Picker::new(CLOSING, &self.popovers, closing_label(chosen))
            .width(Picker::WIDE)
            .items(Closing::ALL.map(|closing| {
                MenuItem::new(closing_label(closing), closing_label(closing))
                    .selected(closing == chosen)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.settings
                            .update(cx, |settings, cx| settings.set_closing(closing, cx));
                        cx.notify();
                    }))
            }));

        let row = Row::picker(t!("settings-closing"), picker);
        match kept {
            true => row.into_any_element(),
            false => row
                .status(t!("settings-closing-no-icon"))
                .into_any_element(),
        }
    }

    pub(super) fn tray_icon_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).tray_icon();

        Row::switch(
            t!("settings-tray-icon"),
            Switch::new("tray-icon", on).on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_tray_icon(!on, cx));
            })),
        )
        .into_any_element()
    }

    /// Whether the player bar shows the button for watching together.
    pub(super) fn sessions_button_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let on = self.settings.read(cx).sessions_button();

        Row::switch(
            t!("settings-together-button"),
            Switch::new("sessions-button", on).on_click(cx.listener(move |this, _, _, cx| {
                this.settings
                    .update(cx, |settings, cx| settings.set_sessions_button(!on, cx));
            })),
        )
        .into_any_element()
    }
}
