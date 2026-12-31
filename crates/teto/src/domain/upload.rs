//! What an upload to a service is allowed to change.
//!
//! [`plan`] compares the local entry with the one the service has just returned and only gives the
//! fields to write. Nothing here knows about the network. The rules:
//!
//! 1. the service's progress never goes down ([`WatchProgress::plan_sync`]); only a rewatch decided
//!    here restarts it from a finished entry;
//! 2. a finished entry stays finished. On it, an upload only starts a rewatch, counts a finished
//!    rewatch, or changes a score or a date according to the following rules;
//! 3. nothing is deleted or emptied;
//! 4. a different status is only replaced if the user changed it themselves here ([`ByHand`]) and
//!    that change is the most recent, both dates being known. Of two scores, the most recent wins
//!    ([`latest`]), on a finished entry too;
//! 5. dates follow the same rules as the merge ([`merged_dates`]): the oldest start, and the end of
//!    the one that saw the most episodes;
//! 6. the comment is never sent.
//!
//! An upload carries all its fields at once: the progress of a rewatch written before its status
//! would move a finished entry backwards.

mod undated;

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::domain::progress::{EpisodeNumber, SyncPlan, WatchProgress};
use crate::domain::score::{Latest, Scored, SeenScore, latest};
use crate::domain::sync::{Field, merged_dates};
use crate::domain::watchlist::{AnimeIds, Entry, Status};

/// A service that receives uploads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Service {
    #[serde(rename = "my_anime_list")]
    MyAnimeList,
    #[serde(rename = "anilist")]
    AniList,
    /// Without an API: its pages are read and its requests imitated. It does not date its entries,
    /// and only takes episodes, status, dates and watch counts.
    #[serde(rename = "nautiljon")]
    Nautiljon,
    #[serde(rename = "anisearch")]
    AniSearch,
    #[serde(rename = "shikimori")]
    Shikimori,
    #[serde(rename = "annict")]
    Annict,
    #[serde(rename = "hikka")]
    Hikka,
    #[serde(rename = "bangumi")]
    Bangumi,
}

impl Service {
    pub const ALL: [Self; 8] = [
        Self::MyAnimeList,
        Self::AniList,
        Self::Nautiljon,
        Self::AniSearch,
        Self::Shikimori,
        Self::Annict,
        Self::Hikka,
        Self::Bangumi,
    ];

    /// The name saved in the database.
    pub fn id(self) -> &'static str {
        match self {
            Self::MyAnimeList => "my_anime_list",
            Self::AniList => "anilist",
            Self::Nautiljon => "nautiljon",
            Self::AniSearch => "anisearch",
            Self::Shikimori => "shikimori",
            Self::Annict => "annict",
            Self::Hikka => "hikka",
            Self::Bangumi => "bangumi",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|service| service.id() == id)
    }

    /// The name of the service, as it is written.
    pub fn name(self) -> &'static str {
        match self {
            Self::MyAnimeList => "MyAnimeList",
            Self::AniList => "AniList",
            Self::Nautiljon => "Nautiljon",
            Self::AniSearch => "aniSearch",
            Self::Shikimori => "Shikimori",
            Self::Annict => "Annict",
            Self::Hikka => "Hikka",
            Self::Bangumi => "Bangumi",
        }
    }

    /// What names the anime for this service. Those that share the MyAnimeList identifier, or whose
    /// public table gives the match, are followed by it.
    pub fn key(self, ids: &AnimeIds) -> Option<String> {
        match self {
            Self::MyAnimeList
            | Self::AniSearch
            | Self::Shikimori
            | Self::Annict
            | Self::Hikka
            | Self::Bangumi => ids.mal.map(|id| id.to_string()),
            Self::AniList => ids.anilist.map(|id| id.to_string()),
            Self::Nautiljon => ids.nautiljon.clone(),
        }
    }

    /// True if the anime is named there by its MyAnimeList identifier.
    pub fn is_named_by_mal(self) -> bool {
        !matches!(self, Self::AniList | Self::Nautiljon)
    }

    /// True if this service can find the anime. Nautiljon searches for it when needed from the
    /// other identifiers, which name it beyond doubt.
    pub fn can_find(self, ids: &AnimeIds) -> bool {
        let named = self.key(ids).is_some();
        named || (self == Self::Nautiljon && (ids.mal.is_some() || ids.anilist.is_some()))
    }

    /// True if this service has a place for this entry as it is.
    pub fn takes(self, entry: &Entry) -> bool {
        match self {
            Self::Nautiljon => undated::takes(entry),
            _ => true,
        }
    }

    /// True if the service keeps scores.
    pub fn keeps_scores(self) -> bool {
        !matches!(self, Self::Nautiljon | Self::Annict)
    }

    /// True if the service keeps start and end dates.
    pub fn keeps_dates(self) -> bool {
        !matches!(self, Self::Shikimori | Self::Annict | Self::Bangumi)
    }

    /// True if the service counts rewatches.
    pub fn keeps_rewatches(self) -> bool {
        !matches!(self, Self::Annict | Self::Bangumi)
    }

    /// True if an entry can be "rewatching" there. Elsewhere, a rewatched anime stays finished.
    pub fn has_rewatching(self) -> bool {
        matches!(
            self,
            Self::MyAnimeList | Self::AniList | Self::Shikimori | Self::AniSearch
        )
    }

    /// True if the service says, for an entry, when it changed. Otherwise, nothing says which
    /// side's change is the most recent.
    pub fn dates_entries(self) -> bool {
        !matches!(
            self,
            Self::Nautiljon | Self::AniSearch | Self::Annict | Self::Bangumi
        )
    }

    /// The number of days after which a hand-made token is no longer valid, if there is one.
    pub fn token_days(self) -> Option<i64> {
        (self == Self::Bangumi).then_some(365)
    }

    /// True if an entry can be removed from it.
    pub fn can_remove(self) -> bool {
        self != Self::Bangumi
    }

    /// True if its requests imitate those of its pages: they are rare and spaced out, and a refusal
    /// stops everything until the user decides.
    pub fn is_unofficial(self) -> bool {
        self == Self::Nautiljon
    }

    /// True if this problem means nothing more may be asked of the service without the user's
    /// agreement.
    pub fn stops_at(self, problem: &Problem) -> bool {
        self.is_unofficial()
            && matches!(
                problem,
                Problem::SignIn
                    | Problem::Refused(_)
                    | Problem::Busy
                    | Problem::Down(_)
                    | Problem::Garbled
                    | Problem::Challenge
                    | Problem::Differs(_)
            )
    }

    /// A score out of one hundred, as the service's scale can keep it. It is never rounded down to
    /// zero, which would erase the score.
    pub fn score(self, score: u8) -> u8 {
        match self {
            Self::MyAnimeList | Self::Shikimori | Self::Hikka | Self::Bangumi => {
                ((score + 5) / 10).max(1) * 10
            }
            Self::AniList | Self::Nautiljon | Self::AniSearch | Self::Annict => score,
        }
    }

    /// True if the service's score is ours, up to the rounding of its scale.
    pub fn same_score(self, mine: u8, its: u8) -> bool {
        match self {
            Self::MyAnimeList | Self::Shikimori | Self::Hikka | Self::Bangumi => {
                self.score(mine) == its || mine.abs_diff(its) <= 5
            }
            Self::AniList | Self::Nautiljon | Self::AniSearch | Self::Annict => mine == its,
        }
    }
}

