//! What the session saw, as a rail of posters: one card per episode, the latest started first.

use gpui::prelude::*;
use gpui::{AnyElement, App, Context, FontWeight, Pixels, Point, SharedString, div};
use i18n::t;
use state::{Entry, Hub, Seen, Site};
use ui::{ActiveTheme as _, Card, ClippedText, MenuItem, Popup};

use super::HomeView;
use crate::screens::watchlist::{change_items, watch_items};
use crate::shared::anime::{POSTER_ICON, POSTER_RATIO, page_items};
use crate::shared::menus::{item_menu, sections};
use crate::shared::shelves::CardRail;
use crate::shared::watchlist_editor::{EntryEdit, WatchlistEditor};

/// How many of the latest episodes the rail shows.
const SHOWN: usize = 12;

/// The episode whose menu is open, and where.
pub(super) type OpenedEpisode = Option<(Seen, Point<Pixels>)>;

impl HomeView {
    /// The rail of what was watched since the app opened, or nothing before anything was.
    pub(super) fn watched(&self, width: Pixels, cx: &Context<Self>) -> Option<AnyElement> {
        let history = self.teto.read(cx).history();
        if history.is_empty() {
            return None;
        }
        let me = cx.entity().downgrade();
        let rail = CardRail::new("home-watched", 0, t!("home-history"), width)
            .posters(true)
            .cards(history.len().min(SHOWN), move |place, _, cx| {
                let view = me.upgrade()?;
                let seen = view.read(cx).teto.read(cx).history().get(place)?.clone();
                let (pressed, opened) = (seen.clone(), seen.clone());
                let (pressing, opening) = (me.clone(), me.clone());
                Some(
                    card(&seen, cx)
                        .press(move |_, window, cx| match listed(&pressed, cx) {
                            Some(entry) => {
                                WatchlistEditor::open(EntryEdit::Change(entry), window, cx);
                            }
                            None => {
                                let now = pressed.now.clone();
                                let _ =
                                    pressing.update(cx, |this, cx| this.open_correction(now, cx));
                            }
                        })
                        .menu(move |event, _, cx| {
                            let episode = Some((opened.clone(), event.position));
                            let _ = opening.update(cx, |this, cx| {
                                this.episode = episode;
                                cx.notify();
                            });
                        }),
                )
            });
        // The rail reaches the edges of the page, as the shelves under it do.
        let inset = cx.theme().metrics.inset;
        Some(div().mx(-inset).child(rail).into_any_element())
    }

    /// The menu opened on an episode: its anime in the list, its pages, and its
    /// correction by hand.
    pub(super) fn episode_menu(&self, cx: &Context<Self>) -> Option<Popup> {
        let (seen, at) = self.episode.clone()?;
        let entry = listed(&seen, cx);
        let detection = self.teto.read(cx).detection_of(&seen, false);
        let pages = [Site::Mal, Site::AniList, Site::Nautiljon]
            .map(|site| (site, detection.page(site)))
            .into_iter()
            .filter_map(|(site, page)| Some((site, page?)))
            .collect();

        let (me, corrected) = (cx.entity().downgrade(), seen.now);
        let relation = vec![
            MenuItem::new("episode-correct", t!("home-detection-correct"))
                .icon("icons/pencil.svg")
                .on_click(move |_, _, cx| {
                    let now = corrected.clone();
                    let _ = me.update(cx, |this, cx| this.open_correction(now, cx));
                }),
        ];
        let list = Hub::global(cx).watchlist.clone();
        let menu = sections(
            item_menu("home-episode-menu"),
            vec![
                entry
                    .as_ref()
                    .map(|entry| watch_items(entry, list))
                    .unwrap_or_default(),
                page_items(pages),
                relation,
                entry.as_ref().map(change_items).unwrap_or_default(),
            ],
        );
        let me = cx.entity().downgrade();
        Some(Popup::new(at, menu).on_close(move |_, _, cx| {
            let _ = me.update(cx, |this, cx| {
                this.episode = None;
                cx.notify();
            });
        }))
    }
}

/// The entry of the list for the anime of `seen`, when it is there.
fn listed(seen: &Seen, cx: &App) -> Option<Entry> {
    let ids = seen.now.ids();
    let entries = Hub::global(cx).watchlist.read(cx).entries();
    entries
        .iter()
        .find(|entry| entry.ids.same_anime(&ids))
        .cloned()
}

/// An episode as its poster, over the title of its anime as the list or the database has it,
/// then the episode and where it was watched.
fn card(seen: &Seen, cx: &App) -> Card {
    let now = &seen.now;
    let entry = listed(seen, cx);
    let poster = now.poster_url.clone().or_else(|| {
        let catalog = Hub::global(cx).catalog.read(cx);
        catalog.poster(entry.as_ref()?).map(str::to_owned)
    });
    let title = entry
        .map(|entry| entry.title)
        .filter(|title| !title.is_empty())
        .or_else(|| now.resolved_title.clone())
        .unwrap_or_else(|| now.series.clone());
    let source = seen.source.name();
    let about = match (now.is_movie, &now.resolved_title) {
        (true, _) => SharedString::from(source.to_owned()),
        // The database names a season by its title and counts its episodes from the first.
        (false, Some(_)) => t!(
            "home-watched-episode",
            episode = now.local_episode.unwrap_or(now.episode),
            source = source
        ),
        (false, None) => t!(
            "home-watched-season",
            season = now.season,
            episode = now.episode,
            source = source
        ),
    };
    let id = SharedString::from(format!(
        "home-watched-{source}-{}-{}-{}",
        now.series, now.season, now.episode
    ));
    Card::new(id, SharedString::from(title))
        .aria_description(about.clone())
        .cover(poster)
        .fallback(POSTER_ICON)
        .portrait(POSTER_RATIO)
        .weight(FontWeight::SEMIBOLD)
        .meta(ClippedText::new("meta", about))
}
