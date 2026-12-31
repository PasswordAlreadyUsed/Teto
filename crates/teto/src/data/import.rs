//! Reading an existing list from a file, and comparing it with the local list.
//!
//! Nothing is written here: the reading gives entries and the reason for each refusal, then
//! [`plan`] says what the import would do with each. An entry already present and different is a
//! conflict, which only the user settles.
//!
//! Formats read: the application's exports (CSV, JSON, XML, SQLite), the MyAnimeList XML export
//! (compressed or not) and the JSON response of the AniList API to a `MediaListCollection` request.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use jiff::civil::Date;
use quick_xml::events::Event;
use serde_json::Value;

use crate::data::export::{JSON_FORMAT, JSON_VERSION, JsonExport};
use crate::data::watchlist::Watchlist;
use crate::domain::title::normalize_title;
use crate::domain::upload::Service;
use crate::domain::watchlist::{AnimeIds, Entry, EntryError, Status};

/// Maximum size of a file, once decompressed.
const MAX_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum number of entries read from a file.
const MAX_ENTRIES: usize = 50_000;
/// Header of a gzip file and of an SQLite database.
const GZIP: &[u8] = &[0x1f, 0x8b];
const SQLITE: &[u8] = b"SQLite format 3\0";

/// The format recognized, from the file's content and not from its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportFormat {
    Csv,
    Json,
    Sqlite,
    MyAnimeList,
    AniList,
    /// The list of a Nautiljon account, read from the site. No file has this format.
    Nautiljon,
    /// The list of an account on another service, read through its API. No file has this format.
    Account(Service),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The file cannot be opened or read.
    File(String),
    TooLarge,
    /// No known format is recognized in it.
    Unknown,
    /// The format is recognized but the content is damaged.
    Broken(ImportFormat, String),
    /// An export from a newer version of the application.
    TooNew,
    /// The MyAnimeList export of a manga list.
    Manga,
}

/// Why a line of the file did not give an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineError {
    Invalid(EntryError),
    /// The status written does not exist.
    Status(String),
    /// The value of a column cannot be read.
    Value(String),
}

/// A refused line: its title, or its place if it has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub label: String,
    pub reason: LineError,
}

/// The content of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parsed {
    pub format: ImportFormat,
    pub entries: Vec<Entry>,
    pub refused: Vec<Refused>,
}

/// Reads a file. Blocking.
pub fn read(path: &Path) -> Result<Parsed, ImportError> {
    let file = |error: std::io::Error| ImportError::File(error.to_string());
    let mut bytes = Vec::new();
    File::open(path)
        .map_err(file)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(file)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    if bytes.starts_with(SQLITE) {
        let broken = |error: String| ImportError::Broken(ImportFormat::Sqlite, error);
        let entries = Watchlist::read_copy(path).map_err(|error| match error {
            crate::data::watchlist::WatchlistError::TooNew(_) => ImportError::TooNew,
            error => broken(error.to_string()),
        })?;
        let lines = entries
            .into_iter()
            .map(|entry| (entry.title.clone(), Ok(Entry { id: 0, ..entry })));
        return Ok(gathered(ImportFormat::Sqlite, lines));
    }
    if bytes.starts_with(GZIP) {
        let mut inflated = Vec::new();
        // The limit applies to the decompressed size: a trapped archive stops there.
        flate2::read::GzDecoder::new(bytes.as_slice())
            .take(MAX_BYTES + 1)
            .read_to_end(&mut inflated)
            .map_err(file)?;
        if inflated.len() as u64 > MAX_BYTES {
            return Err(ImportError::TooLarge);
        }
        bytes = inflated;
    }
    let text = String::from_utf8(bytes).map_err(|_| ImportError::Unknown)?;
    parse(text.trim_start_matches('\u{feff}'))
}

fn parse(text: &str) -> Result<Parsed, ImportError> {
    let start = text.trim_start();
    if start.starts_with('<') {
        return my_anime_list(text);
    }
    if start.starts_with('{') || start.starts_with('[') {
        return json(text);
    }
    csv(text)
}