/// What the user has changed here themselves since the last upload. This is what can replace a
/// different value from the service: the entry's date is not enough, since every episode watched
/// changes it too.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ByHand {
    pub status: bool,
}

/// What is kept from a service's entry since the last time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Known {
    /// The date it gave its entry after our last upload: if it has not changed, the last change
    /// there is ours, even if the service's clock is ahead of ours.
    pub seen_at: Option<i64>,
    pub score: Option<SeenScore>,
}

/// A service's entry, as it has just returned it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct There {
    pub entry: Entry,
    /// There is a start or end date there, even a partial one (`2020-01`): it gives no day, but it
    /// is not to be filled in.
    pub started: bool,
    pub finished: bool,
    /// True if the service said how many times the anime was rewatched there.
    pub counted: bool,
}

impl There {
    pub fn of(entry: Entry) -> Self {
        Self {
            started: entry.started_on.is_some(),
            finished: entry.finished_on.is_some(),
            counted: true,
            entry,
        }
    }
}

/// What the service knows about the anime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Found {
    pub ids: AnimeIds,
    /// The number of episodes according to it, if it knows.
    pub total: Option<u32>,
    /// Broadcast is not finished, for a service that does not accept an anime being marked as
    /// finished while it is still airing.
    pub airing: bool,
    /// The entry in the account's list, if the anime is there.
    pub there: Option<There>,
}

/// The fields to write; `None` leaves the service as it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Change {
    pub status: Option<Status>,
    pub progress: Option<u32>,
    /// Out of one hundred, already rounded to the service's scale.
    pub score: Option<u8>,
    pub started_on: Option<Date>,
    pub finished_on: Option<Date>,
    pub rewatches: Option<u32>,
}

impl Change {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The fields written, for the summary.
    pub fn fields(&self) -> Vec<Field> {
        [
            (self.status.is_some(), Field::Status),
            (self.progress.is_some(), Field::Progress),
            (self.score.is_some(), Field::Score),
            (
                self.started_on.is_some() || self.finished_on.is_some(),
                Field::Dates,
            ),
            (self.rewatches.is_some(), Field::Rewatches),
        ]
        .into_iter()
        .filter_map(|(written, field)| written.then_some(field))
        .collect()
    }

    /// The entry the service must return once this change is written on `before`.
    pub fn over(&self, before: &Entry) -> Entry {
        Entry {
            status: self.status.unwrap_or(before.status),
            progress: self.progress.unwrap_or(before.progress),
            score: self.score.or(before.score),
            started_on: self.started_on.or(before.started_on),
            finished_on: self.finished_on.or(before.finished_on),
            rewatches: self.rewatches.unwrap_or(before.rewatches),
            ..before.clone()
        }
    }
}

/// What an upload would do.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub change: Change,
    /// What the service says otherwise, and what is left there.
    pub kept: Vec<Field>,
}

/// Why an upload did not succeed. Kept in the database with the upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    /// The account is no longer recognized: the user must sign in again.
    SignIn,
    /// The service refuses the request (HTTP code).
    Refused(u16),
    /// The service does not know this anime.
    Unknown,
    /// Too many requests.
    Busy,
    /// The service is down (HTTP code).
    Down(u16),
    Timeout,
    /// No response: no network, or the service is unreachable.
    Offline,
    /// A response that cannot be read.
    Garbled,
    /// The two do not count the same number of episodes.
    Length {
        here: u32,
        there: u32,
    },
    /// The entry's identifiers designate two different anime.
    OtherAnime,
    /// The service replied with something other than what was written.
    Differs(Vec<Field>),
    /// The site asks to prove that we are not a robot.
    Challenge,
    /// The anime's page is not known for certain: the user must provide it.
    Unidentified,
    /// No table says for certain what this anime is on this service.
    Unmatched,
    /// The site's list is too long to be read in full.
    Partial,
    /// A write more recent than ours has happened in the meantime.
    Stale,
    /// The anime is already in another list on the site.
    Elsewhere,
    /// The user chose to skip this anime: it only restarts with a new change.
    Skipped,
}

/// Why nothing more is sent to a service, until the user asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pause {
    /// The user asked for it.
    User,
    /// The service replied this way.
    Problem(Problem),
}

impl Problem {
    /// True if the same upload can succeed later without anything changing.
    pub fn passing(&self) -> bool {
        matches!(
            self,
            Self::Busy
                | Self::Down(_)
                | Self::Timeout
                | Self::Offline
                | Self::Garbled
                | Self::Stale
        )
    }
}

/// What must be written on `service` so that its entry follows the local entry.
pub fn plan(
    service: Service,
    local: &Entry,
    found: &Found,
    hand: ByHand,
    known: Known,
) -> Result<Plan, Problem> {
    let other = |mine: Option<u32>, its: Option<u32>| mine.zip(its).is_some_and(|(a, b)| a != b);
    if other(local.ids.mal, found.ids.mal) || other(local.ids.anilist, found.ids.anilist) {
        return Err(Problem::OtherAnime);
    }
    if service.is_unofficial() {
        return undated::plan(local, found);
    }
    let local = &fitted(service, local, found);
    match &found.there {
        None => Ok(Plan {
            change: added(service, local, found)?,
            kept: Vec::new(),
        }),
        Some(there) => changed(service, local, found, there, hand, known),
    }
}

/// The local entry as the service can keep it. What it does not keep is neither compared nor sent.
fn fitted(service: Service, local: &Entry, found: &Found) -> Entry {
    let mut entry = local.clone();
    if !service.has_rewatching() && entry.status == Status::Rewatching {
        // An anime rewatched has been watched in full: that is all this service can say about it.
        entry.status = Status::Completed;
        entry.progress = entry.total.or(found.total).unwrap_or(0);
    }
    if !service.keeps_scores() {
        entry.score = None;
    }
    if !service.keeps_dates() {
        (entry.started_on, entry.finished_on) = (None, None);
    }
    if !service.keeps_rewatches() {
        entry.rewatches = 0;
    }
    entry
}

