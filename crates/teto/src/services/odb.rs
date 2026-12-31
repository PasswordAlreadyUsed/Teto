//! Download and refresh of the Anime Offline Database.
//!
//! The ODB is the **first mandatory step** of recognition. The official dataset is ≈ 62 MB of JSON;
//! the zstd archive published by the project is ≈ 6 MB. It is decompressed, validated, then
//! distilled into the local index (see `data::odb`). A copy ships with the program: [`load`] never
//! uses the network, and [`update`] then looks for a more recent version.
//!
//! The refresh is no longer on a fixed date: the **published version** is checked via the GitHub
//! API (at most once a day). If it is identical to the cached version, no download takes place. On
//! a network failure, the cached database is kept.
//!
//! These functions are blocking and must be called from GPUI's background executor, never from the
//! interface thread.

use std::io::{self, Read};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::data::odb::{self, OdbMeta};
use crate::data::paths::AppPaths;
use crate::domain::odb::OfflineDb;
use crate::services::tls;
use serde::Deserialize;

/// Official zstd archive, always the latest published version.
///
/// The old Teto downloaded the raw JSON (≈ 60 MB). The archive contains the same dataset: no change
/// of content, only of transport.
pub const ODB_URL: &str = "https://github.com/manami-project/anime-offline-database/releases/latest/download/anime-offline-database-minified.json.zst";

/// GitHub API: latest published release (only to read the tag).
pub const ODB_RELEASE_API: &str =
    "https://api.github.com/repos/manami-project/anime-offline-database/releases/latest";

/// Archive shipped with the program (`assets/data`): the first startup has nothing to download.
const BUILT_IN: &[u8] = include_bytes!(concat!(
    env!("OUT_DIR"),
    "/embedded/assets/data/anime-offline-database.json.zst"
));

/// Start of the archive where its publication date is.
const HEAD_BYTES: u64 = 4096;

/// Maximum size accepted for the downloaded archive.
const MAX_ARCHIVE_BYTES: u64 = 16 * 1024 * 1024;
/// Maximum size accepted after decompression (zip bomb protection).
const MAX_JSON_BYTES: usize = 128 * 1024 * 1024;
/// Maximum size of the GitHub API response.
const MAX_RELEASE_BYTES: u64 = 1024 * 1024;
/// Minimum interval between two version checks.
const VERSION_CHECK_INTERVAL_SECS: i64 = 24 * 60 * 60;

/// State of the database, ready to be displayed.
#[derive(Debug, Clone)]
pub enum OdbStatus {
    /// No local database and no successful download.
    Absent,
    /// Database available with its publication metadata.
    Ready {
        entries: usize,
        dataset_version: Option<String>,
        published_at: Option<String>,
    },
    /// Last attempt failed. `db` may still be present if a cached database was kept.
    Error { message: String },
}

/// Result of a load or a refresh.
#[derive(Debug)]
pub struct OdbLoad {
    pub db: Option<Arc<OfflineDb>>,
    pub status: OdbStatus,
}

/// Loads the local database, without network: the one from the cache, or the one shipped with the
/// program when the cache is absent or older than it.
pub fn load(paths: &AppPaths) -> OdbLoad {
    let meta = odb::load_meta(paths);
    let cached = load_cached(paths);
    let cached_date = meta.as_ref().and_then(|meta| meta.last_update.clone());

    if let Some(db) = &cached
        && cached_date >= built_in_date()
    {
        return ready(db.clone(), meta);
    }

    log::info!("odb: installing the database that comes with the program");
    match build(paths, BUILT_IN, None) {
        Ok((db, meta)) => ready(Arc::new(db), Some(meta)),
        Err(error) => {
            log::warn!("odb: the built-in database cannot be used: {error}");
            match cached {
                Some(db) => ready(db, meta),
                None => OdbLoad {
                    db: None,
                    status: OdbStatus::Error {
                        message: error.to_string(),
                    },
                },
            }
        }
    }
}

