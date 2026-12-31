//! An anime the search found as the pages that list them draw it: one of the list, which a press
//! opens in the editor, or one of the offline database, which a press adds.

use gpui::prelude::*;
use gpui::{App, FontWeight, SharedString, Window};
use i18n::t;
use state::{Anime, AnimeChoice, Found, Hub, Status};
use ui::{Card, ClippedText};

use crate::shared::anime::{POSTER_ICON, POSTER_RATIO};
use crate::shared::watchlist_editor::{EntryEdit, WatchlistEditor, progress_label, status_key};

/// The card of what was found, with what is known of it under its title.
pub(crate) fn found_card(found: &Found, cx: &App) -> Card {
    let (poster, about) = match found {
        Found::Listed(anime) => (poster(anime, cx), listed(anime)),
        Found::Known { choice, poster } => (poster.clone(), known(choice)),
    };
    let id = SharedString::from(format!("found-{}", found.key()));
    Card::new(id, SharedString::from(found.title().to_owned()))
        .aria_description(about.clone())
        .cover(poster)
        .fallback(POSTER_ICON)
        .portrait(POSTER_RATIO)
        .weight(FontWeight::SEMIBOLD)
        .meta(ClippedText::new("meta", about))
}

/// What a press on it does: its entry opens, or the form that adds it, already filled in.
pub(crate) fn open_found(found: &Found, window: &mut Window, cx: &mut App) {
    let edit = match found {
        Found::Listed(anime) => EntryEdit::Change(anime.entry.clone()),
        Found::Known { choice, .. } => EntryEdit::Propose(choice.clone()),
    };
    WatchlistEditor::open(edit, window, cx);
}

fn poster(anime: &Anime, cx: &App) -> Option<String> {
    let catalog = Hub::global(cx).catalog.read(cx);
    catalog.poster(&anime.entry).map(str::to_owned)
}

/// Where the user is in an anime of the list.
fn listed(anime: &Anime) -> SharedString {
    let status = i18n::lookup(status_key(anime.entry.status), None);
    match anime.entry.status {
        Status::Planned => status,
        _ => SharedString::from(format!("{status} · {}", progress_label(&anime.entry))),
    }
}

/// The kind, the year and the number of episodes, as far as they are known.
pub(crate) fn known(choice: &AnimeChoice) -> SharedString {
    let episodes = choice.episodes.filter(|count| *count > 0);
    let parts = [
        Some(choice.kind.clone()).filter(|kind| !kind.is_empty()),
        choice.year.map(|year| year.to_string()),
        episodes.map(|count| t!("home-detection-fix-episodes", count = count).to_string()),
    ];
    let parts: Vec<String> = parts.into_iter().flatten().collect();
    SharedString::from(parts.join(" · "))
}
