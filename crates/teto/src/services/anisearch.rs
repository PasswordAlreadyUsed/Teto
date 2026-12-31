//! aniSearch, by its public API (<https://api.anisearch.com/docs/api_user_oauth.html>).
//!
//! It knows an anime by its MyAnimeList id as well as by its own. It only gives the list whole,
//! ten times a minute at most, and answers a write by a mere yes: the list is read again after
//! one, and that reading serves the next anime. It gives no title, no length, and no date of its
//! entries.
//!
//! The score kept there is the personal one, out of a hundred, which only its owner sees. The
//! public one, which counts in the average of the anime, is never written.

use std::hash::{DefaultHasher, Hash as _, Hasher as _};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use ureq::http::Method;

use crate::data::import::{LineError, rounded};
use crate::domain::upload::{Answer, Change, Found, Problem, Service, There};
use crate::domain::watchlist::{AnimeIds, Entry, Status};
use crate::services::api::{
    Api, Describe, Key, Line, Listed, Manner, USER_AGENT, listed, number, positive,
};
use crate::services::limit::Limiter;
use crate::services::mal::Renew;
use crate::services::oauth::Provider;
use crate::services::upload::{Failure, Job, ListWriter};

pub const PROVIDER: Provider = Provider {
    base: "https://www.anisearch.com",
    scope: "user.profile ratings.anime",
    redirect: "http://localhost:42429/callback",
    user_agent: USER_AGENT,
};

const BASE: &str = "https://api.anisearch.com";
/// Ten readings a minute. A write is allowed more often, but is always followed by one.
static LIMITER: Limiter = Limiter::new(Duration::from_secs(3), Some(8));
/// How long the list serves after it was read.
const SHELF: Duration = Duration::from_secs(60);

type Lines = Arc<Vec<Value>>;

/// The list as it was last read, when, and by which account.
type Shelf = Mutex<Option<(u64, Instant, Lines)>>;

static SHELVED: Shelf = Mutex::new(None);

pub struct Account {
    api: Api,
    /// Tells the account from another without holding its token.
    mark: u64,
    shelf: &'static Shelf,
}

impl Account {
    pub fn new(token: String, renew: Renew) -> Self {
        Self::at(BASE, token, renew, &LIMITER, &SHELVED)
    }

    pub(crate) fn at(
        base: &str,
        token: String,
        renew: Renew,
        limiter: &'static Limiter,
        shelf: &'static Shelf,
    ) -> Self {
        let mut mark = DefaultHasher::new();
        token.hash(&mut mark);
        let manner = Manner {
            key: Key::Bearer,
            user_agent: USER_AGENT,
            refusal: |_| None,
        };
        Self {
            api: Api::new(base, manner, token, renew, limiter),
            mark: mark.finish(),
            shelf,
        }
    }

    /// The name of the account.
    pub fn name(&self) -> Result<String, Failure> {
        let profile = self.api.get(1, "/v1/my/profile")?;
        let name = profile["name"].as_str().ok_or(Problem::Garbled)?;
        Ok(name.to_owned())
    }

    pub fn list(&self, describe: Describe) -> Result<Listed, Failure> {
        let lines = self.read()?;
        // What the user is not interested in is no part of what they watch.
        let kept = lines
            .iter()
            .filter(|line| line["status"] != "not_interested");
        Ok(listed(
            Service::AniSearch,
            kept.map(|line| {
                let mal = positive(&line["id-myanimelist"]);
                let known = mal.and_then(|mal| Some((mal, describe(mal)?)));
                let Some((mal, known)) = known else {
                    let id = number(&line["id-anisearch"]).unwrap_or_default();
                    return Line::Unknown(format!("aniSearch {id}"));
                };
                match entry(line) {
                    Ok(there) => Line::Entry(Box::new(Entry {
                        title: known.title,
                        ids: AnimeIds {
                            mal: Some(mal),
                            ..AnimeIds::default()
                        },
                        total: known.total,
                        ..there.entry
                    })),
                    Err(reason) => Line::Refused(known.title, reason),
                }
            }),
        ))
    }

    /// Reads the list and shelves it.
    fn read(&self) -> Result<Lines, Failure> {
        let Value::Array(lines) = self.api.get_list("/v1/my/anime/ratings")? else {
            return Err(Problem::Garbled.into());
        };
        let lines = Arc::new(lines);
        let mut shelf = self.shelf.lock().unwrap_or_else(PoisonError::into_inner);
        *shelf = Some((self.mark, Instant::now(), lines.clone()));
        Ok(lines)
    }

