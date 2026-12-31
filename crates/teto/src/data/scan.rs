//! Persistence of detection settings, `config\scan.json`.

use std::collections::BTreeMap;
use std::fs;
use std::io;

use serde::{Deserialize, Serialize};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::scan::{ScanOverrides, ScanValues};
use crate::domain::site::SiteId;
use crate::media::jellyfin::JellyfinSettings;

/// The global values and what each source replaces.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScanSettings {
    pub defaults: ScanValues,
    pub jellyfin: ScanOverrides,
    /// The computer's video players.
    pub players: ScanOverrides,
    pub sites: BTreeMap<SiteId, ScanOverrides>,
    /// Do not advance the local list with the seen episodes.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub list_by_hand: bool,
}

/// Loads the settings. Without a file, the values that `jellyfin.json` held before this file
/// existed become those of Jellyfin, if someone had changed them.
pub fn load_scan(paths: &AppPaths, jellyfin: &JellyfinSettings) -> ScanSettings {
    match fs::read(paths.scan_config()) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            log::warn!("teto: cannot read the scan settings ({error}), using the defaults");
            ScanSettings::default()
        }),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                log::warn!("teto: cannot open the scan settings ({error}), using the defaults");
            }
            ScanSettings {
                jellyfin: carried_over(jellyfin),
                ..ScanSettings::default()
            }
        }
    }
}

/// Saves the settings (atomic write).
pub fn save_scan(paths: &AppPaths, settings: &ScanSettings) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(settings)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_atomic(&paths.scan_config(), &bytes)
}

fn carried_over(jellyfin: &JellyfinSettings) -> ScanOverrides {
    let before = JellyfinSettings::default();
    let changed = |value: u32, default: u32| (value != default).then_some(value);
    ScanOverrides {
        poll_secs: changed(jellyfin.poll_interval_secs, before.poll_interval_secs),
        min_percent: changed(jellyfin.min_progress_percent, before.min_progress_percent),
        min_minutes: changed(jellyfin.min_progress_minutes, before.min_progress_minutes),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_jellyfin_values_become_its_own() {
        assert!(carried_over(&JellyfinSettings::default()).is_empty());
        let edited = JellyfinSettings {
            poll_interval_secs: 9,
            ..JellyfinSettings::default()
        };
        assert_eq!(
            carried_over(&edited),
            ScanOverrides {
                poll_secs: Some(9),
                ..ScanOverrides::default()
            }
        );
    }

    #[test]
    fn a_file_naming_only_some_values_keeps_the_other_defaults() {
        let read: ScanSettings = serde_json::from_str(
            r#"{"defaults":{"min_percent":60},"sites":{"7":{"poll_secs":30}}}"#,
        )
        .expect("settings");
        assert_eq!(read.defaults.min_percent, 60);
        assert_eq!(read.defaults.poll_secs, ScanValues::default().poll_secs);
        assert_eq!(read.sites[&SiteId(7)].poll_secs, Some(30));

        let written = serde_json::to_string(&read).expect("json");
        assert_eq!(
            serde_json::from_str::<ScanSettings>(&written).expect("settings"),
            read
        );
    }
}
