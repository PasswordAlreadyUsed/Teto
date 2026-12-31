//! Sending an entry of the local list to a service.
//!
//! [`send`] reads the entry from the service, asks [`crate::domain::upload`] what must be written
//! there, writes it, then compares the answer with what was expected. A service that receives
//! uploads only has to provide [`ListWriter`].
//!
//! Blocking functions. No message contains a token or an account name.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ureq::Body;
use ureq::http::Response;

use crate::domain::score::Scored;
use crate::domain::sync::Field;
use crate::domain::upload::{
    Answer, ByHand, Change, Found, Known, Plan, Problem, Service, differences, plan,
};
use crate::domain::watchlist::{Entry, Status};
use crate::services::limit::Limiter;

/// Number of attempts at an upload that the service refuses for a time.
pub const ATTEMPTS: u32 = 8;
/// The wait after the first failure, which then doubles up to `RETRY_MAX`.
const RETRY_FIRST: Duration = Duration::from_secs(30);
const RETRY_MAX: Duration = Duration::from_secs(60 * 60);
/// A longer wait announced by a service is an error on its part.
const AFTER_MAX: Duration = Duration::from_secs(24 * 60 * 60);
/// A service that forbids access (403) may take us for an abuser: nothing is asked of it for a
/// while.
const FORBIDDEN_REST: Duration = Duration::from_secs(10 * 60);
/// The wait of a saturated service that does not announce one: one minute for AniList.
const BUSY_REST: Duration = Duration::from_secs(60);
/// Maximum size accepted for responses.
const MAX_BYTES: u64 = 1024 * 1024;

/// A failure, and the wait the service asks for before talking to it again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub problem: Problem,
    pub after: Option<Duration>,
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        Self {
            problem,
            after: None,
        }
    }
}

/// What a service must be able to do to receive uploads.
pub trait ListWriter {
    /// What the service knows of the anime and of its place in the account's list. Must fail if the
    /// account is not recognized: an entry that is not seen must not pass for absent.
    fn find(&self, job: &Job) -> Result<Found, Failure>;

    /// Writes these fields, and no others, after a `find` of the same upload. In a single request
    /// if the service allows it; otherwise, a write cut off at any moment must be able to be
    /// resumed by a new upload.
    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure>;

    /// Removes from the account's list the entry that the `find` of the same upload has just seen.
    /// [`Problem::Unknown`] means that it is no longer there.
    fn remove(&self, job: &Job) -> Result<(), Failure>;
}

/// What must be sent.
#[derive(Debug, Clone)]
pub struct Job {
    pub service: Service,
    /// The local entry as it is now.
    pub entry: Entry,
    pub hand: ByHand,
    /// What is kept of the service's entry.
    pub known: Known,
}

/// Where the service's entry was and where it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sent {
    pub fields: Vec<Field>,
    /// The status and progress from before, if the anime was in the list.
    pub from: Option<(Status, u32)>,
    pub to: (Status, u32),
    /// The new date of the service's entry, if it has one.
    pub seen_at: Option<i64>,
    pub looked: Looked,
}

/// What an upload learned from the service, whether it wrote or not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Looked {
    /// The score it has now.
    pub score: Option<Scored>,
    /// The address of the anime on the site, known for certain.
    pub page: Option<String>,
    /// What the service says differently from the local list, and which is left there.
    pub kept: Vec<Field>,
}

/// How an upload ended, if it did not fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The upload is no longer allowed: nothing was written.
    Stopped,
    /// The service already had everything that could be sent.
    Same(Looked),
    Sent(Sent),
}

/// Sends an entry: reads, compares, writes, checks. `allowed` is asked just before the reading,
/// then just before the writing, which then goes through to the end: a rate limit can separate them
/// for a long time.
pub fn send(
    job: &Job,
    writer: &dyn ListWriter,
    allowed: &dyn Fn() -> bool,
) -> Result<Outcome, Failure> {
    if !job.service.can_find(&job.entry.ids) {
        return Err(Problem::Unknown.into());
    }
    if !job.service.takes(&job.entry) {
        return Ok(Outcome::Same(Looked::default()));
    }
    if !allowed() {
        return Ok(Outcome::Stopped);
    }
    let found = writer.find(job)?;
    let Plan { change, kept } = plan(job.service, &job.entry, &found, job.hand, job.known)?;
    let scored = |entry: &Entry| {
        let score = Scored {
            score: entry.score,
            at: 0,
            entry_at: entry.updated_at,
        };
        // Without a score too: it is the trace that the anime is in the account's list.
        (!job.service.is_unofficial()).then_some(score)
    };
    if change.is_empty() {
        return Ok(Outcome::Same(Looked {
            score: found.there.as_ref().and_then(|there| scored(&there.entry)),
            page: found.ids.nautiljon,
            kept,
        }));
    }
    if !allowed() {
        return Ok(Outcome::Stopped);
    }
    let answer = writer.write(job, &change)?;
    let before = found.there.map(|there| there.entry);
    let planned = || change.over(&before.clone().unwrap_or_default());
    let expected = answer.expected.clone().unwrap_or_else(planned);
    let differs = differences(job.service, &expected, &answer);
    if !differs.is_empty() {
        return Err(Problem::Differs(differs).into());
    }
    Ok(Outcome::Sent(Sent {
        fields: change.fields(),
        from: before.map(|entry| (entry.status, entry.progress)),
        to: (expected.status, expected.progress),
        seen_at: Some(answer.entry.updated_at).filter(|at| *at > 0),
        looked: Looked {
            score: scored(&answer.entry),
            page: answer.page,
            kept,
        },
    }))
}

