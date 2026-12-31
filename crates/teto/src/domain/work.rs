//! Recognizing a work on a site that gives no known identifier.
//!
//! Writing into a list requires certainty: a title that looks similar is not enough, and two
//! seasons often have almost the same name. A page is kept only if a title is **equal** to one of
//! those of the ODB database, if the year and the format are the same, and if the number of
//! episodes does not say otherwise. Otherwise, it is up to the user to provide it.

use std::collections::HashMap;

use crate::domain::odb::{OdbEntry, OfflineDb};
use crate::domain::title::normalize_title;

/// The format of a work, for those that both the ODB and Nautiljon name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Series,
    Film,
    Ova,
    Ona,
    Special,
}

impl Format {
    fn of_odb(kind: &str) -> Option<Self> {
        match kind {
            "TV" => Some(Self::Series),
            "MOVIE" => Some(Self::Film),
            "OVA" => Some(Self::Ova),
            "ONA" => Some(Self::Ona),
            "SPECIAL" => Some(Self::Special),
            _ => None,
        }
    }

    /// The format written on Nautiljon; `None` for another, or "Unknown".
    pub fn of_nautiljon(label: &str) -> Option<Self> {
        match label.trim() {
            "Série" => Some(Self::Series),
            "Film" => Some(Self::Film),
            "OAV" | "OVA" => Some(Self::Ova),
            "ONA" => Some(Self::Ona),
            "Spécial" => Some(Self::Special),
            _ => None,
        }
    }
}

/// What is known of a work on one side or the other.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Work {
    pub titles: Vec<String>,
    pub year: Option<i32>,
    pub format: Option<Format>,
    pub episodes: Option<u32>,
}

impl Work {
    pub fn of(entry: &OdbEntry) -> Self {
        let titles = std::iter::once(&entry.title).chain(&entry.synonyms);
        Self {
            titles: titles.cloned().collect(),
            year: entry.year,
            format: Format::of_odb(&entry.kind),
            episodes: entry.episodes.filter(|count| *count > 0),
        }
    }

    /// True if both are the same work for sure.
    pub fn is(&self, other: &Self) -> bool {
        let known = |a: Option<_>, b: Option<_>| a.is_some() && a == b;
        let titles: Vec<String> = self.keys().collect();
        known(self.year, other.year)
            && self.format.is_some()
            && self.format == other.format
            && self
                .episodes
                .zip(other.episodes)
                .is_none_or(|(a, b)| a == b)
            && other.keys().any(|title| titles.contains(&title))
    }

    /// True if enough is known for [`Self::is`] to conclude.
    pub fn is_certain(&self) -> bool {
        self.year.is_some() && self.format.is_some() && self.keys().next().is_some()
    }

    /// The titles to search for, without repetition: those written in Latin letters.
    pub fn searches(&self) -> Vec<&str> {
        let mut seen = Vec::new();
        let mut searches = Vec::new();
        for title in &self.titles {
            if let Some(key) = key(title)
                && !seen.contains(&key)
            {
                seen.push(key);
                searches.push(title.as_str());
            }
        }
        searches
    }

    fn keys(&self) -> impl Iterator<Item = String> {
        self.titles.iter().filter_map(|title| key(title))
    }
}

/// What a title is compared by. `None` if the normalization loses a part that matters: it removes
/// the letters of another writing, and would keep from a Japanese title only its season number.
fn key(title: &str) -> Option<String> {
    let foreign = |c: char| c.is_alphabetic() && u32::from(c) > 0x024F;
    let key = normalize_title(title);
    let letters = key.chars().filter(char::is_ascii_alphabetic).count();
    (letters >= 2 && !title.chars().any(foreign)).then_some(key)
}

/// The ODB works filed by title, to find many of them at once.
pub struct Works<'a> {
    by_title: HashMap<String, Vec<&'a OdbEntry>>,
}

impl<'a> Works<'a> {
    pub fn new(odb: &'a OfflineDb) -> Self {
        let mut by_title: HashMap<String, Vec<&'a OdbEntry>> = HashMap::new();
        for entry in odb.entries() {
            for title in std::iter::once(&entry.title).chain(&entry.synonyms) {
                if let Some(key) = key(title) {
                    let entries = by_title.entry(key).or_default();
                    if !entries.iter().any(|known| std::ptr::eq(*known, entry)) {
                        entries.push(entry);
                    }
                }
            }
        }
        Self { by_title }
    }

