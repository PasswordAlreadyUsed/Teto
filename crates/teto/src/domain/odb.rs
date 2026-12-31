//! Anime Offline Database: model, in-memory index and search by title.
//!
//! The database is the **first mandatory step** of recognition: for a title, it provides the
//! MyAnimeList and AniList identifiers of the matching work. This module does no input or output;
//! the download and the cache live in `services::odb` and `data::odb`.

use std::collections::HashMap;
use std::io;

use serde::Deserialize;

use crate::domain::title::{normalize_title, normalized_similarity, script_title};

/// A distilled entry of the ODB dataset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OdbEntry {
    pub mal_id: Option<u32>,
    pub anilist_id: Option<u32>,
    /// AniDB identifier, when the ODB provides it.
    pub anidb_id: Option<u32>,
    /// Main title, as provided by the ODB.
    pub title: String,
    /// Alternative titles (other languages, transliterations).
    pub synonyms: Vec<String>,
    /// `TV`, `MOVIE`, `OVA`, `ONA`, `SPECIAL`…
    pub kind: String,
    pub episodes: Option<u32>,
    pub year: Option<i32>,
    /// ODB season (`WINTER`, `SPRING`, `SUMMER`, `FALL`) when known.
    pub season: Option<String>,
    /// Related works declared by the ODB (`relatedAnime`: sequels, prequels, specials, adaptations,
    /// without relation type).
    pub related: Vec<RelatedRef>,
}

/// Reference to a related work, by provider identifier.
///
/// The ODB publishes relations only as entry addresses: the reference keeps the provider, because
/// the same number means nothing from one service to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelatedRef {
    Mal(u32),
    AniList(u32),
    AniDb(u32),
}

impl RelatedRef {
    /// Reads an entry address from the three known providers; the others (Kitsu, LiveChart…) link
    /// nothing here.
    fn from_source(url: &str) -> Option<Self> {
        id_from_source(url, "myanimelist.net")
            .map(Self::Mal)
            .or_else(|| id_from_source(url, "anilist.co").map(Self::AniList))
            .or_else(|| id_from_source(url, "anidb.net").map(Self::AniDb))
    }

    /// Stable text form of the local index (`m12`, `a34`, `d56`).
    pub fn encode(self) -> String {
        match self {
            Self::Mal(id) => format!("m{id}"),
            Self::AniList(id) => format!("a{id}"),
            Self::AniDb(id) => format!("d{id}"),
        }
    }

    /// Reads back the form produced by [`RelatedRef::encode`].
    pub fn decode(text: &str) -> Option<Self> {
        let id = text.get(1..)?.parse().ok()?;
        match text.as_bytes().first()? {
            b'm' => Some(Self::Mal(id)),
            b'a' => Some(Self::AniList(id)),
            b'd' => Some(Self::AniDb(id)),
            _ => None,
        }
    }
}

impl OdbEntry {
    /// True if this entry carries the identifier designated by `reference`.
    fn is(&self, reference: RelatedRef) -> bool {
        match reference {
            RelatedRef::Mal(id) => self.mal_id == Some(id),
            RelatedRef::AniList(id) => self.anilist_id == Some(id),
            RelatedRef::AniDb(id) => self.anidb_id == Some(id),
        }
    }

    /// True if either of the two entries declares the other as related: providers do not always
    /// publish the relation in both directions.
    pub fn is_linked_to(&self, other: &OdbEntry) -> bool {
        self.related.iter().any(|reference| other.is(*reference))
            || other.related.iter().any(|reference| self.is(*reference))
    }

    /// Broadcast rank (`year × 4 + season`), to order the parts of one franchise; `None` if the
    /// year is unknown.
    pub fn air_order(&self) -> Option<i32> {
        let quarter = match self.season.as_deref() {
            Some("SPRING") => 1,
            Some("SUMMER") => 2,
            Some("FALL") => 3,
            _ => 0,
        };
        self.year.map(|year| year * 4 + quarter)
    }
}