/// Looks for a more recent version, at most once a day, and installs it. `None` when there is
/// nothing new or the network is missing: the database already loaded remains the right one then.
pub fn update(paths: &AppPaths) -> Option<OdbLoad> {
    let meta = odb::load_meta(paths);
    if !needs_version_check(meta.as_ref()) {
        return None;
    }

    let published = match fetch_published_version() {
        Ok(published) => published,
        Err(error) => {
            log::warn!("odb: cannot check for a newer version ({error})");
            return None;
        }
    };
    let meta = meta.unwrap_or_default();
    if meta.dataset_version.as_deref() == Some(published.as_str()) {
        note_check(paths, meta);
        return None;
    }

    log::info!("odb: a new version is out ({published})");
    match download_and_build(paths) {
        Ok((db, meta)) => Some(ready(Arc::new(db), Some(meta))),
        Err(error) => {
            log::warn!("odb: {error}");
            // An unreadable archive will still be unreadable in an hour; an outage will not.
            if !matches!(error, OdbError::Network(_)) {
                note_check(paths, meta);
            }
            None
        }
    }
}

/// Records that the published version has just been checked.
fn note_check(paths: &AppPaths, meta: OdbMeta) {
    let checked = OdbMeta {
        checked_at: Some(now_unix()),
        ..meta
    };
    if let Err(error) = odb::save_meta(paths, &checked) {
        log::warn!("odb: cannot save the metadata: {error}");
    }
}

/// Publication date of the shipped database, read at the start of the archive without decompressing
/// all of it.
fn built_in_date() -> Option<String> {
    let decoder = ruzstd::decoding::StreamingDecoder::new(BUILT_IN).ok()?;
    let mut head = Vec::new();
    decoder.take(HEAD_BYTES).read_to_end(&mut head).ok()?;
    let head = String::from_utf8_lossy(&head);
    let (_, after) = head.split_once("\"lastUpdate\"")?;
    after.split('"').nth(1).map(str::to_owned)
}

fn load_cached(paths: &AppPaths) -> Option<Arc<OfflineDb>> {
    match odb::load_cached(paths) {
        Ok(db) => Some(Arc::new(db)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => {
            log::warn!("odb: unreadable cache: {error}");
            None
        }
    }
}

fn needs_version_check(meta: Option<&OdbMeta>) -> bool {
    let Some(meta) = meta else {
        return true;
    };
    if meta.dataset_version.is_none() {
        return true;
    }
    match meta.checked_at {
        None => true,
        Some(checked) => now_unix().saturating_sub(checked) > VERSION_CHECK_INTERVAL_SECS,
    }
}

fn ready(db: Arc<OfflineDb>, meta: Option<OdbMeta>) -> OdbLoad {
    let meta = meta.unwrap_or_default();
    OdbLoad {
        status: OdbStatus::Ready {
            entries: db.len(),
            dataset_version: meta.dataset_version,
            published_at: meta.last_update,
        },
        db: Some(db),
    }
}

fn download_and_build(paths: &AppPaths) -> Result<(OfflineDb, OdbMeta), OdbError> {
    build(paths, &download_archive()?, Some(now_unix()))
}

/// Decompresses, validates and caches an archive.
fn build(
    paths: &AppPaths,
    archive: &[u8],
    checked_at: Option<i64>,
) -> Result<(OfflineDb, OdbMeta), OdbError> {
    let json = decompress(archive)?;

    let (db, info) = OfflineDb::from_json_slice_with_info(&json)
        .map_err(|error| OdbError::Json(error.to_string()))?;
    if db.is_empty() {
        return Err(OdbError::Invalid(
            "the database holds no usable entry".to_string(),
        ));
    }

    // Best-effort persistence: the in-memory database remains usable if the disk refuses the write,
    // but it will be reinstalled at the next startup.
    if let Err(error) = odb::store_json(paths, &json) {
        log::warn!("odb: cannot save the raw copy: {error}");
    }
    if let Err(error) = odb::save_index(paths, &db) {
        log::warn!("odb: cannot save the index: {error}");
    }

    let meta = OdbMeta {
        dataset_version: info.dataset_version.clone(),
        last_update: info.last_update,
        checked_at,
    };
    if let Err(error) = odb::save_meta(paths, &meta) {
        log::warn!("odb: cannot save the metadata: {error}");
    }

    Ok((db, meta))
}

fn fetch_published_version() -> Result<String, OdbError> {
    let mut response = http_agent(Duration::from_secs(30))
        .get(ODB_RELEASE_API)
        .header("User-Agent", "teto")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| OdbError::Network(error.to_string()))?;

    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_RELEASE_BYTES)
        .read_to_vec()
        .map_err(|error| OdbError::Network(error.to_string()))?;

    #[derive(Deserialize)]
    struct Release {
        tag_name: String,
    }

    let release: Release =
        serde_json::from_slice(&bytes).map_err(|error| OdbError::Json(error.to_string()))?;
    if release.tag_name.is_empty() {
        return Err(OdbError::Invalid(
            "GitHub's API gives no version tag".to_string(),
        ));
    }
    Ok(release.tag_name)
}

