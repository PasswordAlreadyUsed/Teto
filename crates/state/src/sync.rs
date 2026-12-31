//! What a sync of the local list with the connected services does, apart from the entity that
//! runs it.
//!
//! A sync reads the services: each list is downloaded whole, then merged into the local one by
//! `teto_core::domain::sync`, whose rules never lose progress. What the local list then has and a
//! service does not is only reported (`crate::upload::ahead`): the user decides to send it.

use std::collections::{HashMap, HashSet};

use teto_core::data::import::{ImportFormat, LineError, Parsed, matched};
use teto_core::data::watchlist::{Watchlist as Database, WatchlistError};
use teto_core::domain::score::{Latest, Scored};
use teto_core::domain::sync::{Field, merge};
use teto_core::domain::upload::{Problem, Service, is_ours, latest_score};
use teto_core::domain::watchlist::{AnimeIds, Entry, Status};
use teto_core::services::api::Listed;

use crate::upload::Unsent;

/// How a sync went, service by service.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SyncReport {
    pub services: Vec<ServiceReport>,
}

/// What one service brought to the local list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServiceReport {
    pub name: &'static str,
    /// The service, once it can be sent something.
    pub service: Option<Service>,
    /// Why its list could not be read. The local list was then left alone.
    pub error: Option<String>,
    /// The same, when what the service answered says it.
    pub problem: Option<Problem>,
    /// Why its list was not even asked for.
    pub skipped: Option<Skipped>,
    /// How many anime its list holds.
    pub read: usize,
    pub added: Vec<String>,
    pub updated: Vec<SyncChange>,
    /// The titles whose status, score, dates or notes differ there and were kept as they are
    /// here.
    pub kept: Vec<SyncChange>,
    /// Anime the user removed here and nothing changed there since.
    pub left_out: usize,
    /// Titles that could not be read or written, with why.
    pub failed: Vec<(String, SyncRefusal)>,
    /// The titles that could not be told apart from every other anime for sure, on a service
    /// that shares no id with the others. Nothing was done with them.
    pub unrecognized: Vec<String>,
    /// What the local list has and this service does not, for the user to send or not. Empty
    /// unless they allowed uploads to it.
    pub ahead: Vec<Unsent>,
    /// The titles that cannot be sent to it, with why.
    pub unsendable: Vec<(String, Problem)>,
}

/// Why a sync left a service alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skipped {
    /// The user, or a refusal of the service, paused it.
    Paused,
    /// Its list was read not long ago, and it has no API to ask more often.
    Recent,
}

/// The whole list of a service, as it was just read.
#[derive(Default)]
pub(crate) struct Fetched {
    pub parsed: Option<Parsed>,
    /// The anime the service does not let end yet, by what names them there.
    pub airing: HashSet<String>,
    /// The titles its own ids do not tell apart for sure.
    pub unknown: Vec<String>,
    /// The ids found for the pages of a service that shares none with the others.
    pub named: HashMap<String, AnimeIds>,
}

impl From<Listed> for Fetched {
    fn from(listed: Listed) -> Self {
        Self {
            unknown: listed.unknown,
            ..Self::from(listed.parsed)
        }
    }
}

impl From<Parsed> for Fetched {
    fn from(parsed: Parsed) -> Self {
        Self {
            parsed: Some(parsed),
            ..Self::default()
        }
    }
}

/// Why the list of a service could not be read.
#[derive(Debug)]
pub(crate) enum Unread {
    /// In the words of its client.
    Said(String),
    Problem(Problem),
}

/// Why one anime of a service was not taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SyncRefusal {
    /// What the service says of it cannot be read.
    Line(LineError),
    /// The local list did not take it, with why.
    Write(String),
    /// It is not counted the same on both sides.
    Problem(Problem),
}

/// One anime of the report and the fields it is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncChange {
    pub title: String,
    pub fields: Vec<Field>,
    /// The status and episodes seen, before and after.
    pub from: (Status, u32),
    pub to: (Status, u32),
}

impl SyncReport {
    pub fn added(&self) -> usize {
        self.services
            .iter()
            .map(|service| service.added.len())
            .sum()
    }

