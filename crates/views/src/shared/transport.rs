use gpui::prelude::*;
use gpui::{App, SharedString, Window, div};
use i18n::t;
use state::{Hub, Way};
use ui::{Button, Side};

/// The buttons that go to the episode before, pause or resume, and go to the next one, for
/// everyone in the session the user is in. Out of a session they are off.
#[derive(IntoElement)]
pub(crate) struct Transport;

impl RenderOnce for Transport {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let together = Hub::global(cx).together.clone();
        let watching = together.read(cx).watching();
        let paused = watching.is_none_or(|watching| watching.own.moment.paused);
        let movie = watching.is_some_and(|watching| watching.own.moment.episode.is_movie());
        let leads = watching.is_some_and(|watching| watching.leads);
        let alone = together.read(cx).party().is_none();
        // Why nothing can be pressed, if so. A press on its way only holds the buttons a moment.
        let able = watching.map(|watching| watching.own.able);
        let off = match able {
            None => Some(t!("transport-nothing")),
            Some(able) if able.toggle => None,
            // A page is told where to go before its video can be told anything.
            Some(able) if able.previous || able.next => Some(t!("transport-not-started")),
            Some(_) => Some(t!("transport-no-control")),
        };
        let busy = watching.is_some_and(|watching| watching.busy);
        let held = move |button: Button, off: Option<SharedString>| match off {
            Some(reason) => button.disabled(true).reason(reason),
            None => button.disabled(busy),
        };
        let skips = |way| match able {
            Some(_) if movie => Some(t!("transport-movie")),
            Some(_) if !leads => Some(t!("transport-host-only")),
            Some(able) if able.skips(way) => None,
            Some(able) if able.toggle => Some(t!("transport-no-neighbour")),
            _ => off.clone(),
        };
        let skip = |id: &'static str, icon, tooltip, side, way| {
            let together = together.clone();
            let button = Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .belt(side)
                .tooltip_above(tooltip)
                .on_click(move |_, _, cx| {
                    together.update(cx, |together, cx| together.skip(way, cx));
                });
            held(button, skips(way))
        };
        let previous = skip(
            "previous",
            "icons/skip-back.svg",
            match alone {
                true => "transport-previous-alone",
                false => "transport-previous",
            },
            Side::Left,
            Way::Previous,
        );
        let next = skip(
            "next",
            "icons/skip-forward.svg",
            match alone {
                true => "transport-next-alone",
                false => "transport-next",
            },
            Side::Right,
            Way::Next,
        );
        let (icon, tooltip) = match paused {
            true => ("icons/play.svg", "play-resume"),
            false => ("icons/pause.svg", "play-pause"),
        };
        // One id for both states, so the button keeps its press and swaps one icon for the other.
        let toggle = Button::new("play-pause")
            .ghost()
            .small()
            .icon(icon)
            .tooltip_above(tooltip)
            .on_click(move |_, _, cx| {
                together.update(cx, |together, cx| together.toggle_pause(cx));
            });

        div()
            .flex()
            .items_center()
            .gap_2()
            .child(previous)
            .child(held(toggle, off))
            .child(next)
    }
}