/// Which of the two scores is the most recent. Our own upload does not make the score it left there
/// more recent.
pub fn latest_score(service: Service, local: &Entry, its: &Entry, known: Known) -> Latest {
    let mine = Scored {
        score: local.score,
        at: local.scored_at,
        entry_at: local.updated_at,
    };
    let its = Scored {
        score: its.score,
        at: 0,
        entry_at: match is_ours(known.seen_at, its.updated_at) {
            true => its.updated_at.min(local.updated_at),
            false => its.updated_at,
        },
    };
    latest(service, mine, its, known.score)
}

/// True if a service's entry, changed at `updated_at`, was changed by our last upload, after which
/// it said `seen_at`. A response and a list can date the same write to within a second.
pub fn is_ours(seen_at: Option<i64>, updated_at: i64) -> bool {
    seen_at.is_some_and(|seen_at| updated_at > 0 && seen_at.abs_diff(updated_at) <= 2_000)
}

/// The entry to create, the anime not being in the service's list.
fn added(service: Service, local: &Entry, found: &Found) -> Result<Change, Problem> {
    fits(local, found)?;
    let status = match ends(local, found) {
        true => Status::Completed,
        false => local.status,
    };
    let progress = match status {
        Status::Completed => last_episode(local, found)?,
        _ => local.progress,
    };
    Ok(Change {
        status: Some(status),
        progress: Some(progress).filter(|seen| *seen > 0),
        score: local.score.map(|score| service.score(score)),
        started_on: local.started_on,
        finished_on: local.finished_on,
        rewatches: Some(local.rewatches).filter(|count| *count > 0),
    })
}

/// What changes on an entry the service already has.
fn changed(
    service: Service,
    local: &Entry,
    found: &Found,
    there: &There,
    hand: ByHand,
    known: Known,
) -> Result<Plan, Problem> {
    use Status::{Completed, Dropped, OnHold, Planned, Rewatching, Watching};
    let its = &there.entry;
    let dated = local.updated_at > 0 && its.updated_at > 0;
    let own = dated && is_ours(known.seen_at, its.updated_at);
    // The last known change is ours, or theirs; neither when a date is missing. A service that
    // never gives one follows what is done here: its progress still does not go down, and a status
    // chosen there only changes if the user changed theirs, or watched more episodes.
    let ours = !service.dates_entries() || (dated && (own || local.updated_at > its.updated_at));
    let theirs = dated && !own && its.updated_at > local.updated_at;

    let mut change = Change::default();
    let mut kept = Vec::new();
    let more_rewatches = Some(local.rewatches).filter(|count| *count > its.rewatches);

    let status = match (local.status, its.status) {
        // A rewatch restarts from a finished entry only if nothing says it has already been
        // finished there.
        (Rewatching, Completed) if ours && local.rewatches >= its.rewatches => {
            fits(local, found)?;
            change.progress = Some(local.progress).filter(|seen| *seen != its.progress);
            change.rewatches = more_rewatches;
            Rewatching
        }
        (Completed, Completed) => {
            // A rewatch started and finished here without the service knowing it.
            change.rewatches = more_rewatches.filter(|_| ours);
            Completed
        }
        (_, Completed) => Completed,

        (Completed, Rewatching)
            if !theirs && (more_rewatches.is_some() || (hand.status && ours)) =>
        {
            change.progress = forward(its.progress, last_episode(local, found)?);
            change.rewatches = more_rewatches;
            Completed
        }
        (Rewatching, Rewatching) => {
            fits(local, found)?;
            change.progress = forward(its.progress, local.progress);
            change.rewatches = more_rewatches;
            Rewatching
        }
        // The service knows it is a rewatch, not the local list.
        (Watching, Rewatching) if ours => {
            fits(local, found)?;
            change.progress = forward(its.progress, local.progress);
            Rewatching
        }
        (_, Rewatching) => Rewatching,

        (mine, before) => {
            let ahead = local.progress > its.progress;
            let ending = ends(local, found);
            let started = before == Planned && local.progress > 0;
            let meant = hand.status && ours;
            let moves = match mine {
                // Whoever watched everything, watched it, even if the service has changed its entry
                // since.
                _ if ending => true,
                Completed => true,
                Watching => started || (ahead && ours) || meant,
                Rewatching => started || ours,
                OnHold | Dropped => started || meant,
                Planned => meant && its.progress == 0 && local.progress == 0,
            };
            let next = match (moves, ending) {
                (false, _) => before,
                (true, true) => Completed,
                (true, false) => mine,
            };
            match (next, mine) {
                (Completed, _) => {
                    fits(local, found)?;
                    change.progress = forward(its.progress, last_episode(local, found)?);
                    change.rewatches = more_rewatches;
                }
                _ if ahead => {
                    fits(local, found)?;
                    change.progress = forward(its.progress, local.progress);
                }
                _ => {}
            }
            if next == Rewatching {
                change.rewatches = more_rewatches;
            }
            next
        }
    };
    change.status = Some(status).filter(|status| *status != its.status);
    if status != local.status && !(status == Completed && ends(local, found)) {
        kept.push(Field::Status);
    }

    match latest_score(service, local, its, known) {
        Latest::Same => {}
        Latest::Ours => change.score = local.score.map(|score| service.score(score)),
        // A sync takes the service's score; an upload leaves it.
        Latest::Theirs | Latest::Unsure => kept.push(Field::Score),
    }

    // Back to "to watch" because of this change, it is dated as such, and not at the next upload.
    let replanned = There {
        entry: change.over(its),
        ..there.clone()
    };
    (change.started_on, change.finished_on) = match change.status {
        Some(Planned) => dates(local, &replanned),
        _ => dates(local, there),
    };
    let after = change.over(its);
    let differs =
        |mine: Option<Date>, its: Option<Date>| mine.zip(its).is_some_and(|(a, b)| a != b);
    if differs(local.started_on, after.started_on) || differs(local.finished_on, after.finished_on)
    {
        kept.push(Field::Dates);
    }
    Ok(Plan { change, kept })
}

/// The dates to write so that the service has those the merge would keep.
fn dates(local: &Entry, there: &There) -> (Option<Date>, Option<Date>) {
    let its = &there.entry;
    // A partial date does not say whether it comes before or after another.
    let vague = |there: bool, day: Option<Date>| there && day.is_none();
    if vague(there.started, its.started_on) || vague(there.finished, its.finished_on) {
        return (None, None);
    }
    match merged_dates(local, its) {
        // The two halves do not go together: those of the service stay.
        None => (None, None),
        Some((start, end)) => (
            start.filter(|day| its.started_on != Some(*day)),
            end.filter(|day| its.finished_on != Some(*day)),
        ),
    }
}

/// True if the last episode is watched while the local list did not know it was the last.
fn ends(local: &Entry, found: &Found) -> bool {
    local.status == Status::Watching
        && local.total.is_none()
        && local.progress > 0
        && found.total == Some(local.progress)
}

