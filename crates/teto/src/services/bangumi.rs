//! Bangumi (bgm.tv), by its public API (<https://bangumi.github.io/api/>), with a token its user
//! makes for this program.
//!
//! It keeps a status, a score out of ten and each episode seen; no dates and no count of
//! rewatches. The date it gives of an entry is not to be relied on, as its documentation says,
//! and its API removes nothing. The length it gives of an anime may count specials, which its list of
//! episodes tells from the others.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Map, Value, json};
use ureq::http::Method;

use crate::data::import::LineError;
use crate::domain::sync::Field;
use crate::domain::upload::{Answer, Change, Found, Problem, Service, There};
use crate::domain::watchlist::{AnimeIds, Entry, Status};
use crate::services::api::{
    Api, Describe, Key, Line, Listed, Manner, listed, no_renewal, number, positive,
};
use crate::services::crosswalk::Ids;
use crate::services::limit::Limiter;
use crate::services::mal::url_encode;
use crate::services::shikimori::out_of_ten;
use crate::services::upload::{Failure, Job, ListWriter};

/// Where its user makes one.
pub const TOKEN_PAGE: &str = "https://next.bgm.tv/demo/access-token";

const BASE: &str = "https://api.bgm.tv";
/// The developer, the program and its version, as it asks.
const NAME: &str = concat!("teto/teto/", env!("CARGO_PKG_VERSION"));
static LIMITER: Limiter = Limiter::new(Duration::from_secs(1), Some(40));
const PAGE: usize = 50;
const PAGES: usize = 400;
const EPISODES: usize = 1000;
/// The kind of an episode seen.
const SEEN: u32 = 2;

/// How many main episodes an anime has, by its id here.
type Lengths = Arc<Mutex<HashMap<u32, u32>>>;
/// Asked once for each anime while the program runs.
static LENGTHS: LazyLock<Lengths> = LazyLock::new(Lengths::default);

pub struct Account {
    api: Api,
    /// Bangumi's id of each anime, by MyAnimeList id.
    ids: Ids,
    /// The anime the last `find` saw.
    seen: RefCell<Option<Seen>>,
    lengths: Lengths,
}

#[derive(Clone)]
struct Seen {
    user: String,
    /// The kind of the entry as Bangumi writes it, when there is one.
    kind: Option<u32>,
    /// The id of each main episode in order, and whether it was seen.
    episodes: Vec<(u64, bool)>,
}

/// The place of the last episode seen.
fn reached(episodes: &[(u64, bool)]) -> usize {
    let last = episodes.iter().rposition(|(_, seen)| *seen);
    last.map_or(0, |place| place + 1)
}

impl Account {
    pub fn new(token: String, ids: Ids) -> Self {
        Self {
            lengths: LENGTHS.clone(),
            ..Self::at(BASE, token, ids, &LIMITER)
        }
    }

    pub(crate) fn at(base: &str, token: String, ids: Ids, limiter: &'static Limiter) -> Self {
        let manner = Manner {
            key: Key::Bearer,
            user_agent: NAME,
            refusal: |_| None,
        };
        Self {
            api: Api::new(base, manner, token, no_renewal(), limiter),
            ids,
            seen: RefCell::new(None),
            lengths: Lengths::default(),
        }
    }

    pub fn name(&self) -> Result<String, Failure> {
        let me = self.api.get(1, "/v0/me")?;
        let name = [&me["nickname"], &me["username"]]
            .into_iter()
            .find_map(|name| name.as_str().filter(|name| !name.is_empty()));
        Ok(name.ok_or(Problem::Garbled)?.to_owned())
    }

    /// What names the account in an address.
    fn user(&self, calls: usize) -> Result<String, Failure> {
        let me = self.api.get(calls, "/v0/me")?;
        Ok(url_encode(me["username"].as_str().ok_or(Problem::Garbled)?))
    }