    pub fn updated(&self) -> usize {
        self.services
            .iter()
            .map(|service| service.updated.len())
            .sum()
    }

    /// How many anime could be sent, over every service.
    pub fn ahead(&self) -> usize {
        self.services
            .iter()
            .map(|service| service.ahead.len())
            .sum()
    }

    /// Takes out the anime that could be sent, to `only` this service when one is given, for the
    /// user agreed to send them.
    pub(crate) fn take_ahead(&mut self, only: Option<Service>) -> Vec<(Service, i64)> {
        self.services
            .iter_mut()
            .filter(|report| only.is_none() || report.service == only)
            .filter_map(|report| Some((report.service?, std::mem::take(&mut report.ahead))))
            .flat_map(|(service, ahead)| {
                ahead
                    .into_iter()
                    .map(move |ahead| (service, ahead.entry_id))
            })
            .collect()
    }

    /// Forgets what could be sent to `service`, which the user no longer allows.
    pub(crate) fn forget_ahead(&mut self, service: Service) {
        for report in &mut self.services {
            if report.service == Some(service) {
                report.ahead.clear();
                report.unsendable.clear();
            }
        }
    }

    /// Whether anything went wrong, on a whole service or one anime.
    pub fn troubled(&self) -> bool {
        self.services.iter().any(|service| {
            let unread = service.error.is_some() || service.problem.is_some();
            unread || !service.failed.is_empty()
        })
    }
}