    /// The list as it was read a moment ago, or read now.
    fn recent(&self) -> Result<Lines, Failure> {
        let shelved = {
            let shelf = self.shelf.lock().unwrap_or_else(PoisonError::into_inner);
            shelf
                .as_ref()
                .filter(|(mark, at, _)| *mark == self.mark && at.elapsed() < SHELF)
                .map(|(_, _, lines)| lines.clone())
        };
        shelved.map_or_else(|| self.read(), Ok)
    }

    fn forget(&self) {
        *self.shelf.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }
}

impl ListWriter for Account {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let there = match line(&self.recent()?, mal)? {
            Some(line) => Some(entry(&line).map_err(|_| Problem::Garbled)?),
            None => None,
        };
        Ok(Found {
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            total: None,
            airing: false,
            there,
        })
    }

    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let before = line(&self.recent()?, mal)?;
        // The status is always asked for, and the one there is written again when it stays.
        let status = match change.status {
            Some(status) => written(status),
            None => before
                .as_ref()
                .and_then(|line| line["status"].as_str())
                .ok_or(Problem::Garbled)?,
        };
        let mut body = Map::new();
        body.insert("use_myanimelist_id".into(), json!(true));
        body.insert("status".into(), json!(status));
        body.insert("touch".into(), json!(true));
        let mut put = |name: &str, value: Option<Value>| {
            if let Some(value) = value {
                body.insert(name.to_owned(), value);
            }
        };
        let again = change.status.map(|status| status == Status::Rewatching);
        put("is_rewatching", again.map(Value::from));
        put("episodes_watched", change.progress.map(Value::from));
        put("personal_rating", change.score.map(Value::from));
        put("times_rewatched", change.rewatches.map(Value::from));
        let day = |day: Option<jiff::civil::Date>| Some(Value::from(day?.to_string()));
        put("start_date", day(change.started_on));
        put("end_date", day(change.finished_on));

        self.forget();
        let path = format!("/v1/my/anime/{mal}/ratings");
        let answer = self.api.write(Method::PUT, &path, &Value::Object(body))?;
        if answer["success"] != true {
            return Err(Problem::Garbled.into());
        }
        let after = line(&self.read()?, mal)?.ok_or(Problem::Garbled)?;
        Ok(Answer {
            entry: entry(&after).map_err(|_| Problem::Garbled)?.entry,
            silent: Vec::new(),
            expected: None,
            page: None,
        })
    }

    fn remove(&self, job: &Job) -> Result<(), Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let line = line(&self.recent()?, mal)?.ok_or(Problem::Unknown)?;
        let id = positive(&line["id-anisearch"]).ok_or(Problem::Garbled)?;
        self.forget();
        let path = format!("/v1/my/anime/{id}/ratings");
        self.api.tell(Method::DELETE, &path, None)
    }
}

/// The line of an anime. Two of them would not say which one is meant.
fn line(lines: &[Value], mal: u32) -> Result<Option<Value>, Failure> {
    let mut found = lines
        .iter()
        .filter(|line| positive(&line["id-myanimelist"]) == Some(mal));
    match (found.next(), found.next()) {
        (Some(_), Some(_)) => Err(Problem::Unmatched.into()),
        (line, _) => Ok(line.cloned()),
    }
}

fn written(status: Status) -> &'static str {
    match status {
        Status::Watching => "ongoing",
        // A rewatch is a completed entry that says so, as on MyAnimeList.
        Status::Completed | Status::Rewatching => "completed",
        Status::OnHold => "on_hold",
        Status::Dropped => "dropped",
        Status::Planned => "bookmark",
    }
}

