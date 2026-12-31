use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Div, ElementId, Entity, FontWeight, Pixels, Rems, SharedString, TextShadow,
    Window, div, px, relative, rems,
};
use ui::{ActiveTheme as _, Artwork, LEADING, Label, Tails as _, Text, Theme, smoothstep, snapped};

/// The space between the cover and the text beside it.
const COVER_GAP: Rems = rems(1.25);
/// The room under the cover of a hero that stands at rest.
const COVER_FOOT: Rems = rems(1.5);
/// The space between the lines of a hero's text at rest: the eyebrow, the title, the meta and
/// the actions.
const LINE_GAP: Rems = rems(0.5);
/// The room the actions keep above them at rest, on top of the space between the lines.
const ACTIONS_LIFT: Rems = rems(0.25);
/// How far the eyebrow drifts up as it fades out of a folding hero.
const EYEBROW_DRIFT: Pixels = px(6.);
/// The part of a hero's fold the eyebrow fades out over.
const EYEBROW_FADE: f32 = 0.35;
/// The part of a hero's fold the actions under its meta fade out over, drifting up as far as
/// `ACTIONS_DRIFT`. They are gone before those at the right edge come.
const ACTIONS_OUT: f32 = 0.42;
const ACTIONS_DRIFT: Pixels = px(6.);
/// Where in a hero's fold its actions start to come in at the right edge, the part of it they
/// take to fade in, and how far right of the edge they slide in from. The text makes way for
/// them between `ACTIONS_OUT` and `ACTIONS_IN`, while no actions stand at all.
const ACTIONS_IN: f32 = 0.48;
const ACTIONS_IN_SPAN: f32 = 0.46;
const ACTIONS_SLIDE: Pixels = px(8.);
/// The part of a hero's fold the text shadows fade out over, as the hero leaves its banner.
const SHADOW_FADE: f32 = 0.6;
/// The blur of each shadow stacked under the hero's text over a banner. A tight one gives the
/// shadow a core and a wider one softens its edge.
const TEXT_SHADOW: [f32; 2] = [2., 8.];
/// How much of the page colour the hero's text shadows carry.
const TEXT_SHADOW_STRENGTH: f32 = 0.5;
/// The room the title's clip leaves around its line, so the widest shadow fades out before the
/// clip cuts it.
const SHADOW_ROOM: Pixels = px(TEXT_SHADOW[1] * 2.);
/// The space between the buttons in a row of hero actions.
const ACTION_GAP: Rems = rems(0.5);
/// The line of facts under a hero title, joined by bullets, which reach screen readers as labels.
#[derive(IntoElement, Default)]
pub(crate) struct HeroMetaStrip {
    items: Vec<SharedString>,
    /// The room kept around a strip held to one line, see [`HeroMetaStrip::one_line`].
    one_line: Option<Pixels>,
}

impl HeroMetaStrip {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn text(mut self, text: impl Into<SharedString>) -> Self {
        self.items.push(text.into());
        self
    }

    /// Holds the strip to its first line, with `room` around it inside its clip for a text
    /// shadow and handed back as margin. The facts that do not fit whole wrap out of sight below
    /// the clip rather than onto a second line, so the strip keeps its height whatever its width.
    pub(crate) fn one_line(mut self, room: Pixels) -> Self {
        self.one_line = Some(room);
        self
    }
}

impl RenderOnce for HeroMetaStrip {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.theme();
        let mut strip = div()
            .flex()
            .flex_wrap()
            .items_center()
            .min_w_0()
            .gap_1()
            .text_size(theme.text(Text::Small))
            .text_color(theme.muted_foreground)
            .when_some(self.one_line, |strip, room| {
                // A second line starts below the room, so not even its shadow reaches the clip.
                strip
                    .h(line(theme.text(Text::Small), window) + room * 2.)
                    .p(room)
                    .m(-room)
                    .gap_y(room * 2.)
                    .overflow_hidden()
            });

        for (index, text) in self.items.into_iter().enumerate() {
            let item = Label::new(text).spoken(("hero-meta", index)).flex_none();
            strip = strip.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_1()
                    .when(index > 0, |this| this.child("•"))
                    .child(item),
            );
        }

        strip
    }
}

#[derive(IntoElement)]
pub(crate) struct PageHero {
    id: ElementId,
    title: SharedString,
    fallback: Option<SharedString>,
    accent: bool,
    eyebrow: Option<SharedString>,
    meta: Option<HeroMetaStrip>,
    /// The hero's buttons, in the order they stand under the meta at rest.
    actions: Vec<AnyElement>,
    shadowed: bool,
    /// How far the hero has folded into a page's compact header when it is pinned over one, and
    /// the room it keeps above its cover at rest.
    fold: Option<(f32, Pixels)>,
}

