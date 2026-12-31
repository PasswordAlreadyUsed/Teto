use gpui::prelude::*;
use gpui::{App, Hsla, Pixels, Window, div, linear_color_stop, linear_gradient};
use ui::ActiveTheme as _;
use ui::{contrast, effects};

use crate::chrome::Chrome;

/// The room every hero leaves above it for the banner behind it, as a share of the cover's edge.
/// It is the same on every page, so covers stand at one height.
const RISE: f32 = 0.6;
/// How much of the page colour lies over the whole banner, so it sits back behind the page.
const DIM: f32 = 0.3;
/// How much of the theme's accent an accent banner mixes into the page colour, for a darkened
/// accent that sits behind the hero without competing with it.
const ACCENT_MIX: f32 = 0.35;
/// The most contrast the accent fill keeps against the page colour. A light accent such as
/// orange mixes in less to stay under it, so it sits as quietly as a dark violet.
const ACCENT_CONTRAST: f32 = 1.2;
/// How far down the hero the accent banner has faded into the page, as a share of the hero's
/// height. It fades from its top, so the hero's cover tile stands on the page colour rather than
/// on an accent of nearly its own lightness.
const ACCENT_FADE_TO: f32 = 0.5;

/// The theme's accent behind a page's hero, darkened toward the page colour, `height` tall with
/// the hero's top `hero` below its own. The caller places it, as a rule absolutely over the
/// page's top edge. It draws nothing while blurs are off. On a see-through window it keeps the
/// window's opacity, as the page under it does.
#[derive(IntoElement)]
pub(crate) struct Banner {
    height: Pixels,
    hero: Pixels,
}

impl Banner {
    pub(crate) fn new(height: Pixels, hero: Pixels) -> Self {
        Self { height, hero }
    }

    /// The room a banner adds above a hero whose cover is `cover` wide.
    pub(crate) fn rise(cover: Pixels) -> Pixels {
        cover * RISE
    }
}

impl RenderOnce for Banner {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let Self { height, hero } = self;
        let theme = cx.theme();
        let page = theme.background;
        let opacity = theme.opacity;
        // The box meets the sheet's top corners, and the frame that rounds them only paints over
        // the page, which a see-through window cannot hide. The box takes their curve itself.
        let corners = Chrome::sheet_corners(cx);

        // The banner is one flat colour, so its dim and fade come down to a single dithered
        // gradient into the page, drawn straight into the frame. Inside a layer it would pass
        // through an offscreen texture whose dark steps no dither hides. On an opaque window it
        // ends on the page colour rather than fading out, since the dither is scaled down with
        // the alpha and would all but vanish toward the bottom.
        // A see-through window's page colour already carries the window's opacity, so the fill is
        // mixed from its opaque colour and takes the opacity once, at its top.
        let opaque = Hsla { a: 1., ..page };
        let accent = accent_fill(opaque, theme.primary).blend(opaque.opacity(DIM));
        let end = match opacity < 1. {
            true => accent.opacity(0.),
            false => page,
        };
        div()
            .h(height)
            .rounded_tl(corners.top_left)
            .rounded_tr(corners.top_right)
            .when(effects(), |this| {
                this.bg(linear_gradient(
                    180.,
                    linear_color_stop(accent.opacity(opacity), 0.),
                    linear_color_stop(end, (hero + (height - hero) * ACCENT_FADE_TO) / height),
                ))
            })
    }
}

/// The fill of an accent banner: `accent` mixed into `page` by `ACCENT_MIX`, or by as much less
/// as keeps it within `ACCENT_CONTRAST` of the page.
fn accent_fill(page: Hsla, accent: Hsla) -> Hsla {
    let mixed = |amount: f32| page.blend(accent.opacity(amount));
    let quiet = |amount: f32| contrast(mixed(amount), page) <= ACCENT_CONTRAST;
    if quiet(ACCENT_MIX) {
        return mixed(ACCENT_MIX);
    }
    let (mut low, mut high) = (0., ACCENT_MIX);
    for _ in 0..12 {
        let middle = (low + high) / 2.;
        match quiet(middle) {
            true => low = middle,
            false => high = middle,
        }
    }
    mixed(low)
}
