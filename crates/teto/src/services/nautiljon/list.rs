//! The anime list of a Nautiljon account, read and written the way its pages do.
//!
//! The site has no API: everything known about its pages, their addresses and their responses is
//! here, and nowhere else (`docs/nautiljon.md`). Nothing is guessed. A page, a field or a response
//! that are not exactly the expected ones stop everything, and nothing is written: better to send
//! nothing than to send at random.
//!
//! A send takes several requests, spaced out ([`Gap`]). Cut off anywhere, it is resumed from the
//! start, and the new read leaves only what is missing to do.
//!
//! Tokens, the account name and cookies are never logged, and no type here shows them in its
//! `Debug`.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use jiff::civil::Date;

use crate::data::import::csv_rows;
use crate::data::watchlist::now;
use crate::domain::page;
use crate::domain::sync::Field;
use crate::domain::upload::{Answer, Change, Found, Known, Plan, Problem, Service, There, plan};
use crate::domain::watchlist::{AnimeIds, Entry, Status};
use crate::domain::work::{Format, Work};
use crate::services::mal::url_encode;
use crate::services::upload::{Failure, Job, ListWriter, chance};

use super::{
    BASE_URL, Jar, NautiljonError, Page, USER_AGENT, fetch, fiche_path, is_anonymous,
    is_cloudflare, jar_parse, jar_serialize, login, parse_fiche, slugify,
};

/// How many titles to search at most before asking the user for the page.
const SEARCHES: usize = 2;
/// Only one visit at a time: a read and a send do not mix. Keeps the date of the last request.
static VISITING: Mutex<Option<Instant>> = Mutex::new(None);
/// The character the site puts in its response when the form is saved.
const SAVED: [&str; 2] = ["&#xe063;", "\u{e063}"];

/// The account, and what is needed to stay logged in.
pub struct Account {
    pub user: String,
    pub password: String,
    pub cookies: Option<String>,
    /// Keeps the cookies the site has just changed.
    pub keep: Box<dyn Fn(&str) + Send>,
    /// A reconnection has already taken place since launch: there is no other.
    pub signed_again: Arc<AtomicBool>,
}

/// The wait between two requests of the same action, drawn at random within these bounds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gap(pub RangeInclusive<Duration>);

/// What helps find an anime's page when its entry does not give it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clue {
    /// Given by the user, or confirmed by them.
    pub slug: Option<String>,
    pub id: Option<u32>,
    /// What the ODB knows about the work, to search for it.
    pub work: Option<Work>,
}

/// An anime from the account's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    pub entry: Entry,
    /// What is needed to recognize it.
    pub work: Work,
    /// Its broadcast is not over: the site does not yet accept "Terminé".
    pub airing: bool,
}

/// Reads the whole account list. An incomplete list is an error: what is missing would pass for
/// absent.
pub fn read(account: Account, gap: Gap) -> Result<Vec<Listed>, Failure> {
    Visit::live(account, gap).whole_list()
}

/// Writes to the account list, one anime per instance.
pub struct Writer {
    visit: RefCell<Visit>,
    clue: Clue,
    /// Where the anime stands, read by `find` and reused by `write`.
    place: Cell<Option<Place>>,
}

/// A key the site gives for an action on an anime.
#[derive(Clone, PartialEq, Eq)]
struct Token(String);

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token")
    }
}

/// A request made to the site.
struct Ask {
    path: String,
    /// The body of a `POST`.
    form: Option<String>,
    /// Made by a script of the page, and not by opening a page.
    script: bool,
}

/// The site, or what stands in for it in the tests.
trait Site {
    fn user(&self) -> &str;
    fn ask(&mut self, ask: &Ask) -> Result<Page, NautiljonError>;
    /// Reconnects, only once: `false` if that has already been done.
    fn sign_in_again(&mut self) -> Result<bool, NautiljonError>;
    fn rest(&mut self, time: Duration);
}

struct Live {
    account: Account,
    jar: Jar,
    turn: MutexGuard<'static, Option<Instant>>,
}

impl Live {
    fn new(account: Account) -> Self {
        let jar = jar_parse(account.cookies.as_deref().unwrap_or_default());
        Self {
            account,
            jar,
            turn: VISITING.lock().unwrap_or_else(PoisonError::into_inner),
        }
    }
}

impl Site for Live {
    fn user(&self) -> &str {
        &self.account.user
    }

    fn ask(&mut self, ask: &Ask) -> Result<Page, NautiljonError> {
        let url = format!("{BASE_URL}{}", ask.path);
        let referer = format!("{BASE_URL}{}", list_path(&self.account.user));
        let mut headers = vec![("User-Agent", USER_AGENT), ("Referer", referer.as_str())];
        if ask.script {
            headers.push(("X-Requested-With", "XMLHttpRequest"));
        }
        if ask.form.is_some() {
            headers.push(("Origin", BASE_URL));
            headers.push((
                "Content-Type",
                "application/x-www-form-urlencoded; charset=UTF-8",
            ));
        }
        let method = match ask.form {
            Some(_) => "POST",
            None => "GET",
        };
        *self.turn = Some(Instant::now());
        let before = jar_serialize(&self.jar);
        let page = fetch(&mut self.jar, method, &url, &headers, ask.form.as_deref())?;
        let after = jar_serialize(&self.jar);
        if before != after {
            (self.account.keep)(&after);
        }
        Ok(page)
    }

