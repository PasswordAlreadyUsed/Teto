//! Export of the local list to CSV, JSON, MyAnimeList XML or SQLite.
//!
//! The CSV, the JSON and the database carry the same fields and read back without loss. The XML
//! carries only what MyAnimeList can read: see [`xml`]. The file is written beside it and then
//! renamed: an interrupted export leaves no half-written file, nor damages the one it replaces.

use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::data::watchlist::Watchlist;
use crate::domain::watchlist::{Entry, Status};

/// What identifies a JSON export, and its version.
pub const JSON_FORMAT: &str = "teto-watchlist";
pub const JSON_VERSION: u32 = 1;

/// Columns of the CSV, in order.
pub const CSV_COLUMNS: [&str; 16] = [
    "title",
    "status",
    "progress",
    "total",
    "score",
    "started_on",
    "finished_on",
    "rewatches",
    "mal_id",
    "anilist_id",
    "anidb_id",
    "nautiljon_slug",
    "notes",
    "updated_at",
    "scored_at",
    "format_version",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Json,
    /// The one MyAnimeList imports.
    Xml,
    Sqlite,
}

impl ExportFormat {
    pub const ALL: [Self; 4] = [Self::Csv, Self::Json, Self::Xml, Self::Sqlite];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Csv => "csv",
            Self::Json => "json",
            Self::Xml => "xml",
            Self::Sqlite => "db",
        }
    }
}

/// The content of a JSON export.
#[derive(Serialize, Deserialize)]
pub struct JsonExport {
    pub format: String,
    pub version: u32,
    pub entries: Vec<Entry>,
}

/// Writes `entries` to `path`, replacing an existing file.
pub fn export(entries: &[Entry], format: ExportFormat, path: &Path) -> Result<(), String> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    let _ = fs::remove_file(&temporary);
    let written = match format {
        ExportFormat::Csv => fs::write(&temporary, csv(entries)).map_err(|error| error.to_string()),
        ExportFormat::Json => json(entries)
            .and_then(|text| fs::write(&temporary, text).map_err(|error| error.to_string())),
        ExportFormat::Xml => fs::write(&temporary, xml(entries)).map_err(|error| error.to_string()),
        ExportFormat::Sqlite => {
            Watchlist::write_copy(&temporary, entries).map_err(|error| error.to_string())
        }
    };
    let result =
        written.and_then(|()| fs::rename(&temporary, path).map_err(|error| error.to_string()));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn json(entries: &[Entry]) -> Result<String, String> {
    serde_json::to_string_pretty(&JsonExport {
        format: JSON_FORMAT.to_owned(),
        version: JSON_VERSION,
        entries: entries.to_vec(),
    })
    .map_err(|error| error.to_string())
}

/// The CSV of RFC 4180, in UTF-8 with its mark, so that spreadsheets do not get the encoding wrong.
fn csv(entries: &[Entry]) -> String {
    let mut text = String::from('\u{feff}');
    line(&mut text, CSV_COLUMNS.map(str::to_owned));
    for entry in entries {
        let number = |value: Option<u32>| value.map(|n| n.to_string()).unwrap_or_default();
        let date = |day: Option<jiff::civil::Date>| day.map(|d| d.to_string()).unwrap_or_default();
        line(
            &mut text,
            [
                entry.title.clone(),
                entry.status.id().to_owned(),
                entry.progress.to_string(),
                number(entry.total),
                number(entry.score.map(u32::from)),
                date(entry.started_on),
                date(entry.finished_on),
                entry.rewatches.to_string(),
                number(entry.ids.mal),
                number(entry.ids.anilist),
                number(entry.ids.anidb),
                entry.ids.nautiljon.clone().unwrap_or_default(),
                entry.notes.clone(),
                entry.updated_at.to_string(),
                entry.scored_at.to_string(),
                JSON_VERSION.to_string(),
            ],
        );
    }
    text
}

fn line<const N: usize>(text: &mut String, cells: [String; N]) {
    let cells =
        cells.map(
            |cell| match cell.contains([',', '"', '\n', '\r']) || cell.trim() != cell {
                true => format!("\"{}\"", cell.replace('"', "\"\"")),
                false => cell,
            },
        );
    text.push_str(&cells.join(","));
    text.push_str("\r\n");
}

