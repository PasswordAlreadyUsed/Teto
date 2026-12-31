use gpui::{Pixels, Styled as _, px};
use ui::{Menu, MenuItem};

/// The width the menus of an anime and of an episode share.
const ITEM_MENU_WIDTH: Pixels = px(196.);

/// Starts the menu of one anime or one episode at the shared width.
pub(crate) fn item_menu(id: &'static str) -> Menu {
    Menu::new(id).min_w(ITEM_MENU_WIDTH)
}

/// Joins the non-empty groups of a menu with a separator between each.
pub(crate) fn sections(menu: Menu, groups: Vec<Vec<MenuItem>>) -> Menu {
    groups
        .into_iter()
        .filter(|group| !group.is_empty())
        .enumerate()
        .fold(menu, |menu, (index, group)| {
            match index {
                0 => menu,
                _ => menu.item(MenuItem::separator(format!("section-{index}"))),
            }
            .items(group)
        })
}
