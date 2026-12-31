//! What the clients of the services with a public API share: one signed-in account, asked at the
//! pace of its service, whose token is renewed once when it is refused.
//!
//! Every function here blocks. Nothing here ever logs an address, a token or an answer.

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::{Value, json};
use ureq::http::{Method, Request};

use crate::data::import::{ImportFormat, LineError, Parsed, gathered};
use crate::domain::upload::{Problem, Service};
use crate::domain::watchlist::Entry;
use crate::services::limit::Limiter;
use crate::services::mal::Renew;
use crate::services::tls;
use crate::services::upload::{Failure, Reply, call_up_to};

/// What an answer about one anime weighs at most.
const ONE: u64 = 4 * 1024 * 1024;
/// The same for a page of a list, or a list whole.
pub(crate) const LIST: u64 = 32 * 1024 * 1024;

/// How this program names itself where a service asks for a name and a version.
pub(crate) const USER_AGENT: &str = concat!("Teto/", env!("CARGO_PKG_VERSION"), " (anime tracker)");

/// What the offline database knows of an anime, by its MyAnimeList id: the services that share
/// these ids do not all give a title or a length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Described {
    pub title: String,
    pub total: Option<u32>,
}

pub type Describe<'a> = &'a dyn Fn(u32) -> Option<Described>;

/// The list of an account, and what there is in it that no id tells apart for sure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub parsed: Parsed,
    pub unknown: Vec<String>,
}

/// One line of a list: an entry, or the name of an anime that could not be told.
pub(crate) enum Line {
    Entry(Box<Entry>),
    /// Its title, and why it could not be read.
    Refused(String, LineError),
    Unknown(String),
}

/// Files the lines of the list of `service`.
pub(crate) fn listed(service: Service, lines: impl Iterator<Item = Line>) -> Listed {
    let mut unknown = Vec::new();
    let mut read = Vec::new();
    for line in lines {
        match line {
            Line::Entry(entry) => read.push((entry.title.clone(), Ok(entry.reconciled()))),
            Line::Refused(title, reason) => read.push((title, Err(reason))),
            Line::Unknown(title) => unknown.push(title),
        }
    }
    Listed {
        parsed: gathered(ImportFormat::Account(service), read.into_iter()),
        unknown,
    }
}

/// How a service takes the token.
#[derive(Clone, Copy)]
pub(crate) enum Key {
    Bearer,
    /// Alone, under this name.
    Header(&'static str),
}

/// What tells one service from another here.
pub(crate) struct Manner {
    pub key: Key,
    pub user_agent: &'static str,
    /// Reads a refusal the HTTP code does not say. `None` leaves it to the code.
    pub refusal: fn(&Reply) -> Option<Problem>,
}

pub(crate) struct Api {
    base: String,
    manner: Manner,
    token: Mutex<String>,
    renew: Renew,
    limiter: &'static Limiter,
}

impl Api {
    pub(crate) fn new(
        base: &str,
        manner: Manner,
        token: String,
        renew: Renew,
        limiter: &'static Limiter,
    ) -> Self {
        Self {
            base: base.to_owned(),
            manner,
            token: Mutex::new(token),
            renew,
            limiter,
        }
    }

    /// Reads `path`. `calls` is how many requests should follow each other closely.
    pub(crate) fn get(&self, calls: usize, path: &str) -> Result<Value, Failure> {
        read(&self.send(ONE, calls, Method::GET, path, None)?)
    }

    /// Reads a page of a list.
    pub(crate) fn get_list(&self, path: &str) -> Result<Value, Failure> {
        read(&self.send(LIST, 1, Method::GET, path, None)?)
    }

    /// The same, of a service whose lists are asked for with a body.
    pub(crate) fn post_list(&self, path: &str, body: &Value) -> Result<Value, Failure> {
        read(&self.send(LIST, 1, Method::POST, path, Some(body))?)
    }

