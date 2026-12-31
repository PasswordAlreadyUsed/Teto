//! Annict, by its public API (<https://docs.annict.com>), with a token its user makes for this
//! program in the settings of the account.
//!
//! It keeps a status for an anime, and one record for each episode seen; no score out of ten, no
//! dates and no count of rewatches. The episode reached is the last one with a record. Its own
//! number of episodes is only how many are entered so far, so it is never taken for a length.
//!
//! Each record shows in the activity of the account: an anime completed all at once only gets its
//! status, and a long way to catch up only its last episode.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::Duration;

use serde_json::{Value, json};

use crate::data::import::LineError;
use crate::domain::sync::Field;
use crate::domain::upload::{Answer, Change, Found, Problem, Service, There};
use crate::domain::watchlist::{AnimeIds, Entry, Status};
use crate::services::api::{
    Api, Describe, Key, Line, Listed, Manner, USER_AGENT, listed, moment, no_renewal, number,
    positive,
};
use crate::services::crosswalk::Ids;
use crate::services::limit::Limiter;
use crate::services::upload::{Failure, Job, ListWriter};

/// Where its user makes one.
pub const TOKEN_PAGE: &str = "https://annict.com/settings/apps";

const BASE: &str = "https://api.annict.com";
const PATH: &str = "/graphql";
/// It announces no limit.
static LIMITER: Limiter = Limiter::new(Duration::from_millis(1500), Some(30));
const PAGES: usize = 200;
/// The episodes of the longest anime, in one answer.
const EPISODES: u32 = 3000;
/// How many episodes are recorded one by one.
const ONE_BY_ONE: usize = 25;
/// How many anime of the list have their episodes asked for, to know how far they are.
const LOOKED_AT: usize = 20;

const NAME: &str = "query{viewer{username}}";
const LIST: &str = "query($after:String){viewer{libraryEntries(first:50,after:$after,states:[WANNA_WATCH,WATCHING,WATCHED,ON_HOLD,STOP_WATCHING]){pageInfo{hasNextPage endCursor}nodes{status{state createdAt}nextEpisode{number}work{annictId malAnimeId title noEpisodes episodes(first:1,orderBy:{field:SORT_NUMBER,direction:ASC}){nodes{number}}}}}}}";
const WORK: &str = "query($id:[Int!],$episodes:Int!){viewer{username}searchWorks(annictIds:$id,first:1){nodes{id annictId noEpisodes viewerStatusState episodes(first:$episodes,orderBy:{field:SORT_NUMBER,direction:ASC}){nodes{id viewerDidTrack}}}}}";
const STATUS: &str = "mutation($work:ID!,$state:StatusState!){updateStatus(input:{workId:$work,state:$state}){work{annictId}}}";
const RECORD: &str = "mutation($episode:ID!){createRecord(input:{episodeId:$episode,shareTwitter:false,shareFacebook:false}){record{id}}}";

pub struct Account {
    api: Api,
    /// Annict's id of each anime, by MyAnimeList id.
    ids: Ids,
    /// The anime the last `find` saw.
    seen: RefCell<Option<Work>>,
}

/// An anime as Annict has it, with where the account is in it.
#[derive(Clone)]
struct Work {
    id: String,
    status: Option<Status>,
    /// The id of each episode in order, and whether it has a record.
    episodes: Vec<(String, bool)>,
}

impl Work {
    /// The place of the last episode seen.
    fn reached(&self) -> usize {
        let last = self.episodes.iter().rposition(|(_, seen)| *seen);
        last.map_or(0, |place| place + 1)
    }
}

impl Account {
    pub fn new(token: String, ids: Ids) -> Self {
        Self::at(BASE, token, ids, &LIMITER)
    }

    pub(crate) fn at(base: &str, token: String, ids: Ids, limiter: &'static Limiter) -> Self {
        let manner = Manner {
            key: Key::Bearer,
            user_agent: USER_AGENT,
            refusal: |_| None,
        };
        Self {
            api: Api::new(base, manner, token, no_renewal(), limiter),
            ids,
            seen: RefCell::new(None),
        }
    }

    pub fn name(&self) -> Result<String, Failure> {
        let data = self.api.graphql(1, PATH, NAME, json!({}))?;
        let name = data["viewer"]["username"].as_str().ok_or(Problem::SignIn)?;
        Ok(name.to_owned())
    }