/// The progress of a finished entry. Two different lengths do not say which one is finished:
/// nothing is then sent.
fn last_episode(local: &Entry, found: &Found) -> Result<u32, Problem> {
    match (local.total, found.total) {
        (Some(here), Some(there)) if here != there => Err(Problem::Length { here, there }),
        (here, there) => Ok(there.or(here).unwrap_or(0).max(local.progress)),
    }
}

/// Refuses a progress that exceeds the number of episodes the service counts.
fn fits(local: &Entry, found: &Found) -> Result<(), Problem> {
    match found.total {
        Some(there) if local.progress > there => Err(Problem::Length {
            here: local.progress,
            there,
        }),
        _ => Ok(()),
    }
}

/// The progress to write, if it moves forward.
fn forward(its: u32, mine: u32) -> Option<u32> {
    let known = EpisodeNumber::new(its).map_or(WatchProgress::DEFAULT, WatchProgress::from_episode);
    match known.plan_sync(EpisodeNumber::new(mine)?) {
        SyncPlan::Advance { to, .. } => Some(to.get()),
        SyncPlan::AlreadyUpToDate => None,
    }
}

/// What a service replied to a write.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub entry: Entry,
    /// The fields the response does not mention.
    pub silent: Vec<Field>,
    /// What the entry must be, if the write had to differ from what was planned.
    pub expected: Option<Entry>,
    /// The anime's address on the site, now known for certain.
    pub page: Option<String>,
}

