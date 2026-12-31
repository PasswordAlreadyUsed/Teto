//! Local cache of the Anime Offline Database.
//!
//! Three files, all regenerable:
//!
//! - `odb.json`: full raw copy of the downloaded dataset (≈ 62 MB);
//! - `index.tsv`: distilled index (one line per work), reloaded at startup;
//! - `meta.json`: published version, publication date and last check.
//!
//! The index avoids reparsing 62 MB of JSON at each launch. If it is missing or unreadable, it is
//! rebuilt from `odb.json`.

use std::fs::{self, File};
use std::io::{self, BufReader};
use std::path::Path;

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::odb::{OdbEntry, OfflineDb, RelatedRef};

/// Version header of the index. To increment at each format change.
const INDEX_HEADER: &str = "teto odb index v4";

/// Number of columns in an index line.
const INDEX_COLUMNS: usize = 10;

/// Separator for synonyms in a column.
const UNIT_SEPARATOR: char = '\u{1f}';

/// Persisted metadata of the ODB database.
///
/// The ODB JSON already contains the version (`$schema`) and the publication date (`lastUpdate`).
/// This file remembers them even when only the index is available, and keeps the last version
/// check.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OdbMeta {
    #[serde(default)]
    pub dataset_version: Option<String>,
    #[serde(default)]
    pub last_update: Option<String>,
    /// Unix timestamp (seconds) of the last version check.
    #[serde(default)]
    pub checked_at: Option<i64>,
}

/// Loads the metadata; `None` if the file is missing or unreadable.
pub fn load_meta(paths: &AppPaths) -> Option<OdbMeta> {
    let bytes = fs::read(paths.odb_meta()).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(meta) => Some(meta),
        Err(error) => {
            log::warn!("odb: unreadable metadata ({error}); ignored");
            None
        }
    }
}

/// Saves the metadata (atomic write).
pub fn save_meta(paths: &AppPaths, meta: &OdbMeta) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(meta)
        .map_err(|error| invalid_data(format!("cannot encode the ODB metadata: {error}")))?;
    write_atomic(&paths.odb_meta(), &bytes)
}

/// Loads the database from the cache: the index first, otherwise the JSON.
///
/// If the JSON is read, the index is rewritten in passing. An [`io::ErrorKind::NotFound`] error
/// means that no local database exists.
pub fn load_cached(paths: &AppPaths) -> io::Result<OfflineDb> {
    match load_index(&paths.odb_index()) {
        Ok(db) => return Ok(db),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            log::warn!("odb: unreadable index ({error}); built again from the JSON");
        }
    }

    let db = load_json(&paths.odb_json())?;
    if let Err(error) = save_index(paths, &db) {
        log::warn!("odb: cannot save the index: {error}");
    }
    Ok(db)
}

/// Saves the raw copy of the JSON (atomic write).
pub fn store_json(paths: &AppPaths, bytes: &[u8]) -> io::Result<()> {
    write_atomic(&paths.odb_json(), bytes)
}

/// Writes the distilled index (atomic write).
pub fn save_index(paths: &AppPaths, db: &OfflineDb) -> io::Result<()> {
    let mut text = String::with_capacity(db.len() * 120 + INDEX_HEADER.len() + 1);
    text.push_str(INDEX_HEADER);
    text.push('\n');

    for entry in db.entries() {
        push_column(&mut text, &optional_id(entry.mal_id));
        push_column(&mut text, &optional_id(entry.anilist_id));
        push_column(&mut text, &optional_id(entry.anidb_id));
        push_column(&mut text, &sanitize(&entry.kind));
        push_column(&mut text, &optional_id(entry.episodes));
        push_column(&mut text, &optional_id(entry.year));
        push_column(&mut text, &sanitize(entry.season.as_deref().unwrap_or("")));
        push_column(&mut text, &sanitize(&entry.title));

        let synonyms: Vec<String> = entry
            .synonyms
            .iter()
            .map(|synonym| sanitize(synonym))
            .filter(|synonym| !synonym.is_empty())
            .collect();
        push_column(&mut text, &synonyms.join("\u{1f}"));

        let related: Vec<String> = entry.related.iter().map(|link| link.encode()).collect();
        text.push_str(&related.join("\u{1f}"));
        text.push('\n');
    }

    write_atomic(&paths.odb_index(), text.as_bytes())
}