/// Merges the list of one service into the local one. Blocking.
pub(crate) fn pull(
    list: &mut Database,
    name: &'static str,
    fetched: Fetched,
    complete: &impl Fn(&mut AnimeIds),
) -> Result<ServiceReport, WatchlistError> {
    let Fetched {
        parsed: Some(parsed),
        named,
        unknown,
        ..
    } = fetched
    else {
        return Ok(ServiceReport {
            name,
            ..ServiceReport::default()
        });
    };
    let mut report = ServiceReport {
        name,
        read: parsed.entries.len(),
        failed: parsed
            .refused
            .into_iter()
            .map(|refused| (refused.label, SyncRefusal::Line(refused.reason)))
            .collect(),
        unrecognized: unknown,
        ..ServiceReport::default()
    };
    let mut remote = parsed.entries;
    let local = list.entries()?;
    let service = sender(parsed.format);
    let undated = service.is_some_and(Service::is_unofficial);
    if undated {
        remote = recognized(remote, &local, &named, complete, &mut report.unrecognized);
    }
    for entry in &mut remote {
        complete(&mut entry.ids);
    }
    let places = matched(&remote, &local);
    let known = service.map(|service| list.known(service)).transpose()?;
    let known_of = |entry: &Entry| {
        let known = known.as_ref().and_then(|known| known.get(&entry.id));
        known.copied().unwrap_or_default()
    };
    for (entry, place) in remote.iter_mut().zip(&places) {
        // Our own upload is not a newer change made there: what it left different was already
        // older than the local list.
        if let Some(mine) = place.map(|place| &local[place])
            && is_ours(known_of(mine).seen_at, entry.updated_at)
        {
            entry.updated_at = entry.updated_at.min(mine.updated_at);
        }
        // Where an anime cannot be said to be watched again, it stays completed meanwhile: that
        // is no other status than the one here.
        if let Some(mine) = place.map(|place| &local[place])
            && mine.status == Status::Rewatching
            && entry.status == Status::Completed
            && service.is_some_and(|service| !service.has_rewatching())
        {
            entry.status = Status::Rewatching;
            entry.progress = mine.progress;
        }
    }
    // Still to be removed there, as the user asked: it was only read before that was done.
    let leaving: HashSet<String> = match service {
        Some(service) => list
            .removals()?
            .iter()
            .filter(|removal| removal.service == service)
            .filter_map(|removal| service.key(&removal.ids))
            .collect(),
        None => HashSet::new(),
    };
    let leaves = |entry: &Entry| {
        let key = service.and_then(|service| service.key(&entry.ids));
        key.is_some_and(|key| leaving.contains(&key))
    };
    let mut writes: Vec<Entry> = Vec::new();
    let mut taken = std::collections::HashSet::new();
    for (entry, place) in remote.iter().zip(places) {
        let Some(place) = place else {
            if leaves(entry)
                || list
                    .removed_at(&entry.ids)?
                    .is_some_and(|at| entry.updated_at <= at)
            {
                report.left_out += 1;
                continue;
            }
            writes.push(entry.clone());
            continue;
        };
        // An entry typed by hand has only its title to go by, which is not enough to know
        // which page it is on a site.
        if undated && !local[place].ids.same_anime(&entry.ids) {
            report.unrecognized.push(entry.title.clone());
            continue;
        }
        // Two anime of the service on one entry here: the first is merged, the other is not
        // allowed to overwrite it.
        if !taken.insert(place) {
            continue;
        }
        let score = service.map_or(Latest::Unsure, |service| {
            latest_score(service, &local[place], entry, known_of(&local[place]))
        });
        let mine = &local[place];
        let merged = match undated {
            true => merge(mine, &only_missing(mine, entry), score),
            false => merge(mine, entry, score),
        };
        if undated && let Some((here, there)) = lengths(mine, entry) {
            // Numbered another way there: what it says of the episodes is about something else.
            if merged.changed.iter().any(|field| *field != Field::Details) {
                let problem = Problem::Length { here, there };
                let refusal = SyncRefusal::Problem(problem);
                report.failed.push((mine.title.clone(), refusal));
            }
            let mut named = mine.clone();
            named.ids.completed_by(&entry.ids);
            if named != *mine {
                writes.push(named);
            }
            continue;
        }
        let change = |fields: Vec<Field>| SyncChange {
            title: local[place].title.clone(),
            fields,
            from: (local[place].status, local[place].progress),
            to: (merged.entry.status, merged.entry.progress),
        };
        if !merged.kept.is_empty() {
            report.kept.push(change(merged.kept.clone()));
        }
        // Ids and lengths filled in are saved but not worth a line of the report.
        if merged.changed.iter().any(|field| *field != Field::Details) {
            report.updated.push(change(merged.changed.clone()));
        }
        if !merged.changed.is_empty() {
            writes.push(merged.entry);
        }
    }
    let new: Vec<bool> = writes.iter().map(|entry| entry.id == 0).collect();
    for ((title, written), new) in list.import(writes)?.into_iter().zip(new) {
        match written {
            Ok(()) if new => report.added.push(title),
            Ok(()) => {}
            Err(error) => {
                report.updated.retain(|change| change.title != title);
                report
                    .failed
                    .push((title, SyncRefusal::Write(error.to_string())));
            }
        }
    }
    // Kept for a service without scores too: it says which anime were there.
    if let Some(service) = service.filter(|service| !service.is_unofficial()) {
        // Read again: the anime just added have their place too.
        let local = list.entries()?;
        let looks: Vec<(i64, Scored)> = remote
            .iter()
            .zip(matched(&remote, &local))
            .filter_map(|(entry, place)| {
                let its = Scored {
                    score: entry.score,
                    at: 0,
                    entry_at: entry.updated_at,
                };
                Some((local[place?].id, its))
            })
            .collect();
        list.see_scores(service, &looks)?;
    }
    Ok(report)
}

