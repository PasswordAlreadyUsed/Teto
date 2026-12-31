//! The voice actors of an anime, from AniList and Anime News Network at once.

use crate::data::paths::AppPaths;
use crate::data::{casts, details};
use crate::domain::cast::{Cast, Dubs};
use crate::domain::odb::OfflineDb;
use crate::domain::watchlist::AnimeIds;
use crate::services::anilist::{self, AniListError};
use crate::services::ann;

/// Everyone who gives their voice to an anime, in every language. AniList says which language is
/// the original one, so nothing shows without it; without the other source, its own voices do.
/// It blocks.
pub fn cast_of(
    paths: &AppPaths,
    odb: Option<&OfflineDb>,
    ids: &AnimeIds,
) -> Result<Cast, AniListError> {
    std::thread::scope(|scope| {
        let dubs = scope.spawn(|| dubs_of(paths, odb, ids));
        let cast = anilist::voice_actors(ids.anilist, ids.mal)?;
        let dubs = dubs.join().unwrap_or_default();
        Ok(cast.with_dubs(dubs, ann::anime_page))
    })
}

fn dubs_of(paths: &AppPaths, odb: Option<&OfflineDb>, ids: &AnimeIds) -> Dubs {
    if let Some(known) = casts::load(paths, ids) {
        return known;
    }
    let known = details::load(paths, std::slice::from_ref(ids)).ok();
    let id = known.and_then(|mut known| known.pop()??.ann);
    let anime = odb.and_then(|odb| {
        let by_mal = ids.mal.and_then(|id| odb.by_mal_id(id));
        by_mal.or_else(|| odb.by_anilist_id(ids.anilist?))
    });
    if id.is_none() && anime.is_none() {
        // The offline database is not there yet: this says nothing of the anime.
        return Dubs::default();
    }
    match ann::dubs(id, anime) {
        Ok(dubs) => {
            if let Err(error) = casts::save(paths, ids, &dubs) {
                log::warn!("voices: a cast cannot be kept ({error})");
            }
            dubs
        }
        Err(error) => {
            log::warn!("voices: Anime News Network gave {error}");
            Dubs::default()
        }
    }
}
