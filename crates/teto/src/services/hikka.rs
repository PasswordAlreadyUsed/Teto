//! Hikka, by its public API (<https://api.hikka.io/docs>). It gives the page of a MyAnimeList id.
//!
//! A write replaces the whole entry: what does not change is written back as it was read, the
//! note included. Hikka fills in the current day where a new entry says none; a second identical
//! write takes that invented day out.

use std::cell::RefCell;
use std::time::Duration;

use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use ureq::http::Method;

use crate::data::import::LineError;
use crate::domain::upload::{Answer, Change, Found, Problem, Service, There};
use crate::domain::watchlist::{AnimeIds, Entry, Status};
use crate::services::api::{
    Api, Describe, Key, Line, Listed, Manner, USER_AGENT, listed, no_renewal, number, positive,
};
use crate::services::limit::Limiter;
use crate::services::mal::url_encode;
use crate::services::shikimori::out_of_ten;
use crate::services::upload::{Failure, Job, ListWriter, Reply};

/// Where the browser is sent back, with what is traded for the token under [`BROUGHT`].
pub const REDIRECT_URI: &str = "http://localhost:42429/callback";
pub const BROUGHT: &str = "reference";
const SCOPE: &str = "read:watchlist,update:watchlist,read:user-details";
const BASE: &str = "https://api.hikka.io";
static LIMITER: Limiter = Limiter::new(Duration::from_secs(1), Some(40));
const PAGE: u32 = 100;
const PAGES: u64 = 200;

pub fn authorize_url(client: &str) -> String {
    format!(
        "https://hikka.io/oauth?reference={}&scope={}",
        url_encode(client),
        url_encode(SCOPE)
    )
}

/// Trades what the browser brought back for a token. It lasts half an hour unless it is used, and
/// then much longer. Blocking.
pub fn exchange(secret: &str, brought: &str) -> Result<String, Failure> {
    exchange_at(BASE, secret, brought, &LIMITER)
}

fn exchange_at(
    base: &str,
    secret: &str,
    brought: &str,
    limiter: &'static Limiter,
) -> Result<String, Failure> {
    let api = Api::new(base, manner(), String::new(), no_renewal(), limiter);
    let body = json!({ "request_reference": brought, "client_secret": secret });
    let answer = api.write(Method::POST, "/auth/token", &body)?;
    let token = answer["secret"].as_str().filter(|token| !token.is_empty());
    Ok(token.ok_or(Problem::Garbled)?.to_owned())
}

fn manner() -> Manner {
    Manner {
        key: Key::Header("auth"),
        user_agent: USER_AGENT,
        refusal,
    }
}

/// Its codes say more than the one of HTTP, which is the same for a refused token and for a
/// wrong field.
fn refusal(reply: &Reply) -> Option<Problem> {
    if reply.status < 400 {
        return None;
    }
    let answer: Value = serde_json::from_slice(&reply.body).ok()?;
    let code = answer["code"].as_str()?;
    match code.split_once(':')?.0 {
        "auth" | "permission" => Some(Problem::SignIn),
        _ if code.ends_with(":not_found") => Some(Problem::Unknown),
        _ => None,
    }
}

/// The anime the last `find` saw: its page, and its entry as it was given.
struct Seen {
    slug: String,
    entry: Option<Value>,
}

pub struct Account {
    api: Api,
    seen: RefCell<Option<Seen>>,
}

impl Account {
    pub fn new(token: String) -> Self {
        Self::at(BASE, token, &LIMITER)
    }

    pub(crate) fn at(base: &str, token: String, limiter: &'static Limiter) -> Self {
        Self {
            api: Api::new(base, manner(), token, no_renewal(), limiter),
            seen: RefCell::new(None),
        }
    }

    pub fn name(&self) -> Result<String, Failure> {
        // The answer holds the e-mail address of the account too: only the name leaves it.
        let me = self.api.get(1, "/user/me")?;
        let name = me["username"].as_str().ok_or(Problem::Garbled)?;
        Ok(name.to_owned())
    }

