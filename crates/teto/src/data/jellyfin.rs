//! Persistence of the Jellyfin settings.
//!
//! The file `config\jellyfin.json` only contains the non-secret settings (activation, URL, user
//! filter, `anime` filter). The API key is saved separately by the platform vault, under the key
//! [`API_KEY_SECRET`]: it never appears in this JSON nor in the log.

use std::fs;
use std::io;

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::media::jellyfin::JellyfinSettings;

/// Key of the secret vault that holds the Jellyfin API key.
pub const API_KEY_SECRET: &str = "jellyfin.api_key";

/// Loads the settings; a missing or unreadable file gives the default values (detection disabled).
pub fn load_settings(paths: &AppPaths) -> JellyfinSettings {
    let path = paths.jellyfin_config();
    match fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(settings) => settings,
            Err(error) => {
                log::warn!("jellyfin: unreadable settings ({error}); using the defaults");
                JellyfinSettings::default()
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => JellyfinSettings::default(),
        Err(error) => {
            log::warn!("jellyfin: cannot read the settings ({error}); using the defaults");
            JellyfinSettings::default()
        }
    }
}

/// Saves the settings (atomic write).
pub fn save_settings(paths: &AppPaths, settings: &JellyfinSettings) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(settings).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("cannot encode the Jellyfin settings: {error}"),
        )
    })?;
    write_atomic(&paths.jellyfin_config(), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::dirs::PlatformDirs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "teto-jellyfin-{}-{}-{}",
                label,
                std::process::id(),
                unique
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("the test folder");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn paths_under(root: &Path) -> AppPaths {
        AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config-root"),
            data_root: root.join("data-root"),
            cache_root: root.join("cache-root"),
        })
    }

    #[test]
    fn settings_round_trip_without_secret() {
        let root = TempRoot::new("round-trip");
        let paths = paths_under(root.path());
        let settings = JellyfinSettings {
            enabled: true,
            server_url: "http://192.168.1.10:8096".into(),
            user_filter: "Alice".into(),
            require_anime_tag: false,
            poll_interval_secs: 9,
            min_progress_percent: 50,
            min_progress_minutes: 3,
        };

        save_settings(&paths, &settings).expect("written");
        let raw = fs::read_to_string(paths.jellyfin_config()).expect("file");
        assert!(!raw.contains("api_key"), "no secret in the JSON");
        assert!(!raw.contains(API_KEY_SECRET));

        let loaded = load_settings(&paths);
        assert_eq!(loaded, settings);
    }

    #[test]
    fn missing_or_invalid_file_gives_defaults() {
        let root = TempRoot::new("defaults");
        let paths = paths_under(root.path());
        assert_eq!(load_settings(&paths), JellyfinSettings::default());
        assert!(JellyfinSettings::default().require_anime_tag);

        fs::create_dir_all(paths.config_dir()).expect("the config folder");
        fs::write(paths.jellyfin_config(), b"not json").expect("an invalid file");
        assert_eq!(load_settings(&paths), JellyfinSettings::default());
    }
}
