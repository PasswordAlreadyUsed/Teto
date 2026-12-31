//! Shikimori, by its public API (<https://shikimori.io/api/doc>). It calls an anime by its
//! MyAnimeList id.

use std::cell::Cell;
use std::time::Duration;

use serde_json::{Map, Value, json};
use ureq::http::Method;

use crate::data::import::LineError;
use crate::domain::upload::{Answer, Change, Found, Problem, Service, There};
use crate::domain::watchlist::{AnimeIds, Entry, Status};
use crate::services::api::{
    Api, Describe, Key, Line, Listed, Manner, listed, moment, number, positive,
};
use crate::services::limit::Limiter;
use crate::services::mal::Renew;
use crate::services::oauth::Provider;
use crate::services::upload::{Failure, Job, ListWriter};

/// It asks for the name of the registered application here, and for nothing more.
const NAME: &str = "Teto";

pub const PROVIDER: Provider = Provider {
    base: "https://shikimori.io",
    scope: "user_rates",
    redirect: "http://127.0.0.1:42429/callback",
    user_agent: NAME,
};

const BASE: &str = "https://shikimori.io";
/// Five a second and ninety a minute are allowed.
static LIMITER: Limiter = Limiter::new(Duration::from_millis(700), Some(60));
const PAGE: u32 = 50;
/// Ten thousand anime.
const PAGES: u32 = 200;
const RATES: &str = "query($page:PositiveInt!,$limit:PositiveInt!,$user:ID!){userRates(page:$page,limit:$limit,userId:$user,targetType:Anime,order:{field:id,order:asc}){id status score episodes rewatches updatedAt anime{malId name episodes}}}";

pub struct Account {
    api: Api,
    /// The entry the last `find` saw.
    rate: Cell<Option<u64>>,
    user: Cell<Option<u64>>,
}

impl Account {
    pub fn new(token: String, renew: Renew) -> Self {
        Self::at(BASE, token, renew, &LIMITER)
    }

    pub(crate) fn at(base: &str, token: String, renew: Renew, limiter: &'static Limiter) -> Self {
        let manner = Manner {
            key: Key::Bearer,
            user_agent: NAME,
            refusal: |_| None,
        };
        Self {
            api: Api::new(base, manner, token, renew, limiter),
            rate: Cell::new(None),
            user: Cell::new(None),
        }
    }

    pub fn name(&self) -> Result<String, Failure> {
        let me = self.me(1)?;
        let name = me["nickname"].as_str().ok_or(Problem::Garbled)?;
        Ok(name.to_owned())
    }

    /// The account. An anonymous visitor is answered `null`, not refused.
    fn me(&self, calls: usize) -> Result<Value, Failure> {
        let me = self.api.get(calls, "/api/users/whoami")?;
        self.user.set(me["id"].as_u64());
        match me["id"].as_u64() {
            Some(_) => Ok(me),
            None => Err(Problem::SignIn.into()),
        }
    }

    pub fn list(&self, describe: Describe) -> Result<Listed, Failure> {
        self.me(1)?;
        let user = self.user.get().ok_or(Problem::SignIn)?.to_string();
        let mut rates = Vec::new();
        for page in 1..=PAGES {
            let variables = json!({ "page": page, "limit": PAGE, "user": user });
            let mut data = self.api.graphql(1, "/api/graphql", RATES, variables)?;
            let Value::Array(lines) = data["userRates"].take() else {
                return Err(Problem::Garbled.into());
            };
            let last = lines.len() < PAGE as usize;
            rates.extend(lines);
            if last {
                return Ok(listed(
                    Service::Shikimori,
                    rates.iter().map(|rate| line(rate, describe)),
                ));
            }
        }
        // A list cut short would make the rest look missing.
        Err(Problem::Partial.into())
    }

    /// The entry of `anime`, asked for by the account and the anime.
    fn rate_of(&self, anime: u32) -> Result<Option<Value>, Failure> {
        let user = self.user.get().ok_or(Problem::SignIn)?;
        let path = format!("/api/v2/user_rates?user_id={user}&target_id={anime}&target_type=Anime");
        let Value::Array(rates) = self.api.get(2, &path)? else {
            return Err(Problem::Garbled.into());
        };
        let theirs = |rate: &Value| {
            rate["user_id"].as_u64() == Some(user) && number(&rate["target_id"]) == Some(anime)
        };
        if rates.iter().any(|rate| !theirs(rate)) {
            return Err(Problem::Garbled.into());
        }
        Ok(rates.into_iter().next())
    }
}