/// Gathers the lines read: the valid entries, and the reason for each refusal.
pub(crate) fn gathered(
    format: ImportFormat,
    lines: impl Iterator<Item = (String, Result<Entry, LineError>)>,
) -> Parsed {
    let mut parsed = Parsed {
        format,
        entries: Vec::new(),
        refused: Vec::new(),
    };
    for (place, (label, line)) in lines.take(MAX_ENTRIES).enumerate() {
        match line.and_then(|entry| entry.checked().map_err(LineError::Invalid)) {
            Ok(entry) => parsed.entries.push(entry),
            Err(reason) => parsed.refused.push(Refused {
                label: match label.trim() {
                    "" => format!("#{}", place + 1),
                    label => label.to_owned(),
                },
                reason,
            }),
        }
    }
    parsed
}

fn json(text: &str) -> Result<Parsed, ImportError> {
    let value: Value = serde_json::from_str(text).map_err(|_| ImportError::Unknown)?;
    // The lists exported under a former name of the app are read too.
    let ours = value["format"].as_str();
    if ours.is_some_and(|name| name == JSON_FORMAT || name.ends_with("-watchlist")) {
        if value["version"].as_u64() > Some(u64::from(JSON_VERSION)) {
            return Err(ImportError::TooNew);
        }
        let export: JsonExport = serde_json::from_value(value)
            .map_err(|error| ImportError::Broken(ImportFormat::Json, error.to_string()))?;
        let lines = export
            .entries
            .into_iter()
            .map(|entry| (entry.title.clone(), Ok(entry)));
        return Ok(gathered(ImportFormat::Json, lines));
    }
    let collection = match &value["data"]["MediaListCollection"] {
        Value::Null => &value["MediaListCollection"],
        found => found,
    };
    match collection["lists"].as_array() {
        Some(lists) => Ok(ani_list(collection, lists)),
        None => Err(ImportError::Unknown),
    }
}

/// A `MediaListCollection` response from the AniList API.
pub(crate) fn ani_list(collection: &Value, lists: &[Value]) -> Parsed {
    let mut items: Vec<&Value> = Vec::new();
    // A custom list repeats entries already seen elsewhere.
    let mut seen = std::collections::HashSet::new();
    for item in lists
        .iter()
        .filter_map(|list| list["entries"].as_array())
        .flatten()
    {
        let id = item["mediaId"]
            .as_u64()
            .or_else(|| item["media"]["id"].as_u64());
        if id.is_none_or(|id| seen.insert(id)) {
            items.push(item);
        }
    }
    let per_point = points(collection, &items);
    let lines = items.into_iter().map(|item| ani_entry(item, per_point));
    gathered(ImportFormat::AniList, lines)
}

/// An entry as the AniList API describes it, with its title. `per_point` is what one point of its
/// score out of a hundred is worth.
pub(crate) fn ani_entry(item: &Value, per_point: f64) -> (String, Result<Entry, LineError>) {
    let media = &item["media"];
    let title = ["romaji", "english", "native", "userPreferred"]
        .iter()
        .find_map(|name| media["title"][name].as_str())
        .unwrap_or_default()
        .to_owned();
    let number = |value: &Value| value.as_u64().and_then(|n| u32::try_from(n).ok());
    let status = match item["status"].as_str().unwrap_or_default() {
        "CURRENT" => Ok(Status::Watching),
        "REPEATING" => Ok(Status::Rewatching),
        "COMPLETED" => Ok(Status::Completed),
        "PAUSED" => Ok(Status::OnHold),
        "DROPPED" => Ok(Status::Dropped),
        "PLANNING" => Ok(Status::Planned),
        other => Err(LineError::Status(other.to_owned())),
    };
    let entry = status.map(|status| Entry {
        title: title.clone(),
        ids: AnimeIds {
            anilist: number(&item["mediaId"]).or_else(|| number(&media["id"])),
            mal: number(&media["idMal"]),
            ..AnimeIds::default()
        },
        status,
        progress: number(&item["progress"]).unwrap_or(0),
        total: number(&media["episodes"]).filter(|total| *total > 0),
        score: item["score"]
            .as_f64()
            .and_then(|score| rounded(score * per_point)),
        started_on: fuzzy_date(&item["startedAt"]),
        finished_on: fuzzy_date(&item["completedAt"]),
        rewatches: number(&item["repeat"]).unwrap_or(0),
        notes: item["notes"].as_str().unwrap_or_default().to_owned(),
        updated_at: item["updatedAt"].as_i64().unwrap_or(0) * 1000,
        ..Entry::default()
    });
    (title, entry.map(Entry::reconciled))
}