    fn sign_in_again(&mut self) -> Result<bool, NautiljonError> {
        if self.account.signed_again.swap(true, Ordering::Relaxed) {
            return Ok(false);
        }
        let (_, cookies) = login(&self.account.user, &self.account.password)?;
        (self.account.keep)(&cookies);
        self.jar = jar_parse(&cookies);
        Ok(true)
    }

    fn rest(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// A series of requests to the site, never bunched together.
struct Visit {
    site: Box<dyn Site>,
    gap: Gap,
    /// A request has already gone out: the next one waits.
    begun: bool,
}

impl Visit {
    /// A visit to the real site, which also waits after the last request of the previous visit.
    fn live(account: Account, gap: Gap) -> Self {
        let live = Live::new(account);
        let begun = live.turn.is_some_and(|at| at.elapsed() < *gap.0.end());
        Self {
            begun,
            ..Self::new(live, gap)
        }
    }

    fn new(site: impl Site + 'static, gap: Gap) -> Self {
        Self {
            site: Box::new(site),
            gap,
            begun: false,
        }
    }

    /// Makes a request in turn, and refuses any response that is not that of a logged-in account.
    fn ask(&mut self, ask: &Ask) -> Result<Page, Failure> {
        if self.begun {
            let (least, most) = (*self.gap.0.start(), *self.gap.0.end());
            let spread = most.saturating_sub(least).mul_f64(chance());
            self.site.rest(least + spread);
        }
        self.begun = true;
        let page = self.site.ask(ask).map_err(unreached)?;
        refusal(&page).map_or(Ok(page), Err)
    }

    fn get(&mut self, path: String, script: bool) -> Result<Page, Failure> {
        self.ask(&Ask {
            path,
            form: None,
            script,
        })
    }

    /// The list page. Every visit starts with it: an expired session shows up here, and is reopened
    /// once.
    fn list(&mut self) -> Result<ListPage, Failure> {
        let path = list_path(self.site.user());
        let page = match self.get(path.clone(), false) {
            Err(failure) if failure.problem == Problem::SignIn => {
                if !self.site.sign_in_again().map_err(unreached)? {
                    return Err(failure);
                }
                self.get(path, false)?
            }
            page => page?,
        };
        ListPage::read(&page.body).ok_or_else(garbled)
    }

    fn form(&mut self, row: &Row) -> Result<Form, Failure> {
        let path = format!(
            "/inc/ajax/collection_statut.php?show&id={}&h={}",
            row.line, row.settings.0
        );
        let page = self.get(path, true)?;
        let form = Form::read(&page.body, row.id).ok_or_else(garbled)?;
        Ok(Form {
            removal: removal_in(&page.body, row.line),
            ..form
        })
    }

    /// What the site offers for anime `id`.
    fn quick(&mut self, id: u32) -> Result<Quick, Failure> {
        let path = format!("/inc/ajax/collection_ajout_rapide.php?s=anime&ligne={id}");
        let page = self.get(path, true)?;
        let quick = Quick::read(&page.body).ok_or_else(garbled)?;
        match quick.id.is_none_or(|its| its == id) {
            true => Ok(Quick {
                id: Some(id),
                ..quick
            }),
            false => Err(garbled()),
        }
    }

    /// The only page that is `work` for sure.
    fn search(&mut self, work: &Work) -> Result<Quick, Failure> {
        for title in work.searches().into_iter().take(SEARCHES) {
            let kw = url_encode(title);
            let path = format!("/inc/ajax/collection_ajout_rapide.php?s=anime&kw={kw}");
            let page = self.get(path, true)?;
            let found = Search::read(&page.body).ok_or_else(garbled)?;
            let mut same = found
                .rows
                .into_iter()
                .filter(|quick| quick.work.is(work))
                .collect::<Vec<_>>();
            match (same.pop(), same.is_empty()) {
                (Some(only), true) if found.whole => return Ok(only),
                // Several, or perhaps others that are not shown.
                (Some(_), _) => break,
                (None, _) => {}
            }
        }
        Err(Problem::Unidentified.into())
    }

    /// The number of a page, which no other response gives from its address.
    fn number_of(&mut self, slug: &str) -> Result<u32, Failure> {
        let found = self.get(fiche_path(slug), false);
        let page = found.map_err(|failure| match failure.problem {
            // A mistyped address is not a sign of blocking.
            Problem::Unknown => Problem::Unidentified.into(),
            _ => failure,
        })?;
        parse_fiche(&page.body).0.ok_or_else(garbled)
    }

    fn whole_list(&mut self) -> Result<Vec<Listed>, Failure> {
        let list = self.list()?;
        if !list.whole {
            return Err(Problem::Partial.into());
        }
        let path = format!("{}?export=1", list_path(self.site.user()));
        let page = self.get(path, false)?;
        join(list.rows, &page.body).ok_or_else(garbled)
    }
}

/// The address of the account list.
fn list_path(user: &str) -> String {
    format!("/membre/vu,{},anime.html", url_encode(user))
}

fn garbled() -> Failure {
    Problem::Garbled.into()
}

/// A request left without an answer, or a refused connection.
fn unreached(error: NautiljonError) -> Failure {
    match error {
        NautiljonError::Unreachable { timed_out: true } => Problem::Timeout,
        NautiljonError::Unreachable { timed_out: false } => Problem::Offline,
        NautiljonError::Invalid(_) => Problem::SignIn,
        NautiljonError::Unavailable(_) => Problem::Garbled,
    }
    .into()
}

/// What, in a response, means that it is time to stop.
fn refusal(page: &Page) -> Option<Failure> {
    let to_login = page
        .location
        .as_deref()
        .is_some_and(|location| location.contains("login"));
    let problem = match page.status {
        _ if page.mitigated => Problem::Challenge,
        429 => Problem::Busy,
        403 if is_cloudflare(&page.body) => Problem::Challenge,
        404 => Problem::Unknown,
        300..=399 if to_login => Problem::SignIn,
        500.. => Problem::Down(page.status),
        200..=299 if is_anonymous(&page.body) => Problem::SignIn,
        200..=299 => return None,
        status => Problem::Refused(status),
    };
    Some(problem.into())
}

/// A line of the list page.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Row {
    /// The number of the line, which is not the anime's number.
    line: u64,
    id: u32,
    slug: String,
    status: Status,
    progress: u32,
    total: Option<u32>,
    airing: bool,
    /// For episodes and status.
    change: Token,
    /// For the dates form.
    settings: Token,
    /// To remove the line, if the page offers it at this point.
    removal: Option<Token>,
}

struct ListPage {
    rows: Vec<Row>,
    /// All the announced entries are there.
    whole: bool,
}

impl ListPage {
    fn read(body: &str) -> Option<Self> {
        if !body.contains("id=\"listingListe\"") {
            return None;
        }
        // `Tout <span>3</span>`, in the status bar.
        let bar = after(body, "collection_watch_statuts")?;
        let announced = number(between(
            after(bar, "data-statut=\"0\"")?,
            "<span>",
            "</span>",
        )?)?;
        let rows = body
            .split("<div id=\"elt_col_")
            .skip(1)
            .map(Row::read)
            .collect::<Option<Vec<_>>>()?;
        let ids: HashSet<u32> = rows.iter().map(|row| row.id).collect();
        let slugs: HashSet<&str> = rows.iter().map(|row| row.slug.as_str()).collect();
        if ids.len() != rows.len() || slugs.len() != rows.len() || rows.len() > announced as usize {
            return None;
        }
        // A long list loads in several parts, by following this link.
        let whole = rows.len() == announced as usize && !body.contains("collection_suite");
        Some(Self { rows, whole })
    }
}

impl Row {
    /// Reads what follows `<div id="elt_col_`. Everything must be there, and everything must agree.
    fn read(part: &str) -> Option<Self> {
        let line = digits(part)?.parse().ok()?;
        let status = status_of(between(part, "data-st=\"", "\"")?)?;
        let card = between(part, "data-carte=\"anime:", "\"")?;
        let id: u32 = card.parse().ok()?;
        let slug = slug_in(between(part, "href=\"", "\"")?)?;
        let shown = between(part, &format!("id=\"ep_{id}\""), "</span>")?;
        let progress = number(after(shown, ">")?)?;

        // animeEp('more','ep_<id>','vu',<id>,'<token>',<broadcast>,<total>,<unknown>)
        let call = between(part, "animeEp('more',", ")")?;
        let arguments: Vec<&str> = call
            .split(',')
            .map(|part| part.trim_matches('\''))
            .collect();
        let [box_id, "vu", its, change, airing, total, unknown] = arguments.as_slice() else {
            return None;
        };
        if *box_id != format!("ep_{id}") || its.parse() != Ok(id) {
            return None;
        }
        let airing = match *airing {
            "2" => false,
            "0" | "1" => true,
            _ => return None,
        };
        let total: u32 = total.parse().ok()?;
        let total = match *unknown {
            "0" => Some(total).filter(|total| *total > 0),
            "1" => None,
            _ => return None,
        };
        if total.is_some_and(|total| progress > total) {
            return None;
        }

        let settings = after(part, "collection_statut.php?show&id=")?;
        if digits(settings)?.parse() != Ok(line) {
            return None;
        }
        Some(Self {
            line,
            id,
            slug,
            status,
            progress,
            total,
            airing,
            change: token(change)?,
            settings: token(between(settings, "&h=", "'")?)?,
            removal: removal_in(part, line),
        })
    }
}

/// A line of the quick add: a page of the site, and what is needed to add it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Quick {
    id: Option<u32>,
    slug: String,
    work: Work,
    /// The anime is already in the list.
    listed: bool,
    /// The address that adds it as "En cours". Absent for an anime not yet released.
    add: Option<String>,
}