/// True if `shorter` is a token prefix of `longer` (the title of the main series opens that of the
/// special or part). Set containment would be too loose: parasitic synonyms of one or two tokens
/// link unrelated franchises. For example, a Japanese synonym normalized to the single token "2023"
/// (the year in parentheses) would put every work of that year in the same family. Safeguards: at
/// least 4 lexical characters in total, and a single token must contain a letter.
fn tokens_are_prefix(shorter: &[&str], longer: &[&str]) -> bool {
    if shorter.is_empty() || shorter.len() > longer.len() {
        return false;
    }
    if shorter.iter().map(|token| token.len()).sum::<usize>() < 4 {
        return false;
    }
    if shorter.len() == 1 && !shorter[0].chars().any(|ch| ch.is_ascii_alphabetic()) {
        return false;
    }
    // At least one distinctive token: foreign synonyms reduced to generic words ("THE FINAL" from
    // a Japanese or Thai title) would otherwise link all the "Final Season" entries together.
    const GENERIC: [&str; 11] = [
        "the", "final", "season", "part", "stage", "chapter", "episode", "movie", "special", "ova",
        "ona",
    ];
    if !shorter
        .iter()
        .any(|token| token.len() >= 3 && !GENERIC.contains(token))
    {
        return false;
    }
    shorter
        .iter()
        .zip(longer.iter())
        .all(|(left, right)| left == right)
}

/// Result of [`OfflineDb::find_by_title`].
#[derive(Debug)]
pub struct TitleMatch<'a> {
    pub entry: &'a OdbEntry,
    pub similarity: f64,
}

/// Metadata of the ODB JSON root (version and publication date).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OdbDatasetInfo {
    /// Published version, deduced from the `$schema` (e.g. `2026-27`).
    pub dataset_version: Option<String>,
    /// Publication date of the dataset (`lastUpdate` field).
    pub last_update: Option<String>,
}

/// In-memory ODB index.
///
/// Built from the downloaded JSON or from the local TSV index. Titles and synonyms are normalized
/// only once, at construction.
#[derive(Debug)]
pub struct OfflineDb {
    entries: Vec<OdbEntry>,
    normalized_titles: Vec<Vec<String>>,
    /// Titles in an alphabet that normalization does not keep, written exactly.
    by_script: HashMap<String, Vec<usize>>,
    by_mal: HashMap<u32, usize>,
    by_anilist: HashMap<u32, usize>,
    by_anidb: HashMap<u32, usize>,
}

impl OfflineDb {
    /// Builds the index from already distilled entries.
    pub fn from_entries(mut entries: Vec<OdbEntry>) -> Self {
        // A total of zero episodes means "unknown" in the ODB (announced or ongoing series): it is
        // never a bound.
        for entry in &mut entries {
            entry.episodes = entry.episodes.filter(|total| *total > 0);
        }
        let mut by_mal = HashMap::new();
        let mut by_anilist = HashMap::new();
        let mut by_anidb = HashMap::new();

        for (index, entry) in entries.iter().enumerate() {
            if let Some(id) = entry.mal_id {
                by_mal.insert(id, index);
            }
            if let Some(id) = entry.anilist_id {
                by_anilist.insert(id, index);
            }
            if let Some(id) = entry.anidb_id {
                by_anidb.insert(id, index);
            }
        }

        let mut by_script: HashMap<String, Vec<usize>> = HashMap::new();
        for (index, entry) in entries.iter().enumerate() {
            let titles = std::iter::once(&entry.title).chain(&entry.synonyms);
            for title in titles.filter_map(|title| script_title(title)) {
                let same = by_script.entry(title).or_default();
                if same.last() != Some(&index) {
                    same.push(index);
                }
            }
        }

        let normalized_titles = entries
            .iter()
            .map(|entry| {
                let mut titles = Vec::with_capacity(entry.synonyms.len() + 1);
                titles.push(normalize_title(&entry.title));
                titles.extend(
                    entry
                        .synonyms
                        .iter()
                        .map(|synonym| normalize_title(synonym)),
                );
                titles.retain(|title| !title.is_empty());
                titles
            })
            .collect();

        Self {
            entries,
            normalized_titles,
            by_script,
            by_mal,
            by_anilist,
            by_anidb,
        }
    }

    /// Reads the complete ODB JSON from a memory buffer.
    pub fn from_json_slice(bytes: &[u8]) -> Result<Self, serde_json::Error> {
        Ok(Self::from_json_slice_with_info(bytes)?.0)
    }