    pub fn list(&self, describe: Describe) -> Result<Listed, Failure> {
        let user = self.user(1)?;
        let known: HashMap<u32, u32> = self.ids.iter().map(|(mal, id)| (*id, *mal)).collect();
        let mut items = Vec::new();
        for page in 0..PAGES {
            let path = format!(
                "/v0/users/{user}/collections?subject_type=2&limit={PAGE}&offset={}",
                page * PAGE
            );
            let mut answer = self.api.get_list(&path)?;
            let Value::Array(found) = answer["data"].take() else {
                return Err(Problem::Garbled.into());
            };
            let last = found.len() < PAGE;
            items.extend(found);
            if last {
                let mut lines = Vec::with_capacity(items.len());
                for item in &items {
                    lines.push(self.line(item, &known, describe)?);
                }
                return Ok(listed(Service::Bangumi, lines.into_iter()));
            }
        }
        Err(Problem::Partial.into())
    }

    fn line(
        &self,
        item: &Value,
        known: &HashMap<u32, u32>,
        describe: Describe,
    ) -> Result<Line, Failure> {
        let subject = &item["subject"];
        let own = || {
            ["name", "name_cn"]
                .into_iter()
                .find_map(|name| subject[name].as_str().filter(|title| !title.is_empty()))
                .unwrap_or_default()
                .to_owned()
        };
        let id = positive(&item["subject_id"]);
        let Some((id, mal)) = id.and_then(|id| Some((id, *known.get(&id)?))) else {
            return Ok(Line::Unknown(own()));
        };
        let known = describe(mal);
        let here = known.as_ref().and_then(|known| known.total);
        let title = known.map_or_else(own, |known| known.title);
        let entry = match entry(item) {
            Err(reason) => return Ok(Line::Refused(title, reason)),
            Ok(entry) => entry,
        };
        let total = self.length(1, id, positive(&subject["eps"]), here)?;
        Ok(Line::Entry(Box::new(Entry {
            title,
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            total: total.or(here),
            ..entry
        })))
    }

    /// The length of an anime said to have `there` episodes, and known to have `here`. When it is
    /// said to have more, its main episodes are counted: as many as `here`, the others are specials.
    fn length(
        &self,
        calls: usize,
        id: u32,
        there: Option<u32>,
        here: Option<u32>,
    ) -> Result<Option<u32>, Failure> {
        if here.is_none() || there <= here {
            return Ok(there);
        }
        Ok(match self.main_episodes(calls, id)? == here {
            true => here,
            false => there,
        })
    }

    fn main_episodes(&self, calls: usize, id: u32) -> Result<Option<u32>, Failure> {
        let lengths = || self.lengths.lock().unwrap_or_else(PoisonError::into_inner);
        let known = lengths().get(&id).copied();
        if known.is_some() {
            return Ok(known);
        }
        let path = format!("/v0/episodes?subject_id={id}&type=0&limit=1");
        let answer = self.api.get_if_any(calls, &path)?;
        let count = answer.and_then(|answer| number(&answer["total"]));
        if let Some(count) = count {
            lengths().insert(id, count);
        }
        Ok(count)
    }