/// The page a quick-add line shows.
fn shown(part: &str) -> Option<page::Row> {
    let link = after(part, "class=\"ajout_rapide_nom\"")?;
    let slug = address_in(between(link, "href=\"", "\"")?)?;
    let name = decoded(between(link, ">", "</a>")?)?;
    // `Série - 2019 · Other title`, or `Inconnu · Other title`.
    let meta = decoded(between(part, "class=\"ajout_rapide_meta\">", "</span>")?)?;
    let (first, other) = match meta.split_once(" · ") {
        Some((first, other)) => (first, Some(other.to_owned())),
        None => (meta.as_str(), None),
    };
    let (format, year) = match first.rsplit_once(" - ") {
        Some((format, year)) => (format, year.trim().parse().ok()),
        None => (first, None),
    };
    Some(page::Row {
        slug,
        work: Work {
            titles: std::iter::once(name).chain(other).collect(),
            year,
            format: Format::of_nautiljon(format),
            episodes: None,
        },
    })
}

/// The pages shown by the search `body`. `None` if it is not a response to one.
pub(super) fn answer_in(body: &str) -> Option<page::Answer> {
    let (announced, parts) = lines(body)?;
    let rows = parts.map(shown).collect::<Option<Vec<_>>>()?;
    let whole = rows.len() == announced;
    Some(page::Answer { rows, whole })
}

