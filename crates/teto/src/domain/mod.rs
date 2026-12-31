//! Models and business rules independent of the interface and the system.
//!
//! This module knows neither GPUI, nor Win32, nor HTTP. It progressively contains: titles and
//! resolution, seasons and absolute or relative numbering, anti-regression rules, viewing sessions.
//!
//! Already implemented:
//!
//! - `progress`: anti-regression rule (never move a list backwards);
//! - `title`: normalization and similarity of titles, ported from the old Teto and covered by
//!   tests;
//! - `odb`: model and in-memory index of the Anime Offline Database;
//! - `details`: posters, studios and tags of a work, and their groupings;
//! - `relations`: `anime-relations` database for parts and episodes;
//! - `file_name`: series, season and episode read from a video file's name;
//! - `links`: addresses of a work's MAL / AniList / AniDB / Nautiljon pages;
//! - `recognition`: resolution from title to work to part/episode;
//! - `watchlist`: entries of the local watch list and their rules;
//! - `sync`: merge of a service's list into the local list;
//! - `pace`: the pace of a site without an API, whose pages are imitated;
//! - `page`: finding a work's page on Nautiljon, to show it;
//! - `work`: recognizing a work for certain on a site without a known identifier;
//! - `score`: which of two scores is the most recent;
//! - `upload`: what an upload to a service is allowed to change;
//! - `resume`: where each anime was left, and by which episode to continue;
//! - `scan`: reading pace and watch thresholds, global or per source;
//! - `site`: the user's tracking sites, extraction rules and addresses;
//! - `crosswalk`: which anime on another site is the one for a MyAnimeList identifier;
//! - `cast`: a work's voice actors, combined from two sources;
//! - `spoken`: the language of an episode's voices, read from what is watched;
//! - `typed`: the anime that a typed title names, when there is no doubt.

pub mod cast;
pub mod crosswalk;
pub mod details;
pub mod file_name;
pub mod links;
pub mod odb;
pub mod pace;
pub mod page;
pub mod progress;
pub mod recognition;
pub mod relations;
pub mod resume;
pub mod scan;
pub mod score;
pub mod site;
pub mod spoken;
pub mod sync;
pub mod title;
pub mod typed;
pub mod upload;
pub mod watchlist;
pub mod work;
