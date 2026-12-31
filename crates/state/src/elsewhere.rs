//! The pages of an anime on the services the user signed in to, beyond the ones Home always looks
//! up.

use std::time::{Duration, Instant};

use teto_core::data::paths::AppPaths;
use teto_core::domain::crosswalk::Table;
use teto_core::domain::links;
use teto_core::domain::upload::Service;
use teto_core::services::crosswalk::ids;
use teto_core::services::hikka;

/// How long a service that did not answer is left alone.
const RETRY_AFTER: Duration = Duration::from_secs(30 * 60);

/// The page of an anime on one of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Elsewhere {
    /// What names the service in an element's id.
    pub key: &'static str,
    /// The service, as it writes its name.
    pub site: &'static str,
    /// The id of the anime there, when the service numbers them.
    pub id: Option<u32>,
    pub url: String,
}

/// What is known of the pages of one anime.
#[derive(Clone, Debug, Default)]
pub(crate) struct Found {
    pub pages: Vec<Elsewhere>,
    /// When a service that did not answer may be asked again. `None` once every one did.
    pub again: Option<Instant>,
}

/// Looks up on each of `services`, in their order, the anime MyAnimeList calls `mal`. Blocking: it
/// may download the tables of ids, and it asks Hikka for its page.
pub(crate) fn look_up(paths: &AppPaths, services: &[Service], mal: u32) -> Found {
    let mut found = Found::default();
    for service in services {
        // The outer `Err` is a service that could not tell.
        let by_table = |table: Table, url: fn(u32) -> String| -> Result<_, ()> {
            let id = ids(paths, table).ok_or(())?.get(&mal).copied();
            Ok(id.map(|id| (Some(id), url(id))))
        };
        let answer = match service {
            Service::AniSearch => by_table(Table::AniSearch, links::anisearch_url),
            Service::Annict => by_table(Table::Annict, links::annict_url),
            Service::Bangumi => by_table(Table::Bangumi, links::bangumi_url),
            Service::Shikimori => Ok(Some((Some(mal), links::shikimori_url(mal)))),
            Service::Hikka => match hikka::Account::slug(mal) {
                Ok(slug) => Ok(slug.map(|slug| (None, links::hikka_url(&slug)))),
                Err(_) => Err(()),
            },
            // Home always looks these up by itself.
            Service::MyAnimeList | Service::AniList | Service::Nautiljon => Ok(None),
        };
        match answer {
            Ok(page) => found.pages.extend(page.map(|(id, url)| Elsewhere {
                key: service.id(),
                site: service.name(),
                id,
                url,
            })),
            Err(()) => found.again = Some(Instant::now() + RETRY_AFTER),
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use teto_core::platform::dirs::PlatformDirs;

    use super::*;

    #[test]
    fn a_service_that_shares_the_ids_of_my_anime_list_needs_no_table() {
        let root = std::env::temp_dir().join(format!("teto-elsewhere-{}", std::process::id()));
        let paths = AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config"),
            data_root: root.join("data"),
            cache_root: root.join("cache"),
        });
        let found = look_up(&paths, &[Service::MyAnimeList, Service::Shikimori], 5);
        assert!(found.again.is_none());
        assert_eq!(
            found.pages,
            [Elsewhere {
                key: "shikimori",
                site: "Shikimori",
                id: Some(5),
                url: "https://shikimori.io/animes/5".to_owned(),
            }]
        );
    }
}
