//! The extraction rules the user types, for a tracking site or for mpv: a field per rule, in the
//! order they are tried, and a sample to try them on before saving.

use gpui::prelude::*;
use gpui::{App, Context, Entity, SharedString, Subscription, div};
use i18n::t;
use state::{Extracted, RuleError, RuleTarget, RuleTrial, SiteRule};
use ui::{ActiveTheme as _, Button, Field, Form, Input, Label, TabBar};

use super::SettingsView;
use super::players::PlayersPrompt;
use super::sites::SitePrompt;

/// Whose rules a list holds.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RuleOwner {
    Site,
    Mpv,
}

impl RuleOwner {
    /// What the ids of its elements begin with.
    fn id(self) -> &'static str {
        match self {
            Self::Site => "teto-site",
            Self::Mpv => "teto-mpv",
        }
    }

    /// What a rule can read, the title first.
    fn targets(self) -> [(RuleTarget, SharedString); 2] {
        let (title, address) = match self {
            Self::Site => (
                t!("settings-site-target-title"),
                t!("settings-site-target-address"),
            ),
            Self::Mpv => (
                t!("settings-mpv-target-title"),
                t!("settings-mpv-target-file"),
            ),
        };
        [(RuleTarget::Title, title), (RuleTarget::Address, address)]
    }

    fn hint(self) -> &'static str {
        match self {
            Self::Site => "settings-site-rule-hint",
            Self::Mpv => "settings-mpv-rule-hint",
        }
    }
}

/// One rule while it is edited. The key names its elements, so a rule keeps its field as the ones
/// around it move or go.
struct RuleField {
    key: usize,
    target: RuleTarget,
    pattern: Entity<Input>,
    _typed: Subscription,
}

impl RuleField {
    fn new(owner: RuleOwner, rule: &SiteRule, cx: &mut Context<SettingsView>) -> Self {
        let pattern = cx.new(|cx| Input::new(owner.hint(), cx));
        pattern.update(cx, |input, cx| input.set_text(rule.pattern.clone(), cx));
        Self {
            key: 0,
            target: rule.target,
            _typed: cx.observe(&pattern, move |this, _, cx| this.rule_typed(owner, cx)),
            pattern,
        }
    }
}

/// The rules of a prompt while it is open.
pub(super) struct RuleList {
    owner: RuleOwner,
    fields: Vec<RuleField>,
    next_key: usize,
    /// A text the rules are tried on, never saved.
    pub sample: Entity<Input>,
    /// What was wrong with the last save, and in which rule.
    pub error: Option<(usize, RuleError)>,
    _typed: Subscription,
}

impl RuleList {
    pub fn new(owner: RuleOwner, rules: &[SiteRule], cx: &mut Context<SettingsView>) -> Self {
        let hint = match owner {
            RuleOwner::Site => "settings-site-sample-hint",
            RuleOwner::Mpv => "settings-mpv-sample-hint",
        };
        let sample = cx.new(|cx| Input::new(hint, cx));
        let mut list = Self {
            owner,
            fields: Vec::new(),
            next_key: 0,
            error: None,
            _typed: cx.observe(&sample, move |this, _, cx| this.rule_typed(owner, cx)),
            sample,
        };
        for rule in rules {
            list.push(RuleField::new(owner, rule, cx));
        }
        list
    }

    fn push(&mut self, field: RuleField) {
        let key = self.next_key;
        self.fields.push(RuleField { key, ..field });
        self.next_key += 1;
    }

    pub fn rules(&self, cx: &App) -> Vec<SiteRule> {
        self.fields
            .iter()
            .map(|rule| SiteRule {
                target: rule.target,
                pattern: rule.pattern.read(cx).text().trim().to_owned(),
            })
            .collect()
    }

    /// Adds the rules to `form`, then the button that adds one and the sample they are tried on.
    /// `least` of them always stay.
    pub fn fill(
        &self,
        mut form: Form,
        least: usize,
        try_on: fn(&[SiteRule], &str) -> RuleTrial,
        cx: &mut Context<SettingsView>,
    ) -> Form {
        let theme = *cx.theme();
        let (owner, count) = (self.owner, self.fields.len());
        let sample = self.sample.read(cx).text().trim().to_owned();
        let trial = (!sample.is_empty() && count > 0).then(|| try_on(&self.rules(cx), &sample));
        for (index, rule) in self.fields.iter().enumerate() {
            let tried = match &trial {
                Some(RuleTrial::Invalid(at, error)) => Some((at, error)),
                _ => None,
            };
            let saved = self.error.as_ref().map(|(at, error)| (at, error));
            let error = [saved, tried].into_iter().flatten();
            let error = error.clone().find(|(at, _)| **at == index);
            let mut field = Field::new(&rule.pattern, cx)
                .label(t!("settings-site-rule", number = index + 1))
                .aside(target_choice(owner, rule, cx))
                .error(error.map(|(_, error)| rule_error(error)));
            if count > least {
                field = field.end(rule_buttons(owner, rule.key, index, cx));
            }
            if index + 1 == count {
                field = field.note(t!("settings-site-rule-note"));
            }
            form = form.field(field);
        }
        let add = Button::new(SharedString::from(format!("{}-add-rule", owner.id())))
            .label(t!("settings-site-add-rule"))
            .icon("icons/plus.svg")
            .small()
            .outline()
            .on_click(cx.listener(move |this, _, _, cx| {
                let rule = RuleField::new(owner, &SiteRule::default(), cx);
                if let Some(list) = this.rules_of(owner) {
                    list.push(rule);
                }
                cx.notify();
            }));
        form = form.child(div().flex().child(add));
        if count == 0 {
            return form;
        }
        form.field(
            Field::new(&self.sample, cx)
                .label(t!("settings-site-sample"))
                .note(t!("settings-site-sample-note")),
        )
        .when_some(
            trial.as_ref().and_then(trial_result),
            |form, (read, text)| {
                form.child(
                    Label::new(text)
                        .status(SharedString::from(format!("{}-trial", owner.id())))
                        .text_color(match read {
                            true => theme.status_success,
                            false => theme.muted_foreground,
                        }),
                )
            },
        )
    }
}