/// The heights a hero pinned over a page folds between.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FoldHeights {
    /// How tall the hero stands at rest below its cover's top, the room under the cover
    /// included, which is the room the page keeps for it.
    pub(crate) rest: Pixels,
    /// The room the compact header keeps above and below what it holds.
    pub(crate) pad: Pixels,
    /// How tall the compact header stands.
    pub(crate) compact: Pixels,
}

/// Where a hero pinned over a page stands at rest, measured in the page's content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Resting {
    /// How far below the top of the page's content the hero's top stands.
    pub(crate) start: Pixels,
    /// How tall the hero stands, the room above its cover included.
    pub(crate) height: Pixels,
    /// The room the hero keeps above its cover.
    pub(crate) above: Pixels,
}

impl FoldHeights {
    /// Where the hero rests on a page that stands its cover `top` below the top of its content.
    /// It keeps the compact header's padding above the cover, or what room the page has there
    /// when that is less, so the cover rests on the pixel it would unpinned, its foot on the end
    /// of the room the page keeps, and its top never reaches the top of the sheet as it folds.
    pub(crate) fn resting(&self, top: Pixels) -> Resting {
        let above = self.pad.min(top.max(Pixels::ZERO));
        Resting {
            start: top - above,
            height: above + self.rest,
            above,
        }
    }
}

impl PageHero {
    pub(crate) fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            fallback: None,
            accent: false,
            eyebrow: None,
            meta: None,
            actions: Vec::new(),
            shadowed: false,
            fold: None,
        }
    }

    /// The corner radius of the hero cover at rest.
    fn cover_radius(theme: &Theme) -> Pixels {
        theme.radius * 1.5
    }

    pub(crate) fn fallback(mut self, icon: impl Into<SharedString>) -> Self {
        self.fallback = Some(icon.into());
        self
    }

    pub(crate) fn accent(mut self) -> Self {
        self.accent = true;
        self
    }

    pub(crate) fn eyebrow(mut self, eyebrow: impl Into<SharedString>) -> Self {
        self.eyebrow = Some(eyebrow.into());
        self
    }

    pub(crate) fn meta(mut self, meta: HeroMetaStrip) -> Self {
        self.meta = Some(meta);
        self
    }

    /// Adds a button to the hero's actions, after those added before it. At rest they stand in
    /// that order under the meta. Folded into a page's compact header they stand against its
    /// right edge in the reverse order, so the first of them, Play, ends the row there.
    pub(crate) fn action(mut self, action: impl IntoElement) -> Self {
        self.actions.push(action.into_any_element());
        self
    }

    /// Lays a shadow in the page colour under the eyebrow, the title and the meta, so they stay
    /// legible over a banner behind the hero. Without blurs the text goes without.
    pub(crate) fn shadowed(mut self) -> Self {
        self.shadowed = true;
        self
    }

    /// The heights the hero folds between when a page pins it over its top.
    pub(super) fn fold_heights(&self, window: &Window, cx: &App) -> FoldHeights {
        self.folding(window, cx.theme()).heights()
    }

    /// Draws the hero pinned over a page as its header, `progress` of the way from standing at
    /// rest at 0 to the compact header at 1, with `above` of room over its cover at rest, see
    /// [`FoldHeights::resting`]. Its cover keeps its top left corner where it stands all the
    /// way, while its actions leave from under the meta and then come in at the right edge.
    pub(super) fn folded(mut self, progress: f32, above: Pixels) -> Self {
        self.fold = Some((progress, above));
        self
    }

    fn folding(&self, window: &Window, theme: &Theme) -> Folding {
        let lines = Lines {
            eyebrow: self.eyebrow.is_some(),
            meta: self.meta.is_some(),
            actions: !self.actions.is_empty(),
        };
        Folding::of(lines, window, theme)
    }
}

impl RenderOnce for PageHero {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.theme();
        let folding = self.folding(window, &theme);
        let pose = self
            .fold
            .map(|(progress, above)| folding.at(progress, above));

        let (art, radius, title_size, shade) = match pose {
            Some(pose) => (pose.cover, pose.radius, pose.title_size, pose.shade),
            None => (
                theme.metrics.cover,
                Self::cover_radius(&theme),
                theme.text(Text::Display),
                1.,
            ),
        };
        let shadow = (self.shadowed && ui::effects() && shade > 0.).then(|| {
            TEXT_SHADOW.map(|blur| {
                TextShadow::new(theme.background.opacity(TEXT_SHADOW_STRENGTH * shade))
                    .blur(px(blur))
            })
        });