fn download_archive() -> Result<Vec<u8>, OdbError> {
    let mut response = http_agent(Duration::from_secs(600))
        .get(ODB_URL)
        .call()
        .map_err(|error| OdbError::Network(error.to_string()))?;

    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_ARCHIVE_BYTES)
        .read_to_vec()
        .map_err(|error| OdbError::Network(error.to_string()))?;

    if bytes.len() < 1_000_000 {
        return Err(OdbError::Invalid(format!(
            "archive far too small ({} bytes)",
            bytes.len()
        )));
    }
    Ok(bytes)
}

/// Common HTTP client, with native TLS set explicitly.
fn http_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .tls_config(tls::config())
        .build()
        .into()
}

fn decompress(archive: &[u8]) -> Result<Vec<u8>, OdbError> {
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(archive)
        .map_err(|error| OdbError::Decode(error.to_string()))?;

    let mut json = Vec::with_capacity(64 * 1024 * 1024);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = decoder
            .read(&mut buffer)
            .map_err(|error| OdbError::Decode(error.to_string()))?;
        if read == 0 {
            break;
        }
        json.extend_from_slice(&buffer[..read]);
        if json.len() > MAX_JSON_BYTES {
            return Err(OdbError::Invalid(format!(
                "decompressed JSON over {} MB",
                MAX_JSON_BYTES / (1024 * 1024)
            )));
        }
    }

    if json.len() < 10_000_000 {
        return Err(OdbError::Invalid(format!(
            "decompressed JSON far too small ({} bytes)",
            json.len()
        )));
    }
    Ok(json)
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Errors of the download and preparation of the ODB.
#[derive(Debug)]
pub enum OdbError {
    Network(String),
    Decode(String),
    Json(String),
    Invalid(String),
    Io(io::Error),
}

impl std::fmt::Display for OdbError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Network(message) => write!(formatter, "cannot download: {message}"),
            Self::Decode(message) => write!(formatter, "unreadable zstd archive: {message}"),
            Self::Json(message) => write!(formatter, "invalid ODB JSON: {message}"),
            Self::Invalid(message) => write!(formatter, "invalid ODB data: {message}"),
            Self::Io(error) => write!(formatter, "cannot use the disk: {error}"),
        }
    }
}

