use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, SharedString, Subscription, px};
use i18n::t;
use state::{
    Outcome, Reach, ScanError, ScanScope, SiteDraft, SiteError, SiteFailure, SiteId, SiteRule,
    SiteSight, Teto, Toast, Toasts, TrackingSite, try_rules,
};
use ui::{ActiveTheme as _, Button, Field, Form, Input, Label, Modal, Switch};

use super::SettingsView;
use super::accounts::{AddCard, Offer, ProviderCard, switch_tool};
use super::rules::{RuleList, RuleOwner};

/// The mark of a site the user added, which has no brand of its own.
const SITE_MARK: &str = "icons/link.svg";

/// The prompt that adds or changes a tracking site, while it is open.
pub(super) struct SitePrompt {
    /// The site being changed, or `None` for a new one.
    id: Option<SiteId>,
    name: Entity<Input>,
    address: Entity<Input>,
    rules: RuleList,
    /// What was wrong with the last save.
    error: Option<SiteError>,
    _typed: Vec<Subscription>,
}

impl SitePrompt {
    fn new(site: Option<&TrackingSite>, cx: &mut Context<SettingsView>) -> Self {
        let field = |hint: &'static str, text: &str, cx: &mut Context<SettingsView>| {
            let field = cx.new(|cx| Input::new(hint, cx));
            field.update(cx, |input, cx| input.set_text(text.to_owned(), cx));
            field
        };
        let name = field(
            "settings-site-name-hint",
            site.map_or("", |site| &site.name),
            cx,
        );
        let address = field(
            "settings-site-address-hint",
            site.map_or("", |site| &site.address),
            cx,
        );
        let _typed = [&name, &address]
            .map(|field| cx.observe(field, |this, _, cx| this.site_typed(cx)))
            .into();
        // A site always has a rule.
        let blank = [SiteRule::default()];
        let rules = site.map(|site| site.rules.as_slice());
        let rules = rules.filter(|rules| !rules.is_empty()).unwrap_or(&blank);
        Self {
            id: site.map(|site| site.id),
            name,
            address,
            rules: RuleList::new(RuleOwner::Site, rules, cx),
            error: None,
            _typed,
        }
    }

    pub(super) fn rules_mut(&mut self) -> &mut RuleList {
        &mut self.rules
    }
}

impl SettingsView {
    /// Opens the prompt on `id`'s site, or on a new one.
    pub(super) fn open_site_prompt(&mut self, id: Option<SiteId>, cx: &mut Context<Self>) {
        let site = id.and_then(|id| {
            let sites = self.teto.read(cx).sites();
            sites.iter().find(|site| site.id == id).cloned()
        });
        self.site_prompt = Some(SitePrompt::new(site.as_ref(), cx));
        cx.notify();
    }

    fn close_site_prompt(&mut self, cx: &mut Context<Self>) {
        self.site_prompt = None;
        cx.notify();
    }

    /// What was wrong with the last save may be right again once a field changes.
    fn site_typed(&mut self, cx: &mut Context<Self>) {
        if let Some(prompt) = &mut self.site_prompt {
            prompt.error = None;
        }
        cx.notify();
    }

    /// Saves the prompt and closes it, or keeps it open on what is wrong.
    fn save_site_prompt(&mut self, cx: &mut Context<Self>) {
        let Some(prompt) = &self.site_prompt else {
            return;
        };
        let draft = SiteDraft {
            id: prompt.id,
            name: prompt.name.read(cx).text().to_owned(),
            address: prompt.address.read(cx).text().to_owned(),
            rules: prompt.rules.rules(cx),
        };
        let name = draft.name.trim().to_owned();
        let saved = self.teto.update(cx, |teto, cx| teto.save_site(draft, cx));
        match saved {
            Ok(()) => {
                Toasts::post(Toast::new(Outcome::Done, "toast-site-saved").name(name), cx);
                self.site_prompt = None;
            }
            Err(SiteFailure::Draft(error)) => {
                if let Some(prompt) = &mut self.site_prompt {
                    match error {
                        SiteError::Rule(at, error) => prompt.rules.error = Some((at, error)),
                        error => prompt.error = Some(error),
                    }
                }
            }
            Err(SiteFailure::Storage(error)) => site_not_saved(error, cx),
        }
        cx.notify();
    }

