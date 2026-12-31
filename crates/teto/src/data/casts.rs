//! The casts Anime News Network answered, kept for a week as it asks: one small file per anime
//! in the cache folder, which can be deleted at any time.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::cast::{Dubs, VoiceActor};
use crate::domain::spoken::Language;
use crate::domain::watchlist::AnimeIds;

const KEPT: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// An anime it did not have may be added there the next day.
const MISSING_KEPT: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Serialize, Deserialize)]
struct Stored {
    anime: Option<u32>,
    actors: Vec<StoredActor>,
}

#[derive(Serialize, Deserialize)]
struct StoredActor {
    id: u32,
    name: String,
    language: String,
    characters: Vec<String>,
    page: String,
}

/// The file of an anime, by the first of its ids that is known.
fn file(paths: &AppPaths, ids: &AnimeIds) -> Option<PathBuf> {
    let name = match (ids.mal, ids.anilist) {
        (Some(id), _) => format!("mal-{id}.json"),
        (None, Some(id)) => format!("anilist-{id}.json"),
        (None, None) => return None,
    };
    Some(paths.casts_dir().join(name))
}

/// What was answered for an anime less than a week ago.
pub fn load(paths: &AppPaths, ids: &AnimeIds) -> Option<Dubs> {
    let path = file(paths, ids)?;
    let written = std::fs::metadata(&path).ok()?.modified().ok()?;
    // A clock that went back makes no answer last for ever.
    let age = written.elapsed().ok()?;
    let stored: Stored = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    let kept = match stored.anime {
        Some(_) => KEPT,
        None => MISSING_KEPT,
    };
    let actors = stored.actors.into_iter().map(|actor| VoiceActor {
        id: actor.id,
        name: actor.name,
        language: Language::read(&actor.language),
        portrait: None,
        characters: actor.characters,
        page: actor.page,
    });
    (age < kept).then(|| Dubs {
        anime: stored.anime,
        actors: actors.collect(),
    })
}

/// Keeps an answer, and forgets the ones that are too old.
pub fn save(paths: &AppPaths, ids: &AnimeIds, dubs: &Dubs) -> std::io::Result<()> {
    let Some(path) = file(paths, ids) else {
        return Ok(());
    };
    let folder = paths.casts_dir();
    std::fs::create_dir_all(&folder)?;
    for old in std::fs::read_dir(&folder)?.flatten() {
        let written = old.metadata().and_then(|file| file.modified());
        let age = written.ok().and_then(|written| written.elapsed().ok());
        if age.is_some_and(|age| age >= KEPT) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let actors = dubs.actors.iter().filter_map(|actor| {
        Some(StoredActor {
            id: actor.id,
            name: actor.name.clone(),
            language: actor.language?.code().to_owned(),
            characters: actor.characters.clone(),
            page: actor.page.clone(),
        })
    });
    let stored = Stored {
        anime: dubs.anime,
        actors: actors.collect(),
    };
    write_atomic(&path, &serde_json::to_vec(&stored)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::dirs::PlatformDirs;

    #[test]
    fn an_answer_is_kept_for_a_week() {
        let folder = std::env::temp_dir().join(format!("teto-casts-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let paths = AppPaths::from_roots(PlatformDirs {
            config_root: folder.join("config"),
            data_root: folder.join("data"),
            cache_root: folder.join("cache"),
        });
        let ids = |mal| AnimeIds {
            mal: Some(mal),
            ..AnimeIds::default()
        };
        let dubs = Dubs {
            anime: Some(7),
            actors: vec![VoiceActor {
                id: 70,
                name: "Marie Voix".to_owned(),
                language: Some(Language::French),
                portrait: None,
                characters: vec!["Lead".to_owned()],
                page: "https://people.example/70".to_owned(),
            }],
        };
        save(&paths, &ids(1), &dubs).expect("kept");
        save(&paths, &ids(2), &Dubs::default()).expect("kept");
        assert_eq!(load(&paths, &ids(1)), Some(dubs));
        assert_eq!(load(&paths, &ids(2)), Some(Dubs::default()));
        assert_eq!(load(&paths, &ids(3)), None);
        assert_eq!(load(&paths, &AnimeIds::default()), None);

        let aged = |mal, days: u64| {
            let file = std::fs::File::options()
                .write(true)
                .open(paths.casts_dir().join(format!("mal-{mal}.json")))
                .expect("its file");
            let then = std::time::SystemTime::now() - Duration::from_secs(days * 24 * 60 * 60);
            file.set_modified(then).expect("a date");
        };
        aged(1, 6);
        aged(2, 2);
        assert!(load(&paths, &ids(1)).is_some());
        assert_eq!(load(&paths, &ids(2)), None, "it may have been added since");
        aged(1, 8);
        assert_eq!(load(&paths, &ids(1)), None);
        save(&paths, &ids(3), &Dubs::default()).expect("kept");
        assert!(!paths.casts_dir().join("mal-1.json").exists());
        let _ = std::fs::remove_dir_all(&folder);
    }
}