    fn of(&self, job: &Job) -> Result<u32, Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        Ok(*self.ids.get(&mal).ok_or(Problem::Unmatched)?)
    }

    fn entry_of(&self, calls: usize, user: &str, id: u32) -> Result<Option<Value>, Failure> {
        let path = format!("/v0/users/{user}/collections/{id}");
        match self.api.get_if_any(calls, &path)? {
            Some(entry) if number(&entry["subject_id"]) != Some(id) => Err(Problem::Garbled.into()),
            entry => Ok(entry),
        }
    }

    /// The main episodes of an anime, and whether each was seen.
    fn episodes(&self, calls: usize, id: u32) -> Result<Vec<(u64, bool)>, Failure> {
        let mut episodes: Vec<(f64, u64, bool)> = Vec::new();
        for page in 0..5 {
            let path = format!(
                "/v0/users/-/collections/{id}/episodes?episode_type=0&limit={EPISODES}&offset={}",
                page * EPISODES
            );
            let mut answer = self.api.get(calls, &path)?;
            let Value::Array(found) = answer["data"].take() else {
                return Err(Problem::Garbled.into());
            };
            let last = found.len() < EPISODES;
            for item in found {
                let episode = &item["episode"];
                let id = episode["id"].as_u64().ok_or(Problem::Garbled)?;
                let place = episode["sort"].as_f64().ok_or(Problem::Garbled)?;
                let seen = number(&item["type"]) == Some(SEEN);
                episodes.push((place, id, seen));
            }
            if last {
                episodes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                return Ok(episodes
                    .into_iter()
                    .map(|(_, id, seen)| (id, seen))
                    .collect());
            }
        }
        Err(Problem::Partial.into())
    }

    /// The entry, with the episode reached counted on the episodes themselves.
    fn there(&self, job: &Job, item: &Value, episodes: &[(u64, bool)]) -> Result<There, Failure> {
        let entry = entry(item).map_err(|_| Problem::Garbled)?;
        Ok(There::of(Entry {
            progress: match episodes.is_empty() {
                // There is nothing to mark an episode in.
                true => job.entry.progress,
                false => u32::try_from(reached(episodes)).unwrap_or(0),
            },
            ..entry
        }))
    }
}

impl ListWriter for Account {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let id = self.of(job)?;
        let user = self.user(5)?;
        let item = self.entry_of(4, &user, id)?;
        let (total, episodes) = match &item {
            Some(item) => {
                let episodes = self.episodes(3, id)?;
                if let Ok(count) = u32::try_from(episodes.len()) {
                    let mut lengths = self.lengths.lock().unwrap_or_else(PoisonError::into_inner);
                    lengths.insert(id, count);
                }
                (positive(&item["subject"]["eps"]), episodes)
            }
            None => {
                let subject = self.api.get(3, &format!("/v0/subjects/{id}"))?;
                if number(&subject["id"]) != Some(id) {
                    return Err(Problem::Garbled.into());
                }
                (positive(&subject["eps"]), Vec::new())
            }
        };
        let total = self.length(2, id, total, job.entry.total)?;
        let there = match &item {
            Some(item) => Some(self.there(job, item, &episodes)?),
            None => None,
        };
        *self.seen.borrow_mut() = Some(Seen {
            user,
            kind: item.as_ref().and_then(|item| number(&item["type"])),
            episodes,
        });
        Ok(Found {
            ids: AnimeIds {
                mal: job.entry.ids.mal,
                ..AnimeIds::default()
            },
            total,
            airing: false,
            there,
        })
    }

    /// The entry, then its episodes: a try cut short between them is taken up where it was.
    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let id = self.of(job)?;
        let Seen {
            user,
            kind,
            mut episodes,
        } = self.seen.borrow().clone().ok_or(Problem::Garbled)?;
        let mut body = Map::new();
        let kind = match change.status {
            Some(Status::Planned) => 1,
            Some(Status::Completed | Status::Rewatching) => 2,
            Some(Status::Watching) => 3,
            Some(Status::OnHold) => 4,
            Some(Status::Dropped) => 5,
            None => kind.ok_or(Problem::Garbled)?,
        };
        body.insert("type".into(), json!(kind));
        if let Some(score) = change.score {
            body.insert("rate".into(), json!(score / 10));
        }
        let path = format!("/v0/users/-/collections/{id}");
        if change.status.is_some() || change.score.is_some() {
            self.api
                .tell(Method::POST, &path, Some(&Value::Object(body)))?;
        }
        let mut silent = Vec::new();
        if let Some(wanted) = change.progress {
            if episodes.is_empty() {
                episodes = self.episodes(2, id)?;
            }
            // Episodes it does not have yet cannot be marked.
            let until = (wanted as usize).min(episodes.len());
            let missing: Vec<u64> = episodes[..until]
                .iter()
                .skip(reached(&episodes))
                .map(|(episode, _)| *episode)
                .collect();
            if !missing.is_empty() {
                let body = json!({ "episode_id": missing, "type": SEEN });
                self.api
                    .tell(Method::PATCH, &format!("{path}/episodes"), Some(&body))?;
            }
            if until < wanted as usize {
                silent.push(Field::Progress);
            }
        }
        let item = self.entry_of(2, &user, id)?.ok_or(Problem::Garbled)?;
        let episodes = self.episodes(1, id)?;
        Ok(Answer {
            entry: self.there(job, &item, &episodes)?.entry,
            silent,
            expected: None,
            page: None,
        })
    }

    /// Never asked: [`Service::can_remove`] says so.
    fn remove(&self, _: &Job) -> Result<(), Failure> {
        Err(Problem::Refused(405).into())
    }
}

