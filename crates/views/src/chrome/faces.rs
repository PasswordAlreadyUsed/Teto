//! The faces of the people of a session: a disc in a colour of their own with the first letter of
//! their name. No picture is ever asked for.

use std::hash::{DefaultHasher, Hash, Hasher};

use gpui::prelude::*;
use gpui::{
    AnyElement, Div, ElementId, FontWeight, Hsla, Pixels, SharedString, Window, div, px, rgb, svg,
};
use i18n::t;
use ui::{Label, Text, Theme, snapped};

/// How much of a face the next one covers, and the gap before the count of the others, both as
/// parts of a face's width.
const FACE_OVERLAP: f32 = 0.5;
const FACE_GAP: f32 = 0.15;
/// The ring round each face that parts it from the one it covers.
const RING: Pixels = px(1.);
/// The colours a person is drawn in, picked by their name. A person keeps their colour whatever
/// the theme is, so these are literals and never theme tokens.
const FACE_COLORS: [u32; 8] = [
    0x509bf5, 0xaf2896, 0xe8115b, 0xff6437, 0xf59b23, 0x27856a, 0x8d67ab, 0x1e90a0,
];
/// How much of a face the person glyph fills, and how far darker than the colour it is.
const GLYPH: f32 = 0.6;
const GLYPH_SHADE: f32 = 0.45;
/// How tall a face's initial stands, as a part of the face, and its colour, white on every face
/// colour whatever the theme is, so a literal like `FACE_COLORS`.
const INITIAL: f32 = 0.45;
const INITIAL_COLOR: u32 = 0xffffff;

/// The face of the person called `name`, which no two people of a session share.
pub(crate) fn face(name: &str, size: Pixels) -> AnyElement {
    let color = color_of(name);
    let glyph = Hsla {
        l: color.l * GLYPH_SHADE,
        ..color
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(size)
        .rounded_full()
        .bg(color)
        .map(|this| match initial(name) {
            Some(letter) => this
                .text_size(size * INITIAL)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(INITIAL_COLOR))
                .child(letter),
            None => this.child(
                svg()
                    .path(icons::path("icons/user.svg"))
                    .size(size * GLYPH)
                    .text_color(glyph),
            ),
        })
        .into_any_element()
}

/// The capital of the first letter or digit in `name`, if it has one.
fn initial(name: &str) -> Option<SharedString> {
    let first = name.chars().find(|c| c.is_alphanumeric())?;
    Some(first.to_uppercase().collect::<String>().into())
}

/// The colour of the person called `name`, the same one on every launch.
fn color_of(name: &str) -> Hsla {
    let mut hasher = DefaultHasher::new();
    name.hash(&mut hasher);
    let at = (hasher.finish() % FACE_COLORS.len() as u64) as usize;
    rgb(FACE_COLORS[at]).into()
}

/// The faces of the first `limit` of `names` in a row at `size`, each half covering the one
/// before it, with how many more there are after them. The faces are placed by hand inside a box
/// as wide as they reach, since flex layout does not count a negative margin into its width and
/// would let the next element cover them.
pub(crate) fn faces(
    names: &[SharedString],
    limit: usize,
    size: Pixels,
    window: &Window,
    theme: &Theme,
) -> Div {
    let shown = names.len().min(limit);
    let more = names.len().saturating_sub(limit);
    // every length is a whole number of device pixels, so the layout rounds nothing unevenly
    let size = snapped(size, window);
    let ring = snapped(RING, window);
    let outer = size + ring * 2.;
    let pitch = snapped(outer - size * FACE_OVERLAP, window);
    let last = shown.saturating_sub(1);
    let width = outer + pitch * last as f32;

    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(size * FACE_GAP)
        .child(div().relative().flex_none().w(width).h(outer).children(
            names.iter().take(limit).enumerate().map(|(at, name)| {
                // a ring in the panel's colour keeps a face apart from the one it covers
                div()
                    .absolute()
                    .top_0()
                    .left(pitch * at as f32)
                    .size(outer)
                    .rounded_full()
                    .border(ring)
                    .border_color(theme.popover)
                    .child(face(name, size))
            }),
        ))
        .when(more > 0, |this| {
            this.child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .justify_center()
                    .h(size)
                    .min_w(size)
                    .px_1()
                    .rounded_full()
                    .bg(theme.secondary)
                    .text_size(theme.text(Text::Tiny))
                    .text_color(theme.muted_foreground)
                    .child(t!("common-more-count", count = more)),
            )
        })
}

/// A small tag beside a person's name, which screen readers reach under `id`.
pub(crate) fn badge(
    id: impl Into<ElementId>,
    label: SharedString,
    theme: &Theme,
) -> impl IntoElement {
    Label::new(label)
        .spoken(id)
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(theme.muted)
        .text_size(theme.text(Text::Tiny))
        .text_color(theme.muted_foreground)
}