impl ListWriter for Account {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        self.me(4)?;
        let anime = self.api.get(3, &format!("/api/animes/{mal}"))?;
        if number(&anime["id"]) != Some(mal) {
            return Err(Problem::Garbled.into());
        }
        let rate = self.rate_of(mal)?;
        self.rate
            .set(rate.as_ref().and_then(|rate| rate["id"].as_u64()));
        Ok(Found {
            ids: AnimeIds {
                mal: positive(&anime["myanimelist_id"]).or(Some(mal)),
                ..AnimeIds::default()
            },
            total: positive(&anime["episodes"]),
            airing: false,
            there: match rate {
                Some(rate) => Some(There::of(entry(&rate).map_err(|_| Problem::Garbled)?)),
                None => None,
            },
        })
    }

    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let mut fields = Map::new();
        let mut put = |name: &str, value: Option<Value>| {
            if let Some(value) = value {
                fields.insert(name.to_owned(), value);
            }
        };
        let status = change.status.map(|status| match status {
            Status::Watching => "watching",
            Status::Completed => "completed",
            Status::Rewatching => "rewatching",
            Status::OnHold => "on_hold",
            Status::Dropped => "dropped",
            Status::Planned => "planned",
        });
        put("status", status.map(Value::from));
        put("episodes", change.progress.map(Value::from));
        put("score", change.score.map(|score| Value::from(score / 10)));
        put("rewatches", change.rewatches.map(Value::from));
        let rate = match self.rate.get() {
            Some(id) => {
                let body = json!({ "user_rate": fields });
                let path = format!("/api/v2/user_rates/{id}");
                self.api.write(Method::PATCH, &path, &body)?
            }
            None => {
                let user = self.user.get().ok_or(Problem::SignIn)?;
                fields.insert("user_id".into(), json!(user));
                fields.insert("target_id".into(), json!(mal));
                fields.insert("target_type".into(), json!("Anime"));
                let body = json!({ "user_rate": fields });
                self.api.write(Method::POST, "/api/v2/user_rates", &body)?
            }
        };
        if number(&rate["target_id"]) != Some(mal) {
            return Err(Problem::Garbled.into());
        }
        Ok(Answer {
            entry: entry(&rate).map_err(|_| Problem::Garbled)?,
            silent: Vec::new(),
            expected: None,
            page: None,
        })
    }

    fn remove(&self, _: &Job) -> Result<(), Failure> {
        let id = self.rate.get().ok_or(Problem::Unknown)?;
        let path = format!("/api/v2/user_rates/{id}");
        self.api.tell(Method::DELETE, &path, None)
    }
}

/// One line of the list, which writes some names another way than the entry alone.
fn line(rate: &Value, describe: Describe) -> Line {
    let anime = &rate["anime"];
    let title = anime["name"].as_str().unwrap_or_default().to_owned();
    let Some(mal) = positive(&anime["malId"]) else {
        return Line::Unknown(title);
    };
    let read = entry(&json!({
        "status": rate["status"],
        "score": rate["score"],
        "episodes": rate["episodes"],
        "rewatches": rate["rewatches"],
        "updated_at": rate["updatedAt"],
    }));
    match read {
        Err(reason) => Line::Refused(title, reason),
        Ok(entry) => Line::Entry(Box::new(Entry {
            title,
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            total: positive(&anime["episodes"]).or_else(|| describe(mal)?.total),
            ..entry
        })),
    }
}

fn entry(rate: &Value) -> Result<Entry, LineError> {
    let status = match rate["status"].as_str().unwrap_or_default() {
        "watching" => Status::Watching,
        "completed" => Status::Completed,
        "rewatching" => Status::Rewatching,
        "on_hold" => Status::OnHold,
        "dropped" => Status::Dropped,
        "planned" => Status::Planned,
        other => return Err(LineError::Status(other.to_owned())),
    };
    Ok(Entry {
        status,
        progress: number(&rate["episodes"]).unwrap_or(0),
        score: out_of_ten(&rate["score"]),
        rewatches: number(&rate["rewatches"]).unwrap_or(0),
        updated_at: moment(&rate["updated_at"]),
        ..Entry::default()
    })
}

