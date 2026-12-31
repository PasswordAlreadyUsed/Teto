//! The tracker, driven by `state::Teto`: Jellyfin detection,
//! ODB/anime-relations recognition, and the MAL/AniList/Nautiljon
//! clients. It has no screens of its own.
//!
//! Module layout:
//! - `data`: local files (paths, Jellyfin settings, ODB/relations
//!   caches, detection cases, logging, appearance prefs)
//! - `domain`: titles, ODB model/index, relations, recognition,
//!   anti-regression progress — no UI, OS or HTTP
//! - `media`: detection sources (Jellyfin client)
//! - `platform`: OS paths, secret store (DPAPI on Windows), browser
//! - `services`: network clients (ODB/relations downloads, MAL,
//!   AniList, Nautiljon web session)
//! - `together`: sessions people watch together in, encrypted and on
//!   private networks only (`docs/watch-together.md`)

pub mod data;
pub mod domain;
pub mod media;
pub mod platform;
pub mod services;
pub mod together;