/// The number of results a search announces, and each of its lines.
fn lines(body: &str) -> Option<(usize, impl Iterator<Item = &str>)> {
    let title = between(body, "class=\"ajout_rapide_titre\">", "</li>")?;
    let announced = match title.trim() {
        "Aucun résultat" => 0,
        title => number(title)?,
    };
    let parts = body.split("<li class=\"ajout_rapide_ligne").skip(1);
    Some((announced as usize, parts))
}

impl Quick {
    fn read(part: &str) -> Option<Self> {
        let page::Row { slug, work } = shown(part)?;
        let mut id = None;
        let mut add = None;
        let mut episodes = None;
        for url in part.split("data-ajout-url=\"").skip(1) {
            let url = decoded(url.split_once('"')?.0)?;
            let query = url.strip_prefix("/inc/ajax/collection_add.php?s=anime&e=")?;
            let its = digits(query)?;
            let number: u32 = its.parse().ok()?;
            if id.replace(number).is_some_and(|known| known != number) {
                return None;
            }
            let rest = query[its.len()..].strip_prefix("&h=")?;
            let (key, kind) = rest.split_once("&t=")?;
            token(key)?;
            if kind == "vu&a=1&statut=1" {
                add = Some(url);
            }
        }
        for url in part.split("data-ajout-suite=\"").skip(1) {
            let url = decoded(url.split_once('"')?.0)?;
            episodes = number(after(&url, "&nb=")?).filter(|count| *count > 0);
        }
        let listed = part.contains("ajout_rapide_deja");
        if !listed && id.is_none() {
            return None;
        }
        Some(Self {
            id,
            slug: slugify(&slug),
            work: Work { episodes, ..work },
            listed,
            add,
        })
    }
}

struct Search {
    rows: Vec<Quick>,
    /// As many lines as announced results.
    whole: bool,
}

