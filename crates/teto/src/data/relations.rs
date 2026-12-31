//! Local cache of the `anime-relations` database.
//!
//! A single text file, regenerable: `cache\relations\anime-relations.txt`. The download belongs to
//! `services::relations`.

use std::fs;
use std::io;
use std::time::{Duration, SystemTime};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::relations::RelationsDb;

/// Age beyond which the file is considered to need refreshing.
pub const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);

/// True if the file is missing or older than [`MAX_AGE`].
pub fn is_stale(paths: &AppPaths) -> bool {
    let Ok(modified) = fs::metadata(paths.relations_file()).and_then(|meta| meta.modified()) else {
        return true;
    };
    match SystemTime::now().duration_since(modified) {
        Ok(age) => age > MAX_AGE,
        // Timestamp in the future: do not trigger a download.
        Err(_) => false,
    }
}

/// Loads and parses the local file.
pub fn load(paths: &AppPaths) -> io::Result<RelationsDb> {
    let text = fs::read_to_string(paths.relations_file())?;
    let db = RelationsDb::parse(&text);
    if db.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "anime-relations file without a usable rule",
        ));
    }
    Ok(db)
}

/// Saves the raw copy of the file (atomic write).
pub fn store(paths: &AppPaths, bytes: &[u8]) -> io::Result<()> {
    write_atomic(&paths.relations_file(), bytes)
}

/// Saves a copy that still has to be compared with the site's: it is already stale.
pub fn store_stale(paths: &AppPaths, bytes: &[u8]) -> io::Result<()> {
    store(paths, bytes)?;
    fs::File::options()
        .write(true)
        .open(paths.relations_file())?
        .set_modified(SystemTime::UNIX_EPOCH + MAX_AGE)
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
                "teto-relations-{}-{}-{}",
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

    const SAMPLE: &str = "::meta\n- version: 1.3.0\n- last_modified: 2026-10-19\n::rules\n- 1|?|11:13-24 -> 2|?|22:1-12!\n";

    #[test]
    fn store_then_load_round_trip() {
        let root = TempRoot::new("round-trip");
        let paths = paths_under(root.path());
        store(&paths, SAMPLE.as_bytes()).expect("written");
        let db = load(&paths).expect("read");
        assert!(!db.is_empty());
        assert_eq!(db.meta().version.as_deref(), Some("1.3.0"));
    }

    #[test]
    fn missing_file_is_not_found() {
        let root = TempRoot::new("absent");
        let paths = paths_under(root.path());
        let error = load(&paths).expect_err("no file");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn staleness_is_based_on_file_timestamp() {
        let root = TempRoot::new("age");
        let paths = paths_under(root.path());
        assert!(is_stale(&paths), "a missing file is stale");

        store(&paths, SAMPLE.as_bytes()).expect("written");
        assert!(!is_stale(&paths), "a new file is fresh");
    }

    #[test]
    fn empty_file_is_rejected() {
        let root = TempRoot::new("empty");
        let paths = paths_under(root.path());
        store(&paths, b"# no rules\n").expect("written");
        let error = load(&paths).expect_err("no rule");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }
}
