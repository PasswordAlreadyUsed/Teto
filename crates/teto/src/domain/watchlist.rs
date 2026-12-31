//! An entry of the local watch list and its rules.
//!
//! Nothing here knows about the database, the network or the interface. Dates are calendar days
//! (`YYYY-MM-DD`), scores range from 1 to 100, the finest of the scales the services accept.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::domain::progress::{EpisodeNumber, SyncPlan, WatchProgress};

/// Bounds of a score.
pub const SCORE: std::ops::RangeInclusive<u8> = 1..=100;
/// Maximum lengths of a title and of a comment, in characters.
const TITLE_MAX: usize = 500;
const NOTES_MAX: usize = 10_000;
/// Beyond that, a number of episodes is an input error.
const EPISODES_MAX: u32 = 100_000;

/// Where the anime stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Watching,
    Rewatching,
    Completed,
    OnHold,
    Dropped,
    #[default]
    Planned,
}

impl Status {
    /// In the order the interface offers them.
    pub const ALL: [Self; 6] = [
        Self::Watching,
        Self::Rewatching,
        Self::Completed,
        Self::OnHold,
        Self::Dropped,
        Self::Planned,
    ];

    /// The name saved in the database and in the exported files.
    pub fn id(self) -> &'static str {
        match self {
            Self::Watching => "watching",
            Self::Rewatching => "rewatching",
            Self::Completed => "completed",
            Self::OnHold => "on_hold",
            Self::Dropped => "dropped",
            Self::Planned => "planned",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|status| status.id() == id)
    }

    /// True if the anime has been watched through to the end at least once: a rewatch in progress
    /// counts.
    pub fn is_seen(self) -> bool {
        matches!(self, Self::Completed | Self::Rewatching)
    }
}

/// The anime's identifiers on the services, those that are known.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct AnimeIds {
    pub mal: Option<u32>,
    pub anilist: Option<u32>,
    pub anidb: Option<u32>,
    pub nautiljon: Option<String>,
}

impl AnimeIds {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// True if both designate the same anime: a common identifier, and none that contradicts it.
    /// AniDB sometimes groups several seasons of the other services: it only counts if MAL and
    /// AniList say nothing.
    pub fn same_anime(&self, other: &Self) -> bool {
        let verdict = |a: Option<u32>, b: Option<u32>| a.zip(b).map(|(a, b)| a == b);
        let strong = [
            verdict(self.mal, other.mal),
            verdict(self.anilist, other.anilist),
            self.nautiljon
                .as_ref()
                .zip(other.nautiljon.as_ref())
                .map(|(a, b)| a == b),
        ];
        if strong.contains(&Some(false)) {
            return false;
        }
        strong.contains(&Some(true)) || verdict(self.anidb, other.anidb) == Some(true)
    }

    /// Fills in the missing identifiers with those of `other`.
    pub fn completed_by(&mut self, other: &Self) {
        self.mal = self.mal.or(other.mal);
        self.anilist = self.anilist.or(other.anilist);
        self.anidb = self.anidb.or(other.anidb);
        if self.nautiljon.is_none() {
            self.nautiljon.clone_from(&other.nautiljon);
        }
    }
}

/// An anime in the list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// Identifier in the local database; 0 until it is there.
    #[serde(skip)]
    pub id: i64,
    pub title: String,
    #[serde(default)]
    pub ids: AnimeIds,
    pub status: Status,
    /// Number of episodes watched.
    #[serde(default)]
    pub progress: u32,
    /// Number of episodes of the work, if known.
    #[serde(default)]
    pub total: Option<u32>,
    /// Score from 1 to 100.
    #[serde(default)]
    pub score: Option<u8>,
    #[serde(default)]
    pub started_on: Option<Date>,
    #[serde(default)]
    pub finished_on: Option<Date>,
    /// Number of completed rewatches.
    #[serde(default)]
    pub rewatches: u32,
    #[serde(default)]
    pub notes: String,
    /// Last modification, in milliseconds since 1970 (UTC).
    #[serde(default)]
    pub updated_at: i64,
    /// When the score was set, changed or removed for the last time; 0 if not known. `updated_at`
    /// does not say it: an episode changes it too.
    #[serde(default)]
    pub scored_at: i64,
}

/// What is wrong in an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryError {
    Title,
    /// More episodes watched than the work has, or an absurd number.
    Progress,
    Total,
    Score,
    /// An end before the start.
    Dates,
    Notes,
}