/// A score out of ten, as one out of a hundred. Zero is none.
pub(crate) fn out_of_ten(score: &Value) -> Option<u8> {
    let score = positive(score).filter(|score| *score <= 10)?;
    u8::try_from(score * 10).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::upload::tests::{Fake, job, limiter, no_renewal, ok, paths, sent};
    use crate::services::upload::{Outcome, send};

    const ME: &str = r#"{"id":3,"nickname":"Someone"}"#;
    const ANIME: &str = r#"{"id":5,"myanimelist_id":5,"episodes":12}"#;

    fn account(service: &Fake) -> Account {
        Account::at(&service.base, "token".to_owned(), no_renewal(), limiter())
    }

    fn rate(status: &str, seen: u32) -> String {
        format!(
            r#"{{"id":9,"user_id":3,"target_id":5,"target_type":"Anime","score":0,"status":"{status}","rewatches":0,"episodes":{seen},"text":null,"updated_at":"2026-01-02T03:04:05.000+03:00"}}"#
        )
    }

    #[test]
    fn an_entry_is_created_then_changed_by_its_own_id() {
        let service = Fake::new(vec![
            ok(ME),
            ok(ANIME),
            ok("[]"),
            ("201 Created", "", rate("watching", 5)),
            ok(ME),
            ok(ANIME),
            ok(format!("[{}]", rate("watching", 5))),
            ok(rate("watching", 6)),
        ]);
        let account = account(&service);
        for seen in [5, 6] {
            let watching = job(Service::Shikimori, Status::Watching, seen);
            let answer = send(&watching, &account, &|| true);
            assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        }
        let asked = service.asked();
        assert_eq!(paths(&asked)[3], "POST /api/v2/user_rates");
        let made = &sent(&asked[3])["user_rate"];
        assert_eq!(
            (&made["user_id"], &made["target_id"]),
            (&json!(3), &json!(5))
        );
        assert_eq!(
            (&made["status"], &made["episodes"]),
            (&json!("watching"), &json!(5))
        );
        assert_eq!(paths(&asked)[7], "PATCH /api/v2/user_rates/9");
        assert_eq!(sent(&asked[7]), json!({ "user_rate": { "episodes": 6 } }));
    }

    #[test]
    fn a_visitor_is_not_taken_for_an_empty_account() {
        let service = Fake::new(vec![ok("null"), ok("null")]);
        let watching = job(Service::Shikimori, Status::Watching, 5);
        let failure = send(&watching, &account(&service), &|| true).expect_err("visitor");
        assert_eq!(failure.problem, Problem::SignIn);
        assert_eq!(service.asked().len(), 1);
        let failure = account(&service).list(&|_| None).expect_err("visitor");
        assert_eq!(failure.problem, Problem::SignIn);
    }

    #[test]
    fn a_list_is_read_with_the_names_of_its_own() {
        let service = Fake::new(vec![
            ok(ME),
            ok(
                r#"{"data":{"userRates":[{"id":"9","status":"rewatching","score":8,"episodes":3,"rewatches":1,"updatedAt":"2026-01-02T03:04:05Z","anime":{"malId":"5","name":"Some Show","episodes":12}},{"id":"10","status":"planned","score":0,"episodes":0,"rewatches":0,"updatedAt":null,"anime":{"malId":null,"name":"Another","episodes":0}}]}}"#,
            ),
        ]);
        let list = account(&service).list(&|_| None).expect("list");
        let [entry] = &list.parsed.entries[..] else {
            panic!("{list:?}");
        };
        assert_eq!((entry.ids.mal, entry.total), (Some(5), Some(12)));
        assert_eq!((entry.status, entry.progress), (Status::Rewatching, 3));
        assert_eq!((entry.score, entry.rewatches), (Some(80), 1));
        assert_eq!(entry.updated_at, 1_767_323_045_000);
        assert_eq!(list.unknown, ["Another"]);
    }

    #[test]
    fn an_entry_is_removed_by_its_own_id() {
        let service = Fake::new(vec![
            ok(ME),
            ok(ANIME),
            ok(format!("[{}]", rate("watching", 5))),
            ("204 No Content", "", String::new()),
        ]);
        let account = account(&service);
        let watching = job(Service::Shikimori, Status::Watching, 5);
        account.find(&watching).expect("found");
        account.remove(&watching).expect("removed");
        assert_eq!(paths(&service.asked())[3], "DELETE /api/v2/user_rates/9");
    }
}