/// The XML that MyAnimeList exports and imports. It has no room either for the identifiers of other
/// services, or for modification dates, and a score there goes from 1 to 10. An anime without a
/// MyAnimeList identifier carries 0 there: the application reads it back by its title, as the site
/// does not recognize it.
fn xml(entries: &[Entry]) -> String {
    let mut text = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<myanimelist>\n  <myinfo>\n    \
         <user_export_type>1</user_export_type>\n  </myinfo>\n",
    );
    for entry in entries {
        let again = entry.status == Status::Rewatching;
        let status = match entry.status {
            Status::Watching => "Watching",
            Status::Rewatching | Status::Completed => "Completed",
            Status::OnHold => "On-Hold",
            Status::Dropped => "Dropped",
            Status::Planned => "Plan to Watch",
        };
        let watched = match again {
            true => entry.total.unwrap_or(entry.progress),
            false => entry.progress,
        };
        let date = |day: Option<jiff::civil::Date>| {
            day.map_or_else(|| "0000-00-00".to_owned(), |day| day.to_string())
        };
        let score = entry.score.map_or(0, |score| (score / 10).max(1));
        text.push_str("  <anime>\n");
        for (name, value) in [
            ("series_animedb_id", entry.ids.mal.unwrap_or(0).to_string()),
            ("series_title", cdata(&entry.title)),
            ("series_episodes", entry.total.unwrap_or(0).to_string()),
            ("my_watched_episodes", watched.to_string()),
            ("my_start_date", date(entry.started_on)),
            ("my_finish_date", date(entry.finished_on)),
            ("my_score", score.to_string()),
            ("my_status", status.to_owned()),
            ("my_comments", cdata(&entry.notes)),
            ("my_times_watched", entry.rewatches.to_string()),
            ("my_rewatching", u8::from(again).to_string()),
            (
                "my_rewatching_ep",
                if again { entry.progress } else { 0 }.to_string(),
            ),
            ("update_on_import", "1".to_owned()),
        ] {
            text.push_str(&format!("    <{name}>{value}</{name}>\n"));
        }
        text.push_str("  </anime>\n");
    }
    text.push_str("</myanimelist>\n");
    text
}

/// Free text in XML, without the characters that XML 1.0 forbids.
fn cdata(text: &str) -> String {
    let allowed = |c: &char| {
        matches!(c, '\t' | '\n' | '\r') || (*c >= ' ' && !matches!(c, '\u{fffe}' | '\u{ffff}'))
    };
    let text: String = text.chars().filter(allowed).collect();
    format!("<![CDATA[{}]]>", text.replace("]]>", "]]]]><![CDATA[>"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::watchlist::{AnimeIds, Status};

    fn entries() -> Vec<Entry> {
        vec![
            Entry {
                title: "Légende, « one »".into(),
                ids: AnimeIds {
                    mal: Some(1),
                    nautiljon: Some("legende".into()),
                    ..AnimeIds::default()
                },
                status: Status::Completed,
                progress: 12,
                total: Some(12),
                score: Some(90),
                started_on: Some("2026-01-02".parse().expect("date")),
                finished_on: Some("2026-02-03".parse().expect("date")),
                rewatches: 1,
                notes: "says \"hi\",\nthen leaves".into(),
                updated_at: 5,
                ..Entry::default()
            },
            Entry {
                title: "葬送".into(),
                ..Entry::default()
            },
        ]
    }

    #[test]
    fn csv_quotes_what_would_break_a_row() {
        let text = csv(&entries()[..1]);
        assert!(text.starts_with('\u{feff}'));
        let rows = text.trim_start_matches('\u{feff}');
        assert!(rows.starts_with("title,status,progress,"));
        assert!(
            rows.contains("\"Légende, « one »\",completed,12,12,90,2026-01-02,2026-02-03,1,1,")
        );
        assert!(rows.contains("\"says \"\"hi\"\",\nthen leaves\""));
    }

    #[test]
    fn the_xml_says_what_my_anime_list_reads() {
        let mut list = entries();
        list[0].title = "a ]]> b & <c>\u{1}".into();
        list[1].status = Status::Rewatching;
        list[1].progress = 3;
        list[1].total = Some(12);
        list[1].score = Some(4);
        let text = xml(&list);
        for part in [
            "<series_animedb_id>1</series_animedb_id>",
            "<series_title><![CDATA[a ]]]]><![CDATA[> b & <c>]]></series_title>",
            "<my_score>9</my_score>",
            "<my_status>Completed</my_status>",
            "<my_finish_date>2026-02-03</my_finish_date>",
            "<series_animedb_id>0</series_animedb_id>",
            "<my_start_date>0000-00-00</my_start_date>",
            "<my_score>1</my_score>",
            "<my_watched_episodes>12</my_watched_episodes>",
            "<my_rewatching>1</my_rewatching>",
            "<my_rewatching_ep>3</my_rewatching_ep>",
        ] {
            assert!(text.contains(part), "{part} in {text}");
        }
    }

    #[test]
    fn every_format_replaces_the_file_and_leaves_nothing_behind() {
        let folder = std::env::temp_dir().join(format!("teto-export-{}", std::process::id()));
        fs::create_dir_all(&folder).expect("folder");
        for format in ExportFormat::ALL {
            let path = folder.join(format!("list.{}", format.extension()));
            fs::write(&path, "old").expect("old file");
            export(&entries(), format, &path).expect("exported");
            assert_ne!(fs::read(&path).expect("file"), b"old");
        }
        let left = fs::read_dir(&folder).expect("folder").count();
        assert_eq!(left, ExportFormat::ALL.len());

        let mut read = Watchlist::read_copy(&folder.join("list.db")).expect("exported database");
        read.iter_mut().for_each(|entry| entry.id = 0);
        assert_eq!(read, entries());
        let text = fs::read_to_string(folder.join("list.json")).expect("json");
        let read: JsonExport = serde_json::from_str(&text).expect("export");
        assert_eq!((read.format.as_str(), read.version), (JSON_FORMAT, 1));
        assert_eq!(read.entries, entries());
        let _ = fs::remove_dir_all(&folder);
    }
}