        let row = div()
            .id(self.id.clone())
            .flex()
            .flex_none()
            .map(|row| match pose {
                None => row.items_end().gap(COVER_GAP).pb(COVER_FOOT),
                Some(pose) => row
                    .items_start()
                    .h(pose.height)
                    .pt(pose.pad_top)
                    .pb(pose.pad_bottom)
                    .gap(pose.gap),
            });
        let column = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h(art)
            .justify_end()
            .gap(LINE_GAP)
            .line_height(relative(LEADING));
        let eyebrow = self.eyebrow.map(|eyebrow| {
            div()
                .when_some(shadow, |this, shadow| this.text_shadow(shadow))
                .child(Label::new(eyebrow).eyebrow().spoken("hero-eyebrow"))
        });

        let artwork = Artwork::new(None::<String>)
            .size(art)
            .corner_radius(radius)
            .when_some(self.fallback, Artwork::fallback)
            .when(self.accent, Artwork::accent);
        // A placeholder tile is see-through, so over a banner the page colour under it keeps the
        // banner from showing through.
        let cover = div()
            .flex_none()
            .when_some(pose, |this, pose| this.mt(pose.cover_top))
            .child(
                div()
                    .rounded(radius)
                    .when(self.shadowed, |this| this.bg(theme.background))
                    .child(artwork),
            );

        row.child(cover).child({
            let title = div()
                .flex()
                .items_center()
                .gap_3()
                .min_w_0()
                .text_size(title_size)
                .font_weight(FontWeight::BOLD)
                .child(
                    div()
                        .id((self.id.clone(), "title"))
                        .role(Role::Heading)
                        .aria_level(1)
                        .aria_label(self.title.clone())
                        .min_w_0()
                        .truncate()
                        .tails()
                        .when_some(shadow, |this, shadow| {
                            // The title clips its line, so it takes room for the
                            // shadow inside the clip and hands it back as margin.
                            this.text_shadow(shadow)
                                .pt(SHADOW_ROOM)
                                .mt(-SHADOW_ROOM)
                                .px(SHADOW_ROOM)
                                .mx(-SHADOW_ROOM)
                        })
                        .child(ui::ClippedText::new("text", self.title)),
                );
            let meta = |meta: HeroMetaStrip| {
                div()
                    .when_some(shadow, |this, shadow| this.text_shadow(shadow))
                    .child(meta)
            };
            match pose {
                Some(pose) => {
                    let actions = (!self.actions.is_empty()).then(|| {
                        Actions::measured(
                            self.actions,
                            (self.id.clone(), "hero-actions-width"),
                            window,
                            cx,
                        )
                    });
                    Column {
                        eyebrow,
                        title,
                        meta: self.meta.map(|strip| meta(strip.one_line(SHADOW_ROOM))),
                        actions,
                    }
                    .place(&pose, &folding, window)
                }
                None => column
                    .children(eyebrow)
                    .child(title)
                    .children(self.meta.map(meta))
                    .when(!self.actions.is_empty(), |column| {
                        column.child(div().pt(ACTIONS_LIFT).child(action_row(self.actions)))
                    }),
            }
        })
    }
}

/// Which lines a hero's text column stands besides its title.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Lines {
    eyebrow: bool,
    meta: bool,
    actions: bool,
}

/// The sizes a folding hero moves between: at 0 its look at rest, the text column standing on
/// the cover's foot with the actions last, and at 1 a compact header that stands its cover as a
/// table row does, the title and the meta stacked beside it and the actions at the right edge.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Folding {
    /// The cover's side at rest.
    cover: Pixels,
    /// How tall the cover and the text beside it stand at rest, the taller of the two.
    rest: Pixels,
    /// The room under the cover at rest.
    foot: Pixels,
    /// The space between the cover and the text at rest.
    gap: Pixels,
    /// The cover's side compact, a table row's cover.
    thumb: Pixels,
    /// The space between the cover and the text compact.
    thumb_gap: Pixels,
    /// The padding above and below the compact header's content.
    pad: Pixels,
    /// How tall the compact header's content stands, the tallest of its cover, actions and text.
    inner: Pixels,
    /// The cover's corner radius at rest and compact.
    radius: (Pixels, Pixels),
    /// The title's text size at rest and compact.
    title: (Pixels, Pixels),
    /// The height of the title's line at rest and compact.
    title_line: (Pixels, Pixels),
    /// How far the text at rest stands below where the lines stacked on the actions would put
    /// it, to land on the pixel a column of them lands on.
    settle: Pixels,
    /// The height of the meta line and of the eyebrow.
    small: Pixels,
    /// The height of the actions.
    control: Pixels,
    /// The space between the lines of the text at rest.
    spacing: Pixels,
    /// The extra room above the actions at rest.
    lift: Pixels,
    /// The space the text leaves before the actions where they stand beside it.
    aside: Pixels,
    lines: Lines,
}

