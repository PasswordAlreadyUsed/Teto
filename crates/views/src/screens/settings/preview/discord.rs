//! A replica of the activity card Discord shows in a profile, in Discord's own dark theme, sizes
//! and type. It draws the very status `state::Discord` sends for the anime watched now, or one of
//! no anime in particular while nothing is watched. Screen readers hear it as a named group of
//! its lines and buttons.

use std::cell::Cell;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, Context, Div, FontWeight, Img, Pixels, SharedString, Window, div, img, px,
    relative, rgb, svg,
};
use i18n::t;
use state::{Hub, Presence};
use ui::{ActiveTheme as _, Artwork, Label, Text, tabular};

use super::PreviewFrame;
use super::Tick;
use crate::screens::settings::SettingsView;
use crate::shared::anime::POSTER_ICON;

/// The face Discord's cards are set in here.
const FONT: &str = "Inter";
/// The activity card's own fill.
const CARD: u32 = 0x2b2d31;
/// The card's header line, "Watching …".
const HEADER: u32 = 0xdbdee1;
/// The anime's title.
const TITLE: u32 = 0xf2f3f5;
/// The line of the episode.
const TEXT: u32 = 0xdbdee1;
/// The times either side of the progress bar.
const MUTED: u32 = 0x949ba4;
/// The progress bar's track and its fill.
const BAR: u32 = 0x4e5058;
const BAR_FILL: u32 = 0xdbdee1;
/// A button and its label.
const BUTTON: u32 = 0x4e5058;
const BUTTON_TEXT: u32 = 0xffffff;
/// How wide the card stands and how far its content sits from its edge.
const CARD_WIDTH: Pixels = px(372.);
const CARD_PAD: Pixels = px(12.);
const CARD_RADIUS: Pixels = px(8.);
/// How much room the popout leaves around the card.
const SURFACE_PAD: Pixels = px(20.);
/// The large image, its corners and the gap to the text beside it.
const ART: Pixels = px(120.);
const ART_RADIUS: Pixels = px(8.);
const ART_GAP: Pixels = px(12.);
/// The mark standing for the application's own icon, as a share of the image.
const APP_MARK_SHARE: f32 = 0.4;
/// Teto's icon on the corner of the image, and how far it stands out of it.
const BADGE: Pixels = px(32.);
const BADGE_OUT: Pixels = px(4.);
const BADGE_ICON: &str = "brand/teto.svg";
/// Discord's type sizes: the header, the title, the line under it, the times and the buttons.
const HEADER_SIZE: Pixels = px(14.);
const TITLE_SIZE: Pixels = px(16.);
const TEXT_SIZE: Pixels = px(14.);
const TIME_SIZE: Pixels = px(14.);
const BUTTON_SIZE: Pixels = px(14.);
/// The progress bar's height, and the room between it and the times either side.
const BAR_HEIGHT: Pixels = px(4.);
const BAR_GAP: Pixels = px(12.);
/// The room between the text and the times under it.
const TIME_GAP: Pixels = px(8.);
/// A button's height and corners, and the gap between two.
const BUTTON_HEIGHT: Pixels = px(32.);
const BUTTON_RADIUS: Pixels = px(8.);
const BUTTON_GAP: Pixels = px(8.);

/// What the Discord page's preview keeps between frames.
pub(in crate::screens::settings) struct DiscordPreview {
    /// When settings opened, which the times of the neutral status count from.
    since: Cell<i64>,
    /// The second-hand that moves the elapsed time on.
    tick: Tick,
}

impl DiscordPreview {
    pub(in crate::screens::settings) fn new() -> Self {
        Self {
            since: Cell::new(unix_time().as_secs() as i64),
            tick: Tick::default(),
        }
    }

    /// Settings opened, so the neutral status counts from a new start.
    pub(super) fn opened(&self) {
        self.since.set(unix_time().as_secs() as i64);
    }
}

/// The Discord page's card over the line that says where the status stands. While the status is
/// off the card dims.
pub(in crate::screens::settings) fn preview(
    state: &DiscordPreview,
    view: &SettingsView,
    window: &Window,
    cx: &mut Context<SettingsView>,
) -> AnyElement {
    let theme = *cx.theme();
    let on = view.settings.read(cx).discord_presence();
    let discord = Hub::global(cx).discord.read(cx);
    let presence = match discord.presence() {
        Some(presence) => presence.clone(),
        None => discord.sample(state.since.get(), cx),
    };
    let now = unix_time();
    if on && presence.times.is_some() {
        let next = Duration::from_secs(1) - Duration::from_nanos(u64::from(now.subsec_nanos()));
        state.tick.after(next, window, cx);
    }

    let header = match view.settings.read(cx).discord_application() {
        Some(_) => t!("settings-discord-preview-watching"),
        None => t!("settings-discord-preview-teto"),
    };
    let card = card(header, &presence, now.as_secs() as i64);
    PreviewFrame::new(
        div()
            .w_full()
            .flex()
            .flex_col()
            .items_center()
            .gap(CARD_PAD)
            .p(SURFACE_PAD)
            .bg(theme.background)
            .child(card.when(!on, |card| card.opacity(super::DIMMED)))
            .child(
                Label::new(view.discord_standing(cx))
                    .status("discord-standing")
                    .text_size(theme.text(Text::Small))
                    .text_color(theme.muted_foreground)
                    .text_center(),
            ),
    )
    .into_any_element()
}