/// Loads the TSV index. The format is strict: an unknown header or a malformed line invalidates the
/// whole file.
pub fn load_index(path: &Path) -> io::Result<OfflineDb> {
    let text = fs::read_to_string(path)?;
    let mut lines = text.lines();

    match lines.next() {
        Some(header) if header == INDEX_HEADER => {}
        Some(header) => {
            return Err(invalid_data(format!("unknown ODB index header ({header})")));
        }
        None => return Err(invalid_data("empty ODB index".to_string())),
    }

    let mut entries = Vec::new();
    for (offset, line) in lines.enumerate() {
        if line.is_empty() {
            continue;
        }
        let number = offset + 2; // the header occupies line 1
        let columns: Vec<&str> = line.split('\t').collect();
        if columns.len() != INDEX_COLUMNS {
            return Err(invalid_data(format!(
                "ODB index line {number}: {} columns instead of {INDEX_COLUMNS}",
                columns.len()
            )));
        }

        let synonyms = columns[8]
            .split(UNIT_SEPARATOR)
            .filter(|synonym| !synonym.is_empty())
            .map(str::to_string)
            .collect();

        let related = columns[9]
            .split(UNIT_SEPARATOR)
            .filter_map(RelatedRef::decode)
            .collect();

        entries.push(OdbEntry {
            mal_id: parse_optional(columns[0], "mal_id", number)?,
            anilist_id: parse_optional(columns[1], "anilist_id", number)?,
            anidb_id: parse_optional(columns[2], "anidb_id", number)?,
            kind: columns[3].to_string(),
            episodes: parse_optional(columns[4], "episodes", number)?,
            year: parse_optional(columns[5], "year", number)?,
            season: Some(columns[6].to_string()).filter(|season| !season.is_empty()),
            title: columns[7].to_string(),
            synonyms,
            related,
        });
    }

    if entries.is_empty() {
        return Err(invalid_data("ODB index without entries".to_string()));
    }
    Ok(OfflineDb::from_entries(entries))
}

fn load_json(path: &Path) -> io::Result<OfflineDb> {
    let file = File::open(path)?;
    let reader = BufReader::new(file);
    OfflineDb::from_json_reader(reader)
        .map_err(|error| invalid_data(format!("invalid ODB JSON: {error}")))
}

fn optional_id<T: std::fmt::Display>(value: Option<T>) -> String {
    value.map(|value| value.to_string()).unwrap_or_default()
}

fn sanitize(value: &str) -> String {
    value
        .chars()
        .map(|c| match c {
            '\t' | '\n' | '\r' => ' ',
            other if other == UNIT_SEPARATOR => ' ',
            other => other,
        })
        .collect()
}

fn push_column(text: &mut String, value: &str) {
    text.push_str(value);
    text.push('\t');
}

fn parse_optional<T>(value: &str, column: &str, line: usize) -> io::Result<Option<T>>
where
    T: std::str::FromStr,
{
    if value.is_empty() {
        return Ok(None);
    }
    value.parse::<T>().map(Some).map_err(|_| {
        invalid_data(format!(
            "ODB index line {line}: invalid column {column} ({value})"
        ))
    })
}