/// A folding hero at one point of its fold. Placements are measured from the top of the
/// `art` tall box the text and actions stand in.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Pose {
    /// The whole hero's height, its padding included.
    height: Pixels,
    pad_top: Pixels,
    pad_bottom: Pixels,
    /// The height of the box the cover, text and actions stand in.
    art: Pixels,
    /// The cover's side, how far below the box's top it stands and its corner radius.
    cover: Pixels,
    cover_top: Pixels,
    radius: Pixels,
    /// The space between the cover and the text.
    gap: Pixels,
    title_size: Pixels,
    title_line: Pixels,
    title_top: Pixels,
    /// Whether the title is between its resting and compact sizes and has to draw unhinted.
    scaling: bool,
    meta_top: Pixels,
    /// How opaque the actions under the meta stand, and where. They stand nowhere at 0.
    below: f32,
    below_top: Pixels,
    /// How opaque the actions at the right edge stand, where, and how far past the edge they
    /// still stand as they slide in. They stand nowhere at 0.
    edge: f32,
    edge_top: Pixels,
    slide: Pixels,
    /// How much of the room the actions at the right edge take the text gives up, from 0 while
    /// they stand nowhere to 1 before they start to show.
    beside: f32,
    /// How much wider the text column stands than at rest, as the cover and its gap shrink.
    grown: Pixels,
    /// How opaque the eyebrow stands, and how far it has drifted up.
    eyebrow: f32,
    drift: Pixels,
    /// How strong the text shadows still are.
    shade: f32,
}

/// The parts of a folding hero's text column, which it places for a pose.
struct Column {
    eyebrow: Option<Div>,
    title: Div,
    meta: Option<Div>,
    actions: Option<Actions>,
}

/// A folding hero's buttons, and how wide their row stands.
struct Actions {
    buttons: Vec<AnyElement>,
    /// How wide the row stands, unknown until it has been laid out once.
    width: Option<Pixels>,
    /// Where the row reports its width once laid out.
    measured: Entity<Option<Pixels>>,
}

impl Folding {
    fn of(lines: Lines, window: &Window, theme: &Theme) -> Self {
        let metrics = theme.metrics;
        let rem = window.rem_size();
        let spacing = LINE_GAP.to_pixels(rem);
        let lift = ACTIONS_LIFT.to_pixels(rem);
        let small = line(theme.text(Text::Small), window);
        let display = theme.text(Text::Display);
        let title = match lines.meta {
            // A title with a line under it takes a row title's size, so the two lines stand as
            // tall as the cover beside them.
            true => theme.text(Text::Heading),
            false => theme.text(Text::Large),
        };
        let title_line = (line(display, window), line(title, window));
        let stack = title_line.1
            + match lines.meta {
                true => small,
                false => Pixels::ZERO,
            };
        // At rest the text stands as a column of its own, one line after another.
        let column = [
            lines.eyebrow.then_some(small),
            Some(title_line.0),
            lines.meta.then_some(small),
            lines.actions.then_some(lift + metrics.control),
        ]
        .into_iter()
        .flatten()
        .fold(-spacing, |column, line| column + spacing + line);
        let mut folding = Self {
            cover: metrics.cover,
            rest: snapped(metrics.cover.max(column), window),
            foot: snapped(COVER_FOOT.to_pixels(rem), window),
            gap: COVER_GAP.to_pixels(rem),
            thumb: metrics.table_thumb,
            thumb_gap: metrics.pad * 1.5,
            pad: snapped(metrics.pad * 1.25, window),
            inner: snapped(metrics.table_thumb.max(metrics.control).max(stack), window),
            radius: radii(theme),
            title: (display, title),
            title_line,
            settle: Pixels::ZERO,
            small,
            control: metrics.control,
            spacing,
            lift,
            aside: metrics.pad * 2.,
            lines,
        };
        // A column rounds the edges it stacks up to the nearest pixel, while a length set by hand
        // rounds a half toward zero, so the text takes the column's pixel before it is placed.
        let resting = folding.title_tops().0;
        folding.settle = snapped(resting, window) - resting;
        folding
    }

    fn heights(&self) -> FoldHeights {
        FoldHeights {
            rest: self.rest + self.foot,
            pad: self.pad,
            compact: self.inner + self.pad * 2.,
        }
    }

    /// The space between the title and the meta compact, where the two lines fill the height
    /// the cover stands.
    fn meta_gap(&self) -> Pixels {
        (self.inner - self.title_line.1 - self.small).max(Pixels::ZERO)
    }

    /// Where the title's line starts at rest and compact. At rest the actions stand on the
    /// foot, the meta above them and the title above that; compact, the title and the meta stand
    /// in the middle beside the cover.
    fn title_tops(&self) -> (Pixels, Pixels) {
        let actions = match self.lines.actions {
            true => self.control + self.lift + self.spacing,
            false => Pixels::ZERO,
        };
        let (rest_meta, compact_meta) = match self.lines.meta {
            true => (self.small + self.spacing, self.meta_gap() + self.small),
            false => (Pixels::ZERO, Pixels::ZERO),
        };
        (
            self.rest - actions - rest_meta - self.title_line.0 + self.settle,
            (self.inner - self.title_line.1 - compact_meta) / 2.,
        )
    }