/// How a removal ended, if it did not fail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Removed {
    /// The removal is no longer allowed: nothing was done.
    Stopped,
    /// The anime was not, or no longer, in the account's list.
    Absent,
    Done,
}

/// Removes the anime of `job` from the account's list, for good: only the user asks for it, anime
/// by anime. The anime is the one named by the service's identifier, never a title. `allowed` is
/// asked as for [`send`].
pub fn remove(
    job: &Job,
    writer: &dyn ListWriter,
    allowed: &dyn Fn() -> bool,
) -> Result<Removed, Failure> {
    if job.service.key(&job.entry.ids).is_none() {
        return Err(Problem::Unidentified.into());
    }
    if !allowed() {
        return Ok(Removed::Stopped);
    }
    // An anime that the service no longer knows is in nobody's list.
    let gone =
        |failure: &Failure| failure.problem == Problem::Unknown && !job.service.is_unofficial();
    let found = match writer.find(job) {
        Err(failure) if gone(&failure) => return Ok(Removed::Absent),
        found => found?,
    };
    let other = |mine: Option<u32>, its: Option<u32>| mine.zip(its).is_some_and(|(a, b)| a != b);
    let ids = &job.entry.ids;
    if other(ids.mal, found.ids.mal) || other(ids.anilist, found.ids.anilist) {
        return Err(Problem::OtherAnime.into());
    }
    if found.there.is_none() {
        return Ok(Removed::Absent);
    }
    if !allowed() {
        return Ok(Removed::Stopped);
    }
    match writer.remove(job) {
        Err(failure) if gone(&failure) => Ok(Removed::Absent),
        removed => removed.map(|()| Removed::Done),
    }
}

/// How long to wait before the next attempt, `attempts` attempts having failed. `chance` goes from
/// 0 to 1 and spreads the attempts, so that several do not fall together. What the service asks for
/// is a minimum.
pub fn retry_after(attempts: u32, asked: Option<Duration>, chance: f64) -> Duration {
    let doubled = RETRY_FIRST.saturating_mul(1 << attempts.saturating_sub(1).min(16));
    let spread = 0.75 + 0.5 * chance.clamp(0., 1.);
    let rest = doubled.min(RETRY_MAX).mul_f64(spread);
    rest.max(asked.unwrap_or_default())
}

/// A random number between 0 and 1, for [`retry_after`].
pub fn chance() -> f64 {
    let mut byte = [0u8; 1];
    // Without randomness, the attempts are only less spread out.
    let _ = getrandom::fill(&mut byte);
    f64::from(byte[0]) / 255.
}

/// The response of a service, read in full, whatever its code.
pub(crate) struct Reply {
    pub status: u16,
    pub after: Option<Duration>,
    pub body: Vec<u8>,
}

impl Reply {
    /// The failure that the HTTP code `status` states, if it states one.
    pub(crate) fn failure(&self, status: u16) -> Option<Failure> {
        let problem = match status {
            200..=299 => return None,
            401 => Problem::SignIn,
            404 => Problem::Unknown,
            408 => Problem::Timeout,
            429 => Problem::Busy,
            500.. => Problem::Down(status),
            _ => Problem::Refused(status),
        };
        let after = match problem {
            Problem::Busy => Some(self.after.unwrap_or(BUSY_REST)),
            Problem::Refused(403) => Some(self.after.unwrap_or(FORBIDDEN_REST)),
            _ => self.after,
        };
        Some(Failure { problem, after })
    }
}

/// Makes a request in turn. `calls` is the number of requests that must be able to follow one
/// another. The agent must return the error codes as responses.
pub(crate) fn call(
    limiter: &Limiter,
    calls: usize,
    request: impl FnOnce() -> Result<Response<Body>, ureq::Error>,
) -> Result<Reply, Failure> {
    call_up_to(MAX_BYTES, limiter, calls, request)
}

