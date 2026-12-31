//! What the Detection section of Home draws for one detection, and the rules that turn Teto's
//! raw guess into it: the corrections the user saved, the links to the three tracking sites, and
//! the verdict.
//!
//! The data here is plain (no gpui): `Teto` owns the entity, the tasks and the files, and builds
//! these values from them.

use std::time::{Duration, Instant};

use teto_core::data::detection_cases::{DetectionCases, RetainedIds};
use teto_core::domain::links;
use teto_core::domain::odb::{OdbEntry, OfflineDb};
use teto_core::domain::title::normalize_title;
use teto_core::domain::watchlist::AnimeIds;
use teto_core::domain::work::Work;
use teto_core::platform;

use crate::elsewhere::Elsewhere;
use crate::teto::TetoNow;

/// How long a poster that could not be fetched waits before the next try.
pub(crate) const RETRY_AFTER: Duration = Duration::from_secs(60);

/// The lowest similarity a title typed in the correction prompt may have to be offered.
const SEARCH_SIMILARITY: f64 = 0.5;

/// How many anime the correction prompt offers for a typed title.
const SEARCH_RESULTS: usize = 8;

/// What the user said about a detection, as far as it stands now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Nothing saved for this episode: the guess is neither confirmed nor corrected.
    Unrated,
    /// The user confirmed the guess.
    Confirmed,
    /// The user corrected the guess and the retained ids now follow the correction.
    Corrected,
    /// The user corrected the guess, but the retained ids do not follow it.
    Wrong,
}

/// One poster: its address once a site named it, and whether the lookup is over.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Poster {
    pub url: Option<String>,
    pub settled: bool,
}

impl Poster {
    pub(crate) fn found(url: Option<String>) -> Self {
        Self { url, settled: true }
    }
}

/// The Nautiljon page a detection is linked to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NautiljonLink {
    pub id: Option<u32>,
    pub slug: Option<String>,
    pub poster: Poster,
    /// Whether the site answered, be it that it has no such page: it is not asked again.
    pub(crate) answered: bool,
}

/// The pages of the three tracking sites a detection is linked to, filled in as each site answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pages {
    pub mal: Poster,
    pub anilist: Poster,
    pub nautiljon: NautiljonLink,
    /// When the last lookup ended, for the pause before a failed one is tried again.
    pub(crate) settled_at: Option<Instant>,
}

impl Pages {
    /// Whether a lookup is worth starting: none ran yet, or one ended without a poster for a site
    /// that has something to look up, long enough ago.
    pub(crate) fn wants_lookup(&self, target: &LinkTarget) -> bool {
        let missing = (target.mal_id.is_some() && self.mal.url.is_none())
            || (target.anilist_id.is_some() && self.anilist.url.is_none())
            || (!matches!(target.nautiljon, NautiljonTarget::None) && !self.nautiljon.answered);
        match self.settled_at {
            None => true,
            Some(at) => missing && at.elapsed() >= RETRY_AFTER,
        }
    }
}

/// Where a detection's Nautiljon page comes from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum NautiljonTarget {
    /// The page of this anime, which the source calls `series`.
    Search {
        work: Work,
        series: String,
    },
    /// The page the user named by its address.
    Slug(String),
    /// The id the user typed, which names no page to fetch a poster from.
    Id(u32),
    None,
}

/// What a detection is looked up by. Two detections with the same target share their links.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct LinkTarget {
    pub mal_id: Option<u32>,
    pub anilist_id: Option<u32>,
    pub nautiljon: NautiljonTarget,
}

/// One detection as Home draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Detection {
    pub now: TetoNow,
    /// Whether this is what is being watched, rather than an earlier detection of the session.
    pub current: bool,
    pub links: Pages,
    /// Its pages on the other sites the user turned on.
    pub elsewhere: Vec<Elsewhere>,
    pub verdict: Verdict,
}

/// A site an anime's page can be opened on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    Mal,
    AniList,
    AniDb,
    Nautiljon,
}

impl Detection {
    /// The public page of the retained anime on `site`, when its id (or, for Nautiljon, the
    /// slug of the page that was found) is known. Nothing is guessed: a missing id gives no page.
    pub fn page(&self, site: Site) -> Option<String> {
        let ids = AnimeIds {
            nautiljon: self.links.nautiljon.slug.clone(),
            ..self.now.ids()
        };
        ids_page(&ids, site)
    }
}

/// The page of the anime with these ids on `site`, when the id it needs is known.
pub fn ids_page(ids: &AnimeIds, site: Site) -> Option<String> {
    match site {
        Site::Mal => ids.mal.map(links::mal_url),
        Site::AniList => ids.anilist.map(links::anilist_url),
        Site::AniDb => ids.anidb.map(links::anidb_url),
        Site::Nautiljon => ids.nautiljon.as_deref().map(links::nautiljon_url),
    }
}

