//! Posters, studios and tags of works, read from the local copy of the ODB.
//!
//! Recognition does not need them and would keep tens of MB in memory: they have their own file
//! (`details.tsv`), read back line by line for the requested anime only. It is rebuilt from
//! `odb.json` when that one is newer.
//!
//! Blocking functions: call them off the interface thread.

use std::fs::{self, File};
use std::io::{self, BufRead as _, BufReader};
use std::path::Path;

use serde::Deserialize;

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::details::Details;
use crate::domain::odb::unique_id;
use crate::domain::watchlist::AnimeIds;

/// Version header of the file. To change with its format.
const HEADER: &str = "teto odb details v2";
/// Separator for names in a column.
const SEPARATOR: char = '\u{1f}';
const COLUMNS: usize = 7;
/// The rank of the AniDB identifier among those that designate a work.
const ANIDB: usize = 2;

#[derive(Deserialize)]
struct Dataset {
    data: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    picture: Option<String>,
    #[serde(default)]
    studios: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
}

/// What the ODB says about each anime in `wanted`, in the same order; `None` for those it does not
/// know. A `NotFound` error means it has never been downloaded.
pub fn load(paths: &AppPaths, wanted: &[AnimeIds]) -> io::Result<Vec<Option<Details>>> {
    let (source, path) = (paths.odb_json(), paths.odb_details());
    if is_stale(&source, &path) {
        build(&source, &path)?;
    }
    match read(&path, wanted) {
        Err(error) if error.kind() == io::ErrorKind::InvalidData => {
            log::warn!("odb: unreadable details ({error}); built again from the JSON");
            build(&source, &path)?;
            read(&path, wanted)
        }
        read => read,
    }
}

/// True if the file is missing, or dates from before the local copy of the ODB.
fn is_stale(source: &Path, path: &Path) -> bool {
    let written = |path: &Path| fs::metadata(path).and_then(|file| file.modified());
    let Ok(made) = written(path) else {
        return true;
    };
    written(source).is_ok_and(|source| source > made)
}

fn build(source: &Path, path: &Path) -> io::Result<()> {
    let dataset: Dataset = serde_json::from_reader(BufReader::new(File::open(source)?))
        .map_err(|error| invalid(format!("invalid ODB JSON: {error}")))?;
    let mut text = String::from(HEADER);
    text.push('\n');
    for record in &dataset.data {
        let id = |host| {
            unique_id(&record.sources, host)
                .map(|id| id.to_string())
                .unwrap_or_default()
        };
        let names = |names: &[String]| {
            let names: Vec<String> = names.iter().map(|name| plain(name)).collect();
            names.join(&SEPARATOR.to_string())
        };
        let line = [
            id("myanimelist.net"),
            id("anilist.co"),
            id("anidb.net"),
            plain(record.picture.as_deref().unwrap_or_default()),
            names(&record.studios),
            names(&record.tags),
            encyclopedia_id(&record.sources).unwrap_or_default(),
        ];
        text.push_str(&line.join("\t"));
        text.push('\n');
    }
    write_atomic(path, text.as_bytes())
}

/// The number of a work at Anime News Network (`…/encyclopedia/anime.php?id=26334`), if there is
/// only one.
fn encyclopedia_id(sources: &[String]) -> Option<String> {
    let mut ids = sources.iter().filter_map(|source| {
        let (_, page) = source.split_once("animenewsnetwork.com/encyclopedia/")?;
        let id = page.strip_prefix("anime.php?id=")?;
        id.parse::<u32>().ok()
    });
    let first = ids.next()?;
    ids.all(|id| id == first).then(|| first.to_string())
}

