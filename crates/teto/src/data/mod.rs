//! Access to Teto's local data.
//!
//! Nothing here depends on the interface. The modules know the files and their format, but not the
//! network: downloading belongs to `services`.

pub mod appearance;
pub mod atomic;
pub mod casts;
pub mod crosswalk;
pub mod details;
pub mod detection_cases;
pub mod examples;
pub mod export;
pub mod import;
pub mod jellyfin;
pub mod logging;
pub mod odb;
pub mod paths;
pub mod players;
pub mod relations;
pub mod resume;
pub mod scan;
pub mod sites;
pub mod upload;
pub mod watchlist;
