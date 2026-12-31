use std::rc::Rc;

use crate::chrome::Tool;
use gpui::App;
use gpui::prelude::*;
use ui::{ActiveTheme as _, MenuItem, Picker, Popovers, Sort, SortAxis};
const SORTS: &str = "sorts";

pub(crate) fn sorts(
    group: &Popovers,
    axes: Vec<SortAxis>,
    rank: impl Fn(&'static str, &mut App) + 'static,
    cx: &App,
) -> Tool {
    let theme = *cx.theme();
    let sorted = axes.iter().any(|axis| axis.order.is_some());
    let rank = Rc::new(rank);

    let picker = Picker::icon(SORTS, group, "icons/arrow-up-down.svg")
        .tooltip("tool-sort")
        .sticky()
        .tint(match sorted {
            true => theme.primary,
            false => theme.muted_foreground,
        })
        .items(axes.into_iter().map(move |axis| {
            let key = axis.key;
            let rank = rank.clone();
            let arrow = axis
                .order
                .filter(|_| axis.directed)
                .map(|order| match order {
                    Sort::Ascending => "icons/chevron-up.svg",
                    Sort::Descending => "icons/chevron-down.svg",
                });

            MenuItem::new(key, axis.label)
                .selected(axis.order.is_some())
                .when_some(arrow, MenuItem::icon)
                .on_click(move |_, _, cx| rank(key, cx))
        }));
    Tool::new(SORTS, picker)
}