/// The fields where the service's response is not what was expected.
pub fn differences(service: Service, expected: &Entry, answer: &Answer) -> Vec<Field> {
    let got = &answer.entry;
    let lost = |wanted: Option<Date>, got: Option<Date>| wanted.is_some() && wanted != got;
    [
        (expected.status != got.status, Field::Status),
        (expected.progress != got.progress, Field::Progress),
        (
            expected
                .score
                .is_some_and(|wanted| got.score.is_none_or(|got| !service.same_score(wanted, got))),
            Field::Score,
        ),
        (
            lost(expected.started_on, got.started_on)
                || lost(expected.finished_on, got.finished_on),
            Field::Dates,
        ),
        (expected.rewatches != got.rewatches, Field::Rewatches),
    ]
    .into_iter()
    .filter(|(differs, field)| *differs && !answer.silent.contains(field))
    .map(|(_, field)| field)
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Status::{Completed, Dropped, OnHold, Planned, Rewatching, Watching};

    const HAND: ByHand = ByHand { status: true };
    const NONE: ByHand = ByHand { status: false };
    const NEW: Known = Known {
        seen_at: None,
        score: None,
    };

    fn day(text: &str) -> Option<Date> {
        Some(text.parse().expect("date"))
    }

    fn entry(status: Status, progress: u32, updated_at: i64) -> Entry {
        Entry {
            title: "Some Show".to_owned(),
            ids: AnimeIds {
                mal: Some(1),
                ..AnimeIds::default()
            },
            status,
            progress,
            total: Some(12),
            updated_at,
            ..Entry::default()
        }
    }

    fn found(entry: Entry) -> Found {
        Found {
            ids: entry.ids.clone(),
            total: entry.total,
            airing: false,
            there: Some(There::of(entry)),
        }
    }

    fn planned(local: &Entry, remote: Entry, hand: ByHand) -> Plan {
        plan(Service::MyAnimeList, local, &found(remote), hand, NEW).expect("plan")
    }

    fn status_of(plan: &Plan) -> (Option<Status>, Option<u32>) {
        (plan.change.status, plan.change.progress)
    }

    #[test]
    fn an_episode_moves_the_service_forward_and_never_back() {
        let up = planned(&entry(Watching, 5, 20), entry(Watching, 4, 10), NONE);
        assert_eq!(status_of(&up), (None, Some(5)));
        for its in [5, 6, 12] {
            // Whatever is newest, and even decided by hand.
            for (mine_at, its_at) in [(20, 10), (10, 20), (0, 0)] {
                let kept = planned(
                    &entry(Watching, 5, mine_at),
                    entry(Watching, its, its_at),
                    HAND,
                );
                assert!(kept.change.is_empty(), "{its}");
            }
        }
    }

    #[test]
    fn a_first_episode_starts_what_was_planned_and_dates_it() {
        let local = Entry {
            started_on: day("2026-01-20"),
            ..entry(Watching, 1, 20)
        };
        let started = planned(&local, entry(Planned, 0, 10), NONE);
        assert_eq!(status_of(&started), (Some(Watching), Some(1)));
        assert_eq!(started.change.started_on, day("2026-01-20"));
        // Even with no date to compare: a plan always gives way to a started anime.
        let undated = planned(&entry(Watching, 1, 0), entry(Planned, 0, 0), NONE);
        assert_eq!(status_of(&undated), (Some(Watching), Some(1)));
    }

    #[test]
    fn the_last_episode_completes_with_its_date() {
        let local = Entry {
            started_on: day("2026-01-02"),
            finished_on: day("2026-01-20"),
            ..entry(Completed, 12, 20)
        };
        let its = Entry {
            started_on: day("2026-01-01"),
            ..entry(Watching, 11, 10)
        };
        let done = planned(&local, its, NONE);
        assert_eq!(status_of(&done), (Some(Completed), Some(12)));
        assert_eq!(done.change.finished_on, day("2026-01-20"));
        // The start known there is not ours: it is left and reported.
        assert_eq!(done.change.started_on, None);
        assert_eq!(done.kept, [Field::Dates]);

        // A film is one episode.
        let film = Entry {
            total: Some(1),
            ..entry(Completed, 1, 20)
        };
        let unseen = Entry {
            total: Some(1),
            ..entry(Planned, 0, 10)
        };
        let seen = planned(&film, unseen, NONE);
        assert_eq!(status_of(&seen), (Some(Completed), Some(1)));
    }

    #[test]
    fn the_last_episode_is_known_from_the_service_when_the_list_does_not_know() {
        let open = Entry {
            total: None,
            ..entry(Watching, 12, 20)
        };
        let done = planned(&open, entry(Watching, 11, 10), NONE);
        assert_eq!(status_of(&done), (Some(Completed), Some(12)));
        assert!(done.kept.is_empty());

        // Nobody knows the length: nothing is ever completed.
        let endless = Entry {
            total: None,
            ..entry(Watching, 11, 10)
        };
        let next = planned(&open, endless, NONE);
        assert_eq!(status_of(&next), (None, Some(12)));
    }

    #[test]
    fn two_different_lengths_stop_an_upload_instead_of_guessing() {
        let long = Entry {
            total: Some(24),
            ..entry(Completed, 24, 20)
        };
        let refused = |local: &Entry, its: Entry| {
            plan(Service::MyAnimeList, local, &found(its), NONE, NEW).expect_err("refused")
        };
        assert_eq!(
            refused(&long, entry(Watching, 3, 10)),
            Problem::Length {
                here: 24,
                there: 12
            }
        );
        let longer = Entry {
            total: Some(13),
            ..entry(Watching, 3, 10)
        };
        assert_eq!(
            refused(&entry(Completed, 12, 20), longer),
            Problem::Length {
                here: 12,
                there: 13
            }
        );
        // Already completed there: there is nothing left to disagree about.
        let over = planned(&long, entry(Completed, 12, 10), NONE);
        assert!(over.change.is_empty());
    }

    #[test]
    fn a_completed_entry_of_the_service_never_moves_unless_it_is_rewatched_here() {
        for status in Status::ALL.into_iter().filter(|s| *s != Rewatching) {
            for (progress, at) in [(0, 20), (3, 20), (12, 20), (3, 0)] {
                let plan = planned(&entry(status, progress, at), entry(Completed, 12, 10), HAND);
                assert!(plan.change.is_empty(), "{status:?} {progress}");
            }
        }
        // Its score is filled in when it has none.
        let scored = |score, at| Entry {
            score,
            ..entry(Completed, 12, at)
        };
        let filled = planned(&scored(Some(90), 10), scored(None, 20), NONE);
        assert_eq!(filled.change.fields(), [Field::Score]);
    }

    #[test]
    fn the_most_recent_score_wins_however_far_each_one_is() {
        let scored = |status, progress, score, at, scored_at| Entry {
            score: Some(score),
            scored_at,
            ..entry(status, progress, at)
        };
        let over = scored(Completed, 12, 50, 10, 0);
        // On a completed entry too, and nothing else of it moves. With no date of its own, a
        // score is as recent as its entry.
        for (status, progress) in [(Completed, 12), (Watching, 3)] {
            for scored_at in [0, 20] {
                let mine = scored(status, progress, 80, 20, scored_at);
                let sent = planned(&mine, over.clone(), NONE);
                assert_eq!(sent.change.fields(), [Field::Score], "{status:?}");
                assert_eq!(sent.change.score, Some(80));
            }
        }
        // An episode seen here later does not make an old score recent.
        let kept = planned(&scored(Completed, 12, 80, 20, 5), over.clone(), HAND);
        assert!(kept.change.is_empty());
        assert_eq!(kept.kept, [Field::Score]);
        // No date at all: nothing to compare.
        let kept = planned(&scored(Completed, 12, 80, 0, 0), over, HAND);
        assert!(kept.change.is_empty());
        assert_eq!(kept.kept, [Field::Score]);
    }

    #[test]
    fn a_partial_date_there_is_not_replaced() {
        let done = Entry {
            started_on: day("2026-01-11"),
            finished_on: day("2026-01-20"),
            ..entry(Completed, 12, 20)
        };
        let partial = Found {
            there: Some(There {
                entry: entry(Watching, 11, 10),
                started: true,
                finished: false,
                counted: true,
            }),
            ..found(entry(Watching, 11, 10))
        };
        let kept = super::plan(Service::MyAnimeList, &done, &partial, HAND, NEW).expect("plan");
        assert_eq!(kept.change.started_on, None);
        assert_eq!(kept.change.finished_on, None);
        assert_eq!(kept.change.status, Some(Completed));
    }

    /// A side of the merge: how far it is, then its start, end, score and its entry's date.
    type Side = (Status, u32, &'static str, &'static str, Option<u8>, i64);

    fn side((status, progress, start, end, score, at): Side) -> Entry {
        Entry {
            started_on: start.parse().ok(),
            finished_on: end.parse().ok(),
            score,
            ..entry(status, progress, at)
        }
    }

    /// What the two sides end with: read into the local list, or sent to the service.
    fn both_ways(local: &Entry, remote: &Entry) -> (Entry, Entry) {
        let score = latest_score(Service::AniList, local, remote, NEW);
        let read = crate::domain::sync::merge(local, remote, score).entry;
        let sent = plan(Service::AniList, local, &found(remote.clone()), NONE, NEW)
            .expect("plan")
            .change
            .over(remote);
        (read, sent)
    }

    #[test]
    fn the_end_comes_from_whoever_saw_the_most_and_the_start_is_the_oldest() {
        let (old, new) = ("2020-02-01", "2026-02-01");
        // Episodes seen on both sides, then the end of A, of B, and the one to keep.
        for (a, b, end_a, end_b, kept) in [
            // A > B: the end of A, however recent, and the one of B when A has none.
            (6, 4, new, old, new),
            (6, 4, old, new, old),
            (6, 4, "", old, old),
            (6, 4, new, "", new),
            // A = B: the oldest.
            (5, 5, new, old, old),
            (5, 5, old, new, old),
            (5, 5, "", new, new),
            (5, 5, new, "", new),
            // A < B: the end of B.
            (4, 6, new, old, old),
            (4, 6, old, new, new),
            (4, 6, old, "", old),
            (4, 6, "", new, new),
        ] {
            for (start_a, start_b) in [
                ("2019-01-01", "2020-01-01"),
                ("2020-01-01", "2019-01-01"),
                ("", "2019-01-01"),
                ("2019-01-01", ""),
            ] {
                let mine = side((Watching, a, start_a, end_a, None, 10));
                let its = side((Watching, b, start_b, end_b, None, 20));
                let (read, sent) = both_ways(&mine, &its);
                for side in [read, sent] {
                    let what = format!("{a} {b} {end_a} {end_b} {start_a} {start_b}");
                    assert_eq!(side.progress, a.max(b), "{what}");
                    assert_eq!(side.finished_on, day(kept), "{what}");
                    assert_eq!(side.started_on, day("2019-01-01"), "{what}");
                }
            }
        }
    }

    #[test]
    fn a_rewatch_counts_as_an_anime_seen_to_the_end() {
        let first = ("2020-01-01", "2020-02-01");
        let again = side((Rewatching, 2, first.0, first.1, None, 20));
        // Against someone at episode 8, the rewatch is further, whose end then stays.
        let its = side((Watching, 8, "2026-01-01", "2026-02-01", None, 10));
        let (read, sent) = both_ways(&again, &its);
        assert_eq!(
            (read.started_on, read.finished_on),
            (day(first.0), day(first.1))
        );
        assert_eq!(
            (sent.started_on, sent.finished_on),
            (day(first.0), day(first.1))
        );
        // Against a completed entry, they are as far: the dates of the first viewing.
        for its_at in [10, 30] {
            let its = side((Completed, 12, "2026-01-01", "2026-02-01", None, its_at));
            let (read, sent) = both_ways(&again, &its);
            assert_eq!(read.finished_on, day(first.1));
            assert_eq!(
                (sent.started_on, sent.finished_on),
                (day(first.0), day(first.1))
            );
        }
    }

    #[test]
    fn an_end_before_the_start_is_kept_out_of_both_sides() {
        let mine = side((Completed, 12, "", "2020-02-01", None, 20));
        let its = side((Completed, 12, "2026-01-01", "2026-02-01", None, 10));
        let (read, sent) = both_ways(&mine, &its);
        assert_eq!(
            (read.started_on, read.finished_on),
            (None, day("2020-02-01"))
        );
        assert_eq!(
            (sent.started_on, sent.finished_on),
            (its.started_on, its.finished_on)
        );
    }

    /// Reading then sending, or sending then reading, ends the same way, with nothing left to
    /// do: whoever is further, and whatever date or score is missing.
    #[test]
    fn reading_and_sending_agree_and_leave_nothing_to_do() {
        let service = Service::AniList;
        let dates = [
            ("", ""),
            ("2020-01-01", ""),
            ("", "2020-02-01"),
            ("2020-01-01", "2020-02-01"),
            ("2026-01-01", "2026-02-01"),
        ];
        let mut cases = 0;
        for (mine_is, its_is) in [
            ((Watching, 6), (Watching, 4)),
            ((Watching, 5), (Watching, 5)),
            ((Watching, 4), (Watching, 6)),
            ((Completed, 12), (Watching, 6)),
            ((Watching, 6), (Completed, 12)),
            ((Completed, 12), (Completed, 12)),
            ((Rewatching, 3), (Completed, 12)),
        ] {
            for (mine_dates, its_dates) in
                dates.iter().flat_map(|a| dates.iter().map(move |b| (a, b)))
            {
                for (mine_score, its_score) in [
                    (None, None),
                    (Some(80), None),
                    (None, Some(50)),
                    (Some(80), Some(50)),
                ] {
                    for (mine_at, its_at) in [(20, 10), (10, 20)] {
                        let mine = side((
                            mine_is.0,
                            mine_is.1,
                            mine_dates.0,
                            mine_dates.1,
                            mine_score,
                            mine_at,
                        ));
                        let its = side((
                            its_is.0,
                            its_is.1,
                            its_dates.0,
                            its_dates.1,
                            its_score,
                            its_at,
                        ));
                        cases += 1;
                        let read = |mine: &Entry, its: &Entry| {
                            let score = latest_score(service, mine, its, NEW);
                            crate::domain::sync::merge(mine, its, score)
                        };
                        let sent = |mine: &Entry, its: &Entry| {
                            let there = found(its.clone());
                            plan(service, mine, &there, NONE, NEW).expect("plan").change
                        };
                        let written = |mine: &Entry, its: &Entry| {
                            let change = sent(mine, its);
                            let at = match change.is_empty() {
                                true => its.updated_at,
                                false => its.updated_at.max(mine.updated_at) + 1,
                            };
                            Entry {
                                updated_at: at,
                                ..change.over(its)
                            }
                        };
                        let what = format!("{mine:?}\n{its:?}");
                        // Read first, then send.
                        let here = read(&mine, &its).entry;
                        let there = written(&here, &its);
                        let read_first = (here, there);
                        // Send first, then read.
                        let there = written(&mine, &its);
                        let here = read(&mine, &there).entry;
                        let sent_first = (here, there);
                        for (here, there) in [&read_first, &sent_first] {
                            assert_eq!(here.score, there.score, "{what}");
                            // An end before the only known start: each side keeps its own.
                            if merged_dates(&mine, &its).is_some() {
                                assert_eq!(here.started_on, there.started_on, "{what}");
                                assert_eq!(here.finished_on, there.finished_on, "{what}");
                            }
                            assert!(read(here, there).changed.is_empty(), "{what}");
                            assert!(sent(here, there).is_empty(), "{what}");
                        }
                        let of = |(here, _): &(Entry, Entry)| {
                            (here.score, here.started_on, here.finished_on, here.progress)
                        };
                        assert_eq!(of(&read_first), of(&sent_first), "{what}");
                    }
                }
            }
        }
        assert!(cases > 1_000);
    }

    #[test]
    fn a_rewatch_starts_moves_and_ends_without_losing_a_count() {
        let rewatching = |progress, rewatches, at| Entry {
            rewatches,
            ..entry(Rewatching, progress, at)
        };
        let completed = |rewatches, at| Entry {
            rewatches,
            ..entry(Completed, 12, at)
        };
        // Start, from the moment it is decided: the progress goes back with the status.
        let start = planned(&rewatching(0, 0, 20), completed(0, 10), HAND);
        assert_eq!(status_of(&start), (Some(Rewatching), Some(0)));
        let first = planned(&rewatching(1, 0, 20), completed(0, 10), NONE);
        assert_eq!(status_of(&first), (Some(Rewatching), Some(1)));

        // Middle: forward only.
        let on = planned(&rewatching(5, 0, 20), rewatching(4, 0, 10), NONE);
        assert_eq!(status_of(&on), (None, Some(5)));
        let behind = planned(&rewatching(3, 0, 20), rewatching(4, 0, 10), HAND);
        assert!(behind.change.is_empty());

        // End: completed again, one more rewatch.
        let end = planned(&completed(1, 20), rewatching(11, 0, 10), NONE);
        assert_eq!(status_of(&end), (Some(Completed), Some(12)));
        assert_eq!(end.change.rewatches, Some(1));

        // Started and ended here while the service heard nothing of it.
        let whole = planned(&completed(1, 20), completed(0, 10), NONE);
        assert_eq!(whole.change.fields(), [Field::Rewatches]);
        // A higher count there is never lowered.
        let fewer = planned(&completed(1, 20), completed(3, 10), NONE);
        assert!(fewer.change.is_empty());
    }

    #[test]
    fn a_rewatch_is_not_restarted_or_ended_on_a_doubt() {
        let rewatching = entry(Rewatching, 5, 10);
        // Completed there since, or with no date to tell.
        for its_at in [20, 10, 0] {
            let plan = planned(&rewatching, entry(Completed, 12, its_at), HAND);
            assert!(plan.change.is_empty(), "{its_at}");
        }
        // Its count says the rewatch going on here is already over there.
        let over = Entry {
            rewatches: 1,
            ..entry(Completed, 12, 10)
        };
        let again = planned(&entry(Rewatching, 5, 20), over, NONE);
        assert!(again.change.is_empty());
        // A rewatch going on there is not ended by an old completion here.
        let going = entry(Rewatching, 5, 10);
        let old = planned(&entry(Completed, 12, 20), going.clone(), NONE);
        assert!(old.change.is_empty());
        assert_eq!(old.kept, [Field::Status]);
        // Unless that is what was just decided here.
        let ended = planned(&entry(Completed, 12, 20), going, HAND);
        assert_eq!(status_of(&ended), (Some(Completed), Some(12)));
    }

    #[test]
    fn a_different_status_needs_a_newer_change_made_by_hand() {
        let theirs = || entry(Watching, 4, 10);
        let mine = |at| entry(OnHold, 4, at);
        let sent = planned(&mine(20), theirs(), HAND);
        assert_eq!(sent.change.status, Some(OnHold));
        // An episode or a note changes the entry's date, not what the user decided.
        for (at, hand) in [(20, NONE), (10, HAND), (5, HAND), (0, HAND)] {
            let kept = planned(&mine(at), theirs(), hand);
            assert!(kept.change.is_empty(), "{at}");
            assert_eq!(kept.kept, [Field::Status]);
        }
        // Dropped there after this episode was seen: it counts, the status stays.
        let late = planned(&entry(Watching, 6, 10), entry(Dropped, 4, 20), NONE);
        assert_eq!(status_of(&late), (None, Some(6)));
        // Seen after it was dropped there: it is being watched again.
        let resumed = planned(&entry(Watching, 6, 20), entry(Dropped, 4, 10), NONE);
        assert_eq!(status_of(&resumed), (Some(Watching), Some(6)));
        // Nothing seen or decided puts a started anime back among the plans.
        let back = planned(&entry(Planned, 0, 20), entry(Watching, 4, 10), HAND);
        assert!(back.change.is_empty());
    }

    #[test]
    fn our_own_last_upload_is_not_taken_for_a_change_made_there() {
        let mine = entry(OnHold, 4, 20_000);
        let its = found(entry(Watching, 4, 25_000));
        let of = |seen_at| {
            let known = Known { seen_at, ..NEW };
            plan(Service::AniList, &mine, &its, HAND, known)
                .expect("plan")
                .change
                .status
        };
        assert_eq!(of(None), None);
        assert_eq!(of(Some(22_000)), None);
        assert_eq!(of(Some(24_000)), Some(OnHold));
        assert_eq!(of(Some(25_000)), Some(OnHold));
    }

    #[test]
    fn a_score_is_sent_on_the_scale_of_the_service_and_not_corrected_for_its_rounding() {
        for (mine, there) in [(1, 10), (4, 10), (14, 10), (85, 90), (84, 80), (100, 100)] {
            assert_eq!(Service::MyAnimeList.score(mine), there, "{mine}");
            assert_eq!(Service::AniList.score(mine), mine);
            assert!(Service::MyAnimeList.same_score(mine, there));
        }
        let scored = |score, at| Entry {
            score: Some(score),
            scored_at: at,
            ..entry(Watching, 4, at)
        };
        for its in [80, 90] {
            let plan = planned(&scored(85, 20), scored(its, 10), HAND);
            assert!(plan.change.is_empty() && plan.kept.is_empty(), "{its}");
        }
        let sent = planned(&scored(85, 20), scored(70, 10), HAND);
        assert_eq!(sent.change.score, Some(90));
    }

    #[test]
    fn an_anime_the_service_does_not_have_is_added_whole() {
        let nothing = |total| Found {
            total,
            ..Found::default()
        };
        let local = Entry {
            score: Some(85),
            started_on: day("2026-01-01"),
            finished_on: day("2026-01-20"),
            rewatches: 2,
            notes: "private".into(),
            ..entry(Completed, 12, 0)
        };
        let add =
            |local: &Entry, found: &Found| plan(Service::MyAnimeList, local, found, NONE, NEW);
        assert_eq!(
            add(&local, &nothing(Some(12))).expect("plan").change,
            Change {
                status: Some(Completed),
                progress: Some(12),
                score: Some(90),
                started_on: day("2026-01-01"),
                finished_on: day("2026-01-20"),
                rewatches: Some(2),
            }
        );
        let plan_only = add(&entry(Planned, 0, 0), &nothing(None)).expect("plan");
        assert_eq!(plan_only.change.fields(), [Field::Status]);
        assert!(add(&local, &nothing(Some(24))).is_err());
        // The service says its anime is another one than the list's.
        let stranger = Found {
            ids: AnimeIds {
                mal: Some(2),
                ..AnimeIds::default()
            },
            ..nothing(Some(12))
        };
        assert_eq!(add(&local, &stranger), Err(Problem::OtherAnime));
    }

    /// The entries of one status, over what else can change the plan.
    fn entries(status: Status, updated_at: i64) -> Vec<Entry> {
        let mut all = Vec::new();
        for progress in [0, 5, 12] {
            for total in [None, Some(12)] {
                for rewatches in [0, 1] {
                    for score in [None, Some(45), Some(90)] {
                        all.push(Entry {
                            total,
                            rewatches,
                            score,
                            ..entry(status, progress, updated_at)
                        });
                    }
                }
            }
        }
        all
    }

    /// Every pair of statuses, progress, lengths, counts, scores, ages and decisions.
    #[test]
    fn no_plan_ever_loses_anything_and_a_second_one_has_nothing_to_do() {
        let times = [(0, 0), (20, 0), (0, 20), (20, 10), (10, 20), (20, 20)];
        let days = [None, day("1970-01-01"), day("2026-01-01")];
        let mut plans = 0;
        for mine in Status::ALL {
            for its in Status::ALL {
                for (place, (mine_at, its_at)) in times.into_iter().enumerate() {
                    for local in entries(mine, mine_at) {
                        for remote in entries(its, its_at) {
                            let shift = place + place / 3;
                            let local = Entry {
                                started_on: days[(shift + 1) % 3],
                                finished_on: days[(shift + 2) % 3],
                                scored_at: [0, mine_at][place % 2],
                                ..local.clone()
                            };
                            let remote = Entry {
                                started_on: days[place % 3],
                                ..remote
                            };
                            for (service, hand) in [
                                (Service::MyAnimeList, HAND),
                                (Service::AniList, NONE),
                                (Service::AniList, HAND),
                            ] {
                                plans += usize::from(sound(service, &local, &remote, hand));
                            }
                        }
                    }
                }
            }
        }
        assert!(plans > 100_000, "{plans}");
    }

    /// The services that share MyAnimeList's ids.
    const OTHERS: [Service; 5] = [
        Service::AniSearch,
        Service::Shikimori,
        Service::Annict,
        Service::Hikka,
        Service::Bangumi,
    ];

    /// What `service` can hold of an entry.
    fn held(service: Service, entry: Entry) -> Entry {
        let days = service.keeps_dates();
        Entry {
            score: entry.score.filter(|_| service.keeps_scores()),
            started_on: entry.started_on.filter(|_| days),
            finished_on: entry.finished_on.filter(|_| days),
            rewatches: match service.keeps_rewatches() {
                true => entry.rewatches,
                false => 0,
            },
            updated_at: match service.dates_entries() {
                true => entry.updated_at,
                false => 0,
            },
            ..entry
        }
    }

    /// The same as above, on what each of the other services can hold.
    #[test]
    fn no_other_service_ever_loses_anything_either() {
        let times = [(0, 0), (20, 10), (10, 20)];
        let days = [None, day("1970-01-01"), day("2026-01-01")];
        let mut plans = 0;
        for service in OTHERS {
            for mine in Status::ALL {
                for its in Status::ALL {
                    if its == Rewatching && !service.has_rewatching() {
                        continue;
                    }
                    for (place, (mine_at, its_at)) in times.into_iter().enumerate() {
                        for local in entries(mine, mine_at) {
                            for remote in entries(its, its_at) {
                                let local = Entry {
                                    started_on: days[(place + 1) % 3],
                                    finished_on: days[(place + 2) % 3],
                                    ..local.clone()
                                };
                                let remote = Entry {
                                    started_on: days[place % 3],
                                    ..remote
                                };
                                let remote = held(service, remote);
                                let hand = [HAND, NONE][(place + mine_at as usize) % 2];
                                plans += usize::from(sound(service, &local, &remote, hand));
                                let change = plan(service, &local, &found(remote), hand, NEW)
                                    .map(|plan| plan.change)
                                    .unwrap_or_default();
                                let kept = held(service, change.over(&Entry::default()));
                                assert_eq!(kept.score, change.score, "{service:?}");
                                assert_eq!(kept.started_on, change.started_on, "{service:?}");
                                assert_eq!(kept.finished_on, change.finished_on, "{service:?}");
                                assert_eq!(kept.rewatches, change.rewatches.unwrap_or(0));
                                assert!(
                                    change.status != Some(Rewatching) || service.has_rewatching()
                                );
                            }
                        }
                    }
                }
            }
        }
        assert!(plans > 50_000, "{plans}");
    }

    #[test]
    fn a_service_without_rewatches_sees_the_anime_as_completed_all_along() {
        let again = Entry {
            rewatches: 1,
            ..entry(Rewatching, 3, 20)
        };
        for service in [Service::Annict, Service::Bangumi, Service::Hikka] {
            let on = |remote: Entry| {
                plan(service, &again, &found(remote), NONE, NEW)
                    .expect("plan")
                    .change
            };
            let over = Entry {
                rewatches: u32::from(service.keeps_rewatches()),
                ..held(service, entry(Completed, 12, 10))
            };
            assert!(on(over).is_empty(), "{service:?}");
            // It was only begun there: it was seen whole here.
            let behind = on(held(service, entry(Watching, 5, 10)));
            assert_eq!(
                (behind.status, behind.progress),
                (Some(Completed), Some(12))
            );
        }
    }

    #[test]
    fn a_service_that_dates_nothing_follows_a_change_made_by_hand() {
        for service in [Service::AniSearch, Service::Bangumi] {
            let paused = entry(OnHold, 4, 20);
            let there = found(entry(Watching, 4, 0));
            let of = |hand| plan(service, &paused, &there, hand, NEW).expect("plan");
            assert_eq!(of(HAND).change.status, Some(OnHold));
            assert!(of(NONE).change.is_empty());
            assert_eq!(of(NONE).kept, [Field::Status]);
        }
    }

    /// Checks one plan against everything it must never do. False when it was refused.
    fn sound(service: Service, local: &Entry, remote: &Entry, hand: ByHand) -> bool {
        let Ok(first) = plan(service, local, &found(remote.clone()), hand, NEW) else {
            return false;
        };
        let after = first.change.over(remote);
        let rewatch =
            (local.status, remote.status, after.status) == (Rewatching, Completed, Rewatching);
        let kept = |before: Option<Date>, after: Option<Date>| {
            before.is_none_or(|day| after.is_some_and(|after| after <= day))
        };
        let started = remote.progress > 0 && remote.status != Planned;
        // The day it was planned there gives way to the day it was begun here.
        let begun = remote.is_only_planned()
            && !local.is_only_planned()
            && after.started_on == local.started_on
            && after.started_on.is_some();
        let rated_at = match local.scored_at {
            0 => local.updated_at,
            at => at,
        };
        for (rule, holds) in [
            (
                "progress goes back",
                after.progress >= remote.progress || rewatch,
            ),
            (
                "completed moves",
                remote.status != Completed || after.status == Completed || rewatch,
            ),
            ("a rewatch is lost", after.rewatches >= remote.rewatches),
            (
                "a start moves later or a date is lost",
                (kept(remote.started_on, after.started_on) || begun)
                    && (remote.finished_on.is_none() || after.finished_on.is_some()),
            ),
            (
                "an end comes before its start",
                after
                    .started_on
                    .zip(after.finished_on)
                    .is_none_or(|(start, end)| {
                        start <= end
                            || (remote.started_on, remote.finished_on) == (Some(start), Some(end))
                    }),
            ),
            (
                "a score is cleared",
                remote.score.is_none() || after.score.is_some(),
            ),
            (
                "a score is replaced by one that may be older",
                rated_at > remote.updated_at || remote.score.is_none_or(|s| after.score == Some(s)),
            ),
            ("back to planned", !started || after.status != Planned),
        ] {
            assert!(holds, "{rule}\n{local:?}\n{remote:?}\n{first:?}");
        }

        let written = found(match first.change.is_empty() {
            true => after,
            false => Entry {
                updated_at: match service.dates_entries() {
                    true => local.updated_at.max(remote.updated_at) + 1,
                    false => 0,
                },
                ..after
            },
        });
        let second = plan(service, local, &written, hand, NEW).expect("planned again");
        assert!(
            second.change.is_empty(),
            "{local:?}\n{remote:?}\n{first:?}\n{second:?}"
        );
        true
    }

    #[test]
    fn an_answer_that_is_not_what_was_written_is_seen() {
        let expected = Entry {
            score: Some(90),
            finished_on: day("2026-01-20"),
            ..entry(Completed, 12, 0)
        };
        let answer = |entry: Entry| Answer {
            entry,
            silent: Vec::new(),
            expected: None,
            page: None,
        };
        let of = |answer: &Answer| differences(Service::AniList, &expected, answer);
        assert!(of(&answer(expected.clone())).is_empty());
        let odd = answer(Entry {
            finished_on: None,
            score: Some(60),
            ..entry(Watching, 11, 0)
        });
        assert_eq!(
            of(&odd),
            [Field::Status, Field::Progress, Field::Score, Field::Dates]
        );
        // What the answer does not speak of is not a difference.
        let silent = Answer {
            silent: vec![Field::Dates],
            ..answer(Entry {
                finished_on: None,
                ..expected.clone()
            })
        };
        assert!(of(&silent).is_empty());
    }
}
