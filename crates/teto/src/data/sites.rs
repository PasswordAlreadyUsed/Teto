//! Persistence of the user-defined tracking sites.
//!
//! `config\tracking_sites.json` only contains what the user entered: names, addresses and rules.
//! Nothing that is detected is written there.

use std::fs;
use std::io;

use serde::{Deserialize, Serialize};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::site::TrackingSite;

#[derive(Default, Serialize, Deserialize)]
struct SitesFile {
    #[serde(default)]
    sites: Vec<TrackingSite>,
}

/// Loads the sites. A missing file gives an empty list; an unreadable file is an error, so that the
/// caller does not overwrite it.
pub fn load_sites(paths: &AppPaths) -> io::Result<Vec<TrackingSite>> {
    match fs::read(paths.sites_config()) {
        Ok(bytes) => serde_json::from_slice::<SitesFile>(&bytes)
            .map(|file| file.sites)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

/// Saves the sites (atomic write).
pub fn save_sites(paths: &AppPaths, sites: &[TrackingSite]) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(&SitesFile {
        sites: sites.to_vec(),
    })
    .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_atomic(&paths.sites_config(), &bytes)
}
