use gpui::prelude::*;
use gpui::{AnyElement, App, Pixels, RenderOnce, Window, div, px};

use crate::chrome::Chrome;

pub(crate) const CARD_MIN: Pixels = px(130.);
pub(crate) const CARD_MAX: Pixels = px(190.);
/// The least room between two cards in a row. The gap grows past it to spread the room a row
/// of cards leaves.
const CARD_GAP: Pixels = px(16.);

/// How a row of cards fills its width. At rest every length is a whole number of device pixels,
/// since gpui rounds authored lengths to them before layout and a row cut finer would round past
/// its width. While a sidebar slides the lengths keep their fractions, which gpui leaves off the
/// grid for as long as they move.
#[derive(Clone, Copy)]
pub(crate) struct CardLayout {
    pub(crate) columns: usize,
    pub(crate) card: Pixels,
    /// The room between two cards. The first `wide` gaps of a row are one device pixel wider,
    /// so a full row ends on the right edge.
    pub(crate) gap: Pixels,
    wide: usize,
    /// One device pixel.
    pixel: Pixels,
}

impl CardLayout {
    fn new(available: Pixels, scale: f32) -> Self {
        let room = (available.max(CARD_MIN) / px(1.) * scale).floor();
        let least = (CARD_GAP / px(1.) * scale).ceil();
        let narrowest = (CARD_MIN / px(1.) * scale).ceil();
        let widest = (CARD_MAX / px(1.) * scale).floor();

        let columns = ((room + least) / (narrowest + least)).floor().max(1.) as usize;
        let count = columns as f32;
        let card = ((room - least * (count - 1.)) / count).floor().min(widest);
        let (gap, wide) = match columns > 1 {
            true => {
                let slack = room - card * count;
                let gap = (slack / (count - 1.)).floor();
                (gap, (slack - gap * (count - 1.)) as usize)
            }
            false => (0., 0),
        };

        Self {
            columns,
            card: px(card / scale),
            gap: px(gap / scale),
            wide,
            pixel: px(1. / scale),
        }
    }

    /// This packing, made for `landing`, stretched across `available` while the page slides
    /// towards `landing`. The columns stay and cards and gaps scale with the page, keeping their
    /// fractions, which gpui glides until the slide lands on the packing itself.
    fn stretched(self, available: Pixels, landing: Pixels) -> Self {
        let room = available.max(CARD_MIN);
        let card = self.card * (room / landing.max(CARD_MIN));
        let gap = match self.columns > 1 {
            true => (room - card * self.columns as f32) / (self.columns - 1) as f32,
            false => Pixels::ZERO,
        };
        Self {
            card,
            gap,
            wide: 0,
            ..self
        }
    }

    /// The room left of the card in `column`, which is nothing for the first one.
    pub(crate) fn lead(&self, column: usize) -> Pixels {
        match column {
            0 => Pixels::ZERO,
            column if column <= self.wide => self.gap + self.pixel,
            _ => self.gap,
        }
    }
}

#[derive(IntoElement)]
pub(crate) struct CardGrid {
    layout: CardLayout,
    cards: Vec<AnyElement>,
}

impl CardGrid {
    pub(crate) fn new(layout: CardLayout) -> Self {
        Self {
            layout,
            cards: Vec::new(),
        }
    }

    /// How cards fill `available` on the window's device pixels. While a sidebar slides, the
    /// grid packs the width it lands on and stretches that across the page, so its columns
    /// change once as the slide starts rather than at every step the page crosses.
    pub(crate) fn layout(available: Pixels, window: &Window, cx: &App) -> CardLayout {
        let landing = available + Chrome::landing(window, cx);
        let landed = CardLayout::new(landing, window.scale_factor());
        match landing == available {
            true => landed,
            false => landed.stretched(available, landing),
        }
    }

    pub(crate) fn children(mut self, cards: impl IntoIterator<Item = AnyElement>) -> Self {
        self.cards.extend(cards);
        self
    }
}

impl RenderOnce for CardGrid {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let layout = self.layout;
        div().flex().w_full().children(
            self.cards
                .into_iter()
                .enumerate()
                .map(move |(column, card)| div().flex_none().ml(layout.lead(column)).child(card)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: [f32; 4] = [1., 1.25, 1.5, 2.];

    /// Every layout from 160 to 2400 pixels wide, in tenths of a pixel, at each scale.
    fn layouts() -> impl Iterator<Item = (Pixels, f32, CardLayout)> {
        SCALES.into_iter().flat_map(|scale| {
            (1600..24000).step_by(7).map(move |tenths| {
                let available = px(tenths as f32 / 10.);
                (available, scale, CardLayout::new(available, scale))
            })
        })
    }

    /// `length` in device pixels, rounded the way gpui rounds an authored length.
    fn device(length: Pixels, scale: f32) -> f32 {
        let scaled = length / px(1.) * scale;
        match scaled - scaled.floor() > 0.5 {
            true => scaled.ceil(),
            false => scaled.floor(),
        }
    }

    #[test]
    fn a_card_stays_within_its_bounds() {
        for (available, scale, layout) in layouts() {
            assert!(
                layout.card <= CARD_MAX,
                "{available:?} at {scale} yielded {:?}",
                layout.card
            );
            assert!(
                layout.card >= CARD_MIN,
                "{available:?} at {scale} yielded {:?}",
                layout.card
            );
        }
    }

    #[test]
    fn a_full_row_ends_on_the_right_edge_once_rounded() {
        for (available, scale, layout) in layouts() {
            let used: f32 = (0..layout.columns)
                .map(|column| device(layout.lead(column), scale) + device(layout.card, scale))
                .sum();
            let room = (available / px(1.) * scale).floor();
            match layout.columns > 1 {
                true => assert_eq!(used, room, "{available:?} at {scale} packed {used}"),
                false => assert!(used <= room, "{available:?} at {scale} packed {used}"),
            }
        }
    }

    #[test]
    fn cards_never_touch() {
        for (available, scale, layout) in layouts() {
            if layout.columns > 1 {
                assert!(
                    layout.gap >= CARD_GAP,
                    "{available:?} at {scale} yielded {:?}",
                    layout.gap
                );
            }
        }
    }

    #[test]
    fn slack_goes_to_the_gaps_once_the_cards_are_capped() {
        let layout = CardLayout::new(CARD_MAX * 2. + CARD_GAP * 2., 1.);

        assert_eq!(layout.card, CARD_MAX);
        assert!(layout.gap > CARD_GAP);
    }

    #[test]
    fn a_single_column_has_no_gap() {
        let layout = CardLayout::new(CARD_MIN, 1.);
        assert_eq!(layout.gap, Pixels::ZERO);
    }

    #[test]
    fn a_stretched_row_keeps_its_columns_and_spans_the_page() {
        for (landing, scale, landed) in layouts() {
            for available in [landing * 0.7, landing * 1.3] {
                let stretched = landed.stretched(available, landing);
                let columns = stretched.columns as f32;
                let row = stretched.card * columns + stretched.gap * (columns - 1.);
                assert_eq!(stretched.columns, landed.columns);
                assert!(stretched.gap >= Pixels::ZERO, "{landing:?} at {scale}");
                assert!(
                    (row - available.max(CARD_MIN)).abs() < px(0.01) || landed.columns == 1,
                    "{landing:?} at {scale} stretched to {available:?} spans {row:?}"
                );
            }
        }
    }
}