impl Search {
    fn read(body: &str) -> Option<Self> {
        let (announced, parts) = lines(body)?;
        let rows = parts
            .map(|part| {
                let id: u32 = between(part, "data-id=\"", "\"")?.parse().ok()?;
                let quick = Quick::read(part)?;
                quick.id.is_none_or(|its| its == id).then_some(Quick {
                    id: Some(id),
                    ..quick
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let whole = rows.len() == announced;
        Some(Self { rows, whole })
    }
}

/// The dates form. The site replaces all its fields: each one is sent back as it was read, except
/// the dates to fill in.
#[derive(Clone, PartialEq, Eq)]
struct Form {
    fields: Vec<(String, String)>,
    /// To remove the line, if this panel offers it.
    removal: Option<Token>,
}

/// The form fields, all known. `commentaire_prive` is only checked there.
const FORM: [&str; 11] = [
    "colParams",
    "s",
    "t",
    "e",
    "h",
    "d",
    "d2",
    "nb_vu",
    "prio",
    "commentaire",
    "tags",
];
const PRIVATE: &str = "commentaire_prive";

impl Form {
    /// Reads the form of anime `id`. An unknown, missing or repeated field, or a value that cannot
    /// be read, and it is refused: sending it back would damage it.
    fn read(body: &str, id: u32) -> Option<Self> {
        let form = between(body, "<form class=\"colInfos\"", "</form>")?;
        let mut fields: Vec<(String, String)> = Vec::new();
        let mut private = false;
        let mut rest = form;
        while let Some(at) = ["<input", "<select", "<textarea"]
            .iter()
            .filter_map(|tag| rest.find(tag))
            .min()
        {
            let tail = &rest[at..];
            let (tag, inside) = tail.split_once('>')?;
            let name = attribute(tag, "name")?;
            let (value, end) = if tag.starts_with("<input") {
                let value = decoded(&attribute(tag, "value").unwrap_or_default())?;
                if name == PRIVATE {
                    if private {
                        return None;
                    }
                    private = true;
                    let checked = tag.split_whitespace().any(|part| {
                        part.trim_end_matches('/') == "checked" || part.starts_with("checked=")
                    });
                    rest = inside;
                    if checked {
                        fields.push((name, value));
                    }
                    continue;
                }
                (value, inside)
            } else if tag.starts_with("<select") {
                let (options, end) = inside.split_once("</select>")?;
                let chosen = options
                    .split("<option")
                    .skip(1)
                    .find(|option| {
                        option
                            .split('>')
                            .next()
                            .is_some_and(|tag| tag.contains("selected"))
                    })
                    .or_else(|| options.split("<option").nth(1))?;
                let value = attribute(chosen.split_once('>')?.0, "value")?;
                (decoded(&value)?, end)
            } else {
                let (text, end) = inside.split_once("</textarea>")?;
                // A line break at the start is not part of the value, and a browser sends the
                // others as two characters.
                let text = text.strip_prefix('\n').unwrap_or(text);
                let text = decoded(text)?.replace("\r\n", "\n");
                (text.replace('\n', "\r\n"), end)
            };
            fields.push((name, value));
            rest = end;
        }
        let known = |name: &str| fields.iter().filter(|(field, _)| field == name).count();
        let others = fields.iter().filter(|(name, _)| name != PRIVATE).count();
        if !private || others != FORM.len() || FORM.iter().any(|name| known(name) != 1) {
            return None;
        }
        let form = Self {
            fields,
            removal: None,
        };
        let fits = form.get("colParams") == "1"
            && form.get("s") == "anime"
            && form.get("t") == "vu"
            && form.get("e").parse() == Ok(id)
            && token(form.get("h")).is_some();
        // A date that cannot be read does not say whether it must be filled in.
        let dates = [form.get("d"), form.get("d2")];
        (fits && dates.into_iter().all(|date| Day::read(date).is_some())).then_some(form)
    }

    fn get(&self, name: &str) -> &str {
        let field = self.fields.iter().find(|(field, _)| field == name);
        field.map(|(_, value)| value.as_str()).unwrap_or_default()
    }

    fn day(&self, name: &str) -> Day {
        Day::read(self.get(name)).unwrap_or(Day::Vague)
    }

    /// The number of times the anime has been watched, the first viewing included.
    fn viewings(&self) -> Option<u32> {
        self.get("nb_vu").trim().parse().ok()
    }

    /// The form with these dates added.
    fn dated(&self, start: Option<Date>, end: Option<Date>) -> Self {
        let mut next = self.clone();
        for (name, day) in [("d", start), ("d2", end)] {
            let field = next.fields.iter_mut().find(|(field, _)| field == name);
            if let (Some((_, value)), Some(day)) = (field, day) {
                *value = format!("{:02}/{:02}/{:04}", day.day(), day.month(), day.year());
            }
        }
        next
    }

    /// The form of an anime rewatched `rewatches` times.
    fn seen_again(&self, rewatches: u32) -> Self {
        let mut next = self.clone();
        let mut fields = next.fields.iter_mut();
        if let Some((_, value)) = fields.find(|(field, _)| field == "nb_vu") {
            *value = rewatches.saturating_add(1).to_string();
        }
        next
    }

    fn body(&self) -> String {
        self.fields
            .iter()
            .map(|(name, value)| format!("{}={}", url_encode(name), url_encode(value)))
            .collect::<Vec<_>>()
            .join("&")
    }

    /// What the user wrote there, apart from the dates. The site keeps count of the viewings
    /// itself.
    fn rest(&self) -> Vec<&(String, String)> {
        self.fields
            .iter()
            .filter(|(name, _)| !matches!(name.as_str(), "d" | "d2" | "h" | "nb_vu"))
            .collect()
    }
}

/// A date from the site: absent, partial (`10/2002`, `2002`), or a day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Day {
    None,
    Vague,
    On(Date),
}

impl Day {
    fn read(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text == "00/00/0000" {
            return Some(Self::None);
        }
        let parts = text
            .split('/')
            .map(|part| part.parse::<i16>().ok())
            .collect::<Option<Vec<_>>>()?;
        match parts.as_slice() {
            [day, month, year] if *day > 0 && *month > 0 => {
                Date::new(*year, i8::try_from(*month).ok()?, i8::try_from(*day).ok()?)
                    .ok()
                    .map(Self::On)
            }
            [_, _, _] | [_, _] | [_] => Some(Self::Vague),
            _ => None,
        }
    }

    fn date(self) -> Option<Date> {
        match self {
            Self::On(day) => Some(day),
            _ => None,
        }
    }
}

/// An anime from the list with its dates, or an anime to add to it.
enum Place {
    Listed(Box<(Row, Form)>),
    Absent(Quick),
}

impl Place {
    fn found(&self) -> Found {
        let (slug, total, airing, there) = match self {
            Self::Listed(place) => {
                let (row, form) = place.as_ref();
                (&row.slug, row.total, row.airing, Some(there(row, form)))
            }
            // The site does not yet say whether the broadcast is over: the addition will say.
            Self::Absent(quick) => (&quick.slug, quick.work.episodes, false, None),
        };
        Found {
            ids: AnimeIds {
                nautiljon: Some(slug.clone()),
                ..AnimeIds::default()
            },
            total,
            airing,
            there,
        }
    }
}

fn there(row: &Row, form: &Form) -> There {
    let (start, end) = (form.day("d"), form.day("d2"));
    There {
        entry: Entry {
            status: row.status,
            progress: row.progress,
            total: row.total,
            started_on: start.date(),
            finished_on: end.date(),
            rewatches: form.viewings().unwrap_or(1).saturating_sub(1),
            ..Entry::default()
        },
        started: start != Day::None,
        finished: end != Day::None,
        counted: form.viewings().is_some(),
    }
}

impl Writer {
    pub fn new(account: Account, gap: Gap, clue: Clue) -> Self {
        Self::on(Visit::live(account, gap), clue)
    }

    fn on(visit: Visit, clue: Clue) -> Self {
        Self {
            visit: RefCell::new(visit),
            clue,
            place: Cell::new(None),
        }
    }

    /// Finds where the anime of `entry` is, by its page and never by a title that looks similar.
    fn locate(&self, visit: &mut Visit, entry: &Entry) -> Result<Place, Failure> {
        let slug = entry.ids.nautiljon.as_ref().or(self.clue.slug.as_ref());
        let by_id = self.clue.id.filter(|_| slug.is_none());
        let work = self.clue.work.as_ref().filter(|work| work.is_certain());
        if slug.is_none() && by_id.is_none() && work.is_none() {
            // Nothing to ask the site: no response would settle the doubt.
            return Err(Problem::Unidentified.into());
        }
        let list = visit.list()?;
        let known = |row: &&Row| {
            slug.is_some_and(|slug| slugify(slug) == row.slug) || by_id == Some(row.id)
        };
        let mut row = list.rows.iter().find(known).cloned();
        let mut quick = None;
        if row.is_none() {
            let id = match (slug, by_id, work) {
                (_, Some(id), _) => id,
                (Some(slug), None, _) => visit.number_of(slug)?,
                (None, None, Some(work)) => {
                    let found = visit.search(work)?;
                    found.id.ok_or(Problem::Unidentified)?
                }
                (None, None, None) => return Err(Problem::Unidentified.into()),
            };
            row = list.rows.iter().find(|row| row.id == id).cloned();
            if row.is_none() {
                // Absent from a list read only in part is not absent.
                if !list.whole {
                    return Err(Problem::Partial.into());
                }
                let found = visit.quick(id)?;
                if slug.is_some_and(|slug| slugify(slug) != found.slug) {
                    return Err(Problem::Unidentified.into());
                }
                // In another list on the site, such as "À voir": never observed.
                if found.listed {
                    return Err(Problem::Elsewhere.into());
                }
                quick = Some(found);
            }
        }
        match (row, quick) {
            (Some(row), _) => {
                let form = visit.form(&row)?;
                Ok(Place::Listed(Box::new((row, form))))
            }
            (None, Some(quick)) => Ok(Place::Absent(quick)),
            (None, None) => Err(garbled()),
        }
    }
}

impl ListWriter for Writer {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let place = self.locate(&mut self.visit.borrow_mut(), &job.entry)?;
        let found = place.found();
        self.place.set(Some(place));
        Ok(found)
    }

    /// The whole action: add if needed, date, advance, then re-read. Cut off, it is resumed from
    /// the start: no step stops the next one from being redone later.
    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let mut visit = self.visit.borrow_mut();
        let (row, form, change) = match self.place.take().ok_or_else(garbled)? {
            Place::Listed(place) => {
                let (row, form) = *place;
                (row, form, *change)
            }
            Place::Absent(quick) => visit.add(job, quick)?,
        };
        let before = there(&row, &form).entry;
        let dated = change.started_on.is_some() || change.finished_on.is_some();
        let moved = change.status.is_some() || change.progress.is_some();
        // The end is dated before finishing, and the rest advances before being dated: what remains
        // to be done after an interruption is still visible on re-reading.
        let ends = change.status == Some(Status::Completed);
        if dated && ends {
            visit.date(&form, &change)?;
        }
        if moved {
            visit.advance(&row, &change)?;
        }
        if dated && !ends {
            visit.date(&form, &change)?;
        }
        let expected = change.over(&before);
        let slug = Some(row.slug.clone());
        if let Some(rewatches) = change.rewatches {
            // The site may have counted the end of the anime itself: the form is re-read.
            let now = visit.form(&row)?;
            visit.save(&now.seen_again(rewatches))?;
        } else if !dated && !moved {
            return Ok(answer(before, expected, slug, false));
        }

        let list = visit.list()?;
        let row = list.rows.into_iter().find(|now| now.id == row.id);
        let row = row.ok_or_else(|| Problem::Differs(vec![Field::Status]))?;
        let after = visit.form(&row)?;
        if after.rest() != form.rest() {
            return Err(Problem::Differs(vec![Field::Notes]).into());
        }
        let counted = change.rewatches.is_some();
        Ok(answer(there(&row, &after).entry, expected, slug, counted))
    }

    /// Removes the line, then re-reads the list: the site's response says nothing.
    fn remove(&self, _: &Job) -> Result<(), Failure> {
        let mut visit = self.visit.borrow_mut();
        let Place::Listed(place) = self.place.take().ok_or_else(garbled)? else {
            return Err(garbled());
        };
        let (row, form) = *place;
        let key = row.removal.or(form.removal).ok_or_else(garbled)?;
        let path = format!("/inc/ajax/collection_add.php?del={}&h={}", row.line, key.0);
        let page = visit.get(path, true)?;
        if page.message || page.status == 204 {
            return Err(garbled());
        }
        let left = visit.list()?;
        match left.rows.iter().any(|left| left.id == row.id) {
            true => Err(Problem::Differs(vec![Field::Status]).into()),
            false => Ok(()),
        }
    }
}

/// `counted` says whether the viewings were written: otherwise the site may have changed them
/// itself.
fn answer(entry: Entry, expected: Entry, page: Option<String>, counted: bool) -> Answer {
    let mut silent = vec![Field::Score];
    if !counted {
        silent.push(Field::Rewatches);
    }
    Answer {
        entry,
        silent,
        expected: Some(expected),
        page,
    }
}

impl Visit {
    /// Adds the anime as "En cours", which counts its first episode, and says what remains to be
    /// done with it now that the site tells more.
    fn add(&mut self, job: &Job, quick: Quick) -> Result<(Row, Form, Change), Failure> {
        let id = quick.id.ok_or_else(garbled)?;
        let path = quick.add.ok_or(Problem::Unknown)?;
        let page = self.get(path, true)?;
        // The response is only a panel: it is the list that says whether the addition took.
        if page.message || page.status == 204 {
            return Err(garbled());
        }
        let list = self.list()?;
        let row = list.rows.into_iter().find(|row| row.id == id);
        let row = row.ok_or_else(|| Problem::Differs(vec![Field::Status]))?;
        let form = self.form(&row)?;
        let place = Place::Listed(Box::new((row, form)));
        let found = place.found();
        let Plan { change, .. } = plan(
            Service::Nautiljon,
            &job.entry,
            &found,
            job.hand,
            Known::default(),
        )?;
        match place {
            Place::Listed(place) => Ok((place.0, place.1, change)),
            Place::Absent(_) => Err(garbled()),
        }
    }