    /// The total width the text column gains from the shrinking cover and gap by the end of the
    /// fold.
    fn full_growth(&self) -> Pixels {
        (self.cover - self.thumb) + (self.gap - self.thumb_gap)
    }

    /// How far from the column's right edge the meta strip lays out and clips for `pose`, given
    /// the edge actions' width. The layout width moves monotonically from the resting width to
    /// the compact width and never dips below it while the cover is still shrinking. The clip
    /// keeps a strip that fills the compact width from touching the edge buttons as they fade in.
    fn meta_bounds(&self, pose: &Pose, actions: Option<Pixels>) -> (Pixels, Pixels) {
        let reach = actions.map_or(Pixels::ZERO, |width| width + self.aside);
        let narrow = (reach - self.full_growth()).max(Pixels::ZERO);
        let layout = pose.grown + narrow * pose.beside;
        let clip = match (pose.edge > 0., actions) {
            (true, Some(width)) => layout.max((width - pose.slide).max(Pixels::ZERO)),
            _ => layout,
        };
        (layout, clip)
    }

    /// The hero `progress` of the way through its fold, keeping `above` of room over its cover
    /// at rest. The sizes that make its height move in step with the progress, which follows the
    /// scroll, so the hero's foot stays on the content below it; the type and the places it
    /// settles into ease in and out. The actions under the meta are gone before those at the
    /// right edge come, so only one row of them ever stands.
    fn at(&self, progress: f32, above: Pixels) -> Pose {
        let linear = progress.clamp(0., 1.);
        let eased = smoothstep(linear);
        let art = lerp(self.rest, self.inner, linear);
        let cover = lerp(self.cover, self.thumb, linear);
        let gap = lerp(self.gap, self.thumb_gap, linear);
        let pad_top = lerp(above, self.pad, linear);
        let pad_bottom = lerp(self.foot, self.pad, linear);
        let title_size = lerp(self.title.0, self.title.1, eased);
        let title_line = lerp(self.title_line.0, self.title_line.1, eased);
        let (resting, middle) = self.title_tops();
        let title_top = lerp(resting, middle, eased);
        let meta_top = title_top + title_line + lerp(self.spacing, self.meta_gap(), eased);
        let text_bottom = match self.lines.meta {
            true => meta_top + self.small,
            false => title_top + title_line,
        };
        let leaving = smoothstep(linear / ACTIONS_OUT);
        let coming = smoothstep((linear - ACTIONS_IN) / ACTIONS_IN_SPAN);
        let fade = smoothstep(linear / EYEBROW_FADE);
        Pose {
            height: pad_top + art + pad_bottom,
            pad_top,
            pad_bottom,
            art,
            cover,
            cover_top: lerp(
                self.rest - self.cover,
                (self.inner - self.thumb) / 2.,
                linear,
            ),
            radius: lerp(self.radius.0, self.radius.1, linear),
            gap,
            title_size,
            title_line,
            title_top,
            scaling: linear > 0. && linear < 1. && self.title.0 != self.title.1,
            meta_top,
            below: 1. - leaving,
            // The actions stand on the foot at rest, where the text's settle does not reach.
            below_top: text_bottom - self.settle * (1. - eased) + self.spacing + self.lift
                - ACTIONS_DRIFT * leaving,
            edge: coming,
            edge_top: (art - self.control) / 2.,
            slide: ACTIONS_SLIDE * (1. - coming),
            beside: smoothstep((linear - ACTIONS_OUT) / (ACTIONS_IN - ACTIONS_OUT)),
            grown: (self.cover - cover) + (self.gap - gap),
            eyebrow: 1. - fade,
            drift: EYEBROW_DRIFT * fade,
            shade: 1. - smoothstep(linear / SHADOW_FADE),
        }
    }
}

