//! The tables of `domain::crosswalk`, kept in the cache folder: one small file per site, which
//! can be deleted at any time.

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::time::Duration;

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::crosswalk::Table;

/// A table as it was last kept, and how long ago.
pub struct Kept {
    pub ids: HashMap<u32, u32>,
    pub age: Duration,
}

pub fn load(paths: &AppPaths, table: Table) -> Option<Kept> {
    let path = paths.crosswalk_file(table.slug());
    let written = std::fs::metadata(&path).ok()?.modified().ok()?;
    let ids = serde_json::from_slice(&std::fs::read(&path).ok()?).ok()?;
    Some(Kept {
        ids,
        // A clock that went back makes no table last for ever.
        age: written.elapsed().unwrap_or(Duration::MAX),
    })
}

pub fn save(paths: &AppPaths, table: Table, ids: &HashMap<u32, u32>) -> io::Result<()> {
    let sorted: BTreeMap<u32, u32> = ids.iter().map(|(mal, other)| (*mal, *other)).collect();
    let bytes = serde_json::to_vec(&sorted)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_atomic(&paths.crosswalk_file(table.slug()), &bytes)
}
