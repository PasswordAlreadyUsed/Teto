use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Pixels, SharedString, div, px};
use i18n::t;
use state::{
    MINUTES_MAX, Outcome, PERCENT_MAX, POLL_SECS, ScanOverrides, ScanScope, ScanValues, Toast,
    Toasts,
};
use ui::{ActiveTheme as _, Button, Label, Modal};

use super::rows::Stepper;
use super::{Group, Row, SettingsView, Slot};

/// The values the steps of each setting go through, the ones people pick closer together. The
/// bounds are the ones the scan itself enforces.
const RATES: [u32; 9] = [
    *POLL_SECS.start(),
    3,
    5,
    10,
    15,
    20,
    30,
    45,
    *POLL_SECS.end(),
];
const MINUTES: [u32; 16] = [
    0,
    1,
    2,
    3,
    5,
    10,
    15,
    20,
    25,
    30,
    45,
    60,
    90,
    120,
    180,
    MINUTES_MAX,
];
/// How far apart the percentages stand.
const PERCENT_STEP: u32 = 5;
/// How wide the panel of a source stands, as the other settings prompts do.
const PROMPT_WIDTH: Pixels = px(560.);

/// One of the settings a source is scanned by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ScanField {
    Rate,
    Percent,
    Minutes,
}

impl ScanField {
    pub(super) const ALL: [Self; 3] = [Self::Rate, Self::Percent, Self::Minutes];

    fn id(self) -> &'static str {
        match self {
            Self::Rate => "rate",
            Self::Percent => "percent",
            Self::Minutes => "minutes",
        }
    }

    /// The setting's name and what it does.
    pub(super) fn meta(self) -> (SharedString, SharedString) {
        match self {
            Self::Rate => (t!("settings-scan-rate"), t!("settings-scan-rate-detail")),
            Self::Percent => (
                t!("settings-scan-percent"),
                t!("settings-scan-percent-detail"),
            ),
            Self::Minutes => (
                t!("settings-scan-minutes"),
                t!("settings-scan-minutes-detail"),
            ),
        }
    }

    fn value(self, values: ScanValues) -> u32 {
        match self {
            Self::Rate => values.poll_secs,
            Self::Percent => values.min_percent,
            Self::Minutes => values.min_minutes,
        }
    }

    fn own(self, own: &mut ScanOverrides) -> &mut Option<u32> {
        match self {
            Self::Rate => &mut own.poll_secs,
            Self::Percent => &mut own.min_percent,
            Self::Minutes => &mut own.min_minutes,
        }
    }

    /// What the lower and the higher step are called, naming what they change.
    fn step_names(self) -> (SharedString, SharedString) {
        match self {
            Self::Rate => (
                t!("settings-scan-rate-lower"),
                t!("settings-scan-rate-higher"),
            ),
            Self::Percent => (
                t!("settings-scan-percent-lower"),
                t!("settings-scan-percent-higher"),
            ),
            Self::Minutes => (
                t!("settings-scan-minutes-lower"),
                t!("settings-scan-minutes-higher"),
            ),
        }
    }

    /// The longest labels the setting can show, which keep the stepper's buttons still.
    fn widest(self) -> [SharedString; 2] {
        let (low, high) = match self {
            Self::Rate => (*POLL_SECS.start(), *POLL_SECS.end()),
            Self::Percent => (0, PERCENT_MAX),
            Self::Minutes => (0, MINUTES_MAX),
        };
        [self.label(low), self.label(high)]
    }

    /// The value in words, where a threshold of zero reads as off.
    fn label(self, value: u32) -> SharedString {
        match (self, value) {
            (Self::Rate, value) => t!("settings-scan-seconds", value = value),
            (_, 0) => t!("settings-scan-off"),
            (Self::Percent, value) => t!("home-detection-percent", percent = value),
            (Self::Minutes, value) => t!("settings-scan-minutes-value", value = value),
        }
    }

    /// The values just under and over `value`, which may stand between two of the steps.
    fn neighbours(self, value: u32) -> (Option<u32>, Option<u32>) {
        let percents = (0..=PERCENT_MAX / PERCENT_STEP).map(|step| step * PERCENT_STEP);
        let steps: Vec<u32> = match self {
            Self::Rate => RATES.into(),
            Self::Percent => percents.collect(),
            Self::Minutes => MINUTES.into(),
        };
        (
            steps.iter().copied().rfind(|step| *step < value),
            steps.iter().copied().find(|step| *step > value),
        )
    }
}

impl SettingsView {
    /// The values every source is scanned by unless it has its own.
    pub(super) fn detection_groups(&self) -> Vec<Group> {
        vec![Group::untitled().rows(ScanField::ALL.map(Slot::Scan))]
    }

    pub(super) fn open_scan_prompt(&mut self, scope: ScanScope, cx: &mut Context<Self>) {
        self.scan_prompt = Some(scope);
        cx.notify();
    }

    fn close_scan_prompt(&mut self, cx: &mut Context<Self>) {
        self.scan_prompt = None;
        cx.notify();
    }

    /// The button of a source's card that opens its scan settings, tinted while the source has
    /// values of its own.
    pub(super) fn scan_button(&self, scope: ScanScope, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        let own = !self.teto.read(cx).scan_overrides(scope).is_empty();
        Button::new(SharedString::from(format!("teto-scan-{}", scope_id(scope))))
            .ghost()
            .icon("icons/sliders-horizontal.svg")
            .tooltip(match own {
                true => "settings-scan-open-own",
                false => "settings-scan-open",
            })
            .tint(match own {
                true => theme.primary,
                false => theme.muted_foreground,
            })
            .size(theme.metrics.control_small)
            .px_0()
            .on_click(cx.listener(move |this, _, _, cx| this.open_scan_prompt(scope, cx)))
            .into_any_element()
    }