/// Opens `url` in the default browser. With `background` the page opens like a background tab:
/// the browser gets it, but the focus stays on the window that asked.
pub fn open_page(url: &str, background: bool) {
    let opened = match background {
        true => platform::open_url_in_background(url),
        false => platform::open_url(url),
    };
    if let Err(error) = opened {
        log::warn!("teto: cannot open a page in the browser ({error})");
    }
}

/// An anime the correction prompt offers, with every id the offline database knows for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnimeChoice {
    pub title: String,
    pub kind: String,
    pub year: Option<i32>,
    pub episodes: Option<u32>,
    pub mal_id: Option<u32>,
    pub anilist_id: Option<u32>,
    pub anidb_id: Option<u32>,
}

impl AnimeChoice {
    /// Every id known for it, as the list keeps them.
    pub fn ids(&self) -> AnimeIds {
        AnimeIds {
            mal: self.mal_id,
            anilist: self.anilist_id,
            anidb: self.anidb_id,
            nautiljon: None,
        }
    }
}

impl From<&OdbEntry> for AnimeChoice {
    fn from(entry: &OdbEntry) -> Self {
        Self {
            title: entry.title.clone(),
            kind: entry.kind.clone(),
            year: entry.year,
            episodes: entry.episodes,
            mal_id: entry.mal_id,
            anilist_id: entry.anilist_id,
            anidb_id: entry.anidb_id,
        }
    }
}

/// The anime of the offline database whose titles are closest to what was typed, best first.
pub(crate) fn search_anime(odb: &OfflineDb, query: &str) -> Vec<AnimeChoice> {
    odb.find_by_title(&normalize_title(query), SEARCH_SIMILARITY, SEARCH_RESULTS)
        .into_iter()
        .map(|found| AnimeChoice::from(found.entry))
        .collect()
}

/// How many anime [`find_anime`] gives.
const FOUND: usize = 24;

/// The anime of the offline database a title being typed may be: those with a title that holds
/// it first, then those with one close to it.
pub(crate) fn find_anime(odb: &OfflineDb, query: &str) -> Vec<AnimeChoice> {
    let typed = normalize_title(query);
    let mut found: Vec<AnimeChoice> = odb
        .find_containing(&typed, FOUND)
        .into_iter()
        .map(AnimeChoice::from)
        .collect();
    for close in search_anime(odb, query) {
        if found.len() < FOUND && !found.contains(&close) {
            found.push(close);
        }
    }
    found
}

/// The offline database's entry for the ids a detection retained, the first id that names one.
pub(crate) fn entry_of(
    odb: &OfflineDb,
    mal_id: Option<u32>,
    anilist_id: Option<u32>,
    anidb_id: Option<u32>,
) -> Option<&OdbEntry> {
    mal_id
        .and_then(|id| odb.by_mal_id(id))
        .or_else(|| anilist_id.and_then(|id| odb.by_anilist_id(id)))
        .or_else(|| anidb_id.and_then(|id| odb.by_anidb_id(id)))
}

/// `now` with the user's saved correction applied, when one covers it: the ids the user gave,
/// completed from the offline database's entry for them, and the title of that entry. An id the
/// user left empty is never kept from the wrong guess.
pub(crate) fn corrected(
    mut now: TetoNow,
    cases: &DetectionCases,
    odb: Option<&OfflineDb>,
) -> TetoNow {
    let Some(case) = cases.correction_for(&now.series, now.season, now.episode, now.is_movie)
    else {
        return now;
    };
    let expected = &case.expected;
    if expected.mal_id.is_none() && expected.anilist_id.is_none() && expected.anidb_id.is_none() {
        return now;
    }
    let entry =
        odb.and_then(|odb| entry_of(odb, expected.mal_id, expected.anilist_id, expected.anidb_id));
    now.mal_id = expected
        .mal_id
        .or_else(|| entry.and_then(|entry| entry.mal_id));
    now.anilist_id = expected
        .anilist_id
        .or_else(|| entry.and_then(|entry| entry.anilist_id));
    now.anidb_id = expected
        .anidb_id
        .or_else(|| entry.and_then(|entry| entry.anidb_id));
    now.resolved_title = entry.map(|entry| entry.title.clone());
    now.local_episode = None;
    now.poster_url = None;
    now
}

/// How many titles [`nautiljon_terms`] keeps, the resolved ones first.
#[cfg(test)]
const TERMS: usize = 8;

