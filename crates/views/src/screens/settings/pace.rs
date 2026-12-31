use std::ops::RangeInclusive;

use gpui::prelude::*;
use gpui::{AnyElement, Context, Pixels, SharedString, px};
use i18n::t;
use state::{Hub, Pace};
use ui::{ActiveTheme as _, Button, Label, Modal};

use super::rows::Stepper;
use super::{Row, SettingsView};

/// How wide the panel stands, as the other settings prompts do.
const PROMPT_WIDTH: Pixels = px(560.);
/// The values the steps go through, the ones people pick closer together. The bounds are the ones
/// the pace itself enforces.
const SECONDS: [u32; 8] = [3, 4, 5, 7, 10, 15, 20, 30];
const MINUTES: [u32; 9] = [1, 2, 3, 5, 10, 15, 20, 30, 60];
const HOURLY: [u32; 9] = [1, 2, 4, 6, 8, 12, 15, 20, 30];

/// One of the settings that say how fast Nautiljon is asked for things.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PaceField {
    Requests,
    Anime,
    Hourly,
}

impl PaceField {
    const ALL: [Self; 3] = [Self::Requests, Self::Anime, Self::Hourly];

    fn id(self) -> &'static str {
        match self {
            Self::Requests => "requests",
            Self::Anime => "anime",
            Self::Hourly => "hourly",
        }
    }

    /// The setting's name and what it does.
    fn meta(self) -> (SharedString, SharedString) {
        match self {
            Self::Requests => (
                t!("settings-nautiljon-pace-requests"),
                t!("settings-nautiljon-pace-requests-detail"),
            ),
            Self::Anime => (
                t!("settings-nautiljon-pace-anime"),
                t!("settings-nautiljon-pace-anime-detail"),
            ),
            Self::Hourly => (
                t!("settings-nautiljon-pace-hourly"),
                t!("settings-nautiljon-pace-hourly-detail"),
            ),
        }
    }

    fn value(self, pace: &mut Pace) -> &mut u32 {
        match self {
            Self::Requests => &mut pace.request_secs,
            Self::Anime => &mut pace.anime_minutes,
            Self::Hourly => &mut pace.per_hour,
        }
    }

    /// What the lower and the higher step are called, naming what they change.
    fn step_names(self) -> (SharedString, SharedString) {
        match self {
            Self::Requests => (
                t!("settings-nautiljon-pace-requests-lower"),
                t!("settings-nautiljon-pace-requests-higher"),
            ),
            Self::Anime => (
                t!("settings-nautiljon-pace-anime-lower"),
                t!("settings-nautiljon-pace-anime-higher"),
            ),
            Self::Hourly => (
                t!("settings-nautiljon-pace-hourly-lower"),
                t!("settings-nautiljon-pace-hourly-higher"),
            ),
        }
    }

    fn bounds(self) -> RangeInclusive<u32> {
        match self {
            Self::Requests => Pace::REQUEST_SECS,
            Self::Anime => Pace::ANIME_MINUTES,
            Self::Hourly => Pace::PER_HOUR,
        }
    }

    fn label(self, value: u32) -> SharedString {
        match self {
            Self::Requests => t!("settings-scan-seconds", value = value),
            Self::Anime => t!("settings-scan-minutes-value", value = value),
            Self::Hourly => t!("settings-nautiljon-pace-hourly-value", value = value),
        }
    }

    fn steps(self) -> &'static [u32] {
        match self {
            Self::Requests => &SECONDS,
            Self::Anime => &MINUTES,
            Self::Hourly => &HOURLY,
        }
    }

    /// The values just under and over `value`, which may stand between two of the steps.
    fn neighbours(self, value: u32) -> (Option<u32>, Option<u32>) {
        let steps = self.steps().iter().copied();
        (
            steps.clone().rfind(|step| *step < value),
            steps.clone().find(|step| *step > value),
        )
    }
}

impl SettingsView {
    /// The button of Nautiljon's card that opens how fast it is asked for things.
    pub(super) fn pace_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = *cx.theme();
        Button::new("teto-pace")
            .ghost()
            .icon("icons/sliders-horizontal.svg")
            .tooltip("settings-nautiljon-pace-open")
            .tint(theme.muted_foreground)
            .size(theme.metrics.control_small)
            .px_0()
            .on_click(cx.listener(|this, _, _, cx| {
                this.pace_prompt = true;
                cx.notify();
            }))
            .into_any_element()
    }

    /// The panel that button opens: each value between its two steps. A change applies at once,
    /// as on the settings pages.
    pub(super) fn pace_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.pace_prompt {
            return None;
        }
        let rows = PaceField::ALL.map(|field| self.pace_step_row(field, cx));
        Some(
            Modal::new("teto-pace-prompt", t!("settings-nautiljon-pace-title"))
                .w(PROMPT_WIDTH)
                .close_button()
                .detail(t!("settings-nautiljon-pace-detail"))
                .children(rows)
                .on_dismiss(cx.listener(|this, _, _, cx| {
                    this.pace_prompt = false;
                    cx.notify();
                }))
                .into_any_element(),
        )
    }

    fn pace_step_row(&self, field: PaceField, cx: &mut Context<Self>) -> AnyElement {
        let list = Hub::global(cx).watchlist.clone();
        let mut pace = list.read(cx).pace(cx);
        let value = *field.value(&mut pace);
        let (title, detail) = field.meta();
        let id = |part: &str| SharedString::from(format!("pace-{}-{part}", field.id()));
        let (lower, higher) = field.neighbours(value);
        let (lower_name, higher_name) = field.step_names();
        let (least, most) = field.bounds().into_inner();
        let stepper = Stepper::new(
            Label::new(field.label(value))
                .steady([field.label(least), field.label(most)])
                .spoken(id("value")),
            [
                (id("lower"), lower_name, lower),
                (id("higher"), higher_name, higher),
            ],
        )
        .group(id("steps"), title.clone())
        .on_step(cx.listener(move |_, value: &u32, _, cx| {
            let mut pace = pace;
            *field.value(&mut pace) = *value;
            list.update(cx, |list, cx| list.set_pace(pace, cx));
            cx.notify();
        }));
        Row::new(title, stepper).detail(detail).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_is_within_the_bounds_the_pace_keeps() {
        for field in PaceField::ALL {
            let bounds = field.bounds();
            let steps = field.steps();
            assert_eq!(steps.first(), Some(bounds.start()), "{field:?}");
            assert_eq!(steps.last(), Some(bounds.end()), "{field:?}");
            assert!(steps.windows(2).all(|pair| pair[0] < pair[1]), "{field:?}");
            let usual = *field.value(&mut Pace::default());
            assert!(steps.contains(&usual), "{field:?}");
        }
    }
}