    /// One scan setting of `scope` between its two steps. For a source, the line under the name
    /// says whether the value is its own, and a button gives the default one back.
    pub(super) fn scan_row(
        &self,
        scope: ScanScope,
        field: ScanField,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = *cx.theme();
        let teto = self.teto.read(cx);
        let value = field.value(teto.scan_values(scope));
        let own = field.own(&mut teto.scan_overrides(scope)).is_some();
        let source = scope != ScanScope::Global;
        // A site has a time of its own by default, for a page that says nothing of its video.
        let of_sites = matches!(scope, ScanScope::Site(_)) && field == ScanField::Minutes;
        let (title, detail) = field.meta();
        let id = |part: &str| {
            SharedString::from(format!("scan-{}-{}-{part}", scope_id(scope), field.id()))
        };
        let (lower, higher) = field.neighbours(value);
        let (lower_name, higher_name) = field.step_names();

        let stepper = Stepper::new(
            Label::new(field.label(value))
                .steady(field.widest())
                .spoken(id("value"))
                .when(source && !own, |label| {
                    label.text_color(theme.muted_foreground)
                }),
            [
                (id("lower"), lower_name, lower),
                (id("higher"), higher_name, higher),
            ],
        )
        .group(id("steps"), title.clone())
        .on_step(cx.listener(move |this, value: &u32, _, cx| {
            this.set_scan(scope, field, Some(*value), cx);
        }));
        let inherit = own.then(|| {
            Button::new(id("inherit"))
                .small()
                .ghost()
                .icon("icons/undo-2.svg")
                .tooltip(match of_sites {
                    true => "settings-scan-inherit-site",
                    false => "settings-scan-inherit",
                })
                .on_click(cx.listener(move |this, _, _, cx| this.set_scan(scope, field, None, cx)))
        });

        let control = div()
            .flex()
            .items_center()
            .gap_1()
            .children(inherit)
            .child(stepper);
        let row = Row::new(title, control).detail(detail);
        match (source, own) {
            (false, _) => row,
            (true, true) => row.status(t!("settings-scan-own")),
            (true, false) if of_sites => row.status(t!("settings-scan-site-default")),
            (true, false) => row.status(t!("settings-scan-inherited")),
        }
        .into_any_element()
    }

    /// Changes one value of `scope`. `None` gives a source the global value back.
    fn set_scan(
        &mut self,
        scope: ScanScope,
        field: ScanField,
        value: Option<u32>,
        cx: &mut Context<Self>,
    ) {
        let saved = self.teto.update(cx, |teto, cx| match (scope, value) {
            (ScanScope::Global, Some(value)) => {
                let mut one = ScanOverrides::default();
                *field.own(&mut one) = Some(value);
                teto.set_scan_defaults(one.over(teto.scan_values(scope)), cx)
            }
            (scope, value) => {
                let mut own = teto.scan_overrides(scope);
                *field.own(&mut own) = value;
                teto.set_scan_overrides(scope, own, cx)
            }
        });
        if let Err(error) = saved {
            Toasts::post(
                Toast::new(Outcome::Failed, "toast-settings-save-failed").detail(error),
                cx,
            );
        }
        cx.notify();
    }

    /// The panel a source's card opens: each scan setting, its own or inherited. A change applies
    /// at once, as on the settings pages.
    pub(super) fn scan_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let scope = self.scan_prompt?;
        let name = self.scope_name(scope, cx)?;
        let rows = ScanField::ALL.map(|field| self.scan_row(scope, field, cx));
        Some(
            Modal::new("teto-scan-prompt", t!("settings-scan-title", name = name))
                .w(PROMPT_WIDTH)
                .close_button()
                .detail(match scope {
                    ScanScope::Site(_) => t!("settings-scan-site-detail"),
                    _ => t!("settings-scan-detail"),
                })
                .children(rows)
                .on_dismiss(cx.listener(|this, _, _, cx| this.close_scan_prompt(cx)))
                .into_any_element(),
        )
    }

    /// The source's name, or `None` for a site that is gone.
    fn scope_name(&self, scope: ScanScope, cx: &App) -> Option<String> {
        match scope {
            ScanScope::Global => None,
            ScanScope::Jellyfin => Some(t!("settings-teto-jellyfin").to_string()),
            ScanScope::Players => Some(t!("settings-players").to_string()),
            ScanScope::Site(id) => {
                let sites = self.teto.read(cx).sites();
                Some(sites.iter().find(|site| site.id == id)?.name.clone())
            }
        }
    }
}

/// What tells a source's elements from another's.
fn scope_id(scope: ScanScope) -> String {
    match scope {
        ScanScope::Global => "global".to_owned(),
        ScanScope::Jellyfin => "jellyfin".to_owned(),
        ScanScope::Players => "players".to_owned(),
        ScanScope::Site(id) => format!("site-{}", id.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_leaves_a_value_between_two_steps_for_the_nearest_ones() {
        assert_eq!(ScanField::Rate.neighbours(9), (Some(5), Some(10)));
        assert_eq!(ScanField::Rate.neighbours(2), (None, Some(3)));
        assert_eq!(ScanField::Percent.neighbours(100), (Some(95), None));
        assert_eq!(ScanField::Minutes.neighbours(0), (None, Some(1)));
        assert_eq!(ScanField::Minutes.neighbours(240), (Some(180), None));
    }
}
