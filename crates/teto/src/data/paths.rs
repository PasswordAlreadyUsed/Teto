//! Storage locations specific to Teto.
//!
//! All paths are derived from the roots provided by [`crate::platform::dirs`]; no path is
//! hard-coded in the business rules. The data of the old Teto (C++) is never read or written.
//!
//! Layout (Windows: `%APPDATA%\Teto`):
//!
//! ```text
//! Teto\
//! ├── config\      JSON configuration and encrypted secrets (DPAPI)
//! ├── cache\       regenerable data (ODB, relations)
//! ├── logs\        logs
//! ├── sessions\    cookies and session state of the services
//! └── temp\        temporary files (debug captures)
//! ```

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::platform::dirs::PlatformDirs;

/// Name of the application folder, common to all platforms.
pub const APP_DIR_NAME: &str = "Teto";

/// Name of the current log file.
pub const LOG_FILE_NAME: &str = "teto.log";

/// Application data folders, computed once at startup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPaths {
    roots: PlatformDirs,
    app_dir_name: String,
}

impl AppPaths {
    /// Builds the paths from explicit roots.
    ///
    /// Used by the tests and, later, by a possible "portable data" mode (`--data-dir`).
    pub fn from_roots(roots: PlatformDirs) -> Self {
        Self::from_roots_named(roots, APP_DIR_NAME)
    }

    /// Builds the paths with an explicit application folder name.
    ///
    /// A host application that embeds this crate passes its own name, so as never to share the
    /// settings, secrets, caches or logs of this crate when used alone.
    pub fn from_roots_named(roots: PlatformDirs, app_dir_name: impl Into<String>) -> Self {
        Self {
            roots,
            app_dir_name: app_dir_name.into(),
        }
    }

    /// Root common to logs, sessions and temporary files.
    pub fn data_dir(&self) -> PathBuf {
        self.roots.data_root.join(&self.app_dir_name)
    }

    /// Application configuration (files to come).
    pub fn config_dir(&self) -> PathBuf {
        self.roots
            .config_root
            .join(&self.app_dir_name)
            .join("config")
    }

    /// Journaux.
    pub fn logs_dir(&self) -> PathBuf {
        self.data_dir().join("logs")
    }

    /// Regenerable cache (ODB database, relations, debug HTML pages).
    pub fn cache_dir(&self) -> PathBuf {
        self.roots.cache_root.join(&self.app_dir_name).join("cache")
    }

    /// Cookies and session state of the services.
    pub fn sessions_dir(&self) -> PathBuf {
        self.data_dir().join("sessions")
    }

    /// Temporary files.
    pub fn temp_dir(&self) -> PathBuf {
        self.data_dir().join("temp")
    }

    /// ODB recognition database (regenerable cache).
    pub fn odb_dir(&self) -> PathBuf {
        self.cache_dir().join("odb")
    }

    /// Raw copy of the downloaded ODB dataset.
    pub fn odb_json(&self) -> PathBuf {
        self.odb_dir().join("odb.json")
    }

    /// Distilled index of the ODB, reloaded at each startup.
    pub fn odb_index(&self) -> PathBuf {
        self.odb_dir().join("index.tsv")
    }

    /// Posters, studios and tags of the ODB works, reread for the list.
    pub fn odb_details(&self) -> PathBuf {
        self.odb_dir().join("details.tsv")
    }

    /// ODB metadata: published version, publication date, last check.
    pub fn odb_meta(&self) -> PathBuf {
        self.odb_dir().join("meta.json")
    }

    /// Voice actors read from Anime News Network, kept one week.
    pub fn casts_dir(&self) -> PathBuf {
        self.cache_dir().join("casts")
    }

    /// Identifier table from another site, reread weekly.
    pub fn crosswalk_file(&self, site: &str) -> PathBuf {
        self.cache_dir().join("ids").join(format!("{site}.json"))
    }

    /// `anime-relations` redirection database (parts and episodes).
    pub fn relations_dir(&self) -> PathBuf {
        self.cache_dir().join("relations")
    }

    /// Local copy of the `anime-relations.txt` file.
    pub fn relations_file(&self) -> PathBuf {
        self.relations_dir().join("anime-relations.txt")
    }

    /// Jellyfin source configuration (without the API key).
    pub fn jellyfin_config(&self) -> PathBuf {
        self.config_dir().join("jellyfin.json")
    }

    /// Detection cases labelled by the user (debug test corpus).
    pub fn detection_cases_file(&self) -> PathBuf {
        self.config_dir().join("detection_cases.json")
    }

    /// Local list (SQLite). This is not a cache: it is never regenerated.
    pub fn watchlist_db(&self) -> PathBuf {
        self.data_dir().join("watchlist.db")
    }

    /// Scan rate and viewing thresholds, global and per source.
    pub fn scan_config(&self) -> PathBuf {
        self.config_dir().join("scan.json")
    }

    /// The computer's video players: what the user chose.
    pub fn players_config(&self) -> PathBuf {
        self.config_dir().join("players.json")
    }

    /// Services to which uploads are allowed.
    pub fn upload_config(&self) -> PathBuf {
        self.config_dir().join("upload.json")
    }

    /// Tracking sites defined by the user, and their rules.
    pub fn sites_config(&self) -> PathBuf {
        self.config_dir().join("tracking_sites.json")
    }

    /// Appearance settings (theme, icons, corners, font, window).
    pub fn appearance_config(&self) -> PathBuf {
        self.config_dir().join("appearance.json")
    }

    /// Folder of user themes (free JSON files or by family).
    pub fn themes_dir(&self) -> PathBuf {
        self.config_dir().join("themes")
    }