/// What one point of the AniList score out of a hundred is worth. The scale depends on the account;
/// without it in the response, a score above ten gives away the one out of a hundred.
fn points(collection: &Value, items: &[&Value]) -> f64 {
    match collection["user"]["mediaListOptions"]["scoreFormat"].as_str() {
        Some("POINT_100") => 1.,
        Some("POINT_10" | "POINT_10_DECIMAL") => 10.,
        Some("POINT_5") => 20.,
        Some("POINT_3") => 100. / 3.,
        _ => match items
            .iter()
            .filter_map(|item| item["score"].as_f64())
            .any(|score| score > 10.)
        {
            true => 1.,
            false => 10.,
        },
    }
}

fn fuzzy_date(value: &Value) -> Option<Date> {
    let part = |name: &str| value[name].as_i64();
    Date::new(
        part("year")?.try_into().ok()?,
        part("month")?.try_into().ok()?,
        part("day")?.try_into().ok()?,
    )
    .ok()
}

/// The MyAnimeList XML export.
fn my_anime_list(text: &str) -> Result<Parsed, ImportError> {
    let broken = |error: String| ImportError::Broken(ImportFormat::MyAnimeList, error);
    let mut reader = quick_xml::Reader::from_str(text);
    let mut lines: Vec<(String, Result<Entry, LineError>)> = Vec::new();
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut inside = false;
    let mut known = false;
    let mut tag = String::new();
    let mut value = String::new();
    loop {
        match reader
            .read_event()
            .map_err(|error| broken(error.to_string()))?
        {
            Event::Start(start) => {
                tag = String::from_utf8_lossy(start.local_name().as_ref()).into_owned();
                value.clear();
                match tag.as_str() {
                    "myanimelist" => known = true,
                    "anime" => {
                        inside = true;
                        fields.clear();
                    }
                    "manga" => return Err(ImportError::Manga),
                    _ => {}
                }
            }
            Event::Text(part) => value.push_str(&part.xml10_content().unwrap_or_default()),
            Event::CData(part) => value.push_str(&String::from_utf8_lossy(&part)),
            Event::GeneralRef(entity) => value.push_str(&reference(&entity)),
            Event::End(end) => {
                let name = String::from_utf8_lossy(end.local_name().as_ref()).into_owned();
                if name == "anime" {
                    inside = false;
                    lines.push(my_anime(&fields));
                } else if inside && name == tag {
                    fields.push((name, value.trim().to_owned()));
                }
                value.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    match known {
        true if inside => Err(broken("the file is cut short".to_owned())),
        true => Ok(gathered(ImportFormat::MyAnimeList, lines.into_iter())),
        false => Err(ImportError::Unknown),
    }
}

/// The character of a predefined or numeric XML entity; any other is ignored.
pub(crate) fn reference(entity: &quick_xml::events::BytesRef<'_>) -> String {
    if let Ok(Some(character)) = entity.resolve_char_ref() {
        return character.to_string();
    }
    let name = String::from_utf8_lossy(entity);
    quick_xml::escape::resolve_predefined_entity(&name)
        .unwrap_or_default()
        .to_owned()
}

fn my_anime(fields: &[(String, String)]) -> (String, Result<Entry, LineError>) {
    let field = |name: &str| {
        fields
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, value)| value.as_str())
            .unwrap_or_default()
    };
    let title = field("series_title").to_owned();
    let entry = (|| {
        let number = |name: &str| match field(name) {
            "" => Ok(0),
            text => text
                .parse::<u32>()
                .map_err(|_| LineError::Value(name.to_owned())),
        };
        let again = field("my_rewatching") == "1";
        let status = match field("my_status") {
            "Watching" | "1" if again => Status::Rewatching,
            "Watching" | "1" => Status::Watching,
            "Completed" | "2" if again => Status::Rewatching,
            "Completed" | "2" => Status::Completed,
            "On-Hold" | "3" => Status::OnHold,
            "Dropped" | "4" => Status::Dropped,
            "Plan to Watch" | "6" => Status::Planned,
            other => return Err(LineError::Status(other.to_owned())),
        };
        let progress = match status {
            Status::Rewatching => number("my_rewatching_ep")?,
            _ => number("my_watched_episodes")?,
        };
        Ok(Entry {
            title: title.clone(),
            ids: AnimeIds {
                mal: Some(number("series_animedb_id")?).filter(|id| *id > 0),
                ..AnimeIds::default()
            },
            status,
            progress,
            total: Some(number("series_episodes")?).filter(|total| *total > 0),
            score: rounded(f64::from(number("my_score")?) * 10.),
            // MyAnimeList writes `0000-00-00`, or a day at 00, for an unknown date.
            started_on: field("my_start_date").parse().ok(),
            finished_on: field("my_finish_date").parse().ok(),
            rewatches: number("my_times_watched")?,
            notes: field("my_comments").to_owned(),
            ..Entry::default()
        })
    })();
    (title, entry.map(Entry::reconciled))
}

/// A CSV whose columns are named as in the export, in any order. Only `title` and `status` are
/// mandatory.
fn csv(text: &str) -> Result<Parsed, ImportError> {
    let mut rows = csv_rows(text)
        .ok_or_else(|| {
            ImportError::Broken(ImportFormat::Csv, "a quoted value never ends".to_owned())
        })?
        .into_iter();
    let head: Vec<String> = rows
        .next()
        .unwrap_or_default()
        .iter()
        .map(|name| name.trim().to_lowercase())
        .collect();
    let at = |name: &str| head.iter().position(|column| column == name);
    if at("title").is_none() || at("status").is_none() {
        return Err(ImportError::Unknown);
    }
    let lines = rows.map(|row| {
        let cell = |name: &str| {
            at(name)
                .and_then(|column| row.get(column))
                .map(|text| text.trim())
                .unwrap_or_default()
        };
        let title = cell("title").to_owned();
        let entry = (|| {
            let number = |name: &str| match cell(name) {
                "" => Ok(None),
                text => text
                    .parse::<u32>()
                    .map(Some)
                    .map_err(|_| LineError::Value(name.to_owned())),
            };
            let date = |name: &str| match cell(name) {
                "" => Ok(None),
                text => text
                    .parse::<Date>()
                    .map(Some)
                    .map_err(|_| LineError::Value(name.to_owned())),
            };
            Ok(Entry {
                title: title.clone(),
                ids: AnimeIds {
                    mal: number("mal_id")?,
                    anilist: number("anilist_id")?,
                    anidb: number("anidb_id")?,
                    nautiljon: Some(cell("nautiljon_slug").to_owned()),
                },
                status: Status::from_id(&cell("status").to_lowercase())
                    .ok_or_else(|| LineError::Status(cell("status").to_owned()))?,
                progress: number("progress")?.unwrap_or(0),
                total: number("total")?,
                score: match number("score")? {
                    None => None,
                    Some(score) => Some(
                        u8::try_from(score).map_err(|_| LineError::Value("score".to_owned()))?,
                    ),
                },
                started_on: date("started_on")?,
                finished_on: date("finished_on")?,
                rewatches: number("rewatches")?.unwrap_or(0),
                notes: cell("notes").to_owned(),
                updated_at: cell("updated_at").parse().unwrap_or(0),
                scored_at: cell("scored_at").parse().unwrap_or(0),
                ..Entry::default()
            })
        })();
        (title, entry)
    });
    Ok(gathered(ImportFormat::Csv, lines))
}

/// Splits a CSV (RFC 4180) into lines; `None` if a quote remains open. The semicolon, which some
/// spreadsheets write, is accepted if it separates the header.
pub(crate) fn csv_rows(text: &str) -> Option<Vec<Vec<String>>> {
    let head = text.lines().next().unwrap_or_default();
    let separator = match head.matches(';').count() > head.matches(',').count() {
        true => ';',
        false => ',',
    };
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut characters = text.chars().peekable();
    while let Some(character) = characters.next() {
        match character {
            '"' if quoted && characters.peek() == Some(&'"') => {
                characters.next();
                cell.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if cell.is_empty() => quoted = true,
            '\r' if !quoted && characters.peek() == Some(&'\n') => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            character if character == separator && !quoted => row.push(std::mem::take(&mut cell)),
            character => cell.push(character),
        }
    }
    if quoted {
        return None;
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    rows.retain(|row| row.iter().any(|cell| !cell.trim().is_empty()));
    Some(rows)
}

pub(crate) fn rounded(score: f64) -> Option<u8> {
    let score = score.round();
    (1. ..=100.).contains(&score).then_some(score as u8)
}

/// What the import would do with an entry of the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fate {
    /// Absent from the list: it will be added to it.
    New,
    /// Already in the list with the same values.
    Same,
    /// Already in the list with other values. It is only replaced if the user asks for it.
    Conflict(Box<Entry>),
    /// Already read earlier in the file.
    Repeated,
}

/// An entry of the file and its outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Planned {
    pub entry: Entry,
    pub fate: Fate,
}

/// Compares the entries of a file with the list, without changing anything.
pub fn plan(entries: Vec<Entry>, list: &[Entry]) -> Vec<Planned> {
    let known = Index::of(list);
    let mut read = Index::default();
    let mut planned: Vec<Planned> = Vec::with_capacity(entries.len());
    for entry in entries {
        let repeated = read
            .near(&entry)
            .any(|at| same_anime(&planned[at].entry, &entry));
        let found = known
            .near(&entry)
            .map(|at| &list[at])
            .find(|known| same_anime(known, &entry));
        let fate = match found {
            _ if repeated => Fate::Repeated,
            None => Fate::New,
            Some(known) if same_values(known, &entry) => Fate::Same,
            Some(known) => Fate::Conflict(Box::new(known.clone())),
        };
        read.add(planned.len(), &entry);
        planned.push(Planned { entry, fate });
    }
    planned
}

/// What two entries can be found by.
#[derive(PartialEq, Eq, Hash)]
enum Mark {
    Mal(u32),
    AniList(u32),
    AniDb(u32),
    Nautiljon(String),
    Title(String),
}

/// The places of the entries under each of their marks, to compare only those that may resemble
/// each other.
#[derive(Default)]
struct Index(std::collections::HashMap<Mark, Vec<usize>>);

impl Index {
    fn of(entries: &[Entry]) -> Self {
        let mut index = Self::default();
        for (at, entry) in entries.iter().enumerate() {
            index.add(at, entry);
        }
        index
    }

    fn add(&mut self, at: usize, entry: &Entry) {
        for mark in marks(entry) {
            self.0.entry(mark).or_default().push(at);
        }
    }

    fn near(&self, entry: &Entry) -> impl Iterator<Item = usize> + use<'_> {
        marks(entry)
            .filter_map(|mark| self.0.get(&mark))
            .collect::<Vec<_>>()
            .into_iter()
            .flatten()
            .copied()
    }
}