    /// The cards of the user's sites and the one that adds a site, after the `before` cards of
    /// the services, for a list of `count` cards that can be chosen.
    pub(super) fn site_cards(
        &self,
        before: usize,
        count: usize,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let sites = self.teto.read(cx).sites().to_vec();
        let mut cards: Vec<AnyElement> = sites
            .iter()
            .enumerate()
            .map(|(index, site)| self.site_card(site, (before + index, count), cx))
            .collect();
        cards.push(
            AddCard::new("teto-site-add", t!("settings-site-add"))
                .on_click(cx.listener(|this, _, _, cx| this.open_site_prompt(None, cx)))
                .into_any_element(),
        );
        cards
    }

    /// One site as a service card: its click opens the prompt, the switch pauses it, and the
    /// button beside it, shown on hover as a service's sign-out is, removes it.
    fn site_card(
        &self,
        site: &TrackingSite,
        place: (usize, usize),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let (id, enabled) = (site.id, site.enabled);
        let trouble = enabled
            .then(|| sight_trouble(self.teto.read(cx).site_sight()))
            .flatten();
        let status = match (&trouble, enabled) {
            (Some(trouble), _) => trouble.clone(),
            (None, true) => t!("settings-provider-current"),
            (None, false) => t!("settings-site-paused"),
        };
        let remove = Button::new(SharedString::from(format!("teto-site-remove-{}", id.0)))
            .ghost()
            .icon("icons/trash-2.svg")
            .tooltip("settings-site-remove")
            .tint(theme.muted_foreground)
            .size(theme.metrics.control_small)
            .px_0()
            .on_click(cx.listener(move |this, _, _, cx| {
                this.removing_site = Some(id);
                cx.notify();
            }));
        let switch = Switch::new(
            SharedString::from(format!("teto-site-on-{}", id.0)),
            enabled,
        )
        .name(SharedString::from(site.name.clone()))
        .on_click(cx.listener(move |this, _, _, cx| {
            let saved = this
                .teto
                .update(cx, |teto, cx| teto.set_site_enabled(id, !enabled, cx));
            if let Err(SiteFailure::Storage(error)) = saved {
                site_not_saved(error, cx);
            }
        }));

        ProviderCard {
            id: SharedString::from(format!("teto-site-{}", id.0)),
            logo: Some(SITE_MARK),
            brand: theme.primary,
            active: enabled,
            lit: false,
            stored: true,
            name: SharedString::from(site.name.clone()),
            status: Some(status),
            alert: trouble.is_some(),
            offer: Offer::Choice {
                tools: vec![
                    self.scan_button(ScanScope::Site(id), cx),
                    switch_tool(switch, None),
                ],
                leave: Some(remove.into_any_element()),
            },
            press: Some(Box::new(cx.listener(move |this, _, _, cx| {
                this.open_site_prompt(Some(id), cx);
            }))),
            place,
        }
        .into_any_element()
    }