/// The former way to search Nautiljon, replaced by `teto_core::domain::page` and kept with its
/// test. The titles Nautiljon was searched with: the resolved anime's, its synonyms, then the series
/// Jellyfin names. Titles with no Latin letter are left out, since the site's catalogue is searched
/// in them, and repeats of a title once normalised are dropped.
#[cfg(test)]
pub(crate) fn nautiljon_terms(entry: Option<&OdbEntry>, series: &str) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    let mut terms: Vec<String> = Vec::new();
    let titles = entry
        .into_iter()
        .flat_map(|entry| std::iter::once(&entry.title).chain(entry.synonyms.iter()))
        .map(String::as_str)
        .chain(std::iter::once(series));
    for title in titles {
        let normalized = normalize_title(title);
        let latin = title.chars().any(|ch| ch.is_ascii_alphabetic());
        if !latin || normalized.is_empty() || seen.contains(&normalized) {
            continue;
        }
        seen.push(normalized);
        terms.push(title.to_owned());
        if terms.len() == TERMS {
            break;
        }
    }
    terms
}

/// The ids a detection retained, as the saved cases record them. The Nautiljon fields are the
/// ones its page gave, or the user's own correction while no page answered: they then tell
/// nothing apart.
pub(crate) fn retained_ids(now: &TetoNow, links: &Pages, cases: &DetectionCases) -> RetainedIds {
    let expected = cases
        .correction_for(&now.series, now.season, now.episode, now.is_movie)
        .map(|case| &case.expected);
    let found = links.nautiljon.id.is_some() || links.nautiljon.slug.is_some();
    RetainedIds {
        mal_id: now.mal_id,
        anilist_id: now.anilist_id,
        anidb_id: now.anidb_id,
        nautiljon_id: match found {
            true => links.nautiljon.id,
            false => expected.and_then(|expected| expected.nautiljon_id),
        },
        nautiljon_slug: match found {
            true => links.nautiljon.slug.clone(),
            false => expected.and_then(|expected| expected.nautiljon_slug.clone()),
        },
        resolved_title: now.resolved_title.clone(),
    }
}

