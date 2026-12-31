//! User-labelled detection cases (debug).
//!
//! During a reading, the home screen lets the user say whether the retained relation is **correct**
//! or **wrong** (and, in that case, enter the right MAL/AniList/AniDB identifiers). Each verdict is
//! accumulated here, in the file `config\detection_cases.json`, with the full context of the
//! detection: this corpus will serve as test cases for the detection and anime recognition
//! algorithms. The same episode labelled several times updates its case (key
//! series|season|episode|type).

use std::fs;
use std::io;

use serde::{Deserialize, Serialize};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::title::normalize_title;
use crate::services::nautiljon::slugify;

/// Verdict for a relation judged wrong, whose entered solution serves as a correction for the
/// following detections of the same work.
pub const VERDICT_WRONG: &str = "mauvaise";

/// Verdict for a relation confirmed as detected.
pub const VERDICT_RIGHT: &str = "correcte";

/// Identifiers as detection retained them for the reading.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetainedIds {
    pub mal_id: Option<u32>,
    pub anilist_id: Option<u32>,
    pub anidb_id: Option<u32>,
    pub nautiljon_id: Option<u32>,
    pub nautiljon_slug: Option<String>,
    pub resolved_title: Option<String>,
}

/// Right identifiers entered by the user (incorrect relation), or a copy of the retained
/// identifiers (correct relation).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpectedIds {
    pub mal_id: Option<u32>,
    pub anilist_id: Option<u32>,
    pub anidb_id: Option<u32>,
    /// Nautiljon correction by numeric identifier, if entered that way.
    #[serde(default)]
    pub nautiljon_id: Option<u32>,
    /// Nautiljon correction by page slug (canonical form of `/animes/<slug>.html` URLs), if entered
    /// that way.
    #[serde(default)]
    pub nautiljon_slug: Option<String>,
}

/// A labelled detection case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectionCase {
    /// Deduplication key: series|season|episode|type.
    pub key: String,
    pub series: String,
    pub season: u32,
    pub episode: u32,
    /// `episode` or `movie`.
    pub kind: String,
    pub year: Option<i32>,
    /// Episode title as named in the source (absent from cases labelled before it was added).
    #[serde(default)]
    pub episode_title: Option<String>,
    /// Raw identifiers provided by Jellyfin on the item read.
    pub jellyfin_anilist_id: Option<u32>,
    pub jellyfin_anidb_id: Option<u32>,
    /// What detection retained at the time of the verdict.
    pub retained: RetainedIds,
    /// Verdict **at the time of labelling** (`correcte` or `mauvaise`), kept for the record: the
    /// display recalculates it by comparing the identifiers currently retained with `expected` (see
    /// [`DetectionCase::matches_retained`]), since the algorithm evolves while the solution given
    /// by the user does not change.
    pub verdict: String,
    /// The expected relation (entered if wrong, a copy of the retained ones if correct).
    pub expected: ExpectedIds,
    /// Verdict timestamp (Unix seconds).
    pub labeled_at_unix: u64,
}

/// The set of labelled cases, persisted as JSON.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectionCases {
    pub cases: Vec<DetectionCase>,
}

/// Key of a case: series|season|episode|type (`Episode` or `Movie`).
pub fn case_key(series: &str, season: u32, episode: u32, is_movie: bool) -> String {
    let kind = match is_movie {
        true => "Movie",
        false => "Episode",
    };
    format!("{series}|{season}|{episode}|{kind}")
}

/// Reads an entered identifier: if empty, it is not filled in; otherwise a positive integer.
pub fn parse_optional_id(text: &str) -> Result<Option<u32>, std::num::ParseIntError> {
    match text.trim() {
        "" => Ok(None),
        id => id.parse().map(Some),
    }
}

