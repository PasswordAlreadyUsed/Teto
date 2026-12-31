//! Detection sources for the media currently playing.
//!
//! Each source produces a reading that the domain can use, without imposing its technical details
//! on the rest of the application.
//!
//! Implemented:
//!
//! - `jellyfin`: active sessions of a Jellyfin server (episodes and films), with real progress, a
//!   user filter and an optional `anime` filter.
//!
//! To come:
//!
//! - browser windows (Windows first); no dependency on a dedicated Chrome profile or on CDP.

pub mod jellyfin;
