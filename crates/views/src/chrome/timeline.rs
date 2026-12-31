use std::time::{Duration, Instant};

use ui::ActiveTheme as _;

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, Context, Entity, Global, MouseUpEvent, Pixels, Point, Render, SharedString, Task, Window,
    canvas, div,
};
use i18n::t;
use state::{AppSettings, Hub, Together};
use ui::{Label, Scrubber, ScrubberState, clock, tabular};

use crate::chrome::player_bar::LINE_DROP;
use crate::shared::seek::{SeekTime, clock_ems, moved};

/// How thick the slim seek line draws at rest and wide open, as multiples of the usual track.
const ISLAND_THIN: f32 = 0.6;
const ISLAND_THICK: f32 = 1.5;
/// How far above the bottom of the seek row the slim line's clocks stand, in pads: just over the
/// open line, whose middle is the row's.
const CLOCK_LIFT: f32 = 2.25;
/// The seek bar's track and thumb in pads, as `ui::Scrubber` draws them.
const TRACK: f32 = 0.5;
const THUMB: f32 = 1.5;
/// How often the clocks are looked at while an episode plays.
const TICK: Duration = Duration::from_millis(500);

/// The window y of the middle of the seek line as the player bar last painted it.
#[derive(Default)]
struct SeekLine(Option<Pixels>);

impl Global for SeekLine {}

/// The player bar's elapsed clock, progress bar and remaining or total clock, for the episode the
/// user watches. Along the slim line of the island and the minimal row the clocks stand above the
/// line instead and show only while it is open. A press or a drag takes the user's own player to
/// that time, once it is let go. Each redraw renders the player bar and its ancestors too, so it
/// redraws only when a clock reads differently.
pub(crate) struct Timeline {
    together: Entity<Together>,
    settings: Entity<AppSettings>,
    seek: ScrubberState,
    /// How far along the line the pointer rests, which opens a slim one.
    over: Option<f32>,
    /// How far along it is dragged and not let go yet.
    pending: Option<f32>,
    /// What the last render drew, so a tick that changes none of it draws nothing.
    drawn: Option<Drawn>,
    /// How far the slim seek line has opened, from 0 for a thin bare line to 1 for a thick one
    /// with both clocks above it. `None` for the full seek bar, with the clocks at either end.
    spread: Option<f32>,
    /// Ticks while an episode plays.
    _clock: Task<()>,
    ticking: bool,
}

/// What a tick can change on the timeline: the seconds of the position and of the whole.
#[derive(Clone, Copy, Default, PartialEq)]
struct Drawn {
    elapsed: Duration,
    total: Duration,
}

impl Timeline {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = Hub::global(cx).settings.clone();
        let together = Hub::global(cx).together.clone();
        cx.observe(&together, |this, _, cx| this.follow(cx))
            .detach();
        cx.observe(&settings, |_, _, cx| cx.notify()).detach();
        Self {
            together,
            settings,
            seek: ScrubberState::new("seek"),
            over: None,
            pending: None,
            drawn: None,
            spread: None,
            _clock: Task::ready(()),
            ticking: false,
        }
    }

    /// Draws the slim seek line opened as far as `spread` says, or the full seek bar for `None`.
    /// It redraws only when that changes.
    pub fn spread(&mut self, spread: Option<f32>, cx: &mut Context<Self>) {
        if self.spread != spread {
            self.spread = spread;
            cx.notify();
        }
    }

    /// Forgets that the pointer rested on the line once it has left the player bar, even when
    /// the island slides out from under a still pointer and hands on no last move.
    pub fn leave(&mut self) {
        self.over = None;
    }

    /// Whether the pointer rests over the seek bar, as of the last move the player bar handed on.
    pub fn over_seek(&self) -> bool {
        self.over.is_some() || self.pending.is_some()
    }

    /// Follows the pointer over the player bar.
    pub fn hover(&mut self, position: Point<Pixels>, cx: &mut Context<Self>) {
        let pad = cx.theme().metrics.pad;
        let over = self.seek.hovered(position, pad);
        if moved(self.over, over) {
            self.over = over;
            cx.notify();
        }
    }

    /// Takes the user's player where the drag was let go.
    fn commit(&mut self, cx: &mut Context<Self>) {
        let Some(fraction) = self.pending.take() else {
            return;
        };
        let to = self.shown(cx).total.mul_f32(fraction);
        self.together
            .update(cx, |together, cx| together.seek(to, cx));
        cx.notify();
    }

    /// Redraws when what the timeline shows has changed since the last render, and keeps time
    /// between two readings of the player while it plays.
    fn follow(&mut self, cx: &mut Context<Self>) {
        if self.drawn != Some(self.shown(cx)) {
            cx.notify();
        }
        let playing = self
            .together
            .read(cx)
            .watching()
            .is_some_and(|watching| !watching.own.moment.paused);
        if playing == self.ticking {
            return;
        }
        self.ticking = playing;
        self._clock = match playing {
            false => Task::ready(()),
            true => cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(TICK).await;
                    if this.update(cx, |this, cx| this.follow(cx)).is_err() {
                        return;
                    }
                }
            }),
        };
    }

    /// Where the episode is now and how long it lasts, in whole seconds.
    fn shown(&self, cx: &App) -> Drawn {
        let Some(watching) = self.together.read(cx).watching() else {
            return Drawn::default();
        };
        let total = watching.own.length.unwrap_or_default();
        let elapsed = watching.own.moment.position_at(Instant::now());
        // A player that stopped at the end is not read past it.
        let elapsed = match total.is_zero() {
            true => elapsed,
            false => elapsed.min(total),
        };
        let whole = |time: Duration| Duration::from_secs(time.as_secs());
        Drawn {
            elapsed: whole(elapsed),
            total: whole(total),
        }
    }
}