impl Entry {
    /// The cleaned entry, if its values hold together.
    pub fn checked(mut self) -> Result<Self, EntryError> {
        self.title = self.title.split_whitespace().collect::<Vec<_>>().join(" ");
        if self.title.is_empty() || self.title.chars().count() > TITLE_MAX {
            return Err(EntryError::Title);
        }
        if self
            .total
            .is_some_and(|total| total == 0 || total > EPISODES_MAX)
        {
            return Err(EntryError::Total);
        }
        if self.progress > self.total.unwrap_or(EPISODES_MAX) {
            return Err(EntryError::Progress);
        }
        if self.score.is_some_and(|score| !SCORE.contains(&score)) {
            return Err(EntryError::Score);
        }
        if let (Some(started), Some(finished)) = (self.started_on, self.finished_on)
            && finished < started
        {
            return Err(EntryError::Dates);
        }
        if self.notes.chars().count() > NOTES_MAX {
            return Err(EntryError::Notes);
        }
        self.ids.nautiljon = self
            .ids
            .nautiljon
            .take()
            .map(|slug| slug.trim().to_owned())
            .filter(|slug| !slug.is_empty());
        Ok(self)
    }

    /// A service's entry, without what contradicts it: a service lets an end before the start, or
    /// more episodes than the work has, be written. The anime and its progress matter more than
    /// these details.
    pub fn reconciled(mut self) -> Self {
        if self.total.is_some_and(|total| self.progress > total) {
            self.total = None;
        }
        if let (Some(started), Some(finished)) = (self.started_on, self.finished_on)
            && finished < started
        {
            (self.started_on, self.finished_on) = (None, None);
        }
        self.notes = self.notes.chars().take(NOTES_MAX).collect();
        self
    }

    /// True for an anime to watch of which nothing has been watched. Its start date is then that of
    /// its addition, which leaves room for that of the first episode.
    pub fn is_only_planned(&self) -> bool {
        self.status == Status::Planned && self.progress == 0
    }

    /// The entry as the user saves it on `today`, with the start date they did not choose: that of
    /// adding an anime to watch, then that on which they started it. `before` is the previous
    /// entry, if there was one.
    pub fn dated(mut self, before: Option<&Self>, today: Date) -> Self {
        match before {
            None if self.is_only_planned() => {
                self.started_on = self.started_on.or(Some(today));
            }
            Some(before)
                if before.is_only_planned()
                    && !self.is_only_planned()
                    && self.started_on == before.started_on =>
            {
                // Finished before today, it was started on a day that nothing says.
                self.started_on = self
                    .finished_on
                    .is_none_or(|end| end >= today)
                    .then_some(today);
            }
            _ => {}
        }
        self
    }