impl Column {
    /// Stands the parts where `pose` puts them, the text at the left, which keeps clear of the
    /// actions wherever they stand at the right edge.
    fn place(self, pose: &Pose, folding: &Folding, window: &Window) -> Div {
        let actions = self
            .actions
            .as_ref()
            .map(|actions| actions.width.unwrap_or_default());
        let reach = actions.map_or(Pixels::ZERO, |width| width + folding.aside);
        let beside = reach * pose.beside;
        let (meta_right, meta_clip) = folding.meta_bounds(pose, actions);
        let overhang = meta_clip - meta_right;
        // gpui snaps a text element's line height to whole device pixels, which shifts its
        // baseline by half the rounding error. Counter that shift while the title scales.
        let title_shift = match pose.scaling {
            true => (pose.title_line - line(pose.title_size, window)) / 2.,
            false => Pixels::ZERO,
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h(pose.art)
            .line_height(relative(LEADING))
            .children(self.eyebrow.filter(|_| pose.eyebrow > 0.).map(|eyebrow| {
                eyebrow
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(pose.art - pose.title_top + folding.spacing + pose.drift)
                    .opacity(pose.eyebrow)
            }))
            // Opting out on an inset wrapper whose own origin stays on the grid keeps the title's
            // fractional top and unhinted outlines off the grid for the whole fold.
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .when(pose.scaling, |this| this.pixel_snap(false))
                    .child(
                        self.title
                            .absolute()
                            .top(pose.title_top + title_shift)
                            .left_0()
                            .right(beside),
                    ),
            )
            // The meta lays out at no less than its compact width, so a fact that fits compact
            // never drops mid-fold and pops back in as the cover finishes shrinking.
            .children(self.meta.map(|meta| {
                div()
                    .absolute()
                    .top(pose.meta_top - SHADOW_ROOM)
                    .left(-SHADOW_ROOM)
                    .right(meta_clip)
                    .h(folding.small + SHADOW_ROOM * 2.)
                    .when(overhang > Pixels::ZERO, |this| this.overflow_hidden())
                    .child(
                        meta.absolute()
                            .top(SHADOW_ROOM)
                            .left(SHADOW_ROOM)
                            .right(-overhang),
                    )
            }))
            .children(self.actions.and_then(|actions| actions.place(pose)))
    }
}

impl Actions {
    /// Buttons whose row reports its width to the state kept under `key`, so the text makes way
    /// for it by as much from the next frame on.
    fn measured(
        buttons: Vec<AnyElement>,
        key: impl Into<ElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let measured = window.use_keyed_state(key, cx, |_, _| None);
        Self {
            buttons,
            width: *measured.read(cx),
            measured,
        }
    }

    /// Stands the row where `pose` puts it: under the meta in its own order near rest, or
    /// centred against the right edge in the reverse order near compact. In between it stands
    /// nowhere, so the buttons are never laid out twice in one frame. A row the text has not
    /// made way for yet, since it was never measured, stands unseen for the frame it takes.
    fn place(self, pose: &Pose) -> Option<Div> {
        let (row, alpha) = match (pose.below > 0., pose.edge > 0.) {
            (true, _) => (
                div()
                    .absolute()
                    .left_0()
                    .top(pose.below_top)
                    .child(action_row(self.buttons)),
                pose.below,
            ),
            (false, true) => (
                div()
                    .absolute()
                    .right(-pose.slide)
                    .top(pose.edge_top)
                    .child(action_row(self.buttons.into_iter().rev())),
                match self.width {
                    Some(_) => pose.edge,
                    None => 0.,
                },
            ),
            (false, false) => return None,
        };
        let row = row.when(alpha < 1., |row| row.opacity(alpha));
        let measured = self.measured;
        Some(row.on_children_prepainted(move |bounds, _, cx| {
            let Some(bounds) = bounds.first() else {
                return;
            };
            let laid = Some(bounds.size.width);
            if *measured.read(cx) != laid {
                measured.update(cx, |width, cx| {
                    *width = laid;
                    cx.notify();
                });
            }
        }))
    }
}

/// The cover's corner radius at rest and compact under `theme`. Compact it rounds as a table
/// row's cover does, so a square cover stays square under round corners rather than turning
/// into a circle that reads as a person's.
fn radii(theme: &Theme) -> (Pixels, Pixels) {
    (PageHero::cover_radius(theme), Artwork::rounding_for(theme))
}

/// A hero's buttons side by side, in the order given.
fn action_row(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    div()
        .flex()
        .items_center()
        .gap(ACTION_GAP)
        .children(buttons)
}

/// The height of one line of text at `size`, on the device pixel the text system lays it out
/// on, so a folding hero at rest stands its lines where a column of them would.
fn line(size: Pixels, window: &Window) -> Pixels {
    window.pixel_snap(size * LEADING)
}

