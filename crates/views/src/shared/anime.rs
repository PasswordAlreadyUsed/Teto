//! An anime of the local list as the pages that browse it draw it: a poster in a grid or a row
//! with how far the user is in it, and what a click on either does.

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{
    App, Div, ElementId, Entity, FontWeight, MouseDownEvent, Pixels, Point, SharedString, Window,
    div, px, relative, svg,
};
use i18n::t;
use state::{Anime, AnimeIds, Entry, Hub, Site, Support, Watchlist, ids_page, open_page};
use ui::{ActiveTheme as _, Button, Card, MenuItem, Popup, Room, Text, snapped, tabular};

use crate::screens::watchlist::entry_menu;
use crate::shared::format;
use crate::shared::watchlist_editor::{EntryEdit, WatchlistEditor, progress_label};

/// How tall a poster stands for its width, as the sites that hold them crop them.
pub(crate) const POSTER_RATIO: f32 = 1.42;
/// What stands in for a poster that is not known.
pub(crate) const POSTER_ICON: &str = "icons/tv.svg";
/// How thick the bar of the episodes seen is.
const BAR: Pixels = px(6.);
/// How wide the count of episodes beside the bar is, in heights of its text.
const COUNT: f32 = 5.;

/// How wide the bar of the episodes seen is in a row, on a page with room and on a narrow one.
const SEEN: Pixels = px(260.);
const SEEN_TIGHT: Pixels = px(110.);

/// The room an anime's row gives the bar of the episodes seen.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowLook {
    pub(crate) poster: Pixels,
    pub(crate) bar: Pixels,
}

impl RowLook {
    /// The look of the rows of a page `width` wide.
    pub(crate) fn within(width: Pixels, window: &Window, cx: &App) -> Self {
        Self {
            poster: snapped(cx.theme().metrics.row, window),
            bar: match Room::of(width).fits(Room::Roomy) {
                true => SEEN,
                false => SEEN_TIGHT,
            },
        }
    }
}

/// How many episodes were seen, with a bar of their share of the whole: the part seen, then what
/// is left. An anime whose number of episodes is unknown has the count alone, over a plain bar.
#[derive(IntoElement)]
pub(crate) struct Seen {
    id: ElementId,
    label: SharedString,
    share: Option<f32>,
    bar: Pixels,
}

impl Seen {
    pub(crate) fn new(id: impl Into<ElementId>, entry: &Entry, bar: Pixels) -> Self {
        Self {
            id: id.into(),
            label: progress_label(entry).into(),
            share: share(entry),
            bar,
        }
    }
}

impl RenderOnce for Seen {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *cx.theme();
        let small = theme.text(Text::Small);
        let left = match self.share {
            Some(_) => theme.danger,
            None => theme.muted_foreground.opacity(0.3),
        };
        div()
            .id(self.id)
            .role(Role::ProgressIndicator)
            .aria_label(t!("watchlist-progress"))
            .aria_value(self.label.clone())
            .flex()
            .items_center()
            .gap_3()
            .child(
                div()
                    .w(small * COUNT)
                    .text_right()
                    .whitespace_nowrap()
                    .text_size(small)
                    .text_color(theme.muted_foreground)
                    .font_features(tabular())
                    .child(self.label),
            )
            .child(
                div()
                    .w(self.bar)
                    .h(BAR)
                    .rounded_full()
                    .overflow_hidden()
                    .bg(left)
                    .when_some(self.share, |this, share| {
                        this.child(
                            div()
                                .h_full()
                                .w(relative(share))
                                .rounded_full()
                                .bg(theme.status_success),
                        )
                    }),
            )
    }
}

/// How much of the anime was seen, from 0 to 1, when its number of episodes is known.
pub(crate) fn share(entry: &Entry) -> Option<f32> {
    let total = entry.total.filter(|total| *total > 0)?;
    Some((entry.progress as f32 / total as f32).clamp(0., 1.))
}

/// The day the anime was last watched, or that it was not yet.
fn viewed(anime: &Anime) -> SharedString {
    match anime.viewed {
        Some(at) => t!(
            "anime-last-viewed",
            date = format::stamp(Some(at)).to_string()
        ),
        None => t!("anime-not-viewed"),
    }
}

/// An anime as a row: its poster, its title over the day it was last watched, and how many
/// episodes were seen.
pub(crate) fn anime_row(
    id: impl Into<ElementId>,
    anime: &Anime,
    look: RowLook,
    menu: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Card {
    let viewed = viewed(anime);
    let resumes = Hub::global(cx).resumes.read(cx);
    let support = resumes.support(anime.entry.id);
    let support =
        support.map(|(kind, name)| (support_icon(kind), SharedString::from(name.to_owned())));
    let said = support.as_ref().map(|(_, name)| format!(", {name}"));
    let said = said.unwrap_or_default();
    let muted = cx.theme().muted_foreground;
    let mark = support.map(|(icon, name)| {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child("·")
            .child(
                svg()
                    .path(icons::path(icon))
                    .size(cx.theme().text(Text::Small))
                    .flex_none()
                    .text_color(muted),
            )
            .child(name)
    });
    let meta = div()
        .flex()
        .items_center()
        .gap_1()
        .min_w_0()
        .child(ui::ClippedText::new("meta", viewed.clone()))
        .children(mark);
    anime_card(id, anime, cx)
        .aria_description(format!("{viewed}{said}, {}", progress_label(&anime.entry)))
        .meta(meta)
        .art(look.poster)
        .trailing(Seen::new("seen", &anime.entry, look.bar))
        .menu(menu)
        .w_full()
        .py(cx.theme().metrics.pad)
}

/// What stands for where an anime was watched.
fn support_icon(support: Support) -> &'static str {
    match support {
        Support::Site => "icons/link.svg",
        Support::Jellyfin => "icons/jellyfin.svg",
        Support::Player => POSTER_ICON,
    }
}