    /// The entry after watching `episode` on `today`, or `None` if nothing changes.
    ///
    /// Progress only moves forward ([`WatchProgress::plan_sync`]). A finished entry does not move:
    /// rewatching an anime is decided by setting it to "rewatching", and its episodes then count
    /// again. The last episode finishes the entry, when their number is known.
    pub fn watched(&self, episode: u32, today: Date) -> Option<Self> {
        if self.status == Status::Completed {
            return None;
        }
        let episode = EpisodeNumber::new(episode)?;
        // An episode number outside the work comes from a bad recognition.
        if self.total.is_some_and(|total| episode.get() > total) {
            return None;
        }
        let known = EpisodeNumber::new(self.progress)
            .map_or(WatchProgress::DEFAULT, WatchProgress::from_episode);
        let SyncPlan::Advance { to, .. } = known.plan_sync(episode) else {
            return None;
        };
        let mut next = self.clone();
        next.progress = to.get();
        let again = self.status == Status::Rewatching;
        if !again {
            next.status = Status::Watching;
            next.started_on = self
                .started_on
                .filter(|_| !self.is_only_planned())
                .or(Some(today));
        }
        if next.total == Some(next.progress) {
            next.status = Status::Completed;
            match again {
                true => next.rewatches += 1,
                false => next.finished_on = self.finished_on.or(Some(today)),
            }
        }
        Some(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> Date {
        text.parse().expect("date")
    }

    fn entry(status: Status, progress: u32, total: Option<u32>) -> Entry {
        Entry {
            title: "Some Show".to_owned(),
            status,
            progress,
            total,
            ..Entry::default()
        }
    }

    #[test]
    fn watching_moves_forward_and_dates_the_start_and_the_end() {
        let today = day("2026-12-21");
        let started = entry(Status::Planned, 0, Some(12))
            .watched(1, today)
            .expect("advance");
        assert_eq!((started.status, started.progress), (Status::Watching, 1));
        assert_eq!(started.started_on, Some(today));

        assert_eq!(started.watched(1, today), None);
        let ahead = Entry {
            progress: 8,
            ..started.clone()
        };
        assert_eq!(ahead.watched(3, today), None);

        let later = day("2026-12-28");
        let done = started.watched(12, later).expect("last episode");
        assert_eq!(done.status, Status::Completed);
        assert_eq!(
            (done.started_on, done.finished_on),
            (Some(today), Some(later))
        );
    }

    #[test]
    fn the_day_an_anime_was_planned_gives_way_to_the_day_it_was_begun() {
        let (added, today) = (day("2026-12-20"), day("2026-12-25"));
        let planned = entry(Status::Planned, 0, Some(12)).dated(None, added);
        assert_eq!(planned.started_on, Some(added));
        // A note or a score begins nothing.
        let noted = Entry {
            notes: "soon".to_owned(),
            ..planned.clone()
        };
        assert_eq!(noted.dated(Some(&planned), today).started_on, Some(added));
        let first = planned.watched(1, today).expect("begun");
        assert_eq!(first.started_on, Some(today));
        let second = first.watched(2, day("2026-12-26")).expect("goes on");
        assert_eq!(second.started_on, Some(today));

        let by_hand = |change: fn(&mut Entry)| {
            let mut next = planned.clone();
            (next.status, next.progress) = (Status::Watching, 3);
            change(&mut next);
            next.dated(Some(&planned), today).started_on
        };
        assert_eq!(by_hand(|_| {}), Some(today));
        // A date the user wrote stays, and an end before today leaves the start unknown.
        let theirs = by_hand(|next| next.started_on = "2026-12-22".parse().ok());
        assert_eq!(theirs, Some(day("2026-12-22")));
        assert_eq!(
            by_hand(|next| next.finished_on = "2026-12-24".parse().ok()),
            None
        );
        // One that is added while it is watched has no date but the user's.
        let going = entry(Status::Watching, 3, Some(12)).dated(None, today);
        assert_eq!(going.started_on, None);
    }

    #[test]
    fn a_completed_entry_only_moves_again_as_a_rewatch() {
        let today = day("2026-12-21");
        let mut done = entry(Status::Completed, 12, Some(12));
        done.finished_on = Some(day("2020-01-01"));
        assert_eq!(done.watched(1, today), None);
        assert_eq!(done.watched(12, today), None);

        let again = Entry {
            status: Status::Rewatching,
            progress: 0,
            ..done
        };
        let first = again.watched(1, today).expect("rewatch");
        assert_eq!((first.status, first.progress), (Status::Rewatching, 1));
        let over = first.watched(12, today).expect("rewatch ends");
        assert_eq!((over.status, over.rewatches), (Status::Completed, 1));
        // The first viewing's date is the one kept.
        assert_eq!(over.finished_on, Some(day("2020-01-01")));
    }

    #[test]
    fn an_episode_outside_the_show_or_an_unknown_length_never_completes() {
        let today = day("2026-12-21");
        assert_eq!(
            entry(Status::Watching, 3, Some(12)).watched(40, today),
            None
        );
        assert_eq!(entry(Status::Watching, 3, Some(12)).watched(0, today), None);
        let open = entry(Status::Watching, 3, None)
            .watched(40, today)
            .expect("advance");
        assert_eq!(open.status, Status::Watching);
    }

    #[test]
    fn an_entry_is_refused_when_its_values_contradict_each_other() {
        let check = |change: fn(&mut Entry)| {
            let mut entry = entry(Status::Watching, 3, Some(12));
            change(&mut entry);
            entry.checked().map(|_| ())
        };
        assert_eq!(check(|_| {}), Ok(()));
        assert_eq!(check(|e| e.title = "  ".into()), Err(EntryError::Title));
        assert_eq!(check(|e| e.progress = 13), Err(EntryError::Progress));
        assert_eq!(check(|e| e.total = Some(0)), Err(EntryError::Total));
        assert_eq!(check(|e| e.score = Some(0)), Err(EntryError::Score));
        assert_eq!(check(|e| e.score = Some(101)), Err(EntryError::Score));
        assert_eq!(
            check(|e| {
                e.started_on = Some("2026-02-02".parse().expect("date"));
                e.finished_on = Some("2026-02-01".parse().expect("date"));
            }),
            Err(EntryError::Dates)
        );
    }

    #[test]
    fn an_odd_detail_of_a_service_costs_the_detail_not_the_anime() {
        let odd = Entry {
            started_on: Some(day("2026-02-02")),
            finished_on: Some(day("2026-02-01")),
            ..entry(Status::Watching, 13, Some(12))
        };
        let kept = odd.reconciled().checked().expect("kept");
        assert_eq!((kept.progress, kept.total), (13, None));
        assert_eq!((kept.started_on, kept.finished_on), (None, None));
    }

    #[test]
    fn two_entries_are_one_anime_only_when_no_id_disagrees() {
        let ids = |mal, anilist, anidb| AnimeIds {
            mal,
            anilist,
            anidb,
            nautiljon: None,
        };
        assert!(ids(Some(1), None, None).same_anime(&ids(Some(1), Some(2), None)));
        // One AniDB work can be two seasons elsewhere.
        assert!(!ids(Some(1), None, Some(9)).same_anime(&ids(Some(2), None, Some(9))));
        assert!(!ids(Some(1), Some(5), None).same_anime(&ids(Some(1), Some(6), None)));
        assert!(ids(None, None, Some(9)).same_anime(&ids(Some(2), None, Some(9))));
        assert!(!ids(None, None, None).same_anime(&ids(None, None, None)));
    }
}