/// What the saved cases say about this detection now.
pub(crate) fn verdict_of(now: &TetoNow, retained: &RetainedIds, cases: &DetectionCases) -> Verdict {
    use teto_core::data::detection_cases::{VERDICT_RIGHT, case_key};

    let key = case_key(&now.series, now.season, now.episode, now.is_movie);
    match cases.find(&key) {
        Some(case) if case.verdict == VERDICT_RIGHT => Verdict::Confirmed,
        Some(case) => match case.matches_retained(retained) {
            true => Verdict::Corrected,
            false => Verdict::Wrong,
        },
        None => match cases
            .correction_for(&now.series, now.season, now.episode, now.is_movie)
            .is_some_and(|case| case.matches_retained(retained))
        {
            true => Verdict::Corrected,
            false => Verdict::Unrated,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teto_core::data::detection_cases::{DetectionCase, ExpectedIds, VERDICT_WRONG, case_key};

    fn entry(title: &str, synonyms: &[&str], ids: (u32, u32, u32)) -> OdbEntry {
        OdbEntry {
            mal_id: Some(ids.0),
            anilist_id: Some(ids.1),
            anidb_id: Some(ids.2),
            title: title.to_owned(),
            synonyms: synonyms
                .iter()
                .map(|synonym| (*synonym).to_owned())
                .collect(),
            kind: "TV".to_owned(),
            episodes: Some(12),
            year: Some(2020),
            season: None,
            related: Vec::new(),
        }
    }

    fn watching(series: &str, season: u32, episode: u32) -> TetoNow {
        TetoNow {
            series: series.to_owned(),
            episode_title: None,
            season,
            episode,
            is_movie: false,
            progress: None,
            paused: false,
            user_name: "user".to_owned(),
            device_name: "device".to_owned(),
            mal_id: Some(1),
            anilist_id: Some(2),
            anidb_id: Some(3),
            resolved_title: Some("Wrong guess".to_owned()),
            local_episode: Some(episode),
            poster_url: Some("https://example.invalid/wrong.jpg".to_owned()),
            duration_secs: None,
            year: None,
            jellyfin_anilist_id: None,
            jellyfin_anidb_id: None,
        }
    }

    fn wrong_case(now: &TetoNow, expected: ExpectedIds) -> DetectionCase {
        DetectionCase {
            key: case_key(&now.series, now.season, now.episode, now.is_movie),
            series: now.series.clone(),
            season: now.season,
            episode: now.episode,
            kind: "episode".to_owned(),
            year: None,
            episode_title: None,
            jellyfin_anilist_id: None,
            jellyfin_anidb_id: None,
            retained: RetainedIds::default(),
            verdict: VERDICT_WRONG.to_owned(),
            expected,
            labeled_at_unix: 1,
        }
    }

    #[test]
    fn a_correction_replaces_every_id_and_the_title_from_the_database() {
        let odb = OfflineDb::from_entries(vec![entry("Right anime", &[], (10, 20, 30))]);
        let now = watching("Some series", 2, 4);
        let mut cases = DetectionCases::default();
        // Only the AniList id is given: the others follow from the database entry.
        cases.record(wrong_case(
            &now,
            ExpectedIds {
                anilist_id: Some(20),
                ..ExpectedIds::default()
            },
        ));

        let fixed = corrected(now, &cases, Some(&odb));
        assert_eq!(
            (fixed.mal_id, fixed.anilist_id, fixed.anidb_id),
            (Some(10), Some(20), Some(30))
        );
        assert_eq!(fixed.resolved_title.as_deref(), Some("Right anime"));
        assert_eq!(fixed.poster_url, None);
    }

    #[test]
    fn a_correction_reaches_the_other_episodes_of_the_season_only() {
        let odb = OfflineDb::from_entries(vec![entry("Right anime", &[], (10, 20, 30))]);
        let mut cases = DetectionCases::default();
        cases.record(wrong_case(
            &watching("Some series", 2, 4),
            ExpectedIds {
                mal_id: Some(10),
                ..ExpectedIds::default()
            },
        ));

        let later = corrected(watching("Some series", 2, 9), &cases, Some(&odb));
        assert_eq!(later.mal_id, Some(10));
        let other_season = corrected(watching("Some series", 3, 1), &cases, Some(&odb));
        assert_eq!(other_season.mal_id, Some(1));
    }

    #[test]
    fn a_site_that_answered_is_not_asked_again() {
        let target = LinkTarget {
            mal_id: None,
            anilist_id: None,
            nautiljon: NautiljonTarget::Search {
                work: Work::of(&entry("Some series", &[], (1, 2, 3))),
                series: "Some series".to_owned(),
            },
        };
        let mut links = Pages::default();
        assert!(links.wants_lookup(&target));
        links.settled_at = Instant::now().checked_sub(RETRY_AFTER);
        assert!(links.settled_at.is_some() && links.wants_lookup(&target));
        // No such page: a later try would only ask the same.
        links.nautiljon.answered = true;
        assert!(!links.wants_lookup(&target));
    }

    #[test]
    fn nautiljon_terms_keep_latin_titles_once_and_resolved_first() {
        let resolved = entry(
            "Sousou no Frieren",
            &["Frieren", "葬送のフリーレン", "sousou  no frieren!"],
            (1, 2, 3),
        );
        assert_eq!(
            nautiljon_terms(Some(&resolved), "Frieren: Beyond Journey's End"),
            vec![
                "Sousou no Frieren".to_owned(),
                "Frieren".to_owned(),
                "Frieren: Beyond Journey's End".to_owned()
            ]
        );
        assert_eq!(nautiljon_terms(None, "Bleach"), vec!["Bleach".to_owned()]);
    }

    #[test]
    fn verdict_follows_the_saved_case_and_the_current_ids() {
        let now = watching("Some series", 1, 1);
        let mut cases = DetectionCases::default();
        let links = Pages::default();
        assert_eq!(
            verdict_of(&now, &retained_ids(&now, &links, &cases), &cases),
            Verdict::Unrated
        );

        let expected = ExpectedIds {
            mal_id: Some(1),
            ..ExpectedIds::default()
        };
        cases.record(wrong_case(&now, expected));
        assert_eq!(
            verdict_of(&now, &retained_ids(&now, &links, &cases), &cases),
            Verdict::Corrected
        );

        let mut drifted = now;
        drifted.mal_id = Some(99);
        assert_eq!(
            verdict_of(&drifted, &retained_ids(&drifted, &links, &cases), &cases),
            Verdict::Wrong
        );
    }

    #[test]
    fn a_page_exists_only_for_what_is_known() {
        let mut now = watching("Series", 1, 1);
        now.anidb_id = None;
        let mut detection = Detection {
            now,
            current: true,
            links: Pages::default(),
            elsewhere: Vec::new(),
            verdict: Verdict::Unrated,
        };
        assert_eq!(
            detection.page(Site::Mal).as_deref(),
            Some("https://myanimelist.net/anime/1")
        );
        assert_eq!(
            detection.page(Site::AniList).as_deref(),
            Some("https://anilist.co/anime/2")
        );
        assert_eq!(detection.page(Site::AniDb), None);
        assert_eq!(detection.page(Site::Nautiljon), None);

        detection.links.nautiljon.slug = Some("series".to_owned());
        assert_eq!(
            detection.page(Site::Nautiljon).as_deref(),
            Some("https://www.nautiljon.com/animes/series.html")
        );
    }
}