/// The status as Discord lays it out under `header`, at `now` in seconds since 1970.
fn card(header: SharedString, presence: &Presence, now: i64) -> impl IntoElement + Styled {
    let buttons = presence.buttons.iter().enumerate().map(|(place, button)| {
        div()
            .id(("discord-preview-button", place))
            .role(Role::Label)
            .aria_label(button.label.clone())
            .h(BUTTON_HEIGHT)
            .w_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(BUTTON_RADIUS)
            .bg(rgb(BUTTON))
            .text_size(BUTTON_SIZE)
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(BUTTON_TEXT))
            .child(button.label.clone())
    });

    div()
        .id("discord-preview")
        .role(Role::Group)
        .aria_label(t!("settings-discord-preview"))
        .w(CARD_WIDTH)
        .max_w_full()
        .p(CARD_PAD)
        .flex()
        .flex_col()
        .gap(CARD_PAD)
        .rounded(CARD_RADIUS)
        .bg(rgb(CARD))
        .font_family(FONT)
        .child(
            Label::new(header)
                .spoken("discord-preview-header")
                .min_w_0()
                .text_size(HEADER_SIZE)
                .text_color(rgb(HEADER))
                .truncate(),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(ART_GAP)
                .child(
                    div()
                        .relative()
                        .flex_none()
                        .child(image(presence.poster.clone()))
                        .when(presence.signed && presence.poster.is_some(), |art| {
                            art.child(badge())
                        }),
                )
                .child(details(presence, now)),
        )
        .when(!presence.buttons.is_empty(), |card| {
            card.child(div().flex().flex_col().gap(BUTTON_GAP).children(buttons))
        })
}

/// The poster cut to a square as Discord does, or the place of the application's own icon, which
/// Discord shows for a status without a picture.
fn image(poster: Option<String>) -> AnyElement {
    match poster {
        Some(url) => Artwork::new(Some(url))
            .size(ART)
            .corner_radius(ART_RADIUS)
            .fallback(POSTER_ICON)
            .into_any_element(),
        None => div()
            .flex_none()
            .size(ART)
            .flex()
            .items_center()
            .justify_center()
            .rounded(ART_RADIUS)
            .bg(rgb(BAR))
            .child(
                svg()
                    .path(icons::path(POSTER_ICON))
                    .size(ART * APP_MARK_SHARE)
                    .text_color(rgb(MUTED)),
            )
            .into_any_element(),
    }
}

/// Teto's icon, which leads to its page.
fn badge() -> Img {
    img(BADGE_ICON)
        .absolute()
        .right(-BADGE_OUT)
        .bottom(-BADGE_OUT)
        .size(BADGE)
        .rounded_full()
        .bg(rgb(CARD))
}

/// The text beside the image: the title, the episode, and how far it is.
fn details(presence: &Presence, now: i64) -> Div {
    let time = |id: &'static str, value: i64| {
        Label::new(clock(value))
            .spoken(id)
            .flex_none()
            .text_size(TIME_SIZE)
            .text_color(rgb(MUTED))
            .font_features(tabular())
    };
    let times = presence.times.map(|(start, end)| {
        let total = (end - start).max(1);
        let elapsed = (now - start).clamp(0, total);
        div()
            .mt(TIME_GAP)
            .flex()
            .items_center()
            .gap(BAR_GAP)
            .child(time("discord-preview-elapsed", elapsed))
            .child(
                div()
                    .flex_1()
                    .h(BAR_HEIGHT)
                    .rounded_full()
                    .bg(rgb(BAR))
                    .child(
                        div()
                            .h_full()
                            .w(relative(elapsed as f32 / total as f32))
                            .rounded_full()
                            .bg(rgb(BAR_FILL)),
                    ),
            )
            .child(time("discord-preview-total", total))
    });

    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_col()
        .child(
            Label::new(SharedString::from(presence.title.clone()))
                .spoken("discord-preview-title")
                .text_size(TITLE_SIZE)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(TITLE))
                .truncate(),
        )
        .children(presence.place.clone().map(|place| {
            Label::new(SharedString::from(place))
                .spoken("discord-preview-place")
                .text_size(TEXT_SIZE)
                .text_color(rgb(TEXT))
                .truncate()
        }))
        .children(times)
}

/// A time in seconds the way Discord counts it, minutes and seconds both padded.
fn clock(total: i64) -> String {
    match total / 3600 {
        0 => format!("{:02}:{:02}", total / 60, total % 60),
        hours => format!("{hours:02}:{:02}:{:02}", total % 3600 / 60, total % 60),
    }
}

fn unix_time() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}