    pub fn list(&self, describe: Describe) -> Result<Listed, Failure> {
        let mut entries = Vec::new();
        let mut after = Value::Null;
        for page in 0.. {
            if page == PAGES {
                return Err(Problem::Partial.into());
            }
            let mut data = self.api.graphql(1, PATH, LIST, json!({ "after": after }))?;
            if data["viewer"].is_null() {
                return Err(Problem::SignIn.into());
            }
            let mut found = data["viewer"]["libraryEntries"].take();
            let Value::Array(nodes) = found["nodes"].take() else {
                return Err(Problem::Garbled.into());
            };
            entries.extend(nodes);
            match found["pageInfo"]["hasNextPage"].as_bool() {
                Some(true) => after = found["pageInfo"]["endCursor"].take(),
                Some(false) => break,
                None => return Err(Problem::Garbled.into()),
            }
        }
        let known: HashMap<u32, u32> = self.ids.iter().map(|(mal, id)| (*id, *mal)).collect();
        let mut looked = 0;
        let mut lines = Vec::with_capacity(entries.len());
        for item in &entries {
            let mut line = line(item, &known, describe);
            // Every episode so far has a record: the next one does not say how many that is.
            if let Line::Entry(entry) = &mut line
                && item["nextEpisode"].is_null()
                && item["work"]["noEpisodes"] != true
                && matches!(entry.status, Status::Watching | Status::OnHold)
                && looked < LOOKED_AT
                && let Some(id) = positive(&item["work"]["annictId"])
            {
                looked += 1;
                if let Some(work) = self.work(1, id)? {
                    entry.progress = u32::try_from(work.reached()).unwrap_or(0);
                }
            }
            lines.push(line);
        }
        Ok(listed(Service::Annict, lines.into_iter()))
    }

    fn work(&self, calls: usize, id: u32) -> Result<Option<Work>, Failure> {
        let variables = json!({ "id": [id], "episodes": EPISODES });
        let data = self.api.graphql(calls, PATH, WORK, variables)?;
        if data["viewer"]["username"].as_str().is_none() {
            return Err(Problem::SignIn.into());
        }
        let nodes = data["searchWorks"]["nodes"]
            .as_array()
            .ok_or(Problem::Garbled)?;
        let Some(work) = nodes.first() else {
            return Ok(None);
        };
        if number(&work["annictId"]) != Some(id) {
            return Err(Problem::Garbled.into());
        }
        let episodes = work["episodes"]["nodes"]
            .as_array()
            .ok_or(Problem::Garbled)?;
        Ok(Some(Work {
            id: work["id"].as_str().ok_or(Problem::Garbled)?.to_owned(),
            status: status(&work["viewerStatusState"]).map_err(|_| Problem::Garbled)?,
            episodes: episodes
                .iter()
                .map(|episode| {
                    let id = episode["id"].as_str()?.to_owned();
                    Some((id, episode["viewerDidTrack"].as_bool()?))
                })
                .collect::<Option<_>>()
                .ok_or(Problem::Garbled)?,
        }))
    }

    fn of(&self, job: &Job) -> Result<u32, Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        Ok(*self.ids.get(&mal).ok_or(Problem::Unmatched)?)
    }

    fn set(&self, work: &Work, state: &str) -> Result<(), Failure> {
        let variables = json!({ "work": work.id, "state": state });
        let data = self.api.graphql(1, PATH, STATUS, variables)?;
        match data["updateStatus"]["work"]["annictId"].is_u64() {
            true => Ok(()),
            false => Err(Problem::Garbled.into()),
        }
    }
}