    /// Reads the complete ODB JSON, keeping the publication metadata.
    pub fn from_json_slice_with_info(
        bytes: &[u8],
    ) -> Result<(Self, OdbDatasetInfo), serde_json::Error> {
        let dataset: OdbDataset = serde_json::from_slice(bytes)?;
        let info = dataset.info();
        Ok((Self::from_records(dataset.data), info))
    }

    /// Reads the complete ODB JSON from a reader.
    pub fn from_json_reader<R: io::Read>(reader: R) -> Result<Self, serde_json::Error> {
        Ok(Self::from_json_reader_with_info(reader)?.0)
    }

    /// Reads the ODB JSON from a reader, keeping the metadata.
    pub fn from_json_reader_with_info<R: io::Read>(
        reader: R,
    ) -> Result<(Self, OdbDatasetInfo), serde_json::Error> {
        let dataset: OdbDataset = serde_json::from_reader(reader)?;
        let info = dataset.info();
        Ok((Self::from_records(dataset.data), info))
    }

    fn from_records(records: Vec<OdbRecord>) -> Self {
        let entries = records
            .into_iter()
            .filter_map(OdbRecord::into_entry)
            .collect();
        Self::from_entries(entries)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn entries(&self) -> &[OdbEntry] {
        &self.entries
    }

    /// Best matches for an **already normalized** title.
    ///
    /// Reproduces `OfflineDb::find_by_title` of the old Teto: each entry is compared to its main
    /// title and to all its synonyms, the best similarity is kept, then the results are sorted by
    /// decreasing score and limited to `cap`.
    pub fn find_by_title(
        &self,
        normalized_query: &str,
        min_similarity: f64,
        cap: usize,
    ) -> Vec<TitleMatch<'_>> {
        if normalized_query.is_empty() || cap == 0 {
            return Vec::new();
        }

        let mut scored: Vec<(f64, usize)> = Vec::new();
        for (index, titles) in self.normalized_titles.iter().enumerate() {
            let mut best = 0.0f64;
            for title in titles {
                best = best.max(normalized_similarity(normalized_query, title));
                if best >= 1.0 {
                    break;
                }
            }
            if best >= min_similarity {
                scored.push((best, index));
            }
        }

        scored.sort_by(|left, right| right.0.total_cmp(&left.0));
        scored.truncate(cap);
        scored
            .into_iter()
            .map(|(similarity, index)| TitleMatch {
                entry: &self.entries[index],
                similarity,
            })
            .collect()
    }

    /// Entries of which a title contains `normalized_query` from the start of a word, for a title
    /// being typed. Those that start with it come first, then the shortest titles, limited to
    /// `cap`.
    pub fn find_containing(&self, normalized_query: &str, cap: usize) -> Vec<&OdbEntry> {
        if normalized_query.is_empty() || cap == 0 {
            return Vec::new();
        }
        let inside = format!(" {normalized_query}");
        let mut found: Vec<((bool, usize), usize)> = Vec::new();
        for (index, titles) in self.normalized_titles.iter().enumerate() {
            let rank = titles
                .iter()
                .filter_map(|title| {
                    let leads = title.starts_with(normalized_query);
                    (leads || title.contains(&inside)).then_some((!leads, title.len()))
                })
                .min();
            found.extend(rank.map(|rank| (rank, index)));
        }
        found.sort_unstable();
        found.truncate(cap);
        found
            .into_iter()
            .map(|(_, index)| &self.entries[index])
            .collect()
    }

