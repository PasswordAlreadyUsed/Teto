//! Adding an anime by hand: which one the user means, and what is written for it.
//!
//! The anime is recognized as a detection is, by an exact id or else by a title that can be no
//! other's, from what is on this computer: no service is asked anything. What the user typed is
//! never replaced by what was recognized, but for the spelling of a title: it only fills what
//! they left empty.

use std::sync::Arc;

use jiff::civil::Date;
use teto_core::data::detection_cases::{DetectionCase, DetectionCases, ExpectedIds};
use teto_core::data::import::matched;
use teto_core::data::watchlist::Watchlist as Database;
use teto_core::domain::odb::{OdbEntry, OfflineDb};
use teto_core::domain::typed::{are_halves, named, spelled, title_of_slug};
use teto_core::domain::upload::ByHand;
use teto_core::domain::watchlist::{AnimeIds, Entry, Status};

use super::SaveRefusal;
use crate::detection::entry_of;
use crate::upload::{by_hand, rated};

/// An anime to add, as the user typed it. What is empty was left to the app.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EntryDraft {
    pub title: String,
    pub ids: AnimeIds,
    /// The status the user chose, or `None` when they did not touch it.
    pub status: Option<Status>,
    pub progress: Option<u32>,
    pub total: Option<u32>,
    pub score: Option<u8>,
    pub started_on: Option<Date>,
    pub finished_on: Option<Date>,
    pub notes: String,
}

/// What adding an anime did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Added {
    /// It is in the list now. An anime that was not `recognized` is as the user typed it.
    New { title: String, recognized: bool },
    /// It was in the list under this title, and took what the user typed if that was new.
    Known { title: String, changed: bool },
}

/// What recognizes a typed anime: the offline database, and what the user said of detections.
pub(crate) struct Recognizer {
    pub odb: Option<Arc<OfflineDb>>,
    pub cases: Arc<DetectionCases>,
}

/// What is known of a recognized anime.
#[derive(Default)]
struct Recognized {
    title: String,
    /// The title the user typed, as the database spells it.
    spelled: Option<String>,
    ids: AnimeIds,
    total: Option<u32>,
}

impl From<&OdbEntry> for Recognized {
    fn from(entry: &OdbEntry) -> Self {
        Self {
            title: entry.title.clone(),
            spelled: None,
            ids: AnimeIds {
                mal: entry.mal_id,
                anilist: entry.anilist_id,
                anidb: entry.anidb_id,
                nautiljon: None,
            },
            total: entry.episodes.filter(|count| *count > 0),
        }
    }
}

impl Recognizer {
    /// The anime `draft` names. The ids decide when there are some; then the title, and last the
    /// Nautiljon page. `None` when nothing is sure.
    fn recognize(&self, draft: &EntryDraft) -> Result<Option<Recognized>, SaveRefusal> {
        let AnimeIds {
            mal,
            anilist,
            nautiljon,
            ..
        } = &draft.ids;
        if mal.is_some() || anilist.is_some() {
            return self.by_ids(*mal, *anilist);
        }
        let titled = self.by_title(&draft.title);
        Ok(titled.or_else(|| self.by_page(nautiljon.as_deref()?)))
    }

    fn by_ids(
        &self,
        mal: Option<u32>,
        anilist: Option<u32>,
    ) -> Result<Option<Recognized>, SaveRefusal> {
        let Some(odb) = self.odb.as_deref() else {
            return Ok(None);
        };
        let found = [
            mal.and_then(|id| odb.by_mal_id(id)),
            anilist.and_then(|id| odb.by_anilist_id(id)),
        ];
        let other = |typed: Option<u32>, known: Option<u32>| {
            typed
                .zip(known)
                .is_some_and(|(typed, known)| typed != known)
        };
        let differs = found
            .iter()
            .flatten()
            .any(|entry| other(mal, entry.mal_id) || other(anilist, entry.anilist_id));
        match found {
            _ if differs => Err(SaveRefusal::TwoAnime),
            [Some(a), Some(b)] if !std::ptr::eq(a, b) => match are_halves(a, b) {
                true => Ok(Some(Recognized {
                    ids: AnimeIds {
                        anilist,
                        ..Recognized::from(a).ids
                    },
                    ..Recognized::from(a)
                })),
                false => Err(SaveRefusal::TwoAnime),
            },
            [a, b] => Ok(a.or(b).map(Recognized::from)),
        }
    }