/// `row` after the button that goes on with its anime where it was watched. Its room stays
/// empty when nothing can be opened, so that every row begins at the same place.
pub(crate) fn resumable(anime: &Anime, row: impl IntoElement, cx: &App) -> Div {
    let entry = anime.entry.id;
    let resumes = Hub::global(cx).resumes.clone();
    let shown = resumes.read(cx);
    let source = shown.support(entry).map(|(_, name)| name.to_owned());
    let play = shown.ready(entry).zip(source).map(|(episode, source)| {
        let said = match anime.entry.total == Some(1) {
            true => t!("resume-film", source = source.as_str()),
            false => t!(
                "resume-episode",
                episode = episode,
                source = source.as_str()
            ),
        };
        let opening = shown.is_opening(entry);
        let resumes = resumes.clone();
        Button::new(SharedString::from(format!("resume-{entry}")))
            .ghost()
            .icon("icons/play-filled.svg")
            .name(said.clone())
            .tooltip(said)
            .disabled(opening)
            .on_click(move |_, _, cx| {
                resumes.update(cx, |resumes, cx| resumes.open(entry, cx));
            })
    });
    let room = cx.theme().metrics.control;
    div()
        .flex()
        .items_center()
        .gap_1()
        .w_full()
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .justify_center()
                .w(room)
                .children(play),
        )
        .child(div().flex_1().min_w_0().child(row))
}

/// How tall a row of [`anime_row`] stands.
pub(crate) fn row_height(poster: Pixels, cx: &App) -> Pixels {
    poster * POSTER_RATIO + cx.theme().metrics.pad * 2.
}

/// An anime as a poster `width` wide, over its title and how far the user is in it.
pub(crate) fn anime_tile(
    id: impl Into<ElementId>,
    anime: &Anime,
    width: Pixels,
    menu: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Card {
    let day = format::stamp(anime.viewed);
    let progress = progress_label(&anime.entry);
    let about = match day.is_empty() {
        true => SharedString::from(progress),
        false => SharedString::from(format!("{progress} · {day}")),
    };
    anime_card(id, anime, cx)
        .aria_description(about.clone())
        .meta(ui::ClippedText::new("meta", about))
        .tile(width)
        .flat()
        .menu(menu)
}

/// How tall a tile `width` wide stands with a poster.
pub(crate) fn tile_height(width: Pixels, window: &Window, cx: &App) -> Pixels {
    Card::tile_height(width * POSTER_RATIO, window, cx)
}

/// What a row and a tile share: the poster, the title, and the editor a press opens.
fn anime_card(id: impl Into<ElementId>, anime: &Anime, cx: &App) -> Card {
    let entry = anime.entry.clone();
    let poster = Hub::global(cx).catalog.read(cx).poster(&entry);
    Card::new(id, SharedString::from(entry.title.clone()))
        .cover(poster.map(str::to_owned))
        .fallback(POSTER_ICON)
        .portrait(POSTER_RATIO)
        .weight(FontWeight::SEMIBOLD)
        .press(move |_, window, cx| {
            WatchlistEditor::open(EntryEdit::Change(entry.clone()), window, cx);
        })
}

/// The pages of an anime of the list, on the sites that know it.
pub(crate) fn entry_pages(ids: &AnimeIds) -> Vec<(Site, String)> {
    [Site::Mal, Site::AniList, Site::Nautiljon]
        .into_iter()
        .filter_map(|site| Some((site, ids_page(ids, site)?)))
        .collect()
}

/// What a menu offers for the `pages` of an anime: opening each in the browser, and copying the
/// address of the first.
pub(crate) fn page_items(pages: Vec<(Site, String)>) -> Vec<MenuItem> {
    let copied = pages.first().map(|(_, page)| {
        let page = page.clone();
        MenuItem::new("anime-copy-link", t!("menu-copy-link"))
            .icon("icons/link.svg")
            .on_click(move |_, _, cx| {
                crate::shared::copy_text(page.clone(), "toast-link-copied", cx)
            })
    });
    pages
        .into_iter()
        .filter_map(|(site, page)| {
            let (id, icon, name) = match site {
                Site::Mal => ("anime-open-mal", "icons/mal.svg", "MyAnimeList"),
                Site::AniList => ("anime-open-anilist", "icons/anilist.svg", "AniList"),
                Site::Nautiljon => ("anime-open-nautiljon", "icons/nautiljon.svg", "Nautiljon"),
                Site::AniDb => return None,
            };
            Some(
                MenuItem::new(id, t!("anime-open-on", site = name))
                    .icon(icon)
                    .on_click(move |_, _, _| open_page(&page, false)),
            )
        })
        .chain(copied)
        .collect()
}

/// Where the menu of an anime was opened, and on which.
pub(crate) type OpenedMenu = Option<(Entry, Point<Pixels>)>;

/// The menu opened on an anime, the same one as in the list. `close` runs once it is done with.
pub(crate) fn opened_menu(
    opened: &OpenedMenu,
    list: &Entity<Watchlist>,
    close: impl Fn(&mut Window, &mut App) + 'static,
) -> Option<Popup> {
    let (entry, at) = opened.clone()?;
    let menu = entry_menu(entry, list.clone());
    Some(Popup::new(at, menu).on_close(move |_, window, cx| close(window, cx)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_only_known_with_the_number_of_episodes() {
        let entry = |progress, total| Entry {
            progress,
            total,
            ..Entry::default()
        };
        assert_eq!(share(&entry(4, Some(16))), Some(0.25));
        assert_eq!(share(&entry(4, None)), None);
        assert_eq!(share(&entry(20, Some(16))), Some(1.));
    }
}