    /// Entries of which a title is exactly this one, in an alphabet that [`normalize_title`] does
    /// not keep (Korean, Arabic, Cyrillic…). Empty for the others.
    pub fn find_by_script(&self, title: &str) -> Vec<TitleMatch<'_>> {
        let found = script_title(title).and_then(|title| self.by_script.get(&title));
        found
            .into_iter()
            .flatten()
            .map(|index| TitleMatch {
                entry: &self.entries[*index],
                similarity: 1.0,
            })
            .collect()
    }

    /// Entry carrying this MyAnimeList identifier, if it exists.
    pub fn by_mal_id(&self, mal_id: u32) -> Option<&OdbEntry> {
        self.by_mal.get(&mal_id).map(|index| &self.entries[*index])
    }

    /// Entry carrying this AniList identifier, if it exists.
    pub fn by_anilist_id(&self, anilist_id: u32) -> Option<&OdbEntry> {
        self.by_anilist
            .get(&anilist_id)
            .map(|index| &self.entries[*index])
    }

    /// Entry carrying this AniDB identifier, if it exists.
    pub fn by_anidb_id(&self, anidb_id: u32) -> Option<&OdbEntry> {
        self.by_anidb
            .get(&anidb_id)
            .map(|index| &self.entries[*index])
    }

    /// Entries that `entry` declares as related (`relatedAnime`) and that this database knows;
    /// references outside the ODB are ignored.
    pub fn linked_entries<'a>(&'a self, entry: &OdbEntry) -> Vec<&'a OdbEntry> {
        let mut linked: Vec<&OdbEntry> = Vec::new();
        for reference in &entry.related {
            let found = match *reference {
                RelatedRef::Mal(id) => self.by_mal_id(id),
                RelatedRef::AniList(id) => self.by_anilist_id(id),
                RelatedRef::AniDb(id) => self.by_anidb_id(id),
            };
            if let Some(found) = found
                && !linked.iter().any(|known| std::ptr::eq(*known, found))
            {
                linked.push(found);
            }
        }
        linked
    }

    /// Entries of the same "family" as the base entry (excluding itself): main series, seasons,
    /// specials and parts whose normalized title is a token prefix of a title in the base, or the
    /// reverse. This is the ground for the hybrid choice of `recognition`: the identifier anchors
    /// the franchise, the context chooses the work.
    pub fn family_candidates<'a>(&'a self, base: &OdbEntry) -> Vec<&'a OdbEntry> {
        let Some(base_index) = self
            .entries
            .iter()
            .position(|entry| std::ptr::eq(entry, base))
        else {
            return Vec::new();
        };
        let split = |title: &'a str| -> Vec<&'a str> {
            title.split(' ').filter(|token| !token.is_empty()).collect()
        };
        let base_titles: Vec<Vec<&str>> = self.normalized_titles[base_index]
            .iter()
            .map(|title| split(title))
            .collect();
        let mut out = Vec::new();
        for (index, titles) in self.normalized_titles.iter().enumerate() {
            if index == base_index {
                continue;
            }
            let related = titles.iter().any(|right| {
                // A prefix starts with the same word: almost all titles stop there, without being
                // split.
                let first = right.split(' ').find(|token| !token.is_empty());
                let mut near = base_titles
                    .iter()
                    .filter(|left| left.first().copied() == first)
                    .peekable();
                if near.peek().is_none() {
                    return false;
                }
                let right_tokens = split(right);
                near.any(|left_tokens| {
                    tokens_are_prefix(left_tokens, &right_tokens)
                        || tokens_are_prefix(&right_tokens, left_tokens)
                })
            });
            if related {
                out.push(&self.entries[index]);
            }
        }
        out
    }
}

/// Root of the ODB JSON: only the `data` array interests us, along with the publication metadata.
#[derive(Debug, Deserialize)]
struct OdbDataset {
    data: Vec<OdbRecord>,
    #[serde(rename = "$schema", default)]
    schema: Option<String>,
    #[serde(rename = "lastUpdate", default)]
    last_update: Option<String>,
}

impl OdbDataset {
    fn info(&self) -> OdbDatasetInfo {
        OdbDatasetInfo {
            dataset_version: self.schema.as_deref().and_then(tag_from_schema),
            last_update: self.last_update.clone(),
        }
    }
}

/// Extracts the tag from an ODB schema URL: `…/refs/tags/2026-27/schemas/…` → `2026-27`.
fn tag_from_schema(schema: &str) -> Option<String> {
    let marker = "/refs/tags/";
    let start = schema.find(marker)? + marker.len();
    let tag: String = schema[start..]
        .chars()
        .take_while(|c| *c != '/' && *c != '?')
        .collect();
    if tag.is_empty() { None } else { Some(tag) }
}