fn entry(line: &Value) -> Result<There, LineError> {
    let again = line["is_rewatching"].as_bool().unwrap_or(false);
    let status = match line["status"].as_str().unwrap_or_default() {
        "ongoing" | "completed" if again => Status::Rewatching,
        "ongoing" => Status::Watching,
        "completed" => Status::Completed,
        "on_hold" => Status::OnHold,
        "dropped" => Status::Dropped,
        "bookmark" | "not_interested" => Status::Planned,
        other => return Err(LineError::Status(other.to_owned())),
    };
    let of = |name: &str| f64::from(number(&line[name]).unwrap_or(0));
    let score = rounded(of("personal_rating"))
        .or_else(|| rounded(of("public_rating") * 10. + of("public_fraction")));
    let day = |name: &str| line[name].as_str().filter(|day| !day.starts_with("0000"));
    let (start, end) = (day("start_date"), day("end_date"));
    let entry = Entry {
        status,
        progress: number(&line["episodes_watched"]).unwrap_or(0),
        score,
        started_on: start.and_then(|day| day.parse().ok()),
        finished_on: end.and_then(|day| day.parse().ok()),
        rewatches: number(&line["times_rewatched"]).unwrap_or(0),
        notes: line["notes"].as_str().unwrap_or_default().to_owned(),
        ..Entry::default()
    };
    let filled = |day: Option<&str>| day.is_some_and(|day| !day.is_empty());
    Ok(There {
        started: filled(start),
        finished: filled(end),
        ..There::of(entry.reconciled())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::upload::tests::{Fake, job, limiter, no_renewal, ok, paths, sent};
    use crate::services::upload::{Outcome, send};

    fn account(service: &Fake) -> Account {
        let shelf = Box::leak(Box::new(Mutex::new(None)));
        Account::at(
            &service.base,
            "token".to_owned(),
            no_renewal(),
            limiter(),
            shelf,
        )
    }

    fn row(mal: u32, status: &str, seen: u32) -> String {
        format!(
            r#"{{"id-anisearch":70,"id-myanimelist":{mal},"status":"{status}","is_rewatching":false,"episodes_watched":{seen},"times_rewatched":0,"public_rating":0,"public_fraction":0,"personal_rating":0,"start_date":null,"end_date":null,"notes":""}}"#
        )
    }

    #[test]
    fn a_write_is_read_again_and_that_reading_serves_the_next_anime() {
        let service = Fake::new(vec![
            ok("[]"),
            ok(r#"{"success":true}"#),
            ok(format!("[{}]", row(5, "ongoing", 5))),
        ]);
        let account = account(&service);
        let mut watching = job(Service::AniSearch, Status::Watching, 5);
        let answer = send(&watching, &account, &|| true);
        assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        let asked = service.asked();
        assert_eq!(
            paths(&asked),
            [
                "GET /v1/my/anime/ratings",
                "PUT /v1/my/anime/5/ratings",
                "GET /v1/my/anime/ratings",
            ]
        );
        let body = sent(&asked[1]);
        assert_eq!(body["use_myanimelist_id"], true);
        assert_eq!(
            (&body["status"], &body["episodes_watched"]),
            (&json!("ongoing"), &json!(5))
        );
        // The public score is never written.
        assert!(body.get("public_rating").is_none() && body.get("personal_rating").is_none());

        watching.entry.progress = 5;
        let answer = send(&watching, &account, &|| true);
        assert!(matches!(answer, Ok(Outcome::Same(_))), "{answer:?}");
        assert!(service.asked().is_empty());
    }

    #[test]
    fn two_lines_with_one_id_are_not_guessed_between() {
        let rows = format!("[{},{}]", row(5, "ongoing", 1), row(5, "completed", 12));
        let service = Fake::new(vec![ok(rows)]);
        let watching = job(Service::AniSearch, Status::Watching, 5);
        let failure = send(&watching, &account(&service), &|| true).expect_err("two");
        assert_eq!(failure.problem, Problem::Unmatched);
        assert_eq!(service.asked().len(), 1);
    }

    #[test]
    fn a_list_takes_its_titles_from_what_is_known_here() {
        let rows = [
            row(5, "completed", 12),
            row(6, "bookmark", 0),
            row(0, "ongoing", 3),
            row(8, "not_interested", 0),
        ];
        let service = Fake::new(vec![ok(format!("[{}]", rows.join(",")))]);
        let describe = |mal: u32| {
            (mal == 5).then(|| crate::services::api::Described {
                title: "Some Show".to_owned(),
                total: Some(12),
            })
        };
        let list = account(&service).list(&describe).expect("list");
        let [entry] = &list.parsed.entries[..] else {
            panic!("{list:?}");
        };
        assert_eq!(
            (entry.title.as_str(), entry.status),
            ("Some Show", Status::Completed)
        );
        assert_eq!((entry.ids.mal, entry.progress), (Some(5), 12));
        assert_eq!(list.unknown.len(), 2);
    }
}
