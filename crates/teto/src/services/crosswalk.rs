//! Downloads the public tables that say which anime of another site is the one of a MyAnimeList
//! id. Nothing about the user or their list is sent: each table is asked for whole.
//!
//! - Annict: <https://github.com/kawaiioverflow/arm>;
//! - Bangumi and aniSearch: <https://github.com/Rhilip/BangumiExtLinker> (CC BY 4.0);
//! - which of several Bangumi ids is meant: Wikidata (CC0).
//!
//! A table is only downloaded once something needs it, then again after a week. Every function
//! here blocks.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::data::crosswalk::{load, save};
use crate::data::paths::AppPaths;
use crate::domain::crosswalk::{Pair, Table, csv_pairs, entries, json_pairs, pages};
use crate::services::tls;

const ARM: &str = "https://raw.githubusercontent.com/kawaiioverflow/arm/master/arm.json";
const LINKER: &str =
    "https://raw.githubusercontent.com/Rhilip/BangumiExtLinker/main/data/anime_map.json";
const WIKIDATA: &str = "https://query.wikidata.org/sparql";
/// What Wikidata calls the MyAnimeList id of an anime, and its Bangumi id.
const PROPERTIES: (&str, &str) = ("P4086", "P5732");
const MAX_BYTES: u64 = 32 * 1024 * 1024;
/// How old a table may get before it is asked for again.
const FRESH: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How long a table that could not be read is left alone.
const RETRY: Duration = Duration::from_secs(30 * 60);
/// A table with fewer lines than this was cut short, or changed its shape.
const LEAST: usize = 200;

/// The ids of one site by MyAnimeList id.
pub type Ids = Arc<HashMap<u32, u32>>;

#[derive(Default)]
struct Memory {
    known: HashMap<(PathBuf, Table), (Ids, Instant)>,
    failed: HashMap<(PathBuf, Table), Instant>,
}

static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);

/// One table is read at a time, so that two of them do not download the same file.
fn memory() -> MutexGuard<'static, Option<Memory>> {
    MEMORY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The ids of `table`, downloaded when there are none or they are old. `None` when they were
/// never read and cannot be now.
pub fn ids(paths: &AppPaths, table: Table) -> Option<Ids> {
    ids_from(paths, table, &download)
}

/// The ids of `table` as they were last read, whatever their age. It neither downloads nor waits
/// for a download, so `None` says nothing of an anime.
pub fn known(paths: &AppPaths, table: Table) -> Option<Ids> {
    let mut memory = MEMORY.try_lock().ok()?;
    let memory = memory.get_or_insert_default();
    let place = (paths.cache_dir(), table);
    if let Some((ids, _)) = memory.known.get(&place) {
        return Some(ids.clone());
    }
    let ids = Arc::new(load(paths, table)?.ids);
    // Old for `ids`, which looks at the date of the file.
    memory.known.insert(place, (ids.clone(), Instant::now()));
    Some(ids)
}