/// The entries of a service that only knows its own pages, with the ids of the anime they are:
/// the ones of the entry here that has the page, or else the ones found for it. The others are
/// named in `unknown` and left out, as is a page of an anime that has another one here.
fn recognized(
    remote: Vec<Entry>,
    local: &[Entry],
    named: &HashMap<String, AnimeIds>,
    complete: &impl Fn(&mut AnimeIds),
    unknown: &mut Vec<String>,
) -> Vec<Entry> {
    let pages: HashMap<&str, &AnimeIds> = local
        .iter()
        .filter_map(|entry| Some((entry.ids.nautiljon.as_deref()?, &entry.ids)))
        .collect();
    let ids: HashSet<(Option<u32>, Option<u32>)> = local
        .iter()
        .filter(|entry| entry.ids.nautiljon.is_some())
        .flat_map(|entry| [(entry.ids.mal, None), (None, entry.ids.anilist)])
        .filter(|ids| *ids != (None, None))
        .collect();
    let mut kept = Vec::with_capacity(remote.len());
    for mut entry in remote {
        let page = entry.ids.nautiljon.clone().unwrap_or_default();
        if let Some(known) = pages.get(page.as_str()) {
            entry.ids.completed_by(known);
        } else if let Some(found) = named.get(&page) {
            entry.ids.completed_by(found);
            complete(&mut entry.ids);
            let taken = [(entry.ids.mal, None), (None, entry.ids.anilist)];
            if taken.iter().any(|id| ids.contains(id)) {
                unknown.push(entry.title);
                continue;
            }
        } else {
            unknown.push(entry.title);
            continue;
        }
        kept.push(entry);
    }
    kept
}

/// What a service that does not date its entries may bring: its dates only where there is none
/// here, and an end only with an anime that is over.
fn only_missing(mine: &Entry, its: &Entry) -> Entry {
    let over = its.status == Status::Completed;
    Entry {
        started_on: its.started_on.filter(|_| mine.started_on.is_none()),
        finished_on: its
            .finished_on
            .filter(|_| mine.finished_on.is_none() && over),
        ..its.clone()
    }
}

/// How many episodes each side counts, when both know and do not agree.
fn lengths(mine: &Entry, its: &Entry) -> Option<(u32, u32)> {
    mine.total
        .zip(its.total)
        .filter(|(here, there)| here != there)
}