    /// Fills in the missing dates, without touching the rest of the form.
    fn date(&mut self, form: &Form, change: &Change) -> Result<(), Failure> {
        self.save(&form.dated(change.started_on, change.finished_on))
    }

    /// Saves the form, which replaces all its fields.
    fn save(&mut self, form: &Form) -> Result<(), Failure> {
        let page = self.ask(&Ask {
            path: "/inc/ajax/collection_statut.php".to_owned(),
            form: Some(form.body()),
            script: true,
        })?;
        match !page.message && SAVED.iter().any(|mark| page.body.contains(mark)) {
            true => Ok(()),
            false => Err(garbled()),
        }
    }

    /// Writes the episode and the status, in a single request.
    fn advance(&mut self, row: &Row, change: &Change) -> Result<(), Failure> {
        let status = change.status.unwrap_or(row.status);
        let seen = change.progress.unwrap_or(row.progress);
        let path = format!(
            "/inc/ajax/collection_statut.php?a=nb_ep&s=anime&e={}&c=vu&h={}&nb={seen}&t={}&q={}",
            row.id,
            row.change.0,
            code_of(status).ok_or_else(garbled)?,
            now(),
        );
        let page = self.get(path, true)?;
        match page.status {
            // A more recent write has gone through in the meantime: nothing was done.
            204 => Err(Problem::Stale.into()),
            _ if !page.message && page.body.trim().parse() == Ok(seen) => Ok(()),
            _ => Err(garbled()),
        }
    }
}

/// Joins the list lines, which have the numbers, to the site's export, which has the dates. They
/// must say the same thing.
fn join(rows: Vec<Row>, export: &str) -> Option<Vec<Listed>> {
    let mut lines = csv_rows(export.trim_start_matches('\u{feff}'))?.into_iter();
    let head = lines.next()?;
    let at = |name: &str| head.iter().position(|column| column.trim() == name);
    let (title, other, format, year) = (
        at("Titre")?,
        at("Titre alternatif")?,
        at("Type / Format")?,
        at("Année")?,
    );
    let (status, start, end, link) = (
        at("Statut")?,
        at("Début du visionnage")?,
        at("Fin du visionnage")?,
        at("Lien de la fiche")?,
    );
    let mut dates: HashMap<String, Vec<String>> = HashMap::new();
    for line in lines {
        if line.len() != head.len() || dates.insert(slug_in(&line[link])?, line).is_some() {
            return None;
        }
    }
    if dates.len() != rows.len() {
        return None;
    }
    rows.into_iter()
        .map(|row| {
            let line = dates.remove(&row.slug)?;
            if named_status(&line[status])? != row.status {
                return None;
            }
            let (start, end) = (Day::read(&line[start])?, Day::read(&line[end])?);
            let entry = Entry {
                title: line[title].trim().to_owned(),
                ids: AnimeIds {
                    nautiljon: Some(row.slug),
                    ..AnimeIds::default()
                },
                status: row.status,
                progress: row.progress,
                total: row.total,
                started_on: start.date(),
                finished_on: end.date(),
                ..Entry::default()
            };
            Some(Listed {
                work: Work {
                    titles: [&line[title], &line[other]]
                        .into_iter()
                        .filter(|title| !title.trim().is_empty())
                        .cloned()
                        .collect(),
                    year: line[year].trim().parse().ok(),
                    format: Format::of_nautiljon(&line[format]),
                    episodes: row.total,
                },
                entry: entry.reconciled(),
                airing: row.airing,
            })
        })
        .collect()
}

/// The key of what removes the line `line`, as the page writes it: the button of its bin,
/// `colSupprime(<row>,'<key>',…)`, or the address that this button requests. A key serves only one
/// action: that of another link is never taken in its place.
fn removal_in(body: &str, line: u64) -> Option<Token> {
    let body = body
        .replace("&amp;", "&")
        .replace("&#039;", "'")
        .replace("&quot;", "\"");
    let button = after(&body, &format!("colSupprime({line},")).map(|rest| {
        let rest = rest.trim_start();
        rest.strip_prefix(['\'', '"']).unwrap_or(rest)
    });
    let link = || {
        after(
            &body,
            &format!("/inc/ajax/collection_add.php?del={line}&h="),
        )
    };
    let key = button.or_else(link)?;
    let end = key.find(|c: char| !c.is_ascii_hexdigit())?;
    token(&key[..end])
}

fn status_of(code: &str) -> Option<Status> {
    match code {
        "1" => Some(Status::Watching),
        "2" => Some(Status::Completed),
        "3" => Some(Status::OnHold),
        "4" => Some(Status::Dropped),
        _ => None,
    }
}

fn code_of(status: Status) -> Option<&'static str> {
    match status {
        Status::Watching => Some("1"),
        Status::Completed => Some("2"),
        Status::OnHold => Some("3"),
        Status::Dropped => Some("4"),
        Status::Rewatching | Status::Planned => None,
    }
}