    /// The anime a title names, as the user corrected it for a detection of that title, or else
    /// as the recognizer is sure of it.
    fn by_title(&self, title: &str) -> Option<Recognized> {
        if title.trim().is_empty() {
            return None;
        }
        // A correction of a later episode may be about another part of the show.
        let corrected = [false, true].into_iter().find_map(|movie| {
            let case = self.cases.correction_for(title, 1, 1, movie)?;
            (case.episode == 1)
                .then(|| self.as_labelled(case))
                .flatten()
        });
        let found = || {
            named(self.odb.as_deref()?, title).map(|entry| Recognized {
                spelled: spelled(&entry, title).map(str::to_owned),
                ..Recognized::from(&entry)
            })
        };
        corrected.or_else(found)
    }

    /// The anime of a Nautiljon page: the one the user gave or confirmed that page for, or else
    /// the one its slug names, read as a title.
    fn by_page(&self, slug: &str) -> Option<Recognized> {
        let labelled = self.cases.cases.iter();
        let labelled = labelled
            .filter(|case| case.expected.nautiljon_slug.as_deref() == Some(slug))
            .max_by_key(|case| case.labeled_at_unix);
        labelled
            .and_then(|case| self.as_labelled(case))
            .or_else(|| self.by_title(&title_of_slug(slug)))
    }

    /// The anime the user said a detection is.
    fn as_labelled(&self, case: &DetectionCase) -> Option<Recognized> {
        let ExpectedIds {
            mal_id, anilist_id, ..
        } = case.expected;
        let odb = self.odb.as_deref()?;
        entry_of(odb, mal_id, anilist_id, None).map(Recognized::from)
    }
}

/// The entry to send after an anime was added or completed, with what the user decided of it.
type Changed = Option<(Entry, ByHand)>;

/// Files what the user typed: on the entry of that anime when the list has one, else on a new
/// one. Blocking.
pub(super) fn add(
    list: &mut Database,
    draft: EntryDraft,
    recognizer: &Recognizer,
    complete: &impl Fn(&mut AnimeIds),
) -> Result<(Added, Changed), SaveRefusal> {
    let draft = EntryDraft {
        title: draft.title.trim().to_owned(),
        ..draft
    };
    if draft.title.is_empty() && draft.ids.is_empty() {
        return Err(SaveRefusal::Nameless);
    }
    let found = recognizer.recognize(&draft)?;
    let recognized = found.is_some();
    let found = found.unwrap_or_default();
    let mut ids = draft.ids.clone();
    ids.completed_by(&found.ids);
    complete(&mut ids);

    if let Some(known) = known(list, [&draft.title, &found.title], &ids, complete)? {
        let next = rated(Some(&known), draft.over(known.clone()));
        let next = next.dated(Some(&known), crate::today());
        if next == known {
            let title = known.title;
            let changed = false;
            return Ok((Added::Known { title, changed }, None));
        }
        let saved = list.save(next)?;
        let title = saved.title.clone();
        let hand = by_hand(Some(&known), &saved);
        let changed = true;
        return Ok((
            Added::Known { title, changed },
            hand.map(|hand| (saved, hand)),
        ));
    }

    let title = match draft.title.is_empty() {
        true => found.title,
        false => found.spelled.unwrap_or_else(|| draft.title.clone()),
    };
    if title.is_empty() {
        return Err(SaveRefusal::Untitled);
    }
    let blank = Entry {
        title,
        total: found.total,
        ..Entry::default()
    };
    let entry = Entry {
        ids,
        ..draft.over(blank)
    };
    let saved = list.save(rated(None, entry).dated(None, crate::today()))?;
    let title = saved.title.clone();
    let hand = by_hand(None, &saved);
    Ok((
        Added::New { title, recognized },
        hand.map(|hand| (saved, hand)),
    ))
}

impl EntryDraft {
    /// `entry` with what the user typed or chose, and nothing cleared by what they left empty.
    /// Its title stays: the one they typed only said which anime they meant.
    fn over(self, entry: Entry) -> Entry {
        let mut ids = self.ids;
        ids.completed_by(&entry.ids);
        Entry {
            ids,
            status: self.status.unwrap_or(entry.status),
            progress: self.progress.unwrap_or(entry.progress),
            total: self.total.or(entry.total),
            score: self.score.or(entry.score),
            started_on: self.started_on.or(entry.started_on),
            finished_on: self.finished_on.or(entry.finished_on),
            notes: match self.notes.trim().is_empty() {
                true => entry.notes,
                false => self.notes,
            },
            ..entry
        }
    }
}