/// Like [`call`], for a response of at most `bytes` bytes: a whole list.
pub(crate) fn call_up_to(
    bytes: u64,
    limiter: &Limiter,
    calls: usize,
    request: impl FnOnce() -> Result<Response<Body>, ureq::Error>,
) -> Result<Reply, Failure> {
    limiter.wait_for(calls);
    let mut response = request().map_err(unreached)?;
    let number = |name: &str| {
        let value = response.headers().get(name)?.to_str().ok()?;
        value.trim().parse::<u64>().ok()
    };
    let status = response.status().as_u16();
    let after = number("retry-after")
        .or_else(|| {
            let reset = number("x-ratelimit-reset").filter(|_| status == 429)?;
            let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?;
            Some(reset.saturating_sub(now.as_secs()))
        })
        .map(|seconds| Duration::from_secs(seconds).min(AFTER_MAX));
    if status == 429 {
        limiter.block(after.unwrap_or(BUSY_REST));
    } else if number("x-ratelimit-remaining") == Some(0) {
        limiter.block(BUSY_REST);
    }
    let body = response
        .body_mut()
        .with_config()
        .limit(bytes)
        .read_to_vec()
        .map_err(unreached)?;
    Ok(Reply {
        status,
        after,
        body,
    })
}

/// The failure of a request left without a response. The message from `ureq` is not copied: it may
/// contain the requested address.
pub(crate) fn unreached(error: ureq::Error) -> Failure {
    match error {
        ureq::Error::Timeout(_) => Problem::Timeout,
        ureq::Error::BodyExceedsLimit(_) | ureq::Error::Protocol(_) => Problem::Garbled,
        _ => Problem::Offline,
    }
    .into()
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Instant;

    use super::*;
    use crate::domain::watchlist::AnimeIds;
    use crate::services::{anilist, mal};

    const TOKEN: &str = "a-secret-token";

    /// A service on loopback: answers each request with the next of `answers` (a status line,
    /// extra headers and a body), and hands over what it was asked.
    pub(crate) struct Fake {
        pub(crate) base: String,
        asked: Receiver<String>,
    }

    impl Fake {
        pub(crate) fn new(answers: Vec<(&'static str, &'static str, String)>) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").expect("listen");
            let base = format!("http://{}", listener.local_addr().expect("address"));
            let (sender, asked) = channel();
            std::thread::spawn(move || {
                for (status, headers, body) in answers {
                    let Ok((mut stream, _)) = listener.accept() else {
                        return;
                    };
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                    let mut request = Vec::new();
                    let mut part = [0u8; 4096];
                    while !whole(&request) {
                        match stream.read(&mut part) {
                            Ok(0) | Err(_) => break,
                            Ok(count) => request.extend_from_slice(&part[..count]),
                        }
                    }
                    let _ = sender.send(String::from_utf8_lossy(&request).into_owned());
                    if status == "silence" {
                        std::thread::sleep(Duration::from_millis(1500));
                        continue;
                    }
                    let _ = write!(
                        stream,
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{headers}Connection: close\r\n\r\n{body}",
                        body.len()
                    );
                }
            });
            Self { base, asked }
        }

        /// What the service was asked so far.
        pub(crate) fn asked(&self) -> Vec<String> {
            self.asked.try_iter().collect()
        }

        fn mal(&self, renew: mal::Renew) -> mal::Writer {
            mal::Writer::at(&self.base, TOKEN.to_owned(), renew, limiter())
        }

        fn anilist(&self) -> anilist::Writer {
            anilist::Writer::at(&self.base, TOKEN.to_owned(), limiter())
        }
    }

    /// Whether the headers and the body they announce were read.
    fn whole(request: &[u8]) -> bool {
        let text = String::from_utf8_lossy(request);
        let Some((head, body)) = text.split_once("\r\n\r\n") else {
            return false;
        };
        let length = head
            .lines()
            .find_map(|line| {
                line.to_ascii_lowercase()
                    .strip_prefix("content-length:")
                    .map(|length| length.trim().parse::<usize>().unwrap_or(0))
            })
            .unwrap_or(0);
        body.len() >= length
    }

    pub(crate) fn limiter() -> &'static Limiter {
        Box::leak(Box::new(Limiter::new(Duration::ZERO, None)))
    }

    pub(crate) fn no_renewal() -> mal::Renew {
        Box::new(|_| Err(Problem::SignIn.into()))
    }

    /// The JSON a request carries.
    pub(crate) fn sent(request: &str) -> serde_json::Value {
        let body = request.split_once("\r\n\r\n").map(|(_, body)| body);
        serde_json::from_str(body.unwrap_or_default()).unwrap_or_default()
    }

    /// The method and the path of each request.
    pub(crate) fn paths(asked: &[String]) -> Vec<&str> {
        asked
            .iter()
            .filter_map(|request| request.split(" HTTP/").next())
            .collect()
    }

    pub(crate) fn ok(body: impl Into<String>) -> (&'static str, &'static str, String) {
        ("200 OK", "", body.into())
    }

    pub(crate) fn job(service: Service, status: Status, progress: u32) -> Job {
        Job {
            service,
            entry: Entry {
                title: "Some Show".into(),
                ids: AnimeIds {
                    mal: Some(5),
                    anilist: Some(7),
                    ..AnimeIds::default()
                },
                status,
                progress,
                total: Some(12),
                updated_at: 1_800_000_000_000,
                ..Entry::default()
            },
            hand: ByHand::default(),
            known: Known::default(),
        }
    }

    fn mal_found(list: &str) -> (&'static str, &'static str, String) {
        (
            "200 OK",
            "",
            format!(r#"{{"id":5,"title":"Some Show","num_episodes":12{list}}}"#),
        )
    }

    fn mal_listed(status: &str, seen: u32, again: bool, times: u32) -> String {
        format!(
            r#"{{"status":"{status}","score":0,"num_episodes_watched":{seen},"is_rewatching":{again},"num_times_rewatched":{times},"updated_at":"2026-01-02T03:04:05+00:00"}}"#
        )
    }

    fn mal_there(
        status: &str,
        seen: u32,
        again: bool,
        times: u32,
    ) -> (&'static str, &'static str, String) {
        let list = mal_listed(status, seen, again, times);
        mal_found(&format!(r#","my_list_status":{list}"#))
    }

    fn always() -> bool {
        true
    }

    /// The body of a request.
    fn body(request: &str) -> &str {
        request.split_once("\r\n\r\n").expect("body").1
    }

    #[test]
    fn my_anime_list_is_read_then_written_with_only_what_changes() {
        let service = Fake::new(vec![
            mal_there("watching", 4, false, 0),
            ("200 OK", "", mal_listed("watching", 5, false, 0)),
        ]);
        let sent = send(
            &job(Service::MyAnimeList, Status::Watching, 5),
            &service.mal(no_renewal()),
            &always,
        )
        .expect("sent");
        assert_eq!(
            sent,
            Outcome::Sent(Sent {
                fields: vec![Field::Progress],
                from: Some((Status::Watching, 4)),
                to: (Status::Watching, 5),
                seen_at: Some(1_767_323_045_000),
                looked: Looked {
                    score: Some(Scored {
                        entry_at: 1_767_323_045_000,
                        ..Scored::default()
                    }),
                    page: None,
                    kept: Vec::new(),
                },
            })
        );
        let asked = service.asked();
        assert!(asked[0].starts_with(
            "GET /anime/5?fields=num_episodes,my_list_status{start_date,finish_date,num_times_rewatched} "
        ) || asked[0].starts_with(
            "GET /anime/5?fields=num_episodes,my_list_status%7Bstart_date,finish_date,num_times_rewatched%7D "
        ), "{}", asked[0]);
        assert!(asked[1].starts_with("PUT /anime/5/my_list_status "));
        assert!(
            asked[1]
                .to_ascii_lowercase()
                .contains("content-type: application/x-www-form-urlencoded")
        );
        assert_eq!(body(&asked[1]), "num_watched_episodes=5");
        for request in &asked {
            assert!(request.contains(&format!("Bearer {TOKEN}")));
            // Without the client id, a request with a bad token cannot pass for an anonymous one.
            assert!(!request.to_ascii_lowercase().contains("x-mal-client-id"));
        }
    }

    #[test]
    fn a_rewatch_on_my_anime_list_is_one_request_that_stays_completed() {
        let service = Fake::new(vec![
            mal_there("completed", 12, false, 0),
            ("200 OK", "", mal_listed("completed", 1, true, 0)),
            mal_there("completed", 11, true, 0),
            ("200 OK", "", mal_listed("completed", 12, false, 1)),
        ]);
        let writer = service.mal(no_renewal());
        let started = job(Service::MyAnimeList, Status::Rewatching, 1);
        assert!(matches!(
            send(&started, &writer, &always),
            Ok(Outcome::Sent(_))
        ));
        let mut ended = job(Service::MyAnimeList, Status::Completed, 12);
        ended.entry.rewatches = 1;
        assert!(matches!(
            send(&ended, &writer, &always),
            Ok(Outcome::Sent(_))
        ));
        let asked = service.asked();
        assert_eq!(
            body(&asked[1]),
            "status=completed&is_rewatching=true&num_watched_episodes=1"
        );
        assert_eq!(
            body(&asked[3]),
            "status=completed&is_rewatching=false&num_watched_episodes=12&num_times_rewatched=1"
        );
    }

    #[test]
    fn an_anime_absent_from_my_anime_list_is_added_with_its_dates_and_score() {
        let service = Fake::new(vec![
            mal_found(""),
            (
                "200 OK",
                "",
                r#"{"status":"completed","score":9,"num_episodes_watched":12,"is_rewatching":false,"updated_at":"2026-01-02T03:04:05+00:00"}"#.into(),
            ),
        ]);
        let mut whole = job(Service::MyAnimeList, Status::Completed, 12);
        whole.entry.score = Some(85);
        whole.entry.started_on = "2026-01-01".parse().ok();
        whole.entry.finished_on = "2026-01-20".parse().ok();
        // The answer does not speak of the dates: that is no difference.
        let sent = send(&whole, &service.mal(no_renewal()), &always);
        assert!(
            matches!(sent, Ok(Outcome::Sent(Sent { from: None, .. }))),
            "{sent:?}"
        );
        assert_eq!(
            body(&service.asked()[1]),
            "status=completed&is_rewatching=false&score=9&num_watched_episodes=12\
             &start_date=2026-01-01&finish_date=2026-01-20"
        );
    }

    #[test]
    fn nothing_is_written_when_there_is_nothing_to_say_or_sending_was_stopped() {
        let service = Fake::new(vec![
            mal_there("completed", 12, false, 0),
            mal_there("watching", 1, false, 0),
        ]);
        let writer = service.mal(no_renewal());
        let watching = job(Service::MyAnimeList, Status::Watching, 5);
        let same = send(&watching, &writer, &always);
        assert!(matches!(same, Ok(Outcome::Same(_))), "{same:?}");
        // Turned off before anything, then between the read and the write.
        assert_eq!(send(&watching, &writer, &|| false), Ok(Outcome::Stopped));
        assert_eq!(service.asked().len(), 1);
        let asks = AtomicUsize::new(0);
        let once = || asks.fetch_add(1, Ordering::Relaxed) == 0;
        assert_eq!(send(&watching, &writer, &once), Ok(Outcome::Stopped));
        let asked = service.asked();
        assert_eq!(asked.len(), 1);
        assert!(asked[0].starts_with("GET "));
    }

    #[test]
    fn an_expired_token_is_renewed_once_and_the_request_made_again() {
        let expired = || {
            (
                "401 Unauthorized",
                "",
                r#"{"error":"invalid_token"}"#.to_owned(),
            )
        };
        let service = Fake::new(vec![
            expired(),
            mal_there("watching", 4, false, 0),
            ("200 OK", "", mal_listed("watching", 5, false, 0)),
        ]);
        let renew: mal::Renew = Box::new(|stale| {
            assert_eq!(stale, TOKEN);
            Ok("fresh".to_owned())
        });
        let watching = job(Service::MyAnimeList, Status::Watching, 5);
        let sent = send(&watching, &service.mal(renew), &always);
        assert!(matches!(sent, Ok(Outcome::Sent(_))), "{sent:?}");
        let asked = service.asked();
        assert!(asked[1].contains("Bearer fresh") && asked[2].contains("Bearer fresh"));

        // Refused again: the user has to sign in, and nothing was written.
        let service = Fake::new(vec![expired(), expired()]);
        let renew: mal::Renew = Box::new(|_| Ok("fresh".to_owned()));
        let failure = send(&watching, &service.mal(renew), &always).expect_err("refused");
        assert_eq!(failure.problem, Problem::SignIn);
        assert!(
            service
                .asked()
                .iter()
                .all(|asked| asked.starts_with("GET "))
        );
    }

    #[test]
    fn each_refusal_says_whether_and_when_to_try_again() {
        let watching = job(Service::MyAnimeList, Status::Watching, 5);
        for (status, headers, problem, passing, after) in [
            (
                "429 Too Many Requests",
                "Retry-After: 7\r\n",
                Problem::Busy,
                true,
                Some(7),
            ),
            ("429 Too Many Requests", "", Problem::Busy, true, Some(60)),
            (
                "503 Unavailable",
                "Retry-After: 9\r\n",
                Problem::Down(503),
                true,
                Some(9),
            ),
            ("500 Error", "", Problem::Down(500), true, None),
            ("400 Bad Request", "", Problem::Refused(400), false, None),
            ("403 Forbidden", "", Problem::Refused(403), false, Some(600)),
            ("404 Not Found", "", Problem::Unknown, false, None),
            (
                "302 Found",
                "Location: http://127.0.0.1:1/\r\n",
                Problem::Refused(302),
                false,
                None,
            ),
            ("200 OK", "", Problem::Garbled, true, None),
        ] {
            let service = Fake::new(vec![(status, headers, "<html>".to_owned())]);
            let failure = send(&watching, &service.mal(no_renewal()), &always).expect_err(status);
            assert_eq!(failure.problem, problem, "{status}");
            assert_eq!(failure.problem.passing(), passing, "{status}");
            assert_eq!(failure.after, after.map(Duration::from_secs), "{status}");
            assert_eq!(service.asked().len(), 1, "{status}");
        }
    }

    #[test]
    fn a_service_that_is_silent_or_absent_is_tried_again_later() {
        let watching = job(Service::MyAnimeList, Status::Watching, 5);
        let service = Fake::new(vec![("silence", "", String::new())]);
        let writer = service.mal(no_renewal()).within(Duration::from_millis(300));
        let failure = send(&watching, &writer, &always).expect_err("silent");
        assert_eq!(failure.problem, Problem::Timeout);

        // A port nobody listens on.
        let closed = TcpListener::bind("127.0.0.1:0").expect("listen");
        let base = format!("http://{}", closed.local_addr().expect("address"));
        drop(closed);
        let writer = mal::Writer::at(&base, TOKEN.to_owned(), no_renewal(), limiter());
        let failure = send(&watching, &writer, &always).expect_err("closed");
        assert_eq!(failure.problem, Problem::Offline);
        assert!(failure.problem.passing());
    }

    #[test]
    fn a_busy_service_holds_back_the_next_request_of_everyone() {
        let service = Fake::new(vec![
            ("429 Too Many Requests", "Retry-After: 1\r\n", String::new()),
            mal_there("completed", 12, false, 0),
        ]);
        let writer = service.mal(no_renewal());
        let watching = job(Service::MyAnimeList, Status::Watching, 5);
        let start = Instant::now();
        assert!(send(&watching, &writer, &always).is_err());
        assert!(matches!(
            send(&watching, &writer, &always),
            Ok(Outcome::Same(_))
        ));
        assert!(start.elapsed() >= Duration::from_millis(950));
    }

    fn ani_found(entry: &str) -> (&'static str, &'static str, String) {
        (
            "200 OK",
            "",
            format!(
                r#"{{"data":{{"Viewer":{{"id":3}},"Media":{{"id":7,"idMal":5,"episodes":12,"mediaListEntry":{entry}}}}}}}"#
            ),
        )
    }

    fn ani_entry(status: &str, seen: u32, repeat: u32, rest: &str) -> String {
        format!(
            r#"{{"mediaId":7,"status":"{status}","progress":{seen},"repeat":{repeat},"score":0,"updatedAt":1767323045,"startedAt":{{"year":null,"month":null,"day":null}},"completedAt":{{"year":null,"month":null,"day":null}}{rest}}}"#
        )
    }

    fn ani_saved(entry: String) -> (&'static str, &'static str, String) {
        (
            "200 OK",
            "",
            format!(r#"{{"data":{{"SaveMediaListEntry":{entry}}}}}"#),
        )
    }

    #[test]
    fn ani_list_is_read_then_written_with_only_the_arguments_that_change() {
        let dated = r#","startedAt":{"year":2026,"month":1,"day":2},"completedAt":{"year":2026,"month":1,"day":20}"#;
        let service = Fake::new(vec![
            ani_found("null"),
            ani_saved(
                ani_entry("COMPLETED", 12, 2, dated).replace(r#""score":0"#, r#""score":85"#),
            ),
            ani_found(&ani_entry("CURRENT", 4, 0, "")),
            ani_saved(ani_entry("CURRENT", 5, 0, "")),
        ]);
        let writer = service.anilist();
        let mut whole = job(Service::AniList, Status::Completed, 12);
        whole.entry.score = Some(85);
        whole.entry.rewatches = 2;
        whole.entry.started_on = "2026-01-02".parse().ok();
        whole.entry.finished_on = "2026-01-20".parse().ok();
        let sent = send(&whole, &writer, &always);
        assert!(matches!(sent, Ok(Outcome::Sent(_))), "{sent:?}");
        let watching = job(Service::AniList, Status::Watching, 5);
        assert!(matches!(
            send(&watching, &writer, &always),
            Ok(Outcome::Sent(_))
        ));

        let asked: Vec<serde_json::Value> = service
            .asked()
            .iter()
            .map(|asked| serde_json::from_str(body(asked)).expect("json"))
            .collect();
        assert_eq!(asked[0]["variables"], serde_json::json!({ "id": 7 }));
        assert_eq!(
            asked[1]["variables"],
            serde_json::json!({
                "mediaId": 7, "status": "COMPLETED", "progress": 12, "scoreRaw": 85, "repeat": 2,
                "startedAt": { "year": 2026, "month": 1, "day": 2 },
                "completedAt": { "year": 2026, "month": 1, "day": 20 },
            })
        );
        // An argument left out stays as it is there; one sent as null could be cleared.
        assert_eq!(
            asked[3]["variables"],
            serde_json::json!({ "mediaId": 7, "progress": 5 })
        );
        let query = asked[3]["query"].as_str().expect("query");
        assert!(
            query.starts_with(
                "mutation ($mediaId: Int, $progress: Int) { \
             SaveMediaListEntry(mediaId: $mediaId, progress: $progress) {"
            ),
            "{query}"
        );
    }

    #[test]
    fn a_rewatch_on_ani_list_is_repeating_then_completed_with_its_count() {
        let service = Fake::new(vec![
            ani_found(&ani_entry("COMPLETED", 12, 1, "")),
            ani_saved(ani_entry("REPEATING", 1, 1, "")),
            ani_found(&ani_entry("REPEATING", 11, 1, "")),
            ani_saved(ani_entry("COMPLETED", 12, 2, "")),
        ]);
        let writer = service.anilist();
        let mut again = job(Service::AniList, Status::Rewatching, 1);
        again.entry.rewatches = 1;
        assert!(matches!(
            send(&again, &writer, &always),
            Ok(Outcome::Sent(_))
        ));
        let mut ended = job(Service::AniList, Status::Completed, 12);
        ended.entry.rewatches = 2;
        assert!(matches!(
            send(&ended, &writer, &always),
            Ok(Outcome::Sent(_))
        ));
        let asked = service.asked();
        let variables = |at: usize| -> serde_json::Value {
            let asked: serde_json::Value = serde_json::from_str(body(&asked[at])).expect("json");
            asked["variables"].clone()
        };
        assert_eq!(
            variables(1),
            serde_json::json!({ "mediaId": 7, "status": "REPEATING", "progress": 1 })
        );
        assert_eq!(
            variables(3),
            serde_json::json!({
                "mediaId": 7, "status": "COMPLETED", "progress": 12, "repeat": 2
            })
        );
    }

    #[test]
    fn what_ani_list_says_inside_its_answer_counts_more_than_its_code() {
        let refusal = |status: u16, message: &str| {
            format!(
                r#"{{"errors":[{{"message":"{message}","status":{status}}}],"data":{{"Viewer":null,"Media":null}}}}"#
            )
        };
        for (line, body, problem) in [
            ("200 OK", refusal(401, "Unauthorized."), Problem::SignIn),
            (
                "400 Bad Request",
                refusal(400, "Invalid token"),
                Problem::SignIn,
            ),
            ("200 OK", refusal(404, "Not Found."), Problem::Unknown),
            ("200 OK", refusal(429, "Too Many Requests."), Problem::Busy),
            ("200 OK", refusal(500, "Internal"), Problem::Down(500)),
            (
                "400 Bad Request",
                refusal(400, "validation"),
                Problem::Refused(400),
            ),
            // Not signed in and no error: the entry it does not show may well exist.
            (
                "200 OK",
                r#"{"data":{"Viewer":null,"Media":{"id":7,"mediaListEntry":null}}}"#.into(),
                Problem::SignIn,
            ),
            ("200 OK", "{}".into(), Problem::Garbled),
        ] {
            let service = Fake::new(vec![(line, "", body)]);
            let watching = job(Service::AniList, Status::Watching, 5);
            let failure = send(&watching, &service.anilist(), &always).expect_err("refused");
            assert_eq!(failure.problem, problem);
        }
    }

    #[test]
    fn an_answer_that_differs_and_an_anime_that_is_another_are_reported() {
        let service = Fake::new(vec![
            ani_found(&ani_entry("CURRENT", 4, 0, "")),
            ani_saved(ani_entry("CURRENT", 4, 0, "")),
            ani_found("null"),
        ]);
        let writer = service.anilist();
        let mut watching = job(Service::AniList, Status::Watching, 5);
        let failure = send(&watching, &writer, &always).expect_err("differs");
        assert_eq!(failure.problem, Problem::Differs(vec![Field::Progress]));
        // The id of one season with the MyAnimeList id of another.
        watching.entry.ids.mal = Some(99);
        let failure = send(&watching, &writer, &always).expect_err("another anime");
        assert_eq!(failure.problem, Problem::OtherAnime);
        assert_eq!(service.asked().len(), 3);
    }

    #[test]
    fn my_anime_list_forgets_an_anime_that_was_read_first_and_only_once() {
        let service = Fake::new(vec![
            mal_there("watching", 4, false, 0),
            ("200 OK", "", String::new()),
            // Gone between the read and the removal, then not listed at all.
            mal_there("watching", 4, false, 0),
            ("404 Not Found", "", "{}".into()),
            mal_found(""),
        ]);
        let writer = service.mal(no_renewal());
        let watching = job(Service::MyAnimeList, Status::Watching, 5);
        assert_eq!(remove(&watching, &writer, &always), Ok(Removed::Done));
        assert_eq!(remove(&watching, &writer, &always), Ok(Removed::Absent));
        assert_eq!(remove(&watching, &writer, &always), Ok(Removed::Absent));
        let asked = service.asked();
        assert_eq!(asked.len(), 5);
        assert!(asked[1].starts_with("DELETE /anime/5/my_list_status "));
        assert!(asked[1].contains(&format!("Bearer {TOKEN}")));
        assert!(asked[4].starts_with("GET "));
    }

    #[test]
    fn ani_list_forgets_the_entry_it_just_gave_and_not_the_anime_number() {
        let listed = || ani_found(&ani_entry("CURRENT", 4, 0, r#","id":987"#));
        let deleted = |deleted: bool| {
            let body = format!(r#"{{"data":{{"DeleteMediaListEntry":{{"deleted":{deleted}}}}}}}"#);
            ("200 OK", "", body)
        };
        let service = Fake::new(vec![
            listed(),
            deleted(true),
            ani_found("null"),
            listed(),
            deleted(false),
            // The answer does not name the entry: nothing is removed.
            ani_found(&ani_entry("CURRENT", 4, 0, "")),
        ]);
        let writer = service.anilist();
        let watching = job(Service::AniList, Status::Watching, 5);
        assert_eq!(remove(&watching, &writer, &always), Ok(Removed::Done));
        assert_eq!(remove(&watching, &writer, &always), Ok(Removed::Absent));
        for _ in 0..2 {
            let failure = remove(&watching, &writer, &always).expect_err("not removed");
            assert_eq!(failure.problem, Problem::Garbled);
        }
        let asked = service.asked();
        let removal: serde_json::Value = serde_json::from_str(body(&asked[1])).expect("json");
        assert_eq!(removal["variables"], serde_json::json!({ "id": 987 }));
        assert_eq!(asked.len(), 6);
    }

    #[test]
    fn nothing_is_removed_on_a_doubt_or_once_it_is_no_longer_allowed() {
        let service = Fake::new(vec![
            ani_found(&ani_entry("CURRENT", 4, 0, r#","id":987"#)),
            ani_found(&ani_entry("CURRENT", 4, 0, r#","id":987"#)),
        ]);
        let writer = service.anilist();
        let mut watching = job(Service::AniList, Status::Watching, 5);
        assert_eq!(remove(&watching, &writer, &|| false), Ok(Removed::Stopped));
        let asks = AtomicUsize::new(0);
        let once = || asks.fetch_add(1, Ordering::Relaxed) == 0;
        assert_eq!(remove(&watching, &writer, &once), Ok(Removed::Stopped));
        // The id of one season with the MyAnimeList id of another.
        watching.entry.ids.mal = Some(99);
        let failure = remove(&watching, &writer, &always).expect_err("another anime");
        assert_eq!(failure.problem, Problem::OtherAnime);
        // Without the service's own id, a title is not enough.
        watching.entry.ids.anilist = None;
        let failure = remove(&watching, &writer, &always).expect_err("no id");
        assert_eq!(failure.problem, Problem::Unidentified);
        let asked = service.asked();
        assert_eq!(asked.len(), 2);
        assert!(asked.iter().all(|asked| !asked.contains("mutation")));
    }

    #[test]
    fn no_failure_shows_the_token_or_the_address() {
        let service = Fake::new(vec![("400 Bad Request", "", TOKEN.to_owned())]);
        let watching = job(Service::MyAnimeList, Status::Watching, 5);
        let failure = send(&watching, &service.mal(no_renewal()), &always).expect_err("refused");
        let shown = format!("{failure:?}");
        assert!(!shown.contains(TOKEN) && !shown.contains("127.0.0.1"));
    }

    #[test]
    fn waits_double_up_to_an_hour_spread_out_and_respect_what_is_asked() {
        let wait = |attempts, asked: Option<u64>, chance| {
            retry_after(attempts, asked.map(Duration::from_secs), chance).as_secs()
        };
        assert_eq!((wait(1, None, 0.5), wait(2, None, 0.5)), (30, 60));
        assert_eq!((wait(3, None, 0.5), wait(9, None, 0.5)), (120, 3600));
        assert_eq!(wait(u32::MAX, None, 1.), 4500);
        assert!(wait(1, None, 0.) < wait(1, None, 1.));
        assert_eq!(wait(1, Some(300), 0.5), 300);
        assert_eq!(wait(5, Some(1), 0.5), 480);
    }
}