/// The service whose list this format is, when it can be sent something.
fn sender(format: ImportFormat) -> Option<Service> {
    match format {
        ImportFormat::MyAnimeList => Some(Service::MyAnimeList),
        ImportFormat::AniList => Some(Service::AniList),
        ImportFormat::Nautiljon => Some(Service::Nautiljon),
        ImportFormat::Account(service) => Some(service),
        ImportFormat::Csv | ImportFormat::Json | ImportFormat::Sqlite => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teto_core::domain::upload::ByHand;

    fn anime(mal: u32, progress: u32, updated_at: i64) -> Entry {
        Entry {
            title: format!("Show {mal}"),
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            status: Status::Watching,
            progress,
            total: Some(12),
            updated_at,
            ..Entry::default()
        }
    }

    fn answer(entries: Vec<Entry>) -> Fetched {
        Fetched::from(Parsed {
            format: ImportFormat::MyAnimeList,
            entries,
            refused: Vec::new(),
        })
    }

    #[test]
    fn an_anime_watched_again_stays_so_where_a_service_only_calls_it_completed() {
        let folder = std::env::temp_dir().join(format!("teto-again-{}", std::process::id()));
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        let again = Entry {
            status: Status::Rewatching,
            rewatches: 1,
            ..anime(1, 3, 5)
        };
        list.import(vec![again]).expect("local list");
        let there = Entry {
            status: Status::Completed,
            ..anime(1, 12, i64::MAX / 2)
        };
        let read = Fetched {
            unknown: vec!["Two anime there".to_owned()],
            ..Fetched::from(Parsed {
                format: ImportFormat::Account(Service::Annict),
                entries: vec![there],
                refused: Vec::new(),
            })
        };
        let report = pull(&mut list, "Annict", read, &|_| {}).expect("pulled");
        let entry = &list.entries().expect("entries")[0];
        assert_eq!((entry.status, entry.progress), (Status::Rewatching, 3));
        assert!(report.updated.is_empty() && report.kept.is_empty());
        assert_eq!(report.unrecognized, ["Two anime there"]);
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_pull_adds_advances_and_never_moves_anything_back() {
        let folder = std::env::temp_dir().join(format!("teto-sync-{}", std::process::id()));
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        list.import(vec![anime(1, 3, 5), anime(2, 9, 5), anime(3, 1, 5)])
            .expect("local list");
        let gone = list.entries().expect("entries")[2].clone();
        list.remove(gone.id).expect("removed");

        let service = || {
            answer(vec![
                anime(1, 7, 1),
                anime(2, 4, 99),
                anime(3, 1, 5),
                anime(4, 2, 1),
            ])
        };
        let report = pull(&mut list, "Service", service(), &|_| {}).expect("pulled");
        assert_eq!(report.added, ["Show 4"]);
        assert_eq!(report.updated.len(), 1);
        assert_eq!(report.updated[0].title, "Show 1");
        assert_eq!((report.updated[0].from.1, report.updated[0].to.1), (3, 7));
        // Removed here and untouched there since: it stays out.
        assert_eq!(report.left_out, 1);
        let progress: Vec<u32> = list
            .entries()
            .expect("entries")
            .iter()
            .map(|entry| entry.progress)
            .collect();
        assert_eq!(progress, [7, 9, 2]);

        // The same answer again changes nothing.
        let again = pull(&mut list, "Service", service(), &|_| {}).expect("pulled");
        assert!(again.added.is_empty() && again.updated.is_empty());

        // Watched there after it was removed here: it comes back.
        let later = answer(vec![anime(3, 2, i64::MAX / 2)]);
        let back = pull(&mut list, "Service", later, &|_| {}).expect("pulled");
        assert_eq!(back.added, ["Show 3"]);
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_site_that_shares_no_id_brings_only_what_is_known_for_sure() {
        let folder = std::env::temp_dir().join(format!("teto-sync-site-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        let day = |text: &str| text.parse().ok();
        let local = |mal: u32, page: Option<&str>| {
            let mut entry = anime(mal, 3, 5);
            entry.ids.nautiljon = page.map(str::to_owned);
            entry
        };
        let dated = Entry {
            started_on: day("2026-02-01"),
            ..local(1, Some("one"))
        };
        let by_hand = Entry {
            ids: AnimeIds::default(),
            ..local(6, None)
        };
        list.import(vec![
            dated,
            local(2, None),
            local(3, None),
            local(4, Some("four")),
            by_hand,
            local(7, None),
        ])
        .expect("local list");
        let gone = list.entries().expect("entries").pop().expect("last");
        list.remove(gone.id).expect("removed");

        let there = |page: &str, title: &str, progress: u32| Entry {
            title: title.to_owned(),
            ids: AnimeIds {
                nautiljon: Some(page.to_owned()),
                ..AnimeIds::default()
            },
            status: Status::Watching,
            progress,
            total: Some(12),
            started_on: day("2026-01-01"),
            ..Entry::default()
        };
        let whole = || {
            let named = [("two", 2), ("three", 3), ("other+four", 4), ("five", 5)];
            let named = named.into_iter().chain([("six", 6), ("seven", 7)]);
            Fetched {
                parsed: Some(Parsed {
                    format: ImportFormat::Nautiljon,
                    entries: vec![
                        there("one", "One", 5),
                        there("two", "Two", 1),
                        // The whole show there, one season of it here.
                        Entry {
                            total: Some(24),
                            ..there("three", "Three", 20)
                        },
                        // Another page of an anime that has one.
                        there("other+four", "Four", 9),
                        there("five", "Five", 2),
                        // The entry here has only a title.
                        there("six", "Show 6", 9),
                        there("seven", "Seven", 9),
                        there("eight", "Show 1", 9),
                    ],
                    refused: Vec::new(),
                }),
                named: named
                    .map(|(page, mal)| {
                        let ids = AnimeIds {
                            mal: Some(mal),
                            ..AnimeIds::default()
                        };
                        (page.to_owned(), ids)
                    })
                    .collect(),
                ..Fetched::default()
            }
        };
        let report = pull(&mut list, "Site", whole(), &|_| {}).expect("pulled");
        assert_eq!(report.unrecognized, ["Four", "Show 1", "Show 6"]);
        assert_eq!(report.added, ["Five"]);
        // Removed here: a list that dates nothing cannot say it was watched again.
        assert_eq!(report.left_out, 1);
        let length = SyncRefusal::Problem(Problem::Length {
            here: 12,
            there: 24,
        });
        assert_eq!(report.failed, [("Show 3".to_owned(), length)]);

        let entries = list.entries().expect("entries");
        let of = |mal: u32| {
            let found = entries.iter().find(|entry| entry.ids.mal == Some(mal));
            found.expect("entry").clone()
        };
        // Moved forward, with the date the user set here.
        assert_eq!((of(1).progress, of(1).started_on), (5, day("2026-02-01")));
        // Not moved back, and dated where nothing was.
        assert_eq!((of(2).progress, of(2).started_on), (3, day("2026-01-01")));
        assert_eq!(of(2).ids.nautiljon.as_deref(), Some("two"));
        assert_eq!((of(3).progress, of(3).started_on), (3, None));
        assert_eq!(of(3).ids.nautiljon.as_deref(), Some("three"));
        assert_eq!((of(4).progress, of(5).progress), (3, 2));

        let again = pull(&mut list, "Site", whole(), &|_| {}).expect("pulled");
        assert!(again.added.is_empty() && again.updated.is_empty());
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_score_my_anime_list_rounded_does_not_come_back_over_the_exact_one() {
        let folder = std::env::temp_dir().join(format!("teto-sync-score-{}", std::process::id()));
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        let scored = |score, updated_at| Entry {
            score: Some(score),
            ..anime(1, 3, updated_at)
        };
        list.import(vec![scored(85, 5)]).expect("local list");
        let score = |list: &Database| list.entries().expect("entries")[0].score;
        // Newer there, since that is where our own upload just went.
        pull(&mut list, "Service", answer(vec![scored(90, 9)]), &|_| {}).expect("pulled");
        assert_eq!(score(&list), Some(85));
        // A score that is really another one is still taken.
        pull(&mut list, "Service", answer(vec![scored(60, 9)]), &|_| {}).expect("pulled");
        assert_eq!(score(&list), Some(60));
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn our_own_upload_does_not_make_what_it_left_there_the_newest() {
        let folder = std::env::temp_dir().join(format!("teto-sync-own-{}", std::process::id()));
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        let scored = |score, updated_at| Entry {
            score: Some(score),
            ..anime(1, 4, updated_at)
        };
        list.import(vec![scored(80, 10_000)]).expect("local list");
        let id = list.entries().expect("entries")[0].id;
        // An episode went there, and the other score it has was left alone.
        list.queue_upload(Service::MyAnimeList, id, ByHand::default())
            .expect("queued");
        let upload = list.next_upload(Service::MyAnimeList).expect("queue");
        list.upload_done(&upload.expect("queued"), Some(90_000))
            .expect("done");
        let score = |list: &Database| list.entries().expect("entries")[0].score;
        let there = |at| answer(vec![scored(50, at)]);
        let report = pull(&mut list, "Service", there(90_000), &|_| {}).expect("pulled");
        assert_eq!((score(&list), report.kept.len()), (Some(80), 1));
        // Changed there since: it is the newest.
        pull(&mut list, "Service", there(99_000), &|_| {}).expect("pulled");
        assert_eq!(score(&list), Some(50));
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn two_anime_of_a_service_on_one_entry_do_not_fight_over_it() {
        let folder = std::env::temp_dir().join(format!("teto-sync-twice-{}", std::process::id()));
        let mut list = Database::open(&folder.join("list.db")).expect("database");
        // An entry typed by hand, with no id: both seasons have its title.
        let by_hand = Entry {
            ids: AnimeIds::default(),
            ..anime(1, 2, 5)
        };
        list.import(vec![by_hand]).expect("local list");
        let second = Entry {
            title: "Show 1".to_owned(),
            ..anime(8, 11, 9)
        };
        let report = pull(
            &mut list,
            "Service",
            answer(vec![anime(1, 3, 1), second]),
            &|_| {},
        )
        .expect("pulled");
        assert_eq!(report.updated.len(), 1);
        let entries = list.entries().expect("entries");
        assert_eq!((entries.len(), entries[0].progress), (1, 3));
        assert_eq!(entries[0].ids.mal, Some(1));
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