/// The entry of the list that is this anime: by its ids, or by one of its `titles` when it was
/// filed with no id.
fn known(
    list: &Database,
    titles: [&String; 2],
    ids: &AnimeIds,
    complete: &impl Fn(&mut AnimeIds),
) -> Result<Option<Entry>, SaveRefusal> {
    let entries = list.entries()?;
    let mut whole = entries.clone();
    for entry in &mut whole {
        complete(&mut entry.ids);
    }
    let named = titles.into_iter().filter(|title| !title.is_empty());
    let mut meant: Vec<Entry> = named
        .map(|title| Entry {
            title: title.clone(),
            ids: ids.clone(),
            ..Entry::default()
        })
        .collect();
    if meant.is_empty() {
        meant.push(Entry {
            ids: ids.clone(),
            ..Entry::default()
        });
    }
    let place = matched(&meant, &whole).into_iter().flatten().next();
    Ok(place.map(|place| entries[place].clone()))
}

#[cfg(test)]
mod tests {
    use teto_core::data::detection_cases::{RetainedIds, VERDICT_WRONG, case_key};

    use super::*;

    fn odb() -> OfflineDb {
        let entry = |mal: u32, title: &str, synonym: &str| OdbEntry {
            mal_id: Some(mal),
            anilist_id: Some(mal + 100),
            anidb_id: None,
            title: title.to_owned(),
            synonyms: vec![synonym.to_owned()],
            kind: "TV".to_owned(),
            episodes: Some(12),
            year: None,
            season: None,
            related: Vec::new(),
        };
        OfflineDb::from_entries(vec![
            entry(1, "Umi no Tabi", "Sea Voyagers"),
            entry(2, "Kaze no Uta", "Wind Song"),
            entry(3, "Hoshi no Machi", "Star Town"),
        ])
    }

    struct Bench {
        list: Database,
        recognizer: Recognizer,
        folder: std::path::PathBuf,
    }

    impl Drop for Bench {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }

    impl Bench {
        fn new(name: &str) -> Self {
            let folder =
                std::env::temp_dir().join(format!("teto-draft-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            Self {
                list: Database::open(&folder.join("list.db")).expect("database"),
                recognizer: Recognizer {
                    odb: Some(Arc::new(odb())),
                    cases: Arc::default(),
                },
                folder,
            }
        }

        fn add(&mut self, draft: EntryDraft) -> Result<Added, SaveRefusal> {
            let odb = self.recognizer.odb.clone().expect("database");
            let complete = move |ids: &mut AnimeIds| {
                if let Some(found) = entry_of(&odb, ids.mal, ids.anilist, None) {
                    ids.completed_by(&Recognized::from(found).ids);
                }
            };
            add(&mut self.list, draft, &self.recognizer, &complete).map(|(added, _)| added)
        }

        fn entries(&self) -> Vec<Entry> {
            self.list.entries().expect("entries")
        }
    }

    fn titled(title: &str) -> EntryDraft {
        EntryDraft {
            title: title.to_owned(),
            ..EntryDraft::default()
        }
    }

    fn numbered(mal: Option<u32>, anilist: Option<u32>, page: Option<&str>) -> EntryDraft {
        EntryDraft {
            ids: AnimeIds {
                mal,
                anilist,
                anidb: None,
                nautiljon: page.map(str::to_owned),
            },
            ..EntryDraft::default()
        }
    }

    #[test]
    fn an_id_a_title_or_a_page_is_enough_and_fills_the_rest() {
        for (name, draft, title) in [
            ("mal", numbered(Some(1), None, None), "Umi no Tabi"),
            ("anilist", numbered(None, Some(101), None), "Umi no Tabi"),
            (
                "page",
                numbered(None, None, Some("sea+voyagers")),
                "Umi no Tabi",
            ),
            ("title", titled(" sea voyagers "), "Sea Voyagers"),
        ] {
            let mut bench = Bench::new(name);
            let recognized = true;
            let added = Added::New {
                title: title.to_owned(),
                recognized,
            };
            assert_eq!(bench.add(draft), Ok(added), "{name}");
            let entry = &bench.entries()[0];
            assert_eq!((entry.ids.mal, entry.ids.anilist), (Some(1), Some(101)));
            assert_eq!((entry.status, entry.total), (Status::Planned, Some(12)));
        }
        // What was typed is not replaced, and the ids win over the title.
        let mut bench = Bench::new("typed");
        let typed = EntryDraft {
            title: "Wind Song".to_owned(),
            total: Some(24),
            ..numbered(Some(1), None, None)
        };
        bench.add(typed).expect("added");
        let entry = &bench.entries()[0];
        assert_eq!((entry.title.as_str(), entry.total), ("Wind Song", Some(24)));
        assert_eq!(entry.ids.anilist, Some(101));
    }