fn lerp(from: Pixels, to: Pixels, progress: f32) -> Pixels {
    from + (to - from) * progress
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::stage::Fold;
    use ui::Rounding;

    /// A hero's fold at the default text size, with an eyebrow and actions, with or without a
    /// meta line.
    fn folding(meta: bool) -> Folding {
        Folding {
            cover: px(140.),
            rest: px(140.),
            foot: px(24.),
            gap: px(20.),
            thumb: px(36.),
            thumb_gap: px(12.),
            pad: px(10.),
            inner: px(36.),
            radius: (px(9.), px(4.)),
            title: (
                px(30.),
                match meta {
                    true => px(16.),
                    false => px(19.),
                },
            ),
            // the lines snapped to the pixel the text system lays them out on
            title_line: (
                px(37.),
                match meta {
                    true => px(20.),
                    false => px(24.),
                },
            ),
            settle: px(0.),
            small: px(15.),
            control: px(32.),
            spacing: px(8.),
            lift: px(4.),
            aside: px(16.),
            lines: Lines {
                eyebrow: true,
                meta,
                actions: true,
            },
        }
    }

    fn steps() -> impl Iterator<Item = f32> {
        (0..=1000).map(|step| step as f32 / 1000.)
    }

    fn near(a: Pixels, b: Pixels) -> bool {
        (a - b).abs() < px(0.001)
    }

    #[test]
    fn the_folding_height_follows_the_progress_in_step() {
        for meta in [true, false] {
            let folding = folding(meta);
            let heights = folding.heights();
            assert_eq!((heights.rest, heights.compact), (px(164.), px(56.)));
            let resting = heights.resting(px(24.));
            assert_eq!((resting.start, resting.height), (px(14.), px(174.)));
            let shrink = resting.height - heights.compact;
            for progress in steps() {
                let pose = folding.at(progress, resting.above);
                assert!(near(pose.height, resting.height - shrink * progress));
                assert!(pose.cover_top + pose.cover <= pose.art + px(0.001));
            }
        }
    }

    #[test]
    fn at_rest_the_hero_stands_as_a_column_of_its_own() {
        // the eyebrow, the title, the meta and the actions, one under another on the foot
        let meta = folding(true);
        let rest = meta.at(0., meta.pad);
        assert_eq!(
            (rest.art, rest.cover, rest.cover_top, rest.pad_top),
            (px(140.), px(140.), px(0.), px(10.))
        );
        assert_eq!(rest.below_top + meta.control, rest.art);
        assert!(near(rest.meta_top + meta.small + px(12.), rest.below_top));
        assert!(near(
            rest.title_top + rest.title_line + px(8.),
            rest.meta_top
        ));
        assert_eq!((rest.below, rest.edge, rest.beside), (1., 0., 0.));
        assert_eq!((rest.eyebrow, rest.shade, rest.grown), (1., 1., px(0.)));

        // without a meta the title stands right above the actions, as it always did
        let bare = folding(false).at(0., px(10.));
        assert!(near(
            bare.title_top + bare.title_line + px(12.),
            bare.below_top
        ));

        // a text column taller than the cover stands it on the same foot
        let tall = Folding {
            rest: px(150.),
            ..folding(true)
        };
        let rest = tall.at(0., px(10.));
        assert_eq!(rest.cover_top + rest.cover, rest.art);
        assert_eq!(rest.below_top + tall.control, rest.art);
    }

    #[test]
    fn compact_the_hero_stands_as_a_row() {
        let meta = folding(true);
        let folded = meta.at(1., meta.pad);
        assert_eq!((folded.art, folded.cover), (px(36.), px(36.)));
        assert_eq!(
            (folded.pad_top, folded.cover_top, folded.pad_bottom),
            (px(10.), px(0.), px(10.))
        );
        // the title and the meta fill the cover's height, as a row's two lines do
        assert_eq!(folded.title_top, px(0.));
        assert!(near(folded.meta_top + meta.small, folded.art));
        // the actions stand in the middle against the right edge, the text clear of them
        assert_eq!((folded.edge_top, folded.slide), (px(2.), px(0.)));
        assert_eq!((folded.below, folded.edge, folded.beside), (0., 1., 1.));
        assert_eq!((folded.eyebrow, folded.shade), (0., 0.));
        assert_eq!(folded.grown, px(112.));

        let bare = folding(false).at(1., px(10.));
        assert!(near(bare.title_top * 2. + bare.title_line, bare.art));
    }

    #[test]
    fn only_one_row_of_actions_ever_stands() {
        for meta in [true, false] {
            let folding = folding(meta);
            for progress in steps() {
                let pose = folding.at(progress, folding.pad);
                assert!(!(pose.below > 0. && pose.edge > 0.), "{progress}");
                assert_eq!(pose.below > 0., progress < ACTIONS_OUT, "{progress}");
                assert_eq!(pose.edge > 0., progress > ACTIONS_IN, "{progress}");
                // the text has made way before any button at the right edge shows
                if pose.edge > 0. {
                    assert_eq!(pose.beside, 1., "{progress}");
                }
            }
            // reduced motion only ever stands the hero at either end, each with its row whole
            assert_eq!(folding.at(0., folding.pad).below, 1.);
            assert_eq!(folding.at(1., folding.pad).edge, 1.);
        }
    }

    #[test]
    fn the_actions_under_the_meta_stay_inside_the_hero_as_they_leave() {
        for meta in [true, false] {
            let folding = folding(meta);
            for progress in steps() {
                let pose = folding.at(progress, folding.pad);
                if pose.below == 0. {
                    continue;
                }
                let text = match meta {
                    true => pose.meta_top + folding.small,
                    false => pose.title_top + pose.title_line,
                };
                assert!(pose.below_top >= text, "{progress}");
                assert!(
                    pose.below_top + folding.control <= pose.art + pose.pad_bottom,
                    "{progress}"
                );
            }
        }
    }

    #[test]
    fn the_pinned_cover_rests_in_place_and_never_meets_the_top() {
        let folding = folding(true);
        let heights = folding.heights();
        // a page's top padding alone, under a banner's rise, and a page with less room than
        // the compact header's padding
        for top in [px(24.), px(80.), px(4.)] {
            let resting = heights.resting(top);
            // the hero's foot is where the room the page keeps for it ends
            assert_eq!(resting.start + resting.height, top + heights.rest);
            for step in 0..=1200 {
                let scroll = px(step as f32 / 4.);
                let fold = Fold::at(
                    scroll,
                    resting.start,
                    resting.height,
                    heights.compact,
                    false,
                );
                let pose = folding.at(fold.progress, resting.above);
                assert!(near(pose.height, fold.height));
                let cover = fold.top + pose.pad_top + pose.cover_top;
                if step == 0 {
                    assert_eq!(cover, top);
                }
                assert!(cover >= resting.above - px(0.001), "{scroll:?}");
                if fold.progress > 0. && top >= heights.pad {
                    // folding, the cover's top stays the compact header's padding down
                    assert!(near(cover, heights.pad), "{scroll:?}");
                }
            }
        }
    }

    #[test]
    fn a_square_cover_never_rounds_into_a_circle() {
        for rounding in Rounding::ALL {
            let mut theme = Theme::dark();
            theme.radius = rounding.radius();
            let folding = Folding {
                radius: radii(&theme),
                ..folding(true)
            };
            assert_eq!(folding.radius.1, Artwork::rounding_for(&theme));
            // well short of the half side that rounds a square into a circle
            for progress in steps() {
                let pose = folding.at(progress, folding.pad);
                assert!(pose.radius < pose.cover / 4., "{rounding:?} {progress}");
            }
        }
    }

    #[test]
    fn nothing_jumps_as_the_hero_folds() {
        for meta in [true, false] {
            let folding = folding(meta);
            let mut last = folding.at(0., folding.pad);
            for progress in steps().skip(1) {
                let pose = folding.at(progress, folding.pad);
                for (now, then) in [
                    (pose.title_top, last.title_top),
                    (pose.meta_top, last.meta_top),
                    (pose.below_top, last.below_top),
                    (pose.edge_top, last.edge_top),
                    (pose.slide, last.slide),
                    (pose.title_size, last.title_size),
                    (pose.radius, last.radius),
                    (pose.drift, last.drift),
                ] {
                    assert!((now - then).abs() < px(0.5), "{progress}");
                }
                for (now, then) in [
                    (pose.below, last.below),
                    (pose.edge, last.edge),
                    (pose.beside, last.beside),
                    (pose.eyebrow, last.eyebrow),
                    (pose.shade, last.shade),
                ] {
                    assert!((now - then).abs() < 0.05, "{progress}");
                }
                last = pose;
            }
        }
    }

    #[test]
    fn the_meta_width_never_dips_below_compact_as_the_hero_folds() {
        let folding = folding(true);
        let rest_width = px(600.);
        for actions in [None, Some(px(40.)), Some(px(280.))] {
            let compact = folding.at(1., folding.pad);
            let (compact_right, compact_clip) = folding.meta_bounds(&compact, actions);
            let compact_width = rest_width + compact.grown - compact_right;
            assert_eq!(compact_clip, compact_right);

            let rest = folding.at(0., folding.pad);
            let (rest_right, rest_clip) = folding.meta_bounds(&rest, actions);
            assert_eq!((rest_right, rest_clip), (Pixels::ZERO, Pixels::ZERO));

            let mut prev_width = rest_width;
            for progress in steps() {
                let pose = folding.at(progress, folding.pad);
                let (layout, clip) = folding.meta_bounds(&pose, actions);
                let width = rest_width + pose.grown - layout;
                assert!(width <= prev_width + px(0.001), "{actions:?} {progress}");
                assert!(width >= compact_width - px(0.001), "{actions:?} {progress}");
                assert!(clip >= layout, "{actions:?} {progress}");
                if let Some(buttons) = actions
                    && pose.edge > 0.
                {
                    assert!(
                        clip >= (buttons - pose.slide).max(Pixels::ZERO) - px(0.001),
                        "{actions:?} {progress}"
                    );
                }
                prev_width = width;
            }
        }
    }

    #[test]
    fn the_title_scales_unhinted_only_while_folding() {
        let folding = folding(true);
        assert!(!folding.at(0., folding.pad).scaling);
        assert!(!folding.at(1., folding.pad).scaling);
        for progress in steps().skip(1).take(999) {
            assert!(folding.at(progress, folding.pad).scaling, "{progress}");
        }
    }
}