    /// The dialog that asks before a site and its rules are removed.
    pub(super) fn site_removal_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let id = self.removing_site?;
        let sites = self.teto.read(cx).sites();
        let name = sites.iter().find(|site| site.id == id)?.name.clone();
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.removing_site = None;
            cx.notify();
        };
        Some(
            Modal::new(
                "teto-site-removal",
                t!("settings-site-remove-title", name = name.as_str()),
            )
            .detail(t!("settings-site-remove-detail"))
            .action(
                Button::new("teto-site-removal-cancel")
                    .ghost()
                    .label(t!("common-cancel"))
                    .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
            )
            .action(
                Button::new("teto-site-removal-apply")
                    .destructive()
                    .label(t!("common-delete"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let removed = this.teto.update(cx, |teto, cx| teto.remove_site(id, cx));
                        match removed {
                            Ok(()) => {
                                Toasts::post(
                                    Toast::new(Outcome::Done, "toast-site-removed")
                                        .name(name.clone()),
                                    cx,
                                );
                            }
                            Err(SiteFailure::Storage(error)) => site_not_saved(error, cx),
                            Err(SiteFailure::Draft(_)) => {}
                        }
                        close(this, cx);
                    })),
            )
            .on_dismiss(cx.listener(move |this, _, _, cx| close(this, cx)))
            .into_any_element(),
        )
    }

    /// The prompt that adds or changes a site: its name, its address, its rules in the order
    /// they are tried, and a sample to try them on before saving.
    pub(super) fn site_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let prompt = self.site_prompt.as_ref()?;
        let theme = *cx.theme();

        let form = Form::new("teto-site-form")
            .field(
                Field::new(&prompt.name, cx)
                    .label(t!("settings-site-name"))
                    .error(
                        (prompt.error == Some(SiteError::Name))
                            .then(|| t!("settings-site-name-missing")),
                    ),
            )
            .field(
                Field::new(&prompt.address, cx)
                    .label(t!("settings-site-address"))
                    .note(t!("settings-site-address-note"))
                    .error(
                        (prompt.error == Some(SiteError::Address))
                            .then(|| t!("settings-site-address-invalid")),
                    ),
            );
        let form = prompt
            .rules
            .fill(form, 1, try_rules, cx)
            .on_submit(cx.listener(|this, _, _, cx| this.save_site_prompt(cx)))
            .on_dismiss(cx.listener(|this, _, _, cx| this.close_site_prompt(cx)));
        let title = match prompt.id {
            Some(_) => t!("settings-site-edit-title"),
            None => t!("settings-site-add-title"),
        };

        Some(
            Modal::new("teto-site-prompt", title)
                .w(px(560.))
                .close_button()
                .detail(t!("settings-site-detail"))
                .children(sight_note(self.teto.read(cx)).map(|note| {
                    Label::new(note)
                        .spoken("teto-site-sight")
                        .text_color(theme.muted_foreground)
                }))
                .child(form)
                .action(
                    Button::new("teto-site-cancel")
                        .ghost()
                        .label(t!("common-cancel"))
                        .on_click(cx.listener(|this, _, _, cx| this.close_site_prompt(cx))),
                )
                .action(
                    Button::new("teto-site-save")
                        .primary()
                        .label(t!("common-save"))
                        .on_click(cx.listener(|this, _, _, cx| this.save_site_prompt(cx))),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| this.close_site_prompt(cx)))
                .into_any_element(),
        )
    }
}

/// Why the sites cannot be read on this desktop, for the status of their cards.
fn sight_trouble(sight: SiteSight) -> Option<SharedString> {
    match sight {
        SiteSight::Unknown | SiteSight::Sees(_) => None,
        SiteSight::Fails(ScanError::Unsupported) => Some(t!("settings-site-unsupported")),
        SiteSight::Fails(ScanError::NoSession) => Some(t!("settings-site-no-session")),
        SiteSight::Fails(ScanError::Busy | ScanError::NoAnswer) => {
            Some(t!("settings-site-no-answer"))
        }
    }
}

/// What this desktop hides from the detection, for the prompt to say before a rule relies on it.
fn sight_note(teto: &Teto) -> Option<SharedString> {
    match teto.site_sight() {
        SiteSight::Unknown | SiteSight::Sees(Reach::Addresses) => None,
        SiteSight::Sees(Reach::Titles) => Some(t!("settings-site-reach-titles")),
        SiteSight::Sees(Reach::MediaOnly) => Some(t!("settings-site-reach-media")),
        trouble => sight_trouble(trouble),
    }
}

fn site_not_saved(error: String, cx: &mut App) {
    Toasts::post(
        Toast::new(Outcome::Failed, "toast-site-save-failed").detail(error),
        cx,
    );
}