impl ListWriter for Account {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let work = self.work(3, self.of(job)?)?.ok_or(Problem::Unknown)?;
        let there = work.status.map(|status| {
            There::of(Entry {
                status,
                progress: match (status, u32::try_from(work.reached()).unwrap_or(0)) {
                    // There is nothing to record an episode in.
                    _ if work.episodes.is_empty() => job.entry.progress,
                    // Completed says that every episode was seen, with a record or not.
                    (Status::Completed, seen) => seen.max(job.entry.progress),
                    (_, seen) => seen,
                },
                ..Entry::default()
            })
        });
        *self.seen.borrow_mut() = Some(work);
        Ok(Found {
            ids: AnimeIds {
                mal: job.entry.ids.mal,
                ..AnimeIds::default()
            },
            total: None,
            airing: false,
            there,
        })
    }

    /// The status, then the episodes: a try cut short between them is taken up where it was.
    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let work = self.seen.borrow().clone().ok_or(Problem::Garbled)?;
        let state = change.status.map(|status| match status {
            Status::Watching => "WATCHING",
            Status::Completed | Status::Rewatching => "WATCHED",
            Status::OnHold => "ON_HOLD",
            Status::Dropped => "STOP_WATCHING",
            Status::Planned => "WANNA_WATCH",
        });
        if let Some(state) = state {
            self.set(&work, state)?;
        }
        let reached = work.reached();
        let completed = change.status.or(work.status) == Some(Status::Completed);
        let wanted = change.progress.map_or(0, |seen| seen as usize);
        // Episodes it does not have yet cannot be recorded.
        let until = wanted.min(work.episodes.len());
        let gap = until.saturating_sub(reached);
        let recorded = match gap {
            0 => &[],
            _ if completed && (reached == 0 || gap > ONE_BY_ONE) => &[],
            1..=ONE_BY_ONE => &work.episodes[reached..until],
            _ => &work.episodes[until - 1..until],
        };
        for (episode, _) in recorded {
            let variables = json!({ "episode": episode });
            let data = self.api.graphql(1, PATH, RECORD, variables)?;
            if data["createRecord"]["record"]["id"].as_str().is_none() {
                return Err(Problem::Garbled.into());
            }
        }
        let after = self.work(1, self.of(job)?)?.ok_or(Problem::Garbled)?;
        // A completed anime is one whatever it has records of, and the last episodes may not be
        // entered yet.
        let silent = match completed || wanted > work.episodes.len() {
            true => vec![Field::Progress],
            false => Vec::new(),
        };
        Ok(Answer {
            entry: Entry {
                status: after.status.ok_or(Problem::Garbled)?,
                progress: u32::try_from(after.reached()).unwrap_or(0),
                ..Entry::default()
            },
            silent,
            expected: None,
            page: None,
        })
    }

    /// The records stay: they are what was seen, not a place in the list.
    fn remove(&self, _: &Job) -> Result<(), Failure> {
        let work = self.seen.borrow().clone().ok_or(Problem::Garbled)?;
        self.set(&work, "NO_STATE")
    }
}

/// `None` is no place in the list.
fn status(state: &Value) -> Result<Option<Status>, LineError> {
    Ok(Some(match state.as_str() {
        None | Some("NO_STATE") => return Ok(None),
        Some("WANNA_WATCH") => Status::Planned,
        Some("WATCHING") => Status::Watching,
        Some("WATCHED") => Status::Completed,
        Some("ON_HOLD") => Status::OnHold,
        Some("STOP_WATCHING") => Status::Dropped,
        Some(other) => return Err(LineError::Status(other.to_owned())),
    }))
}