    /// What `path` answers, or `None` where it says there is nothing.
    pub(crate) fn get_if_any(&self, calls: usize, path: &str) -> Result<Option<Value>, Failure> {
        match self.get(calls, path) {
            Err(failure) if failure.problem == Problem::Unknown => Ok(None),
            other => other.map(Some),
        }
    }

    /// Writes, and reads the answer.
    pub(crate) fn write(&self, method: Method, path: &str, body: &Value) -> Result<Value, Failure> {
        read(&self.send(ONE, 1, method, path, Some(body))?)
    }

    /// Writes where the code of the answer says it all.
    pub(crate) fn tell(
        &self,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<(), Failure> {
        self.send(ONE, 1, method, path, body).map(|_| ())
    }

    /// The data of a GraphQL answer. Its errors may come with the code 200.
    pub(crate) fn graphql(
        &self,
        calls: usize,
        path: &str,
        query: &str,
        variables: Value,
    ) -> Result<Value, Failure> {
        let body = json!({ "query": query, "variables": variables });
        let reply = self.send(LIST, calls, Method::POST, path, Some(&body))?;
        let mut answer = read(&reply)?;
        if answer["errors"].get(0).is_some() {
            return Err(Problem::Refused(422).into());
        }
        match answer["data"].take() {
            data @ Value::Object(_) => Ok(data),
            _ => Err(Problem::Garbled.into()),
        }
    }

    fn send(
        &self,
        bytes: u64,
        calls: usize,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Reply, Failure> {
        let used = self
            .token
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let attempt = |token: &str| self.attempt(token, bytes, calls, method.clone(), path, body);
        match attempt(&used) {
            Err(Failure {
                problem: Problem::SignIn,
                ..
            }) => {
                let fresh = (self.renew)(&used)?;
                self.token
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone_from(&fresh);
                attempt(&fresh)
            }
            other => other,
        }
    }

    fn attempt(
        &self,
        token: &str,
        bytes: u64,
        calls: usize,
        method: Method,
        path: &str,
        body: Option<&Value>,
    ) -> Result<Reply, Failure> {
        // A refusal is an answer to read, and nothing is ever written anywhere but where it was
        // addressed.
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(if bytes > ONE { 60 } else { 20 })))
            .http_status_as_error(false)
            .max_redirects(0)
            .tls_config(tls::system_roots())
            .build()
            .into();
        let (name, value) = match self.manner.key {
            Key::Bearer => ("Authorization", format!("Bearer {token}")),
            Key::Header(name) => (name, token.to_owned()),
        };
        let request = Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.base))
            .header("Accept", "application/json")
            .header("User-Agent", self.manner.user_agent)
            .header(name, value);
        let reply = call_up_to(bytes, self.limiter, calls, || match body {
            Some(body) => agent.run(
                request
                    .header("Content-Type", "application/json")
                    .body(body.to_string())?,
            ),
            None => agent.run(request.body(())?),
        })?;
        if let Some(problem) = (self.manner.refusal)(&reply) {
            return Err(problem.into());
        }
        match reply.failure(reply.status) {
            Some(failure) => Err(failure),
            None => Ok(reply),
        }
    }
}

fn read(reply: &Reply) -> Result<Value, Failure> {
    serde_json::from_slice(&reply.body).map_err(|_| Problem::Garbled.into())
}

/// For a service whose tokens are not renewed: the user signs in again.
pub fn no_renewal() -> Renew {
    Box::new(|_| Err(Problem::SignIn.into()))
}

pub(crate) fn number(value: &Value) -> Option<u32> {
    match value {
        Value::String(text) => text.parse().ok(),
        value => value.as_u64().and_then(|n| u32::try_from(n).ok()),
    }
}

/// A number that says nothing when it is zero, such as a length or an id.
pub(crate) fn positive(value: &Value) -> Option<u32> {
    number(value).filter(|n| *n > 0)
}

/// A date and time as milliseconds since 1970, 0 when there is none.
pub(crate) fn moment(value: &Value) -> i64 {
    value
        .as_str()
        .and_then(|at| at.parse::<jiff::Timestamp>().ok())
        .map_or(0, |at| at.as_millisecond())
}