    pub fn list(&self, describe: Describe) -> Result<Listed, Failure> {
        let name = url_encode(&self.name()?);
        let mut lines = Vec::new();
        for page in 1..=PAGES {
            let path = format!("/watch/{name}/list?page={page}&size={PAGE}");
            let mut answer = self.api.post_list(&path, &json!({}))?;
            let pages = answer["pagination"]["pages"].as_u64();
            let Value::Array(items) = answer["list"].take() else {
                return Err(Problem::Garbled.into());
            };
            lines.extend(items);
            if page >= pages.ok_or(Problem::Garbled)? {
                return Ok(listed(
                    Service::Hikka,
                    lines.iter().map(|item| line(item, describe)),
                ));
            }
        }
        Err(Problem::Partial.into())
    }

    /// The page of an anime, which the MyAnimeList id names for sure.
    pub fn slug(mal: u32) -> Result<Option<String>, Failure> {
        let api = Api::new(BASE, manner(), String::new(), no_renewal(), &LIMITER);
        Ok(page_of(&api, 1, mal)?.and_then(|page| Some(page["slug"].as_str()?.to_owned())))
    }
}

fn page_of(api: &Api, calls: usize, mal: u32) -> Result<Option<Value>, Failure> {
    let page = api.get_if_any(calls, &format!("/integrations/mal/anime/{mal}"))?;
    match page {
        Some(page) if number(&page["mal_id"]) != Some(mal) => Err(Problem::Garbled.into()),
        page => Ok(page),
    }
}

impl ListWriter for Account {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let mal = job.entry.ids.mal.ok_or(Problem::Unknown)?;
        let page = page_of(&self.api, 3, mal)?.ok_or(Problem::Unknown)?;
        let slug = page["slug"].as_str().ok_or(Problem::Garbled)?.to_owned();
        let known = self
            .api
            .get_if_any(2, &format!("/watch/{}", url_encode(&slug)))?;
        let there = match &known {
            Some(known) => Some(There::of(entry(known).map_err(|_| Problem::Garbled)?)),
            None => None,
        };
        *self.seen.borrow_mut() = Some(Seen { slug, entry: known });
        Ok(Found {
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            total: positive(&page["episodes_total"]),
            airing: false,
            there,
        })
    }

    fn write(&self, _: &Job, change: &Change) -> Result<Answer, Failure> {
        let seen = self.seen.borrow();
        let Seen { slug, entry: known } = seen.as_ref().ok_or(Problem::Garbled)?;
        let nothing = Value::Null;
        let before = known.as_ref().unwrap_or(&nothing);
        let stays = |name: &str, default: Value| match &before[name] {
            Value::Null => default,
            value => value.clone(),
        };
        let status = change.status.map(|status| match status {
            Status::Watching => "watching",
            Status::Completed | Status::Rewatching => "completed",
            Status::OnHold => "on_hold",
            Status::Dropped => "dropped",
            Status::Planned => "planned",
        });
        let or = |mine: Option<Value>, name: &str, default: Value| {
            mine.unwrap_or_else(|| stays(name, default))
        };
        let day = |day: Option<Date>| Some(Value::from(noon(day?)?));
        let score = change.score.map(|score| Value::from(score / 10));
        let body = json!({
            "note": stays("note", Value::Null),
            "status": or(status.map(Value::from), "status", Value::Null),
            "episodes": or(change.progress.map(Value::from), "episodes", json!(0)),
            "rewatches": or(change.rewatches.map(Value::from), "rewatches", json!(0)),
            "score": or(score, "score", json!(0)),
            "start_date": or(day(change.started_on), "start_date", Value::Null),
            "end_date": or(day(change.finished_on), "end_date", Value::Null),
        });
        let path = format!("/watch/{}", url_encode(slug));
        let put = || self.api.write(Method::PUT, &path, &body);
        let mut answer = put()?;
        let invented = |name: &str, answer: &Value| body[name].is_null() && !answer[name].is_null();
        if invented("start_date", &answer) || invented("end_date", &answer) {
            answer = put()?;
        }
        Ok(Answer {
            entry: entry(&answer).map_err(|_| Problem::Garbled)?,
            silent: Vec::new(),
            expected: None,
            page: None,
        })
    }

    fn remove(&self, _: &Job) -> Result<(), Failure> {
        let seen = self.seen.borrow();
        let slug = &seen.as_ref().ok_or(Problem::Garbled)?.slug;
        let path = format!("/watch/{}", url_encode(slug));
        self.api.tell(Method::DELETE, &path, None)
    }
}