fn marks(entry: &Entry) -> impl Iterator<Item = Mark> {
    let ids = &entry.ids;
    [
        ids.mal.map(Mark::Mal),
        ids.anilist.map(Mark::AniList),
        ids.anidb.map(Mark::AniDb),
        ids.nautiljon.clone().map(Mark::Nautiljon),
        Some(Mark::Title(normalize_title(&entry.title))),
    ]
    .into_iter()
    .flatten()
}

/// The entry that replaces `known`: the file's values, on the same line of the list, with the
/// identifiers that the file does not have.
pub fn replacing(known: &Entry, entry: &Entry) -> Entry {
    let mut next = Entry {
        id: known.id,
        ..entry.clone()
    };
    next.ids.completed_by(&known.ids);
    next.total = next.total.or(known.total);
    next
}

/// The identifiers decide. When one of the two has none, the normalized title must be the same.
fn same_anime(a: &Entry, b: &Entry) -> bool {
    match a.ids.is_empty() || b.ids.is_empty() {
        true => normalize_title(&a.title) == normalize_title(&b.title),
        false => a.ids.same_anime(&b.ids),
    }
}

/// Ranks the entries of a service against those of the list: for each, the place of the local entry
/// of the same anime, if there is one.
pub fn matched(remote: &[Entry], list: &[Entry]) -> Vec<Option<usize>> {
    let index = Index::of(list);
    remote
        .iter()
        .map(|entry| index.near(entry).find(|at| same_anime(&list[*at], entry)))
        .collect()
}