    #[test]
    fn what_names_no_anime_or_two_is_refused_and_an_unknown_title_kept_as_typed() {
        let mut bench = Bench::new("refused");
        let nothing = EntryDraft {
            notes: "a note".to_owned(),
            ..titled("  ")
        };
        for (draft, refusal) in [
            (nothing, SaveRefusal::Nameless),
            (numbered(Some(1), Some(102), None), SaveRefusal::TwoAnime),
            (numbered(Some(1), Some(999), None), SaveRefusal::TwoAnime),
            (numbered(Some(999), None, None), SaveRefusal::Untitled),
            (numbered(None, None, Some("unheard")), SaveRefusal::Untitled),
        ] {
            assert_eq!(bench.add(draft), Err(refusal));
        }
        assert!(bench.entries().is_empty());

        let added = Added::New {
            title: "Unheard Of".to_owned(),
            recognized: false,
        };
        assert_eq!(bench.add(titled("Unheard Of")), Ok(added));
        assert!(bench.entries()[0].ids.is_empty());
    }

    #[test]
    fn an_anime_already_there_takes_only_what_was_typed() {
        let mut bench = Bench::new("known");
        let mut watching = numbered(Some(1), None, None);
        watching.status = Some(Status::Watching);
        watching.progress = Some(5);
        watching.score = Some(80);
        watching.notes = "good".to_owned();
        bench.add(watching).expect("added");
        let before = bench.entries()[0].clone();

        // By another of its names: nothing was typed about it, so nothing moves.
        let known = |changed| Added::Known {
            title: "Umi no Tabi".to_owned(),
            changed,
        };
        assert_eq!(bench.add(titled("Sea Voyagers")), Ok(known(false)));
        assert_eq!(bench.entries(), std::slice::from_ref(&before));

        let more = EntryDraft {
            progress: Some(6),
            ..numbered(None, Some(101), Some("umi+no+tabi"))
        };
        assert_eq!(bench.add(more), Ok(known(true)));
        let after = bench.entries().remove(0);
        let expected = Entry {
            progress: 6,
            ids: AnimeIds {
                nautiljon: Some("umi+no+tabi".to_owned()),
                ..before.ids.clone()
            },
            updated_at: after.updated_at,
            ..before
        };
        assert_eq!((bench.entries().len(), &after), (1, &expected));

        // An entry with no id is found again by its title, whichever name was typed.
        bench
            .list
            .save(Entry {
                title: "Star Town".to_owned(),
                ..Entry::default()
            })
            .expect("saved");
        for name in ["star town", "Hoshi no Machi"] {
            let mut draft = titled(name);
            draft.ids.mal = Some(3);
            let _ = bench.add(draft);
        }
        assert_eq!(bench.entries().len(), 2);
    }

    #[test]
    fn what_the_user_said_of_a_detection_of_that_title_counts() {
        let mut bench = Bench::new("corrected");
        let mut cases = DetectionCases::default();
        let case = |series: &str, episode: u32, mal: u32| DetectionCase {
            key: case_key(series, 1, episode, false),
            series: series.to_owned(),
            season: 1,
            episode,
            kind: "episode".to_owned(),
            year: None,
            episode_title: None,
            jellyfin_anilist_id: None,
            jellyfin_anidb_id: None,
            retained: RetainedIds::default(),
            verdict: VERDICT_WRONG.to_owned(),
            expected: ExpectedIds {
                mal_id: Some(mal),
                nautiljon_slug: Some(format!("page+{mal}")),
                ..ExpectedIds::default()
            },
            labeled_at_unix: 1,
        };
        cases.record(case("La Mer", 1, 1));
        // Another part of the show starts there: it says nothing of the title.
        cases.record(case("Le Vent", 13, 2));
        bench.recognizer.cases = Arc::new(cases);
        bench.add(titled("La Mer")).expect("added");
        bench.add(titled("Le Vent")).expect("added");
        bench
            .add(numbered(None, None, Some("page+2")))
            .expect("added");
        let ids: Vec<_> = bench
            .entries()
            .into_iter()
            .map(|entry| (entry.title, entry.ids.mal))
            .collect();
        let expected = [
            ("Kaze no Uta", Some(2)),
            ("La Mer", Some(1)),
            ("Le Vent", None),
        ];
        assert_eq!(ids, expected.map(|(title, mal)| (title.to_owned(), mal)));
    }
}