/// The middle of a day, which is the same day in every country but a few islands.
fn noon(day: Date) -> Option<i64> {
    let noon = TimeZone::UTC.to_timestamp(day.at(12, 0, 0, 0)).ok()?;
    Some(noon.as_second())
}

fn line(item: &Value, describe: Describe) -> Line {
    let anime = &item["anime"];
    let own = || {
        ["title_ja", "title_en", "title_ua", "slug"]
            .into_iter()
            .find_map(|name| anime[name].as_str().filter(|title| !title.is_empty()))
            .unwrap_or_default()
            .to_owned()
    };
    let Some(mal) = positive(&anime["mal_id"]) else {
        return Line::Unknown(own());
    };
    let known = describe(mal);
    let total = known.as_ref().and_then(|known| known.total);
    let title = known.map_or_else(own, |known| known.title);
    match entry(item) {
        Err(reason) => Line::Refused(title, reason),
        Ok(entry) => Line::Entry(Box::new(Entry {
            title,
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            total: positive(&anime["episodes_total"]).or(total),
            ..entry
        })),
    }
}

fn entry(item: &Value) -> Result<Entry, LineError> {
    let status = match item["status"].as_str().unwrap_or_default() {
        "watching" => Status::Watching,
        "completed" => Status::Completed,
        "on_hold" => Status::OnHold,
        "dropped" => Status::Dropped,
        "planned" => Status::Planned,
        other => return Err(LineError::Status(other.to_owned())),
    };
    let day = |name: &str| {
        let at = jiff::Timestamp::from_second(item[name].as_i64()?).ok()?;
        let day = at.to_zoned_datetime(TimeZone::UTC).date();
        (day >= date(1900, 1, 1)).then_some(day)
    };
    Ok(Entry {
        status,
        progress: number(&item["episodes"]).unwrap_or(0),
        score: out_of_ten(&item["score"]),
        started_on: day("start_date"),
        finished_on: day("end_date"),
        rewatches: number(&item["rewatches"]).unwrap_or(0),
        notes: item["note"].as_str().unwrap_or_default().to_owned(),
        updated_at: item["updated"].as_i64().unwrap_or(0).saturating_mul(1000),
        ..Entry::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::services::upload::tests::{Fake, job, limiter, ok, paths, sent};
    use crate::services::upload::{Outcome, send};

    const PAGE_OF_5: &str = r#"{"slug":"some-show-abc","mal_id":5,"episodes_total":12}"#;

    fn account(service: &Fake) -> Account {
        Account::at(&service.base, "token".to_owned(), limiter())
    }

    fn watch(status: &str, seen: u32, rest: &str) -> String {
        format!(
            r#"{{"reference":"r","note":"mine","updated":1767323045,"status":"{status}","rewatches":0,"score":0,"episodes":{seen}{rest}}}"#
        )
    }

    #[test]
    fn an_invented_day_is_taken_out_and_a_note_stays() {
        let service = Fake::new(vec![
            ok(PAGE_OF_5),
            (
                "404 Not Found",
                "",
                r#"{"message":"","code":"watch:not_found"}"#.to_owned(),
            ),
            ok(watch(
                "watching",
                5,
                r#","start_date":1767323045,"end_date":null"#,
            )),
            ok(watch(
                "watching",
                5,
                r#","start_date":null,"end_date":null"#,
            )),
            ok(PAGE_OF_5),
            ok(watch(
                "watching",
                5,
                r#","start_date":1767268800,"end_date":null"#,
            )),
            ok(watch(
                "watching",
                6,
                r#","start_date":1767268800,"end_date":null"#,
            )),
        ]);
        let account = account(&service);
        for seen in [5, 6] {
            let watching = job(Service::Hikka, Status::Watching, seen);
            let answer = send(&watching, &account, &|| true);
            assert!(matches!(answer, Ok(Outcome::Sent(_))), "{answer:?}");
        }
        let asked = service.asked();
        assert_eq!(
            paths(&asked)[..4],
            [
                "GET /integrations/mal/anime/5",
                "GET /watch/some-show-abc",
                "PUT /watch/some-show-abc",
                "PUT /watch/some-show-abc",
            ]
        );
        assert!(asked[0].contains("auth: token") && !asked[0].contains("Bearer"));
        assert_eq!(sent(&asked[2]), sent(&asked[3]));
        assert_eq!(sent(&asked[2])["start_date"], Value::Null);
        // What did not change is written back.
        assert_eq!(
            sent(&asked[6]),
            json!({
                "note": "mine", "status": "watching", "episodes": 6, "rewatches": 0,
                "score": 0, "start_date": 1_767_268_800, "end_date": null,
            })
        );
    }

    #[test]
    fn the_days_go_there_and_back() {
        let day = date(2026, 1, 1);
        let item = json!({ "status": "planned", "start_date": noon(day), "end_date": null });
        let entry = entry(&item).expect("entry");
        assert_eq!((entry.started_on, entry.finished_on), (Some(day), None));
    }

    #[test]
    fn a_refused_token_is_told_from_a_wrong_field() {
        for (code, problem) in [
            ("auth:invalid_token", Problem::SignIn),
            ("permission:denied", Problem::SignIn),
            ("system:validation_error", Problem::Refused(400)),
        ] {
            let body = format!(r#"{{"message":"","code":"{code}"}}"#);
            let service = Fake::new(vec![("400 Bad Request", "", body)]);
            let failure = account(&service).name().expect_err(code);
            assert_eq!(failure.problem, problem, "{code}");
        }
    }

    #[test]
    fn a_list_is_read_to_its_last_page() {
        let page = |page: u32, mal: &str| {
            let item = watch(
                "completed",
                12,
                &format!(
                    r#","anime":{{"slug":"s","mal_id":{mal},"title_ja":"Some Show","episodes_total":12}}"#
                ),
            );
            ok(format!(
                r#"{{"pagination":{{"page":{page},"pages":2,"total":2}},"list":[{item}]}}"#
            ))
        };
        let service = Fake::new(vec![
            ok(r#"{"username":"someone","email":"x"}"#),
            page(1, "5"),
            page(2, "null"),
        ]);
        let list = account(&service).list(&|_| None).expect("list");
        assert_eq!(list.parsed.entries.len(), 1);
        assert_eq!(list.parsed.entries[0].ids.mal, Some(5));
        assert_eq!(list.unknown, ["Some Show"]);
        assert_eq!(
            paths(&service.asked())[2],
            "POST /watch/someone/list?page=2&size=100"
        );
    }

    #[test]
    fn what_the_browser_brings_back_is_traded_for_a_token() {
        let service = Fake::new(vec![ok(r#"{"secret":"the-token","expiration":1}"#)]);
        let token = exchange_at(&service.base, "secret", "brought", limiter());
        assert_eq!(token.expect("token"), "the-token");
        assert_eq!(
            sent(&service.asked()[0]),
            json!({ "request_reference": "brought", "client_secret": "secret" })
        );
    }
}