fn ids_from(
    paths: &AppPaths,
    table: Table,
    download: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Option<Ids> {
    let mut memory = memory();
    let memory = memory.get_or_insert_default();
    let place = (paths.cache_dir(), table);
    if let Some((ids, until)) = memory.known.get(&place)
        && Instant::now() < *until
    {
        return Some(ids.clone());
    }
    let kept = load(paths, table);
    if let Some(kept) = &kept
        && kept.age < FRESH
    {
        let ids = Arc::new(kept.ids.clone());
        let until = Instant::now() + (FRESH - kept.age);
        memory.known.insert(place, (ids.clone(), until));
        return Some(ids);
    }
    let resting = memory
        .failed
        .get(&place)
        .is_some_and(|at| at.elapsed() < RETRY);
    if !resting {
        match build(table, download) {
            Ok(built) => {
                for (table, ids) in built {
                    if let Err(error) = save(paths, table, &ids) {
                        log::warn!("teto: cannot keep the ids of {} ({error})", table.slug());
                    }
                    let known = (Arc::new(ids), Instant::now() + FRESH);
                    memory.known.insert((paths.cache_dir(), table), known);
                }
                return memory.known.get(&place).map(|(ids, _)| ids.clone());
            }
            Err(error) => {
                log::warn!("teto: cannot read the ids of {} ({error})", table.slug());
                memory.failed.insert(place, Instant::now());
            }
        }
    }
    kept.map(|kept| Arc::new(kept.ids))
}

/// A table, with its ids by MyAnimeList id.
type Built = (Table, HashMap<u32, u32>);

/// What `table` holds now, with the other tables the same download gave.
fn build(
    table: Table,
    download: &dyn Fn(&str) -> Result<Vec<u8>, String>,
) -> Result<Vec<Built>, String> {
    let lines = |url: &str| -> Result<Vec<Value>, String> {
        serde_json::from_slice(&download(url)?).map_err(|_| "unreadable table".to_owned())
    };
    let wikidata = || -> Result<Vec<Pair>, String> {
        let (mal, bangumi) = PROPERTIES;
        let query = format!("SELECT ?mal ?x WHERE {{ ?i wdt:{mal} ?mal ; wdt:{bangumi} ?x }}");
        let url = format!("{WIKIDATA}?query={}", super::mal::url_encode(&query));
        Ok(csv_pairs(&String::from_utf8_lossy(&download(&url)?)))
    };
    let whole = |pairs: Vec<Pair>| match pairs.len() {
        0..LEAST => Err(format!("only {} lines", pairs.len())),
        _ => Ok(pairs),
    };
    Ok(match table {
        Table::Annict => {
            let pairs = whole(json_pairs(&lines(ARM)?, "mal_id", "annict_id"))?;
            vec![(table, entries(&pairs, &[]))]
        }
        Table::Bangumi | Table::AniSearch => {
            let lines = lines(LINKER)?;
            let bangumi = whole(json_pairs(&lines, "mal_id", "bgm_id"))?;
            let anisearch = whole(json_pairs(&lines, "mal_id", "anisearch_id"))?;
            // Without the second table, one that has several ids is only left out.
            let second = match wikidata() {
                Ok(second) => second,
                Err(error) if table == Table::Bangumi => return Err(error),
                Err(_) => return Ok(vec![(Table::AniSearch, pages(&anisearch))]),
            };
            vec![
                (Table::Bangumi, entries(&bangumi, &second)),
                (Table::AniSearch, pages(&anisearch)),
            ]
        }
    })
}

fn download(url: &str) -> Result<Vec<u8>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .tls_config(tls::system_roots())
        .build()
        .into();
    let version = env!("CARGO_PKG_VERSION");
    // The address says nothing of the user, but the message of `ureq` may be long.
    let failed = |error: ureq::Error| match error {
        ureq::Error::StatusCode(code) => format!("HTTP {code}"),
        ureq::Error::Timeout(_) => "timed out".to_owned(),
        _ => "unreachable".to_owned(),
    };
    agent
        .get(url)
        .header("User-Agent", format!("Teto/{version} (anime tracker)"))
        .header("Accept", "text/csv, application/json;q=0.9, */*;q=0.5")
        .call()
        .map_err(failed)?
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(failed)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fmt::Write as _;

    use serde_json::json;

    use super::*;
    use crate::platform::dirs::PlatformDirs;

    fn paths(name: &str) -> AppPaths {
        let root = std::env::temp_dir().join(format!("teto-ids-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config"),
            data_root: root.join("data"),
            cache_root: root.join("cache"),
        })
    }

    /// Enough lines for a table to look whole.
    fn table() -> Vec<u8> {
        let lines: Vec<Value> = (1..=300)
            .map(|id| {
                json!({ "mal_id": id, "annict_id": id + 1000,
                        "bgm_id": (id + 2000).to_string(), "anisearch_id": id + 3000 })
            })
            .chain([json!({ "mal_id": "7", "bgm_id": "9999" })])
            .collect();
        serde_json::to_vec(&lines).expect("table")
    }

    #[test]
    fn a_table_is_downloaded_once_then_read_from_its_file() {
        let paths = paths("once");
        let asked = RefCell::new(Vec::new());
        let answer = |url: &str| {
            asked.borrow_mut().push(url.to_owned());
            Ok(table())
        };
        let ids = ids_from(&paths, Table::Annict, &answer).expect("ids");
        assert_eq!(ids.get(&5), Some(&1005));
        assert_eq!(asked.borrow().as_slice(), [ARM]);
        let refuse = |_: &str| Err("no network".to_owned());
        assert!(ids_from(&paths, Table::Annict, &refuse).is_some());
        let place = (paths.cache_dir(), Table::Annict);
        memory().as_mut().expect("memory").known.remove(&place);
        let read = ids_from(&paths, Table::Annict, &refuse).expect("kept");
        assert_eq!(read, ids);
    }

    #[test]
    fn one_download_gives_two_tables_and_wikidata_settles_a_doubt() {
        let paths = paths("two");
        let answer = |url: &str| {
            if url == LINKER {
                return Ok(table());
            }
            assert!(url.contains("P5732") && url.contains("P4086"), "{url}");
            let mut rows = String::from("mal,x\r\n7,9999\r\n");
            let _ = write!(rows, "8,1\r\n");
            Ok(rows.into_bytes())
        };
        let bangumi = ids_from(&paths, Table::Bangumi, &answer).expect("ids");
        assert_eq!(bangumi.get(&5), Some(&2005));
        assert_eq!(bangumi.get(&7), Some(&9999));
        assert_eq!(bangumi.get(&8), None);
        let refuse = |_: &str| Err("no network".to_owned());
        let anisearch = ids_from(&paths, Table::AniSearch, &refuse).expect("ids");
        assert_eq!(anisearch.get(&5), Some(&3005));
    }

    #[test]
    fn a_table_cut_short_is_refused_and_not_asked_for_again_at_once() {
        let paths = paths("short");
        let asked = RefCell::new(0);
        let answer = |_: &str| {
            *asked.borrow_mut() += 1;
            Ok(br#"[{"mal_id":1,"annict_id":2}]"#.to_vec())
        };
        assert!(ids_from(&paths, Table::Annict, &answer).is_none());
        assert!(ids_from(&paths, Table::Annict, &answer).is_none());
        assert_eq!(*asked.borrow(), 1);
    }
}