/// A raw entry of the ODB JSON. Unused fields are ignored by serde.
#[derive(Debug, Deserialize)]
struct OdbRecord {
    #[serde(default)]
    sources: Vec<String>,
    #[serde(default)]
    title: String,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    episodes: Option<u32>,
    #[serde(default)]
    synonyms: Vec<String>,
    #[serde(rename = "animeSeason", default)]
    anime_season: Option<AnimeSeasonRecord>,
    #[serde(rename = "relatedAnime", default)]
    related_anime: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AnimeSeasonRecord {
    #[serde(default)]
    season: Option<String>,
    #[serde(default)]
    year: Option<i32>,
}

impl OdbRecord {
    /// Identifier of the provider `host`, provided it is unique.
    ///
    /// The ODB sometimes merges entries that the provider considers distinct: the entry then
    /// carries several identifiers from the same service, and none is more legitimate than another.
    /// Like Jellyfin's AniDB plugin, which accepts a title only if it is unique, we prefer to say
    /// nothing about that service rather than designate an entry at random.
    fn unique_id(&self, host: &str) -> Option<u32> {
        unique_id(&self.sources, host)
    }

    /// Distills an entry. Works without a MAL or AniList identifier are ignored: they cannot serve
    /// as a bridge between services.
    fn into_entry(self) -> Option<OdbEntry> {
        let mal_id = self.unique_id("myanimelist.net");
        let anilist_id = self.unique_id("anilist.co");
        let anidb_id = self.unique_id("anidb.net");
        if mal_id.is_none() && anilist_id.is_none() {
            return None;
        }

        let (season, year) = match self.anime_season {
            Some(season) => (season.season, season.year),
            None => (None, None),
        };

        Some(OdbEntry {
            mal_id,
            anilist_id,
            anidb_id,
            title: self.title,
            synonyms: self.synonyms,
            kind: self.kind,
            episodes: self.episodes,
            year,
            season,
            related: self
                .related_anime
                .iter()
                .filter_map(|url| RelatedRef::from_source(url))
                .collect(),
        })
    }
}

/// The only identifier of `host` among the addresses of an entry, if there is only one.
pub(crate) fn unique_id(sources: &[String], host: &str) -> Option<u32> {
    let mut ids = sources
        .iter()
        .filter_map(|source| id_from_source(source, host));
    let first = ids.next()?;
    ids.all(|id| id == first).then_some(first)
}

/// Extracts a numeric identifier from an ODB source URL.
///
/// Example: `https://myanimelist.net/anime/51478/…` → `51478`.
pub(crate) fn id_from_source(url: &str, host: &str) -> Option<u32> {
    let host_position = url.find(host)?;
    let rest = &url[host_position + host.len()..];
    let marker = "/anime/";
    let start = rest.find(marker)? + marker.len();
    let digits: String = rest[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn family_prefix_requires_a_distinctive_token() {
        // "The Final" alone (remnant of a normalized foreign title) does not link two different
        // "Final Season" franchises.
        assert!(!tokens_are_prefix(
            &["the", "final"],
            &["the", "final", "season"]
        ));
        assert!(!tokens_are_prefix(&["2023"], &["2023"]));
        assert!(tokens_are_prefix(
            &["steins", "gate"],
            &["steins", "gate", "oukoubakko", "no", "poriomania"]
        ));
        assert!(tokens_are_prefix(
            &["shingeki", "no", "kyojin", "the", "final", "season"],
            &[
                "shingeki", "no", "kyojin", "the", "final", "season", "part", "2"
            ]
        ));
    }

    #[test]
    fn merged_record_with_two_ids_of_one_service_names_none() {
        let record: OdbRecord = serde_json::from_str(
            r#"{
                "sources": [
                    "https://myanimelist.net/anime/1",
                    "https://myanimelist.net/anime/2",
                    "https://anilist.co/anime/30"
                ],
                "title": "Fusion",
                "type": "TV"
            }"#,
        )
        .expect("json");
        let entry = record.into_entry().expect("the AniList id is enough");
        assert_eq!(entry.mal_id, None);
        assert_eq!(entry.anilist_id, Some(30));
    }

    #[test]
    fn a_title_being_typed_is_found_from_the_start_of_a_word() {
        let entry = |id, title: &str| OdbEntry {
            mal_id: None,
            anilist_id: Some(id),
            anidb_id: None,
            title: title.to_owned(),
            synonyms: Vec::new(),
            kind: "TV".to_owned(),
            episodes: None,
            year: None,
            season: None,
            related: Vec::new(),
        };
        let db = OfflineDb::from_entries(vec![
            entry(1, "The Blue Garden"),
            entry(2, "Gardenia"),
            entry(3, "Garden"),
            entry(4, "Safeguard"),
        ]);
        let ids = |query, cap| -> Vec<_> {
            let found = db.find_containing(query, cap);
            found.iter().filter_map(|entry| entry.anilist_id).collect()
        };
        assert_eq!(ids("gard", 10), [3, 2, 1]);
        assert_eq!(ids("gard", 2), [3, 2]);
        assert!(ids("", 10).is_empty());
        assert!(ids("arden", 10).is_empty());
    }

    #[test]
    fn related_links_resolve_in_both_directions() {
        let entry = |anilist, related: Vec<RelatedRef>| OdbEntry {
            mal_id: None,
            anilist_id: Some(anilist),
            anidb_id: None,
            title: format!("Série {anilist}"),
            synonyms: Vec::new(),
            kind: "TV".to_owned(),
            episodes: Some(0),
            year: Some(2020),
            season: Some("FALL".to_owned()),
            related,
        };
        let first = entry(1, vec![RelatedRef::AniList(2)]);
        let second = entry(2, Vec::new());
        let db = OfflineDb::from_entries(vec![first, second]);
        let (first, second) = (db.by_anilist_id(1).unwrap(), db.by_anilist_id(2).unwrap());
        assert!(first.is_linked_to(second) && second.is_linked_to(first));
        assert_eq!(db.linked_entries(first).len(), 1);
        assert!(db.linked_entries(second).is_empty());
        // A total of zero episodes means "unknown".
        assert_eq!(first.episodes, None);
        assert_eq!(first.air_order(), Some(2020 * 4 + 3));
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
            },
            {
                "sources": [
                    "https://myanimelist.net/anime/52991/Sousou_no_Frieren",
                    "https://anilist.co/anime/154587"
                ],
                "title": "Sousou no Frieren",
                "type": "TV",
                "episodes": 28,
                "synonyms": ["Frieren: Beyond Journey's End", "葬送のフリーレン"]
            },
            {
                "sources": ["https://anidb.net/anime/42"],
                "title": "Sans identifiant exploitable",
                "type": "TV"
            }
        ]
    }"#;

    fn sample() -> OfflineDb {
        OfflineDb::from_json_slice(SAMPLE.as_bytes()).expect("valid test JSON")
    }

    #[test]
    fn entries_without_service_ids_are_skipped() {
        assert_eq!(sample().len(), 3);
    }

    #[test]
    fn mal_and_anilist_ids_are_extracted() {
        let db = sample();
        let entry = db.by_mal_id(48549).expect("the entry of MAL 48549");
        assert_eq!(entry.anilist_id, Some(145140));
        assert_eq!(entry.anidb_id, Some(17617));
        assert_eq!(entry.title, "Dr. Stone: New World");
        assert_eq!(entry.kind, "TV");
        assert_eq!(entry.episodes, Some(11));
        assert_eq!(entry.year, Some(2023));
        assert_eq!(entry.season.as_deref(), Some("SPRING"));

        assert_eq!(
            db.by_anilist_id(154587).map(|entry| entry.title.as_str()),
            Some("Sousou no Frieren")
        );
        assert!(db.by_anilist_id(1).is_none());
        assert_eq!(
            db.by_anidb_id(17617).map(|entry| entry.title.as_str()),
            Some("Dr. Stone: New World")
        );
        assert!(db.by_anidb_id(1).is_none());
    }

    #[test]
    fn a_title_of_another_alphabet_is_found_as_it_is_written() {
        let entry = |id, title: &str, synonym: &str| OdbEntry {
            mal_id: Some(id),
            anilist_id: None,
            anidb_id: None,
            title: title.to_owned(),
            synonyms: vec![synonym.to_owned()],
            kind: String::new(),
            episodes: None,
            year: None,
            season: None,
            related: Vec::new(),
        };
        let odb = OfflineDb::from_entries(vec![
            entry(1, "Some Show", "어떤 만화"),
            entry(2, "Some Show 2", "어떤 만화 2"),
            entry(3, "Other", "Ünrelated"),
        ]);
        let found = |title: &str| -> Vec<Option<u32>> {
            let found = odb.find_by_script(title);
            found.iter().map(|found| found.entry.mal_id).collect()
        };
        assert_eq!(found("어떤만화"), [Some(1)]);
        assert_eq!(found("어떤 만화 2"), [Some(2)]);
        assert!(found("어떤").is_empty());
        assert!(found("Some Show").is_empty());
        assert!(
            found("Ünrelated").is_empty(),
            "Latin letters are compared otherwise"
        );
    }

    #[test]
    fn exact_title_is_found_first() {
        let db = sample();
        let query = normalize_title("Dr. Stone: New World");
        let matches = db.find_by_title(&query, 0.42, 14);
        assert!(!matches.is_empty());
        assert_eq!(matches[0].entry.mal_id, Some(48549));
        assert_eq!(matches[0].similarity, 1.0);
    }

    #[test]
    fn synonyms_are_searched() {
        let db = sample();
        let query = normalize_title("Frieren: Beyond Journey's End");
        let matches = db.find_by_title(&query, 0.42, 14);
        assert_eq!(
            matches.first().map(|hit| hit.entry.mal_id),
            Some(Some(52991))
        );
        assert_eq!(matches[0].similarity, 1.0);
    }

    #[test]
    fn fuzzy_search_is_sorted_by_similarity() {
        let db = sample();
        let query = normalize_title("Dr Stone");
        let matches = db.find_by_title(&query, 0.42, 14);
        assert_eq!(matches[0].entry.mal_id, Some(38691));
        assert_eq!(matches[0].similarity, 1.0);
        assert!(matches.len() >= 2);
        assert!(matches[1].similarity <= matches[0].similarity);
    }

    #[test]
    fn result_cap_is_respected() {
        let db = sample();
        let matches = db.find_by_title("dr stone", 0.0, 1);
        assert_eq!(matches.len(), 1);
    }

    #[test]
    fn empty_query_matches_nothing() {
        let db = sample();
        assert!(db.find_by_title("", 0.0, 14).is_empty());
    }

    #[test]
    fn id_extraction_handles_query_and_trailing_path() {
        assert_eq!(
            id_from_source(
                "https://myanimelist.net/anime/5114/x?foo=1",
                "myanimelist.net"
            ),
            Some(5114)
        );
        assert_eq!(
            id_from_source("https://anilist.co/anime/21", "anilist.co"),
            Some(21)
        );
        assert_eq!(
            id_from_source("https://anilist.co/manga/21", "anilist.co"),
            None
        );
        assert_eq!(
            id_from_source("https://example.com/anime/21", "anilist.co"),
            None
        );
    }

    #[test]
    fn publication_metadata_is_parsed_from_root() {
        let json = r#"{
            "$schema": "https://raw.githubusercontent.com/manami-project/anime-offline-database/refs/tags/2026-27/schemas/anime-offline-database-minified.schema.json",
            "lastUpdate": "2026-07-04",
            "data": [
                {
                    "sources": ["https://myanimelist.net/anime/1/Cowboy_Bebop"],
                    "title": "Cowboy Bebop",
                    "type": "TV"
                }
            ]
        }"#;
        let (db, info) = OfflineDb::from_json_slice_with_info(json.as_bytes())
            .expect("valid JSON with metadata");
        assert_eq!(db.len(), 1);
        assert_eq!(info.dataset_version.as_deref(), Some("2026-27"));
        assert_eq!(info.last_update.as_deref(), Some("2026-07-04"));
    }

    #[test]
    fn missing_publication_metadata_is_none() {
        let (_, info) =
            OfflineDb::from_json_slice_with_info(SAMPLE.as_bytes()).expect("valid test JSON");
        assert_eq!(info.dataset_version, None);
        assert_eq!(info.last_update, None);
    }

    #[test]
    fn schema_tag_extraction_handles_missing_marker() {
        assert_eq!(tag_from_schema("https://example.com/schema.json"), None);
        assert_eq!(
            tag_from_schema("https://x/refs/tags/2026-27/schema.json").as_deref(),
            Some("2026-27")
        );
    }
}