impl Render for Timeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Drawn { elapsed, total } = self.shown(cx);
        self.drawn = Some(Drawn { elapsed, total });
        let theme = *cx.theme();
        let muted = theme.muted_foreground;
        let empty = muted.opacity(0.3);
        // The slim line's clocks take the room of what stands over it, so they read a step larger
        // and a little brighter than the tiny muted ones beside a full seek bar.
        let (clock_text, ink) = match self.spread {
            Some(_) => (theme.text(ui::Text::Small), theme.foreground.opacity(0.7)),
            None => (theme.text(ui::Text::Tiny), muted),
        };

        let time_left = self.settings.read(cx).player_bar_time_left();
        let seekable = !total.is_zero()
            && self
                .together
                .read(cx)
                .watching()
                .is_some_and(|watching| watching.own.able.seek);
        let pending = self.pending.filter(|_| seekable);
        // While it is dragged, the clocks read where it would be let go.
        let elapsed = pending.map_or(elapsed, |at| total.mul_f32(at));
        let time = SeekTime::of(elapsed, total, pending, false, time_left);
        let bubble = pending
            .or(self.over)
            .filter(|_| seekable)
            .map(|at| (at, clock(total.mul_f32(at))));
        let clock_width = clock_text * clock_ems(total, time_left);

        let clock_label = |id: &'static str, text: SharedString, align_end: bool| {
            Label::new(text)
                .spoken(id)
                .w(clock_width)
                .flex_none()
                .whitespace_nowrap()
                .text_size(clock_text)
                .font_features(tabular())
                .text_color(ink)
                .when_else(align_end, |this| this.text_right(), |this| this.text_left())
        };

        // The remaining or total clock, whichever the settings ask for.
        let closing = |align_end: bool| match time_left {
            true => clock_label("player-time-left", time.end.text.clone(), align_end)
                .when_some(time.end.spoken.clone(), |this, spoken| this.said(spoken)),
            false => clock_label("player-duration", clock(total), align_end),
        };
        // The slim line rests thin and bare, and swells with its clocks as it opens. Its
        // thumb is part of the line rather than a dot of its own: at rest it is as thick as the
        // line and its colour, and it grows and lightens to a full thumb as the line opens. The
        // line and thumb follow the spring past either end, while colours stay within it.
        let (thickness, pin, dot) = match self.spread {
            Some(spread) => {
                let thickness = ISLAND_THIN + (ISLAND_THICK - ISLAND_THIN) * spread;
                let flush = thickness * TRACK / THUMB;
                (
                    thickness,
                    ui::mix(theme.progress_bar, theme.foreground, spread.clamp(0., 1.)),
                    flush + (1. - flush) * spread,
                )
            }
            None => (1., theme.foreground, 1.),
        };
        // The slim line stands just under the title and episode, so its hit area reaches no
        // higher than the gap between them.
        let above = self.spread.map(|_| theme.metrics.pad * LINE_DROP);

        div()
            .id("player-seek")
            .role(Role::Group)
            .aria_label(t!("player-position"))
            .relative()
            .flex()
            .items_center()
            .gap_2()
            .w_full()
            // The clocks stand above the line at its two ends and show as it opens. They stay in
            // the tree while it is shut, clear, so a screen reader still has the time left. They
            // come before the seek bar so its bubble paints over them.
            .when_some(self.spread, |this, spread| {
                let spread = spread.clamp(0., 1.);
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        .bottom(theme.metrics.pad * CLOCK_LIFT)
                        .flex()
                        .justify_between()
                        .child(
                            clock_label("player-elapsed", time.elapsed.clone(), false)
                                .opacity(spread),
                        )
                        .child(closing(true).opacity(spread)),
                )
            })
            .when(self.spread.is_none(), |this| {
                this.child(clock_label("player-elapsed", time.elapsed.clone(), true))
            })
            .child(
                div().flex_1().min_w_0().child(
                    Scrubber::new(&self.seek, time.progress)
                        .name(t!("player-position"))
                        .value(clock(elapsed))
                        .thickness(thickness)
                        .thumb_scale(dot)
                        .colors(theme.progress_bar, empty, pin)
                        .enabled(seekable)
                        .when_some(bubble, |this, (at, text)| this.bubble(at, text))
                        .on_move(cx.listener(|this, fraction: &f32, _, cx| {
                            this.pending = Some(*fraction);
                            cx.notify();
                        }))
                        .on_release(cx.listener(|this, _: &MouseUpEvent, _, cx| this.commit(cx)))
                        .when_some(above, |this, above| this.reach_above(above)),
                ),
            )
            .when(self.spread.is_none(), |this| this.child(closing(false)))
            .child(
                canvas(
                    move |bounds, _, cx| {
                        let line = match above {
                            Some(above) => bounds.origin.y + above,
                            None => bounds.center().y,
                        };
                        cx.default_global::<SeekLine>().0 = Some(line);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .inset_0(),
            )
    }
}