/// Interprets the entered Nautiljon correction: a pasted page address, a slug (or a title,
/// slugified as the site does), or a purely numeric identifier. Returns `(id, slug)`, of which at
/// most one is filled in.
pub fn parse_nautiljon_input(text: &str) -> (Option<u32>, Option<String>) {
    let text = text.trim();
    if text.is_empty() {
        return (None, None);
    }
    if let Some(start) = text.find("/animes/") {
        let rest = &text[start + "/animes/".len()..];
        // A slug can contain dots ("dr.+stone"): cut at `.html`, otherwise at the first address
        // separator.
        let end = rest
            .find(".html")
            .unwrap_or_else(|| rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        let slug = slugify(&rest[..end]);
        return (None, Some(slug).filter(|slug| !slug.is_empty()));
    }
    if text.chars().all(|ch| ch.is_ascii_digit())
        && let Ok(id) = text.parse::<u32>()
    {
        return (Some(id), None);
    }
    (None, Some(slugify(text)).filter(|slug| !slug.is_empty()))
}

impl DetectionCases {
    /// Records (or replaces, for an equal key) a labelled case.
    pub fn record(&mut self, case: DetectionCase) {
        if let Some(slot) = self
            .cases
            .iter_mut()
            .find(|existing| existing.key == case.key)
        {
            *slot = case;
        } else {
            self.cases.push(case);
        }
    }

    /// The labelled case for this detection key, if it exists.
    pub fn find(&self, key: &str) -> Option<&DetectionCase> {
        self.cases.iter().find(|case| case.key == key)
    }

    /// The correction that applies to a detection: the one given for this exact episode, otherwise
    /// the most recent one given for the same series and the same season (same work, other
    /// episode). Only relations judged wrong correct: a confirmed relation forces nothing.
    pub fn correction_for(
        &self,
        series: &str,
        season: u32,
        episode: u32,
        is_movie: bool,
    ) -> Option<&DetectionCase> {
        let kind = match is_movie {
            true => "movie",
            false => "episode",
        };
        let name = normalize_title(series);
        let same_season = self
            .cases
            .iter()
            .filter(|case| case.verdict == VERDICT_WRONG)
            .filter(|case| {
                case.kind == kind && case.season == season && normalize_title(&case.series) == name
            });
        let mut candidates: Vec<&DetectionCase> = same_season.collect();
        candidates.sort_by_key(|case| (case.episode == episode, case.labeled_at_unix));
        candidates.pop()
    }
}

impl DetectionCase {
    /// True if the identifiers **currently** retained match the recorded solution (`expected`):
    /// this is the recalculated verdict, used for display. An empty `expected` field (service not
    /// filled in by the user) does not decide; Nautiljon is compared by slug and/or by id depending
    /// on what was entered.
    pub fn matches_retained(&self, retained: &RetainedIds) -> bool {
        let field = |expected: Option<u32>, actual: Option<u32>| {
            expected.is_none_or(|want| actual == Some(want))
        };
        field(self.expected.mal_id, retained.mal_id)
            && field(self.expected.anilist_id, retained.anilist_id)
            && field(self.expected.anidb_id, retained.anidb_id)
            && field(self.expected.nautiljon_id, retained.nautiljon_id)
            && self
                .expected
                .nautiljon_slug
                .as_ref()
                .is_none_or(|want| retained.nautiljon_slug.as_ref() == Some(want))
    }
}

/// Loads the labelled cases; a missing or unreadable file gives an empty corpus.
pub fn load_cases(paths: &AppPaths) -> DetectionCases {
    let path = paths.detection_cases_file();
    match fs::read(&path) {
        Ok(bytes) => match serde_json::from_slice(&bytes) {
            Ok(cases) => cases,
            Err(error) => {
                log::warn!("detection cases: unreadable ({error}); starting from none");
                DetectionCases::default()
            }
        },
        Err(error) if error.kind() == io::ErrorKind::NotFound => DetectionCases::default(),
        Err(error) => {
            log::warn!("detection cases: cannot be read ({error}); starting from none");
            DetectionCases::default()
        }
    }
}

/// Saves the labelled cases (atomic write).
pub fn save_cases(paths: &AppPaths, cases: &DetectionCases) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(cases).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("cannot encode the detection cases: {error}"),
        )
    })?;
    write_atomic(&paths.detection_cases_file(), &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::dirs::PlatformDirs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    struct TempRoot(std::path::PathBuf);

    impl TempRoot {
        fn new(label: &str) -> Self {
            let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "teto-detection-cases-{}-{}-{}",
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

    fn sample_case(key: &str, verdict: &str) -> DetectionCase {
        DetectionCase {
            key: key.to_owned(),
            series: "Dr. STONE".into(),
            season: 1,
            episode: 3,
            kind: "episode".into(),
            year: Some(2019),
            episode_title: None,
            jellyfin_anilist_id: Some(105896),
            jellyfin_anidb_id: None,
            retained: RetainedIds {
                mal_id: Some(38000),
                anilist_id: Some(105896),
                anidb_id: Some(14979),
                nautiljon_id: Some(8290),
                nautiljon_slug: Some("dr.+stone".into()),
                resolved_title: Some("Dr. STONE".into()),
            },
            verdict: verdict.into(),
            expected: ExpectedIds {
                mal_id: Some(38000),
                anilist_id: Some(105896),
                anidb_id: Some(14979),
                nautiljon_id: Some(8290),
                nautiljon_slug: Some("dr.+stone".into()),
            },
            labeled_at_unix: 1_700_000_000,
        }
    }

    #[test]
    fn cases_round_trip_and_same_key_replaces() {
        let root = TempRoot::new("round-trip");
        let paths = paths_under(root.path());
        let mut cases = DetectionCases::default();
        cases.record(sample_case("Dr. STONE|1|3|Episode", "correcte"));
        cases.record(sample_case("Dr. STONE|1|4|Episode", "mauvaise"));
        // Relabelling of the first episode: it replaces, it does not duplicate.
        cases.record(sample_case("Dr. STONE|1|3|Episode", "mauvaise"));
        assert_eq!(cases.cases.len(), 2);

        save_cases(&paths, &cases).expect("written");
        let loaded = load_cases(&paths);
        assert_eq!(loaded, cases);
        assert_eq!(
            loaded
                .find("Dr. STONE|1|3|Episode")
                .map(|case| case.verdict.as_str()),
            Some("mauvaise")
        );
        assert!(loaded.find("inconnu").is_none());
    }

    #[test]
    fn verdict_recomputation_compares_current_retained_to_expected() {
        let mut case = sample_case("k", "mauvaise");
        // The retained one has matched the solution since labelling (algorithm corrected).
        assert!(case.matches_retained(&case.retained.clone()));
        // A divergent field drops back to "mauvaise"…
        let mut drifted = case.retained.clone();
        drifted.anilist_id = Some(999);
        assert!(!case.matches_retained(&drifted));
        // …and a divergent Nautiljon slug too.
        let mut other_slug = case.retained.clone();
        other_slug.nautiljon_slug = Some("autre+slug".into());
        assert!(!case.matches_retained(&other_slug));
        // A field not filled in the solution does not decide.
        case.expected.anidb_id = None;
        case.expected.nautiljon_slug = None;
        let mut drifted = case.retained.clone();
        drifted.anidb_id = Some(123);
        drifted.nautiljon_slug = None;
        assert!(case.matches_retained(&drifted));
        // Nor does it forgive a filled field that has become absent on the retained side.
        let mut missing = case.retained.clone();
        missing.mal_id = None;
        assert!(!case.matches_retained(&missing));
    }

    #[test]
    fn case_key_matches_the_standalone_app_format() {
        assert_eq!(case_key("Dr. STONE", 1, 3, false), "Dr. STONE|1|3|Episode");
        assert_eq!(case_key("Film", 0, 1, true), "Film|0|1|Movie");
    }

    #[test]
    fn optional_ids_are_empty_or_numbers() {
        assert_eq!(parse_optional_id("  "), Ok(None));
        assert_eq!(parse_optional_id(" 41491 "), Ok(Some(41491)));
        assert!(parse_optional_id("MAL 1").is_err());
    }

    #[test]
    fn nautiljon_input_reads_url_slug_title_or_id() {
        assert_eq!(
            parse_nautiljon_input("https://www.nautiljon.com/animes/dr.+stone.html"),
            (None, Some("dr.+stone".into()))
        );
        assert_eq!(parse_nautiljon_input("9425"), (Some(9425), None));
        assert_eq!(
            parse_nautiljon_input("Dr. Stone"),
            (None, Some(slugify("Dr. Stone")))
        );
        assert_eq!(parse_nautiljon_input("   "), (None, None));
    }

    #[test]
    fn correction_prefers_the_exact_episode_then_the_latest_of_the_season() {
        let mut older = sample_case("Dr. STONE|1|3|Episode", VERDICT_WRONG);
        older.expected.mal_id = Some(1);
        let mut newer = sample_case("Dr. STONE|1|4|Episode", VERDICT_WRONG);
        newer.episode = 4;
        newer.expected.mal_id = Some(2);
        newer.labeled_at_unix += 10;
        let mut confirmed = sample_case("Dr. STONE|1|9|Episode", VERDICT_RIGHT);
        confirmed.episode = 9;
        confirmed.expected.mal_id = Some(3);
        let mut cases = DetectionCases::default();
        for case in [older, newer, confirmed] {
            cases.record(case);
        }

        let mal = |episode, season| {
            cases
                .correction_for("dr stone", season, episode, false)
                .and_then(|case| case.expected.mal_id)
        };
        // Exact episode: its own correction, even if another is more recent.
        assert_eq!(mal(3, 1), Some(1));
        // Other episode of the season: the most recent correction.
        assert_eq!(mal(7, 1), Some(2));
        // A confirmed relation corrects nothing; nor does another season.
        assert_eq!(mal(9, 2), None);
        assert!(cases.correction_for("dr stone", 1, 1, true).is_none());
    }

    #[test]
    fn missing_file_gives_empty_corpus() {
        let root = TempRoot::new("absent");
        let paths = paths_under(root.path());
        assert_eq!(load_cases(&paths), DetectionCases::default());
    }
}