fn line(item: &Value, known: &HashMap<u32, u32>, describe: Describe) -> Line {
    let work = &item["work"];
    let title = work["title"].as_str().unwrap_or_default().to_owned();
    let ours = positive(&work["annictId"]).and_then(|id| known.get(&id).copied());
    let mal = match (ours, positive(&work["malAnimeId"])) {
        (Some(ours), Some(theirs)) if ours != theirs => None,
        (ours, theirs) => ours.or(theirs),
    };
    let Some(mal) = mal else {
        return Line::Unknown(title);
    };
    let known = describe(mal);
    let total = known.as_ref().and_then(|known| known.total);
    let title = known.map_or(title, |known| known.title);
    let status = match status(&item["status"]["state"]) {
        Ok(Some(status)) => status,
        Ok(None) => return Line::Refused(title, LineError::Status("NO_STATE".to_owned())),
        Err(reason) => return Line::Refused(title, reason),
    };
    let first = number(&work["episodes"]["nodes"][0]["number"]);
    let next = number(&item["nextEpisode"]["number"]);
    let progress = match status {
        Status::Completed => total.unwrap_or(0),
        _ => first
            .zip(next)
            .map_or(0, |(first, next)| next.saturating_sub(first)),
    };
    Line::Entry(Box::new(Entry {
        title,
        ids: AnimeIds {
            mal: Some(mal),
            ..AnimeIds::default()
        },
        status,
        progress,
        total,
        updated_at: moment(&item["status"]["createdAt"]),
        ..Entry::default()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::upload::tests::{Fake, job, limiter, ok, sent};
    use crate::services::upload::{Outcome, send};

    use std::sync::Arc;

    fn account(service: &Fake) -> Account {
        let ids: Ids = Arc::new(HashMap::from([(5, 50), (6, 60)]));
        Account::at(&service.base, "token".to_owned(), ids, limiter())
    }

    /// The anime with its episodes, of which the first `seen` have a record.
    fn work(state: &str, episodes: usize, seen: usize) -> (&'static str, &'static str, String) {
        let episodes: Vec<Value> = (1..=episodes)
            .map(|place| json!({ "id": format!("e{place}"), "viewerDidTrack": place <= seen }))
            .collect();
        ok(json!({ "data": {
            "viewer": { "username": "someone" },
            "searchWorks": { "nodes": [{
                "id": "w", "annictId": 50, "noEpisodes": false,
                "viewerStatusState": state, "episodes": { "nodes": episodes },
            }] },
        } })
        .to_string())
    }

    fn told() -> (&'static str, &'static str, String) {
        ok(r#"{"data":{"updateStatus":{"work":{"annictId":50}}}}"#)
    }

    fn recorded() -> (&'static str, &'static str, String) {
        ok(r#"{"data":{"createRecord":{"record":{"id":"r"}}}}"#)
    }

    #[test]
    fn each_episode_since_the_last_one_is_recorded() {
        let service = Fake::new(vec![
            work("NO_STATE", 12, 0),
            told(),
            recorded(),
            recorded(),
            work("WATCHING", 12, 2),
        ]);
        let watching = job(Service::Annict, Status::Watching, 2);
        let answer = send(&watching, &account(&service), &|| true);
        assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        let asked = service.asked();
        let told: Vec<Value> = asked[1..4]
            .iter()
            .map(|asked| sent(asked)["variables"].clone())
            .collect();
        assert_eq!(
            told,
            [
                json!({ "work": "w", "state": "WATCHING" }),
                json!({ "episode": "e1" }),
                json!({ "episode": "e2" }),
            ]
        );
    }

    #[test]
    fn an_anime_completed_all_at_once_does_not_fill_the_activity() {
        let service = Fake::new(vec![
            work("NO_STATE", 12, 0),
            told(),
            work("WATCHED", 12, 0),
        ]);
        let completed = job(Service::Annict, Status::Completed, 12);
        let answer = send(&completed, &account(&service), &|| true);
        assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        assert_eq!(service.asked().len(), 3);

        // Neither does a long way to catch up: only its last episode.
        let service = Fake::new(vec![
            work("NO_STATE", 100, 0),
            told(),
            recorded(),
            work("WATCHING", 100, 0),
        ]);
        let mut long = job(Service::Annict, Status::Watching, 60);
        long.entry.total = Some(100);
        let _ = send(&long, &account(&service), &|| true);
        assert_eq!(
            sent(&service.asked()[2])["variables"],
            json!({ "episode": "e60" })
        );
    }

    #[test]
    fn an_anime_without_a_sure_id_is_not_asked_for() {
        let service = Fake::new(vec![]);
        let mut other = job(Service::Annict, Status::Watching, 2);
        other.entry.ids.mal = Some(7);
        let failure = send(&other, &account(&service), &|| true).expect_err("unmatched");
        assert_eq!(failure.problem, Problem::Unmatched);
        assert!(!failure.problem.passing());
    }

    #[test]
    fn a_list_is_read_with_the_episode_reached() {
        let item = |id: u32, mal: Value, state: &str, next: Value| {
            json!({
                "status": { "state": state, "createdAt": "2026-01-02T03:04:05Z" },
                "nextEpisode": next,
                "work": {
                    "annictId": id, "malAnimeId": mal, "title": format!("Work {id}"),
                    "noEpisodes": false, "episodes": { "nodes": [{ "number": 1 }] },
                },
            })
        };
        let page = |nodes: Vec<Value>, more: bool| {
            ok(json!({ "data": { "viewer": { "libraryEntries": {
                "pageInfo": { "hasNextPage": more, "endCursor": "c" }, "nodes": nodes,
            } } } })
            .to_string())
        };
        let service = Fake::new(vec![
            page(
                vec![item(50, json!("5"), "WATCHING", json!({ "number": 4 }))],
                true,
            ),
            page(
                vec![
                    item(60, json!("999"), "WATCHED", Value::Null),
                    item(70, json!("70"), "WANNA_WATCH", json!({ "number": 1 })),
                    item(80, Value::Null, "WATCHED", Value::Null),
                ],
                false,
            ),
        ]);
        let list = account(&service).list(&|_| None).expect("list");
        let read: Vec<_> = list
            .parsed
            .entries
            .iter()
            .map(|entry| (entry.ids.mal, entry.status, entry.progress))
            .collect();
        assert_eq!(
            read,
            [
                (Some(5), Status::Watching, 3),
                (Some(70), Status::Planned, 0),
            ]
        );
        // The two sources disagree about the first, and none knows the second.
        assert_eq!(list.unknown, ["Work 60", "Work 80"]);
        assert_eq!(sent(&service.asked()[1])["variables"]["after"], "c");
    }

    #[test]
    fn a_removal_takes_the_place_in_the_list_away() {
        let service = Fake::new(vec![work("WATCHING", 12, 2), told()]);
        let account = account(&service);
        let watching = job(Service::Annict, Status::Watching, 2);
        account.find(&watching).expect("found");
        account.remove(&watching).expect("removed");
        assert_eq!(sent(&service.asked()[1])["variables"]["state"], "NO_STATE");
    }
}