fn read(path: &Path, wanted: &[AnimeIds]) -> io::Result<Vec<Option<Details>>> {
    let mut lines = BufReader::new(File::open(path)?).lines();
    if lines.next().transpose()?.as_deref() != Some(HEADER) {
        return Err(invalid("unknown header".to_owned()));
    }
    // The rank of the identifier that found each anime: AniDB sometimes groups several works of the
    // other sites, and only counts if nothing else designates it.
    let mut found: Vec<Option<(usize, Details)>> = vec![None; wanted.len()];
    for line in lines {
        let line = line?;
        let columns: Vec<&str> = line.split('\t').collect();
        let [mal, anilist, anidb, picture, studios, tags, ann] = columns[..] else {
            return Err(invalid(format!(
                "{} columns instead of {COLUMNS}",
                columns.len()
            )));
        };
        let ids = [mal, anilist, anidb].map(|id| id.parse::<u32>().ok());
        for (wanted, found) in wanted.iter().zip(&mut found) {
            let rank = [wanted.mal, wanted.anilist, wanted.anidb]
                .iter()
                .zip(ids)
                .position(|(wanted, id)| wanted.is_some() && *wanted == id);
            let Some(rank) = rank else {
                continue;
            };
            let ann = ann.parse().ok();
            if let Some((known, details)) = found {
                // A work whose two halves are not joined has its number on one side only.
                if rank < ANIDB {
                    details.ann = details.ann.or(ann);
                }
                if *known <= rank {
                    continue;
                }
            }
            let before = found.as_ref().filter(|(known, _)| *known < ANIDB);
            let ann = ann.or_else(|| before.and_then(|(_, details)| details.ann));
            let names = |column: &str| {
                let names = column.split(SEPARATOR).filter(|name| !name.is_empty());
                names.map(str::to_owned).collect()
            };
            let details = Details {
                picture: Some(picture.to_owned()).filter(|url| url.starts_with("https://")),
                studios: names(studios),
                tags: names(tags),
                ann,
            };
            *found = Some((rank, details));
        }
    }
    Ok(found
        .into_iter()
        .map(|found| found.map(|(_, details)| details))
        .collect())
}

fn plain(text: &str) -> String {
    text.replace(['\t', '\n', '\r', SEPARATOR], " ")
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_are_found_by_the_surest_id_and_follow_a_new_database() {
        let folder = std::env::temp_dir().join(format!("teto-details-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).expect("folder");
        let (source, path) = (folder.join("odb.json"), folder.join("details.tsv"));
        fs::write(
            &source,
            r#"{"data": [
                {"sources": ["https://anidb.net/anime/5"], "tags": ["wrong"]},
                {"sources": ["https://myanimelist.net/anime/1", "https://anidb.net/anime/5"],
                 "picture": "https://pictures.example/1.jpg",
                 "studios": ["white fox"], "tags": ["time\ttravel", "maid"]},
                {"sources": ["https://anilist.co/anime/11",
                 "https://animenewsnetwork.com/encyclopedia/anime.php?id=70"]}
            ]}"#,
        )
        .expect("json");
        assert!(is_stale(&source, &path));
        build(&source, &path).expect("built");
        assert!(!is_stale(&source, &path));

        let ids = |mal, anidb| AnimeIds {
            mal,
            anidb,
            ..AnimeIds::default()
        };
        let wanted = [ids(Some(1), Some(5)), ids(Some(9), None), ids(None, None)];
        let read = read(&path, &wanted).expect("read");
        let first = read[0].as_ref().expect("known");
        assert_eq!(
            first.picture.as_deref(),
            Some("https://pictures.example/1.jpg")
        );
        assert_eq!(first.studios, ["white fox"]);
        // Its other half, which only AniList names, has the page of the encyclopedia.
        let halves = AnimeIds {
            anilist: Some(11),
            ..ids(Some(1), None)
        };
        let whole = super::read(&path, &[halves]).expect("read").remove(0);
        let whole = whole.expect("known");
        assert_eq!((whole.ann, whole.studios.len()), (Some(70), 1));
        assert_eq!(first.tags, ["time travel", "maid"]);
        assert_eq!(read[1..], [None, None]);
        let _ = fs::remove_dir_all(&folder);
    }
}