    /// Encrypted application secrets (DPAPI on Windows).
    pub fn secrets_dir(&self) -> PathBuf {
        self.config_dir().join("secrets")
    }

    /// Current log file.
    pub fn log_file(&self) -> PathBuf {
        self.logs_dir().join(LOG_FILE_NAME)
    }

    /// Folders to create at startup, in display order.
    pub fn layout(&self) -> [(&'static str, PathBuf); 5] {
        [
            ("config", self.config_dir()),
            ("logs", self.logs_dir()),
            ("cache", self.cache_dir()),
            ("sessions", self.sessions_dir()),
            ("temp", self.temp_dir()),
        ]
    }

    /// Creates all the folders if they do not exist.
    pub fn ensure_layout(&self) -> io::Result<()> {
        for (_, dir) in self.layout() {
            create_dir_all(&dir)?;
        }
        Ok(())
    }
}

fn create_dir_all(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("cannot create {}: {error}", dir.display()),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    /// Single folder under the system temporary folder, with no external dependency. The name is
    /// stable for the duration of the test.
    struct TempRoot(PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "teto-test-{}-{}-{}",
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
    fn all_layout_dirs_are_distinct() {
        let root = TempRoot::new("distinct");
        let paths = paths_under(root.path());
        let mut dirs: Vec<PathBuf> = paths.layout().iter().map(|(_, dir)| dir.clone()).collect();
        let total = dirs.len();
        dirs.sort();
        dirs.dedup();
        assert_eq!(dirs.len(), total, "the five folders have to differ");
    }

    #[test]
    fn log_file_lives_in_logs_dir() {
        let root = TempRoot::new("log");
        let paths = paths_under(root.path());
        assert_eq!(paths.log_file(), paths.logs_dir().join(LOG_FILE_NAME));
    }

    #[test]
    fn layout_contains_expected_dirs() {
        let root = TempRoot::new("names");
        let paths = paths_under(root.path());
        let names: Vec<&str> = paths.layout().iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["config", "logs", "cache", "sessions", "temp"]);

        // Each folder must end with its own name: a "cache" folder that would point to the
        // application root would otherwise go unnoticed.
        for (name, dir) in paths.layout() {
            assert_eq!(
                dir.file_name().and_then(|n| n.to_str()),
                Some(name),
                "the folder {name} points to {}",
                dir.display()
            );
        }
    }

    #[test]
    fn ensure_layout_creates_every_dir() {
        let root = TempRoot::new("creation");
        let paths = paths_under(root.path());
        paths.ensure_layout().expect("the folders are created");
        for (name, dir) in paths.layout() {
            assert!(dir.is_dir(), "the folder {name} should exist");
        }
        // Idempotent: a second call must not fail.
        paths.ensure_layout().expect("created twice");
    }

    #[test]
    fn the_folder_bears_the_name_of_the_app() {
        assert_eq!(APP_DIR_NAME, "Teto");
    }

    #[test]
    fn named_app_dir_replaces_the_default() {
        let root = TempRoot::new("host-name");
        let roots = PlatformDirs {
            config_root: root.path().join("teto-config"),
            data_root: root.path().join("teto-data"),
            cache_root: root.path().join("teto-cache"),
        };
        let host = AppPaths::from_roots_named(roots.clone(), "host-teto");
        let standalone = AppPaths::from_roots(roots);

        assert_eq!(
            host.config_dir(),
            root.path()
                .join("teto-config")
                .join("host-teto")
                .join("config")
        );
        assert!(host.secrets_dir().starts_with(host.config_dir()));
        assert!(host.logs_dir().starts_with(host.data_dir()));
        assert!(host.cache_dir().starts_with(root.path().join("teto-cache")));
        assert_ne!(host.config_dir(), standalone.config_dir());
        assert_ne!(host.secrets_dir(), standalone.secrets_dir());
        assert_ne!(host.logs_dir(), standalone.logs_dir());
        assert_ne!(host.cache_dir(), standalone.cache_dir());
        assert_ne!(host.log_file(), standalone.log_file());
    }

    #[test]
    fn odb_files_live_under_cache() {
        let root = TempRoot::new("odb");
        let paths = paths_under(root.path());
        assert_eq!(paths.odb_dir(), paths.cache_dir().join("odb"));
        assert!(paths.odb_json().starts_with(paths.odb_dir()));
        assert!(paths.odb_index().starts_with(paths.odb_dir()));
        assert!(paths.odb_meta().starts_with(paths.odb_dir()));
        assert_ne!(paths.odb_json(), paths.odb_index());
    }

    #[test]
    fn relations_file_lives_under_cache() {
        let root = TempRoot::new("relations");
        let paths = paths_under(root.path());
        assert_eq!(paths.relations_dir(), paths.cache_dir().join("relations"));
        assert!(paths.relations_file().starts_with(paths.relations_dir()));
        assert_ne!(paths.relations_file(), paths.odb_json());
    }

    #[test]
    fn jellyfin_settings_and_secrets_live_under_config() {
        let root = TempRoot::new("jellyfin");
        let paths = paths_under(root.path());
        assert_eq!(
            paths.jellyfin_config(),
            paths.config_dir().join("jellyfin.json")
        );
        assert_eq!(paths.secrets_dir(), paths.config_dir().join("secrets"));
        assert!(paths.secrets_dir().starts_with(paths.config_dir()));
        assert_ne!(paths.secrets_dir(), paths.config_dir());
        assert_ne!(paths.jellyfin_config(), paths.log_file());
    }
}
