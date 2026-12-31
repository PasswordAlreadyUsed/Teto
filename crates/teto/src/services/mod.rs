//! Network integrations: tracking services and data sources.
//!
//! MyAnimeList and AniList connect through OAuth. Their list is read in full by a synchronization,
//! and one entry at a time is written by `upload`, only if the user asked for it. `limit` keeps all
//! these requests under the service's limit. Nautiljon, which has no API, connects through a web
//! session (username and password in the platform's vault, cookies restored then automatic re-login
//! if the session has expired: see the `nautiljon` module).
//!
//! The recognition datasets are:
//!
//! - `odb`: Anime Offline Database (titles and MAL/AniList IDs);
//! - `relations`: `anime-relations` (parts and episode offsets).
//!
//! `anisearch`, `shikimori`, `annict`, `hikka` and `bangumi` read and write an account's list
//! through the public API of each, with what `api` gives them in common. `crosswalk` downloads the
//! tables that say which anime is the one behind a MyAnimeList ID.
//!
//! `ann` reads the voice actors from the Anime News Network encyclopedia, and `voices` gathers them
//! with those from AniList.
//!
//! Kitsu is deliberately excluded from scope: the service was removed from the old Teto and must
//! not come back.

pub mod anilist;
pub mod anisearch;
pub mod ann;
pub mod annict;
pub mod api;
pub mod bangumi;
pub mod crosswalk;
pub mod hikka;
pub mod limit;
pub mod mal;
pub mod nautiljon;
pub mod oauth;
pub mod odb;
pub mod relations;
pub mod shikimori;
pub(crate) mod tls;
pub mod upload;
pub mod voices;