fn entry(item: &Value) -> Result<Entry, LineError> {
    let status = match number(&item["type"]) {
        Some(1) => Status::Planned,
        Some(2) => Status::Completed,
        Some(3) => Status::Watching,
        Some(4) => Status::OnHold,
        Some(5) => Status::Dropped,
        _ => return Err(LineError::Status(item["type"].to_string())),
    };
    Ok(Entry {
        status,
        progress: number(&item["ep_status"]).unwrap_or(0),
        score: out_of_ten(&item["rate"]),
        notes: item["comment"].as_str().unwrap_or_default().to_owned(),
        ..Entry::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::api::Described;
    use crate::services::upload::tests::{Fake, job, limiter, ok, paths, sent};
    use crate::services::upload::{Outcome, send};

    type Reply = (&'static str, &'static str, String);

    fn account(service: &Fake) -> Account {
        let ids: Ids = Arc::new(HashMap::from([(5, 50)]));
        Account::at(&service.base, "token".to_owned(), ids, limiter())
    }

    fn me() -> Reply {
        ok(r#"{"username":"someone","nickname":"Some One"}"#)
    }

    fn collected(kind: u32, rate: u32) -> String {
        format!(
            r#"{{"subject_id":50,"type":{kind},"rate":{rate},"comment":null,"ep_status":2,"updated_at":"2026-01-02T03:04:05Z","subject":{{"name":"Some Show","name_cn":"","eps":12}}}}"#
        )
    }

    fn episodes(count: u32, seen: u32) -> Reply {
        let data: Vec<Value> = (1..=count)
            .map(|n| {
                json!({ "type": if n <= seen { 2 } else { 0 }, "episode": { "id": 100 + n, "sort": n } })
            })
            .collect();
        ok(json!({ "data": data, "total": count }).to_string())
    }

    fn done() -> Reply {
        ("204 No Content", "", String::new())
    }

    fn absent() -> Reply {
        ("404 Not Found", "", "{}".to_owned())
    }

    #[test]
    fn an_entry_is_created_then_its_episodes_are_marked() {
        let service = Fake::new(vec![
            me(),
            absent(),
            ok(r#"{"id":50,"eps":12}"#),
            done(),
            episodes(12, 0),
            done(),
            ok(collected(3, 0)),
            episodes(12, 2),
        ]);
        let watching = job(Service::Bangumi, Status::Watching, 2);
        let answer = send(&watching, &account(&service), &|| true);
        assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        let asked = service.asked();
        assert_eq!(paths(&asked)[3], "POST /v0/users/-/collections/50");
        assert_eq!(sent(&asked[3]), json!({ "type": 3 }));
        assert_eq!(
            paths(&asked)[5],
            "PATCH /v0/users/-/collections/50/episodes"
        );
        assert_eq!(
            sent(&asked[5]),
            json!({ "episode_id": [101, 102], "type": 2 })
        );
    }

    #[test]
    fn a_score_goes_with_the_kind_already_there() {
        let service = Fake::new(vec![
            me(),
            ok(collected(3, 0)),
            episodes(12, 2),
            done(),
            ok(collected(3, 8)),
            episodes(12, 2),
        ]);
        let mut scored = job(Service::Bangumi, Status::Watching, 2);
        scored.entry.score = Some(80);
        let answer = send(&scored, &account(&service), &|| true);
        assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        assert_eq!(sent(&service.asked()[3]), json!({ "type": 3, "rate": 8 }));
    }

    #[test]
    fn a_list_only_holds_what_its_ids_tell() {
        let other = collected(2, 0).replace("\"subject_id\":50", "\"subject_id\":51");
        let service = Fake::new(vec![
            me(),
            ok(format!(
                r#"{{"data":[{},{other}],"total":2}}"#,
                collected(1, 9)
            )),
        ]);
        let list = account(&service).list(&|_| None).expect("list");
        let [entry] = &list.parsed.entries[..] else {
            panic!("{list:?}");
        };
        assert_eq!((entry.ids.mal, entry.total), (Some(5), Some(12)));
        assert_eq!((entry.status, entry.score), (Status::Planned, Some(90)));
        // Its date is not to be relied on.
        assert_eq!(entry.updated_at, 0);
        assert_eq!(list.unknown, ["Some Show"]);
    }

    /// As Steins;Gate is: 25 episodes, of which the last is a special.
    fn with_a_special(kind: u32) -> String {
        collected(kind, 0).replace("\"eps\":12", "\"eps\":13")
    }

    fn counted(count: u32) -> Reply {
        ok(json!({ "data": [], "total": count }).to_string())
    }

    #[test]
    fn a_special_counted_as_an_episode_does_not_keep_an_anime_from_being_completed() {
        let service = Fake::new(vec![
            me(),
            absent(),
            ok(r#"{"id":50,"eps":13}"#),
            counted(12),
            done(),
            episodes(12, 0),
            done(),
            ok(with_a_special(2)),
            episodes(12, 12),
        ]);
        let mut seen = job(Service::Bangumi, Status::Completed, 12);
        seen.entry.total = Some(12);
        let answer = send(&seen, &account(&service), &|| true);
        assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        let asked = service.asked();
        assert_eq!(
            paths(&asked)[3],
            "GET /v0/episodes?subject_id=50&type=0&limit=1"
        );
        assert_eq!(sent(&asked[4]), json!({ "type": 2 }));
        let marked: Vec<u32> = (101..=112).collect();
        assert_eq!(sent(&asked[6]), json!({ "episode_id": marked, "type": 2 }));
    }

    #[test]
    fn an_anime_of_another_length_is_still_left_to_the_user() {
        // Its main episodes are 13 too, or it has more of them than the list has.
        for (eps, main) in [(13, 13), (24, 24), (13, 5)] {
            let service = Fake::new(vec![
                me(),
                absent(),
                ok(format!(r#"{{"id":50,"eps":{eps}}}"#)),
                counted(main),
            ]);
            let mut seen = job(Service::Bangumi, Status::Completed, 12);
            seen.entry.total = Some(12);
            let refused = send(&seen, &account(&service), &|| true).map_err(|it| it.problem);
            let length = Problem::Length {
                here: 12,
                there: eps,
            };
            assert_eq!(refused, Err(length));
        }
    }

    #[test]
    fn a_list_gives_the_length_without_the_specials_and_asks_it_once() {
        let list = || ok(format!(r#"{{"data":[{}],"total":1}}"#, with_a_special(2)));
        let service = Fake::new(vec![me(), list(), counted(12), me(), list()]);
        let account = account(&service);
        let describe = |_| {
            Some(Described {
                title: "Some Show".to_owned(),
                total: Some(12),
            })
        };
        for _ in 0..2 {
            let list = account.list(&describe).expect("list");
            assert_eq!(list.parsed.entries[0].total, Some(12));
        }
        assert_eq!(service.asked().len(), 5);
    }
}