fn named_status(name: &str) -> Option<Status> {
    match name.trim() {
        "En cours" => Some(Status::Watching),
        "Terminé" => Some(Status::Completed),
        "En pause" => Some(Status::OnHold),
        "Abandonné" => Some(Status::Dropped),
        _ => None,
    }
}

fn token(text: &str) -> Option<Token> {
    let hexadecimal = text.bytes().all(|byte| byte.is_ascii_hexdigit());
    (text.len() == 64 && hexadecimal).then(|| Token(text.to_owned()))
}

/// The slug of an address `/animes/<slug>.html`, with or without the site name, written as
/// everywhere in the application.
fn slug_in(href: &str) -> Option<String> {
    address_in(href)
        .map(|slug| slugify(&slug))
        .filter(|slug| !slug.is_empty())
}

/// The slug of an address, exactly as the site writes it: `slugify` removes the accented letters
/// and signs, which the page address keeps.
fn address_in(href: &str) -> Option<String> {
    let href = decoded(href)?;
    let path = href.strip_prefix(BASE_URL).unwrap_or(&href);
    let slug = path.strip_prefix("/animes/")?.strip_suffix(".html")?;
    let plain = !slug.is_empty() && !slug.contains(['/', '?', '#', '"', ' ']);
    plain.then(|| slug.to_owned())
}

