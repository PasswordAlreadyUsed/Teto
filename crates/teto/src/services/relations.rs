//! Downloading and refreshing the `anime-relations` database.
//!
//! Community text file (≈ 50 KB) that describes the redirections of parts and episodes (split-cour,
//! continuous numbering). It is downloaded from GitHub, validated, then cached; see
//! `data::relations`.
//!
//! These functions are blocking and must be called from GPUI's background executor.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use crate::data::paths::AppPaths;
use crate::data::relations as cache;
use crate::domain::relations::RelationsDb;
use crate::services::tls;

/// Official raw file.
pub const RELATIONS_URL: &str =
    "https://raw.githubusercontent.com/erengy/anime-relations/master/anime-relations.txt";

/// File shipped with the program (`assets/data`): the first start has nothing to download.
const BUILT_IN: &str = include_str!(concat!(
    env!("OUT_DIR"),
    "/embedded/assets/data/anime-relations.txt"
));

/// Maximum size accepted (the real file is ≈ 50 KB).
const MAX_BYTES: u64 = 2 * 1024 * 1024;

/// State of the relations database, ready to be displayed.
#[derive(Debug, Clone)]
pub enum RelationsStatus {
    Absent,
    Ready {
        rules: usize,
        version: Option<String>,
        last_modified: Option<String>,
    },
    Error {
        message: String,
    },
}

/// Result of a load or a refresh.
#[derive(Debug)]
pub struct RelationsLoad {
    pub db: Option<Arc<RelationsDb>>,
    pub status: RelationsStatus,
}

/// Loads the local database, without network: the one from the cache, or the one shipped with the
/// program when the cache is absent or older than it.
pub fn load(paths: &AppPaths) -> RelationsLoad {
    let built_in = RelationsDb::parse(BUILT_IN);
    if let Some(db) = load_cached(paths)
        && db.meta().last_modified >= built_in.meta().last_modified
    {
        return ready(db);
    }
    if let Err(error) = cache::store_stale(paths, BUILT_IN.as_bytes()) {
        log::warn!("relations: cannot save the local copy: {error}");
    }
    ready(Arc::new(built_in))
}

/// Downloads the database when the cache is stale. `None` when it is fresh or when the network is
/// missing: the database already loaded then stays the right one.
pub fn update(paths: &AppPaths) -> Option<RelationsLoad> {
    if !cache::is_stale(paths) {
        return None;
    }
    match download_and_parse(paths) {
        Ok(db) => Some(ready(Arc::new(db))),
        Err(error) => {
            log::warn!("relations: {error}");
            None
        }
    }
}

fn load_cached(paths: &AppPaths) -> Option<Arc<RelationsDb>> {
    match cache::load(paths) {
        Ok(db) => Some(Arc::new(db)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            log::warn!("relations: unreadable cache: {error}");
            None
        }
    }
}

fn ready(db: Arc<RelationsDb>) -> RelationsLoad {
    RelationsLoad {
        status: RelationsStatus::Ready {
            rules: db.len(),
            version: db.meta().version.clone(),
            last_modified: db.meta().last_modified.clone(),
        },
        db: Some(db),
    }
}

fn download_and_parse(paths: &AppPaths) -> Result<RelationsDb, RelationsError> {
    let bytes = download()?;
    let text = std::str::from_utf8(&bytes)
        .map_err(|error| RelationsError::Invalid(format!("file not in UTF-8: {error}")))?;

    let db = RelationsDb::parse(text);
    if db.is_empty() {
        return Err(RelationsError::Invalid(
            "the downloaded file holds no usable rule".to_string(),
        ));
    }

    if let Err(error) = cache::store(paths, &bytes) {
        log::warn!("relations: cannot save the local copy: {error}");
    }
    Ok(db)
}

fn download() -> Result<Vec<u8>, RelationsError> {
    // Explicit provider: ureq's default features are disabled.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .tls_config(tls::config())
        .build()
        .into();

    let mut response = agent
        .get(RELATIONS_URL)
        .call()
        .map_err(|error| RelationsError::Network(error.to_string()))?;

    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|error| RelationsError::Network(error.to_string()))?;

    if bytes.len() < 1_000 || bytes.first() != Some(&b'#') {
        return Err(RelationsError::Invalid(format!(
            "file far too small or invalid ({} bytes)",
            bytes.len()
        )));
    }
    Ok(bytes)
}

/// Errors from the download of `anime-relations`.
#[derive(Debug)]
pub enum RelationsError {
    Network(String),
    Invalid(String),
}

impl std::fmt::Display for RelationsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(message) => write!(formatter, "cannot download: {message}"),
            Self::Invalid(message) => write!(formatter, "invalid data: {message}"),
        }
    }
}

impl std::error::Error for RelationsError {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::relations as cache;
    use crate::platform::dirs::PlatformDirs;
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "teto-service-relations-{}-{}-{}",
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
    fn fresh_cache_is_loaded_without_network() {
        let root = TempRoot::new("fresh");
        let paths = paths_under(root.path());
        cache::store(&paths, SAMPLE.as_bytes()).expect("written");

        let load = load(&paths);
        match load.status {
            RelationsStatus::Ready {
                rules,
                version,
                last_modified,
            } => {
                assert_eq!(rules, 2);
                assert_eq!(version.as_deref(), Some("1.3.0"));
                assert_eq!(last_modified.as_deref(), Some("2026-10-19"));
            }
            other => panic!("unexpected state: {other:?}"),
        }
        assert!(load.db.is_some());
    }

    #[test]
    #[ignore = "downloads the real file from GitHub"]
    fn downloads_the_real_relations_file() {
        let root = TempRoot::new("real");
        let paths = paths_under(root.path());

        let load = update(&paths).expect("downloaded");
        match load.status {
            RelationsStatus::Ready { rules, .. } => {
                assert!(rules > 400, "only {rules} rules");
            }
            other => panic!("failed download: {other:?}"),
        }
        assert!(paths.relations_file().is_file());
    }
}