/// True if the file brings nothing: what it does not say is not a difference.
fn same_values(known: &Entry, entry: &Entry) -> bool {
    let told = |known: bool, silent: bool| known || silent;
    known.status == entry.status
        && known.progress == entry.progress
        && told(known.score == entry.score, entry.score.is_none())
        && told(
            known.started_on == entry.started_on,
            entry.started_on.is_none(),
        )
        && told(
            known.finished_on == entry.finished_on,
            entry.finished_on.is_none(),
        )
        && told(known.rewatches == entry.rewatches, entry.rewatches == 0)
        && told(known.notes == entry.notes, entry.notes.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::export::{ExportFormat, export};

    const MAL: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<myanimelist>
  <myinfo><user_export_type>1</user_export_type></myinfo>
  <anime>
    <series_animedb_id>1</series_animedb_id>
    <series_title><![CDATA[Some <Show> & More]]></series_title>
    <series_type>TV</series_type>
    <series_episodes>12</series_episodes>
    <my_watched_episodes>12</my_watched_episodes>
    <my_start_date>2026-01-02</my_start_date>
    <my_finish_date>0000-00-00</my_finish_date>
    <my_score>8</my_score>
    <my_status>Completed</my_status>
    <my_comments><![CDATA[]]></my_comments>
    <my_times_watched>1</my_times_watched>
    <my_rewatching>0</my_rewatching>
  </anime>
  <anime>
    <series_animedb_id>2</series_animedb_id>
    <series_title>A &amp; B &#233;</series_title>
    <series_episodes>0</series_episodes>
    <my_watched_episodes>3</my_watched_episodes>
    <my_score>0</my_score>
    <my_status>On-Hold</my_status>
  </anime>
  <anime>
    <series_animedb_id>3</series_animedb_id>
    <series_title>Odd</series_title>
    <my_watched_episodes>3</my_watched_episodes>
    <my_status>Sleeping</my_status>
  </anime>
</myanimelist>"#;

    fn entry(title: &str, mal: Option<u32>, status: Status, progress: u32) -> Entry {
        Entry {
            title: title.to_owned(),
            ids: AnimeIds {
                mal,
                ..AnimeIds::default()
            },
            status,
            progress,
            ..Entry::default()
        }
    }

    #[test]
    fn a_list_exported_under_a_former_name_is_read() {
        let text = r#"{"format":"former-watchlist","version":1,"entries":[]}"#;
        assert!(json(text).is_ok());
        let text = r#"{"format":"former-watchlist","version":99,"entries":[]}"#;
        assert!(matches!(json(text), Err(ImportError::TooNew)));
    }

    #[test]
    fn a_my_anime_list_export_is_read_and_its_odd_line_reported() {
        let parsed = parse(MAL).expect("export");
        assert_eq!(parsed.format, ImportFormat::MyAnimeList);
        let first = &parsed.entries[0];
        assert_eq!(first.title, "Some <Show> & More");
        assert_eq!((first.status, first.progress), (Status::Completed, 12));
        assert_eq!((first.total, first.score), (Some(12), Some(80)));
        assert_eq!(first.started_on, "2026-01-02".parse().ok());
        assert_eq!((first.finished_on, first.rewatches), (None, 1));
        let second = &parsed.entries[1];
        assert_eq!(second.title, "A & B é");
        assert_eq!((second.total, second.score), (None, None));
        assert_eq!(
            parsed.refused,
            [Refused {
                label: "Odd".into(),
                reason: LineError::Status("Sleeping".into())
            }]
        );
        assert!(matches!(
            parse("<myanimelist><manga><x>1</x></manga></myanimelist>"),
            Err(ImportError::Manga)
        ));
        assert!(matches!(parse("<html></html>"), Err(ImportError::Unknown)));
    }

    #[test]
    fn an_ani_list_answer_is_read_once_per_anime_and_on_its_scale() {
        let answer = r#"{"data":{"MediaListCollection":{
            "user":{"mediaListOptions":{"scoreFormat":"POINT_5"}},
            "lists":[
              {"entries":[{"mediaId":5,"status":"REPEATING","progress":4,"score":4,
                "repeat":2,"startedAt":{"year":2026,"month":1,"day":2},
                "completedAt":{"year":null,"month":null,"day":null},"updatedAt":10,
                "media":{"idMal":7,"episodes":12,"title":{"romaji":"Some Show"}}}]},
              {"name":"Custom","entries":[{"mediaId":5,"status":"REPEATING","progress":4,
                "media":{"title":{"romaji":"Some Show"}}}]}
            ]}}}"#;
        let parsed = parse(answer).expect("answer");
        assert_eq!(parsed.format, ImportFormat::AniList);
        assert_eq!(parsed.entries.len(), 1);
        let entry = &parsed.entries[0];
        assert_eq!((entry.ids.anilist, entry.ids.mal), (Some(5), Some(7)));
        assert_eq!((entry.status, entry.score), (Status::Rewatching, Some(80)));
        assert_eq!((entry.rewatches, entry.updated_at), (2, 10_000));
        assert_eq!(entry.finished_on, None);
        assert!(matches!(parse(r#"{"a":1}"#), Err(ImportError::Unknown)));
    }

    #[test]
    fn a_csv_is_read_by_its_column_names_whatever_their_order() {
        let parsed =
            parse("status;title;progress;extra\ncompleted;\"One; two\";3;x\r\nwatching;Two;abc;\n")
                .expect("csv");
        assert_eq!(parsed.entries[0].title, "One; two");
        assert_eq!(parsed.entries[0].progress, 3);
        assert_eq!(
            parsed.refused[0].reason,
            LineError::Value("progress".into())
        );
        assert!(matches!(
            parse("name,state\na,b\n"),
            Err(ImportError::Unknown)
        ));
        assert!(matches!(
            parse("title,status\n\"open,watching\n"),
            Err(ImportError::Broken(ImportFormat::Csv, _))
        ));
    }

    #[test]
    fn every_export_reads_back_as_it_was() {
        let list = vec![
            Entry {
                score: Some(75),
                notes: "a \"b\",\n; c".into(),
                started_on: "2026-01-02".parse().ok(),
                total: Some(12),
                updated_at: 9,
                ..entry("One, « two »", Some(1), Status::Watching, 3)
            },
            Entry {
                total: Some(24),
                finished_on: "2026-02-03".parse().ok(),
                rewatches: 2,
                ..entry("Three ]]> <3", Some(3), Status::Rewatching, 5)
            },
            entry("葬送", None, Status::Planned, 0),
        ];
        // MyAnimeList scores out of ten and does not keep the date of changes.
        let mut told = list.clone();
        told[0].score = Some(70);
        told[0].updated_at = 0;
        let folder = std::env::temp_dir().join(format!("teto-import-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("folder");
        for format in ExportFormat::ALL {
            // The content is recognized whatever the extension.
            let path = folder.join(format!("{}.txt", format.extension()));
            export(&list, format, &path).expect("exported");
            let parsed = read(&path).expect("read");
            let expected = match format {
                ExportFormat::Xml => &told,
                _ => &list,
            };
            assert_eq!(&parsed.entries, expected, "{format:?}");
            assert!(parsed.refused.is_empty());
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn nothing_already_in_the_list_is_replaced_without_being_a_conflict() {
        let list = vec![
            Entry {
                id: 1,
                score: Some(90),
                ..entry("Kept", Some(1), Status::Completed, 12)
            },
            Entry {
                id: 2,
                ..entry("By hand", None, Status::Watching, 2)
            },
        ];
        let file = vec![
            // Says nothing of the score: not a difference.
            entry("Kept", Some(1), Status::Completed, 12),
            entry("Kept again", Some(1), Status::Watching, 3),
            entry("By  Hand!", Some(8), Status::Watching, 5),
            entry("Fresh", Some(9), Status::Planned, 0),
        ];
        let planned = plan(file, &list);
        let fates: Vec<_> = planned.iter().map(|row| &row.fate).collect();
        assert_eq!(fates[0], &Fate::Same);
        assert_eq!(fates[1], &Fate::Repeated);
        assert_eq!(fates[2], &Fate::Conflict(Box::new(list[1].clone())));
        assert_eq!(fates[3], &Fate::New);

        let next = replacing(&list[1], &planned[2].entry);
        assert_eq!((next.id, next.progress, next.ids.mal), (2, 5, Some(8)));
    }
}