impl SettingsView {
    /// The rules of the prompt that is open.
    fn rules_of(&mut self, owner: RuleOwner) -> Option<&mut RuleList> {
        match owner {
            RuleOwner::Site => self.site_prompt.as_mut().map(SitePrompt::rules_mut),
            RuleOwner::Mpv => self.players_prompt.as_mut().map(PlayersPrompt::rules_mut),
        }
    }

    /// What was wrong with the last save may be right again once a field changes.
    fn rule_typed(&mut self, owner: RuleOwner, cx: &mut Context<Self>) {
        if let Some(list) = self.rules_of(owner) {
            list.error = None;
        }
        cx.notify();
    }
}

/// The choice of what a rule reads.
fn target_choice(owner: RuleOwner, rule: &RuleField, cx: &mut Context<SettingsView>) -> TabBar {
    let key = rule.key;
    let pick = cx.listener(move |this, target: &RuleTarget, _, cx| {
        let list = this.rules_of(owner).into_iter();
        for rule in list.flat_map(|list| &mut list.fields) {
            if rule.key == key {
                rule.target = *target;
            }
        }
        cx.notify();
    });
    let id = SharedString::from(format!("{}-rule-target-{key}", owner.id()));
    TabBar::segmented(id, owner.targets(), rule.target, pick).name(t!("settings-site-target"))
}

/// The buttons at the end of a rule: try it earlier, and remove it.
fn rule_buttons(
    owner: RuleOwner,
    key: usize,
    index: usize,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement + use<> {
    let button = |action: &str, icon: &'static str, tooltip: &'static str| {
        let id = format!("{}-rule-{key}-{action}", owner.id());
        Button::new(SharedString::from(id))
            .icon(icon)
            .tooltip(tooltip)
            .small()
            .ghost()
    };
    let raise = button("up", "icons/chevron-up.svg", "settings-site-rule-up")
        .disabled(index == 0)
        .on_click(cx.listener(move |this, _, _, cx| {
            if let Some(list) = this.rules_of(owner)
                && let Some(at) = list.fields.iter().position(|rule| rule.key == key)
                && at > 0
            {
                list.fields.swap(at - 1, at);
                list.error = None;
            }
            cx.notify();
        }));
    let remove = button("remove", "icons/x.svg", "settings-site-rule-remove").on_click(
        cx.listener(move |this, _, _, cx| {
            if let Some(list) = this.rules_of(owner) {
                list.fields.retain(|rule| rule.key != key);
                list.error = None;
            }
            cx.notify();
        }),
    );
    div().flex().items_center().child(raise).child(remove)
}

/// What is wrong with a rule, in words. The engine's own explanation is not translated.
fn rule_error(error: &RuleError) -> SharedString {
    match error {
        RuleError::Empty => t!("settings-site-rule-empty"),
        RuleError::Syntax(reason) => t!("settings-site-rule-syntax", reason = reason.as_str()),
        RuleError::TooLarge => t!("settings-site-rule-large"),
        RuleError::NoTitleGroup => t!("settings-site-rule-untitled"),
    }
}

/// What the sample gave and whether it was read. An invalid rule says so under its own field.
fn trial_result(trial: &RuleTrial) -> Option<(bool, SharedString)> {
    match trial {
        RuleTrial::Invalid(..) => None,
        RuleTrial::NoMatch => Some((false, t!("settings-site-trial-none"))),
        RuleTrial::Match(index, found) => Some((true, trial_match(index + 1, found))),
    }
}

fn trial_match(number: usize, found: &Extracted) -> SharedString {
    let none = t!("home-detection-none");
    let or_none = |value: Option<u32>| value.map_or_else(|| none.to_string(), |n| n.to_string());
    t!(
        "settings-site-trial-match",
        number = number,
        title = found.title.as_str(),
        season = or_none(found.season),
        episode = or_none(found.episode),
    )
}