fn invalid_data(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::dirs::PlatformDirs;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "teto-odb-{}-{}-{}",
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

    const SAMPLE: &str = r#"{
        "data": [
            {
                "sources": [
                    "https://myanimelist.net/anime/48549/Dr_Stone_New_World",
                    "https://anilist.co/anime/145140",
                    "https://anidb.net/anime/17617"
                ],
                "title": "Dr. Stone: New World",
                "type": "TV",
                "episodes": 11,
                "animeSeason": { "season": "SPRING", "year": 2023 },
                "synonyms": ["Dr Stone New World", "Dr. Stone 3rd Season"]
            },
            {
                "sources": ["https://myanimelist.net/anime/38691/Dr_Stone"],
                "title": "Dr. Stone",
                "type": "TV",
                "episodes": 24,
                "animeSeason": { "season": "SUMMER", "year": 2019 },
                "synonyms": []
            }
        ]
    }"#;

    fn paths_under(root: &Path) -> AppPaths {
        AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config-root"),
            data_root: root.join("data-root"),
            cache_root: root.join("cache-root"),
        })
    }

    fn database() -> OfflineDb {
        OfflineDb::from_json_slice(SAMPLE.as_bytes()).expect("valid test JSON")
    }

    #[test]
    fn index_round_trip_preserves_entries() {
        let root = TempRoot::new("round-trip");
        let paths = paths_under(root.path());
        let original = database();
        save_index(&paths, &original).expect("the index is written");

        let loaded = load_index(&paths.odb_index()).expect("the index is read");
        assert_eq!(loaded.len(), original.len());
        assert_eq!(loaded.entries(), original.entries());
        assert_eq!(
            loaded.by_anidb_id(17617).map(|e| e.title.as_str()),
            Some("Dr. Stone: New World")
        );
        assert_eq!(
            loaded.by_mal_id(48549).map(|e| e.title.as_str()),
            Some("Dr. Stone: New World")
        );
    }

    #[test]
    fn index_rejects_unknown_header() {
        let root = TempRoot::new("header");
        let paths = paths_under(root.path());
        fs::create_dir_all(paths.odb_dir()).expect("the odb folder");
        fs::write(paths.odb_index(), "wrong header\n").expect("written");

        let error = load_index(&paths.odb_index()).expect_err("the index has to be refused");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn index_rejects_malformed_line() {
        let root = TempRoot::new("ligne");
        let paths = paths_under(root.path());
        fs::create_dir_all(paths.odb_dir()).expect("the odb folder");
        fs::write(paths.odb_index(), format!("{INDEX_HEADER}\n1\t2\tTV\n")).expect("written");

        let error = load_index(&paths.odb_index()).expect_err("the index has to be refused");
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn load_cached_builds_index_from_json_then_reuses_it() {
        let root = TempRoot::new("cache");
        let paths = paths_under(root.path());
        fs::create_dir_all(paths.odb_dir()).expect("the odb folder");
        fs::write(paths.odb_json(), SAMPLE).expect("the JSON is written");

        let first = load_cached(&paths).expect("first reading");
        assert_eq!(first.len(), 2);
        assert!(paths.odb_index().is_file(), "the index has to be created");

        fs::remove_file(paths.odb_json()).expect("the JSON is removed");
        let second = load_cached(&paths).expect("read from the index");
        assert_eq!(second.len(), 2);
    }

    #[test]
    fn missing_cache_is_reported_as_not_found() {
        let root = TempRoot::new("absent");
        let paths = paths_under(root.path());
        let error = load_cached(&paths).expect_err("no local database");
        assert_eq!(error.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn metadata_round_trip() {
        let root = TempRoot::new("meta");
        let paths = paths_under(root.path());
        let meta = OdbMeta {
            dataset_version: Some("2026-27".to_string()),
            last_update: Some("2026-07-04".to_string()),
            checked_at: Some(1_765_000_000),
        };
        save_meta(&paths, &meta).expect("the metadata is written");
        assert_eq!(load_meta(&paths), Some(meta));
    }

    #[test]
    fn missing_metadata_is_none() {
        let root = TempRoot::new("no-meta");
        let paths = paths_under(root.path());
        assert_eq!(load_meta(&paths), None);
    }
}