impl std::error::Error for OdbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for OdbError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    use crate::platform::dirs::PlatformDirs;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "teto-service-{}-{}-{}",
                label,
                std::process::id(),
                unique
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("the test folder");
            Self(path)
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempRoot {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn paths_under(root: &std::path::Path) -> AppPaths {
        AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config-root"),
            data_root: root.join("data-root"),
            cache_root: root.join("cache-root"),
        })
    }

    const SAMPLE: &str = r#"{
        "$schema": "https://raw.githubusercontent.com/manami-project/anime-offline-database/refs/tags/2026-27/schemas/anime-offline-database-minified.schema.json",
        "lastUpdate": "2026-07-04",
        "data": [
            {
                "sources": ["https://myanimelist.net/anime/1/Cowboy_Bebop"],
                "title": "Cowboy Bebop",
                "type": "TV",
                "episodes": 26
            }
        ]
    }"#;

    #[test]
    fn fresh_cache_with_metadata_is_loaded_without_network() {
        let root = TempRoot::new("fresh");
        let paths = paths_under(root.path());
        fs::create_dir_all(paths.odb_dir()).expect("the odb folder");
        fs::write(paths.odb_json(), SAMPLE).expect("the JSON is written");
        fs::write(
            paths.odb_meta(),
            r#"{"dataset_version":"2026-27","last_update":"2026-07-04","checked_at":9999999999}"#,
        )
        .expect("the metadata is written");

        let load = load(&paths);
        match load.status {
            OdbStatus::Ready {
                entries,
                dataset_version,
                published_at,
            } => {
                assert_eq!(entries, 1);
                assert_eq!(dataset_version.as_deref(), Some("2026-27"));
                assert_eq!(published_at.as_deref(), Some("2026-07-04"));
            }
            other => panic!("unexpected state: {other:?}"),
        }
        assert!(load.db.is_some());
        assert!(paths.odb_index().is_file());
    }

    #[test]
    fn a_first_start_installs_the_built_in_database() {
        let root = TempRoot::new("built-in");
        let paths = paths_under(root.path());

        let load = load(&paths);
        match load.status {
            OdbStatus::Ready {
                entries,
                published_at,
                ..
            } => {
                assert!(entries > 10_000, "only {entries} entries");
                assert!(published_at.is_some());
                assert_eq!(published_at, built_in_date());
            }
            other => panic!("unexpected state: {other:?}"),
        }
        assert!(paths.odb_json().is_file());
        assert!(paths.odb_index().is_file());
        let meta = odb::load_meta(&paths);
        assert!(
            needs_version_check(meta.as_ref()),
            "a built-in database was not compared with the published version yet"
        );
    }

    #[test]
    fn the_built_in_database_replaces_only_an_older_cache() {
        for (label, date, replaced) in [
            ("older", "2020-01-01", true),
            ("newer", "2999-01-01", false),
        ] {
            let root = TempRoot::new(label);
            let paths = paths_under(root.path());
            fs::create_dir_all(paths.odb_dir()).expect("the odb folder");
            fs::write(paths.odb_json(), SAMPLE).expect("the JSON is written");
            let meta = OdbMeta {
                dataset_version: Some("x".to_string()),
                last_update: Some(date.to_string()),
                checked_at: None,
            };
            odb::save_meta(&paths, &meta).expect("the metadata is written");

            let db = load(&paths).db.expect("a database");
            assert_eq!(db.len() > 1, replaced, "{label}");
        }
    }

    #[test]
    fn version_check_respects_interval_and_missing_version() {
        let fresh = OdbMeta {
            dataset_version: Some("2026-27".to_string()),
            last_update: Some("2026-07-04".to_string()),
            checked_at: Some(now_unix()),
        };
        assert!(!needs_version_check(Some(&fresh)));

        let old = OdbMeta {
            checked_at: Some(now_unix() - VERSION_CHECK_INTERVAL_SECS - 1),
            ..fresh.clone()
        };
        assert!(needs_version_check(Some(&old)));

        let no_version = OdbMeta {
            dataset_version: None,
            ..fresh
        };
        assert!(needs_version_check(Some(&no_version)));

        assert!(needs_version_check(None));
    }

    #[test]
    #[ignore = "downloads the real archive (about 6 MB) and asks GitHub's API"]
    fn downloads_the_real_offline_database() {
        let root = TempRoot::new("real");
        let paths = paths_under(root.path());

        let load = update(&paths).expect("downloaded");
        match load.status {
            OdbStatus::Ready {
                entries,
                dataset_version,
                published_at,
            } => {
                assert!(entries > 10_000, "only {entries} entries");
                assert!(dataset_version.is_some());
                assert!(published_at.is_some());
            }
            other => panic!("failed download: {other:?}"),
        }
        assert!(paths.odb_json().is_file());
        assert!(paths.odb_index().is_file());
        assert!(paths.odb_meta().is_file());
    }

    #[test]
    #[ignore = "asks GitHub's API"]
    fn published_version_matches_cached_dataset() {
        let version = fetch_published_version().expect("the published version");
        assert!(!version.is_empty());
    }
}