    /// The only ODB work that is `work` for sure, if there is only one.
    pub fn find(&self, work: &Work) -> Option<&'a OdbEntry> {
        let mut found: Vec<&'a OdbEntry> = Vec::new();
        for entry in work
            .keys()
            .filter_map(|key| self.by_title.get(&key))
            .flatten()
        {
            if Work::of(entry).is(work) && !found.iter().any(|known| std::ptr::eq(*known, *entry)) {
                found.push(entry);
            }
        }
        match found.as_slice() {
            [only] => Some(only),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(title: &str, year: i32, episodes: u32) -> Work {
        Work {
            titles: vec![title.to_owned()],
            year: Some(year),
            format: Some(Format::Series),
            episodes: Some(episodes),
        }
    }

    fn odb(title: &str, synonyms: &[&str], mal_id: u32, year: i32, episodes: u32) -> OdbEntry {
        OdbEntry {
            mal_id: Some(mal_id),
            anilist_id: None,
            anidb_id: None,
            title: title.to_owned(),
            synonyms: synonyms.iter().map(|title| (*title).to_owned()).collect(),
            kind: "TV".to_owned(),
            episodes: Some(episodes),
            year: Some(year),
            season: None,
            related: Vec::new(),
        }
    }

    #[test]
    fn a_page_is_the_same_work_only_when_everything_agrees() {
        let quartz = work("Quartz Harbor", 2021, 12);
        assert!(quartz.is(&work("QUARTZ  HARBOR!", 2021, 12)));
        for other in [
            // The same title another year, another length, a season, or only alike.
            work("Quartz Harbor", 2022, 12),
            work("Quartz Harbor", 2021, 24),
            work("Quartz Harbor 2", 2021, 12),
            work("Quartz Harbour", 2021, 12),
            work("Quartz", 2021, 12),
            Work {
                format: Some(Format::Film),
                ..quartz.clone()
            },
            // What is not known does not agree.
            Work {
                year: None,
                ..quartz.clone()
            },
            Work {
                format: None,
                ..quartz.clone()
            },
        ] {
            assert!(!quartz.is(&other), "{other:?}");
        }
        // Only the number of episodes may be missing.
        let open = Work {
            episodes: None,
            ..quartz.clone()
        };
        assert!(quartz.is(&open) && open.is(&quartz));
        // Any title of one can be any title of the other.
        let named = Work {
            titles: vec!["Le Port de Quartz".into(), "Quartz Harbor".into()],
            ..quartz
        };
        assert!(quartz.is(&named));
    }

    #[test]
    fn a_title_in_another_script_is_not_compared_by_what_is_left_of_it() {
        // Normalised, both would be "2".
        assert!(!work("石英港 2", 2021, 12).is(&work("別の港 2", 2021, 12)));
        assert!(!work("石英 TV", 2021, 12).is(&work("TV", 2021, 12)));
        let mixed = Work {
            titles: vec![
                "石英港".into(),
                "Quartz Harbor".into(),
                "quartz harbor".into(),
            ],
            ..work("", 2021, 12)
        };
        assert_eq!(mixed.searches(), ["Quartz Harbor"]);
        // An accent is not another script.
        assert!(work("Élégie", 2021, 12).is(&work("Elegie", 2021, 12)));
    }

    #[test]
    fn a_work_is_found_in_the_database_only_when_it_is_the_only_one() {
        let base = OfflineDb::from_entries(vec![
            odb("Quartz Harbor", &["Port de Quartz"], 1, 2021, 12),
            odb("Quartz Harbor 2nd Season", &["Quartz Harbor"], 2, 2023, 12),
            odb("Twin Lanterns", &[], 3, 2020, 12),
            odb("Twin Lanterns", &[], 4, 2020, 12),
        ]);
        let works = Works::new(&base);
        let find = |work: &Work| works.find(work).and_then(|entry| entry.mal_id);
        assert_eq!(find(&work("Quartz Harbor", 2021, 12)), Some(1));
        // The other season has this title too, but not this year.
        assert_eq!(find(&work("Quartz Harbor", 2023, 12)), Some(2));
        assert_eq!(find(&work("Quartz Harbor", 2022, 12)), None);
        assert_eq!(find(&work("Twin Lanterns", 2020, 12)), None);
        assert_eq!(find(&work("Unheard Of", 2020, 12)), None);
    }

    #[test]
    fn formats_are_only_the_ones_both_sides_name() {
        assert_eq!(Format::of_nautiljon("Spécial"), Some(Format::Special));
        assert_eq!(Format::of_nautiljon("Inconnu"), None);
        assert_eq!(Format::of_odb("UNKNOWN"), None);
    }
}