fn after<'a>(text: &'a str, mark: &str) -> Option<&'a str> {
    text.split_once(mark).map(|(_, rest)| rest)
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    after(text, start)?
        .split_once(end)
        .map(|(inside, _)| inside)
}

/// The digits at the start of a text, if it has any.
fn digits(text: &str) -> Option<&str> {
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    (end > 0).then(|| &text[..end])
}

/// A number at the start of a text, whose thousands may be separated.
fn number(text: &str) -> Option<u32> {
    let text = text.trim_start();
    let mut found = digits(text)?.to_owned();
    let mut rest = &text[found.len()..];
    while let Some(next) = rest.strip_prefix(['\u{a0}', '\u{202f}', ' '])
        && let Some(group) = digits(next)
        && group.len() == 3
    {
        found.push_str(group);
        rest = &next[3..];
    }
    found.parse().ok()
}

/// The value of a tag attribute, as written.
fn attribute(tag: &str, name: &str) -> Option<String> {
    let value = after(tag, &format!(" {name}=\""))?;
    value.split_once('"').map(|(value, _)| value.to_owned())
}

/// A text from the page without its entities. `None` if one of them is unknown: returning it as is
/// would change what the user wrote.
fn decoded(text: &str) -> Option<String> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, entity)) = rest.split_once('&') {
        out.push_str(before);
        let named = entity.split_once(';').filter(|(name, _)| {
            name.len() <= 8 && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'#')
        });
        let Some((name, tail)) = named else {
            // A lone ampersand.
            out.push('&');
            rest = entity;
            continue;
        };
        let number = name
            .strip_prefix('#')
            .map(|code| match code.strip_prefix(['x', 'X']) {
                Some(code) => u32::from_str_radix(code, 16),
                None => code.parse(),
            });
        out.push(match (name, number) {
            (_, Some(code)) => char::from_u32(code.ok()?)?,
            ("amp", _) => '&',
            ("lt", _) => '<',
            ("gt", _) => '>',
            ("quot", _) => '"',
            ("apos", _) => '\'',
            ("nbsp", _) => '\u{a0}',
            _ => return None,
        });
        rest = tail;
    }
    out.push_str(rest);
    Some(out)
}

#[cfg(test)]
mod tests;
