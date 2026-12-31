//! The local list, in an SQLite database.
//!
//! It lives in the application data (`watchlist.db`), with no account and no network. All the
//! functions are blocking: call them off the interface thread.

use std::collections::HashMap;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension as _, Row, params};

use crate::domain::pace::Turns;
use crate::domain::score::{Latest, Scored, SeenScore, latest};
use crate::domain::upload::{ByHand, Known, Pause, Problem, Service, is_ours};
use crate::domain::watchlist::{AnimeIds, Entry, EntryError, Status};

/// Schema version, kept in `PRAGMA user_version`.
const VERSION: i64 = 5;

const SCHEMA: &str = "
    CREATE TABLE entries (
        id INTEGER PRIMARY KEY,
        title TEXT NOT NULL,
        mal_id INTEGER,
        anilist_id INTEGER,
        anidb_id INTEGER,
        nautiljon_slug TEXT,
        status TEXT NOT NULL,
        progress INTEGER NOT NULL,
        total INTEGER,
        score INTEGER,
        started_on TEXT,
        finished_on TEXT,
        rewatches INTEGER NOT NULL,
        notes TEXT NOT NULL,
        updated_at INTEGER NOT NULL
    ) STRICT;
    CREATE UNIQUE INDEX entries_mal ON entries (mal_id) WHERE mal_id IS NOT NULL;
    CREATE UNIQUE INDEX entries_anilist ON entries (anilist_id) WHERE anilist_id IS NOT NULL;
    CREATE UNIQUE INDEX entries_nautiljon ON entries (nautiljon_slug)
        WHERE nautiljon_slug IS NOT NULL;
";

/// Since version 2: the anime removed by hand, so that a sync does not bring them back as long as
/// nothing has changed elsewhere.
const REMOVED: &str = "
    CREATE TABLE removed (
        mal_id INTEGER,
        anilist_id INTEGER,
        nautiljon_slug TEXT,
        removed_at INTEGER NOT NULL
    ) STRICT;
";

/// Since version 3: the uploads to do to the services, one per anime and per service. An upload
/// does not keep the values to write: they are read from the entry at the moment it leaves.
/// `next_at` is the date of the next attempt, absent when the upload failed for good and waits for
/// the user.
///
/// `sent` keeps the date that each service gave its entry after our last write: as long as it does
/// not change, nobody else has touched it, whatever that service's clock says.
const UPLOADS: &str = "
    CREATE TABLE uploads (
        service TEXT NOT NULL,
        entry_id INTEGER NOT NULL,
        status_by_hand INTEGER NOT NULL,
        score_by_hand INTEGER NOT NULL,
        dates_by_hand INTEGER NOT NULL,
        revision INTEGER NOT NULL,
        attempts INTEGER NOT NULL,
        next_at INTEGER,
        problem TEXT,
        PRIMARY KEY (service, entry_id)
    ) STRICT;
    CREATE TABLE sent (
        service TEXT NOT NULL,
        entry_id INTEGER NOT NULL,
        seen_at INTEGER NOT NULL,
        PRIMARY KEY (service, entry_id)
    ) STRICT;
";

/// Since version 4: when the score of an entry changed, and the score each service had the last
/// time the two were compared. A score already there before has no known date.
const SCORES: &str = "
    ALTER TABLE entries ADD COLUMN scored_at INTEGER NOT NULL DEFAULT 0;
    CREATE TABLE scores (
        service TEXT NOT NULL,
        entry_id INTEGER NOT NULL,
        score INTEGER,
        at INTEGER NOT NULL,
        PRIMARY KEY (service, entry_id)
    ) STRICT;
";

/// Since version 5: where each service stands. `paused` says why nothing goes to it any more
/// (JSON), `next_at` when it can be contacted at the earliest, `pulled_at` when its list was read.
/// `turns` keeps the starts of actions in the last hour, which count toward its cap even after a
/// restart.
const SERVICES: &str = "
    CREATE TABLE services (
        service TEXT PRIMARY KEY,
        paused TEXT,
        next_at INTEGER NOT NULL DEFAULT 0,
        pulled_at INTEGER
    ) STRICT;
    CREATE TABLE turns (
        service TEXT NOT NULL,
        at INTEGER NOT NULL
    ) STRICT;
";

/// When an episode of each entry was last seen. `updated_at` does not say so: a score or a status
/// changes it too. The table is added without changing the version: an older application still
/// opens the database, and ignores it.
const VIEWINGS: &str = "
    CREATE TABLE IF NOT EXISTS viewings (
        entry_id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL
    ) STRICT;
";

/// The watched episodes, from `first` to `last` at once, at `at`: what the recent page shows. The
/// table is added without changing the version. When created, it takes from `viewings` the last
/// episode of each anime.
const RECENTS: &str = "
    CREATE TABLE recents (
        id INTEGER PRIMARY KEY,
        entry_id INTEGER NOT NULL,
        first INTEGER NOT NULL,
        last INTEGER NOT NULL,
        at INTEGER NOT NULL
    ) STRICT;
    INSERT INTO recents (entry_id, first, last, at)
        SELECT entry_id, progress, progress, at FROM viewings JOIN entries ON entries.id = entry_id
        WHERE progress > 0;
";

/// How many rows the recent page shows at most.
const RECENTS_SHOWN: u32 = 1000;

/// The anime removed here that the user asked to remove from a service too, until that is done. The
/// local entry no longer exists: its identifiers are kept here. `next_at` and `problem` are those
/// of the uploads. The table is added without changing the version; a number is used only once
/// here, so that a removal in progress does not settle another.
const REMOVALS: &str = "
    CREATE TABLE IF NOT EXISTS removals (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        service TEXT NOT NULL,
        title TEXT NOT NULL,
        mal_id INTEGER,
        anilist_id INTEGER,
        nautiljon_slug TEXT,
        attempts INTEGER NOT NULL,
        next_at INTEGER,
        problem TEXT
    ) STRICT;
";

/// What `turns` keeps, in milliseconds: the cap is counted per hour.
const TURNS_KEPT: i64 = 60 * 60 * 1000;

const COLUMNS: &str = "id, title, mal_id, anilist_id, anidb_id, nautiljon_slug, status, progress, \
                       total, score, started_on, finished_on, rewatches, notes, updated_at, \
                       scored_at";

#[derive(Debug)]
pub enum WatchlistError {
    /// The database or its file refused the operation.
    Storage(String),
    /// The database comes from a newer version of the application.
    TooNew(i64),
    /// The values of the entry contradict each other.
    Invalid(EntryError),
    /// Another anime in the list already has one of these identifiers.
    Duplicate(String),
    /// The entry no longer exists.
    Missing,
}

impl std::fmt::Display for WatchlistError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(error) => write!(f, "the watchlist database failed: {error}"),
            Self::TooNew(version) => {
                write!(
                    f,
                    "the watchlist database is from a newer version ({version})"
                )
            }
            Self::Invalid(error) => write!(f, "the entry is not valid: {error:?}"),
            Self::Duplicate(title) => write!(f, "another entry has the same id: {title}"),
            Self::Missing => f.write_str("the entry is no longer in the watchlist"),
        }
    }
}

impl std::error::Error for WatchlistError {}

impl From<rusqlite::Error> for WatchlistError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

impl From<EntryError> for WatchlistError {
    fn from(error: EntryError) -> Self {
        Self::Invalid(error)
    }
}

type Result<T> = std::result::Result<T, WatchlistError>;

/// An upload whose turn has come, or will come first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Upload {
    pub service: Service,
    /// The entry as it is now.
    pub entry: Entry,
    pub hand: ByHand,
    pub known: Known,
    /// Changes each time the entry is put back in the queue.
    pub revision: i64,
    /// The attempts that have already failed.
    pub attempts: u32,
    /// When to try, in milliseconds since 1970 (UTC).
    pub next_at: i64,
}

/// An anime to remove from a service's list, where the user no longer wants it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub id: i64,
    pub service: Service,
    pub title: String,
    pub ids: AnimeIds,
    /// The attempts that have already failed.
    pub attempts: u32,
    /// When to try, in milliseconds since 1970 (UTC). Absent when the removal failed and will only
    /// go again on request.
    pub next_at: Option<i64>,
    /// Why the last attempt failed.
    pub problem: Option<Problem>,
}

/// What has to be done on a service, one thing at a time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Work {
    Send(Box<Upload>),
    Remove(Removal),
}

impl Work {
    pub fn service(&self) -> Service {
        match self {
            Self::Send(upload) => upload.service,
            Self::Remove(removal) => removal.service,
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Self::Send(upload) => &upload.entry.title,
            Self::Remove(removal) => &removal.title,
        }
    }

    pub fn attempts(&self) -> u32 {
        match self {
            Self::Send(upload) => upload.attempts,
            Self::Remove(removal) => removal.attempts,
        }
    }

    /// When to do it, in milliseconds since 1970 (UTC).
    pub fn next_at(&self) -> i64 {
        match self {
            Self::Send(upload) => upload.next_at,
            Self::Remove(removal) => removal.next_at.unwrap_or_default(),
        }
    }
}

/// One watched episode, or several marked at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Recent {
    pub id: i64,
    pub entry_id: i64,
    pub first: u32,
    pub last: u32,
    /// In milliseconds since 1970 (UTC).
    pub at: i64,
}

/// One line of the queue, for the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Queued {
    pub service: Service,
    pub entry_id: i64,
    pub title: String,
    /// False when the upload failed and will only go again on request.
    pub waiting: bool,
    /// When it can leave at the earliest, if it is waiting.
    pub next_at: Option<i64>,
    /// Why the last attempt failed.
    pub problem: Option<Problem>,
}

/// The open database.
pub struct Watchlist {
    connection: Connection,
}

impl Watchlist {
    /// Opens the database, or creates it. A database newer than the application is refused rather
    /// than damaged.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)
                .map_err(|error| WatchlistError::Storage(error.to_string()))?;
        }
        let connection = Connection::open(path)?;
        connection.busy_timeout(std::time::Duration::from_secs(5))?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        Self::prepared(connection)
    }

    fn prepared(mut connection: Connection) -> Result<Self> {
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > VERSION {
            return Err(WatchlistError::TooNew(version));
        }
        if version < VERSION {
            let change = connection.transaction()?;
            if version < 1 {
                change.execute_batch(SCHEMA)?;
            }
            if version < 2 {
                change.execute_batch(REMOVED)?;
            }
            if version < 3 {
                change.execute_batch(UPLOADS)?;
            }
            if version < 4 {
                change.execute_batch(SCORES)?;
            }
            change.execute_batch(SERVICES)?;
            change.pragma_update(None, "user_version", VERSION)?;
            change.commit()?;
        }
        connection.execute_batch(VIEWINGS)?;
        connection.execute_batch(REMOVALS)?;
        let known: bool = connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'recents')",
            [],
            |row| row.get(0),
        )?;
        if !known {
            let change = connection.transaction()?;
            change.execute_batch(RECENTS)?;
            change.commit()?;
        }
        Ok(Self { connection })
    }

    /// When each entry was last seen, in milliseconds since 1970 (UTC), for those where it is
    /// known.
    pub fn viewings(&self) -> Result<HashMap<i64, i64>> {
        let mut query = self
            .connection
            .prepare("SELECT entry_id, at FROM viewings")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.map(|row| row.map_err(WatchlistError::from)).collect()
    }

    /// The latest watched episodes, the most recent first.
    pub fn recents(&self) -> Result<Vec<Recent>> {
        let mut query = self.connection.prepare(
            "SELECT id, entry_id, first, last, at FROM recents ORDER BY at DESC, id DESC LIMIT ?1",
        )?;
        let rows = query.query_map([RECENTS_SHOWN], |row| {
            Ok(Recent {
                id: row.get(0)?,
                entry_id: row.get(1)?,
                first: row.get(2)?,
                last: row.get(3)?,
                at: row.get(4)?,
            })
        })?;
        rows.map(|row| row.map_err(WatchlistError::from)).collect()
    }

    /// Forgets the watched episodes. The list and its dates stay as they are.
    pub fn clear_recents(&mut self) -> Result<()> {
        self.connection.execute("DELETE FROM recents", [])?;
        Ok(())
    }

    /// Writes `entries` into a new database, which holds nothing else: the SQLite export format.
    /// `path` must not exist.
    pub(crate) fn write_copy(path: &Path, entries: &[Entry]) -> Result<()> {
        let mut copy = Self::prepared(Connection::open(path)?)?;
        let change = copy.connection.transaction()?;
        for entry in entries {
            insert(&change, entry)?;
        }
        change.commit()?;
        copy.connection
            .close()
            .map_err(|(_, error)| WatchlistError::from(error))
    }

    /// Reads the entries of an exported database, never writing to it.
    pub fn read_copy(path: &Path) -> Result<Vec<Entry>> {
        let flags =
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let connection = Connection::open_with_flags(path, flags)?;
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > VERSION {
            return Err(WatchlistError::TooNew(version));
        }
        // An export from an older version does not have the date of the scores.
        let columns = match version < 4 {
            true => COLUMNS.replace("scored_at", "0 AS scored_at"),
            false => COLUMNS.to_owned(),
        };
        Self { connection }.read_entries(&columns)
    }

    /// All the entries, by title.
    pub fn entries(&self) -> Result<Vec<Entry>> {
        self.read_entries(COLUMNS)
    }

    fn read_entries(&self, columns: &str) -> Result<Vec<Entry>> {
        let mut query = self.connection.prepare(&format!(
            "SELECT {columns} FROM entries ORDER BY title COLLATE NOCASE, id"
        ))?;
        let rows = query.query_map([], read)?;
        rows.map(|row| row.map_err(WatchlistError::from)).collect()
    }

    /// Saves an entry, new (`id` at 0) or known, and returns it as saved. `updated_at` is set here.
    pub fn save(&mut self, entry: Entry) -> Result<Entry> {
        self.save_all(vec![entry])?
            .pop()
            .ok_or(WatchlistError::Missing)
    }

    /// Saves several entries in one go: all of them, or none.
    pub fn save_all(&mut self, entries: Vec<Entry>) -> Result<Vec<Entry>> {
        let now = now();
        let change = self.connection.transaction()?;
        let mut saved = Vec::with_capacity(entries.len());
        for entry in entries {
            let mut entry = entry.checked()?;
            entry.updated_at = now;
            if let Some(title) = taken(&change, &entry)? {
                return Err(WatchlistError::Duplicate(title));
            }
            entry.id = write(&change, &entry, now)?;
            saved.push(entry);
        }
        change.commit()?;
        Ok(saved)
    }

    /// Saves the entries of an import, each one on its own: one that is refused does not stop the
    /// others. Their modification date is kept.
    pub fn import(&mut self, entries: Vec<Entry>) -> Result<Vec<(String, Result<()>)>> {
        let mut change = self.connection.transaction()?;
        let mut report = Vec::with_capacity(entries.len());
        for entry in entries {
            let title = entry.title.clone();
            let step = change.savepoint()?;
            let written = (|| {
                let entry = entry.checked()?;
                if let Some(title) = taken(&step, &entry)? {
                    return Err(WatchlistError::Duplicate(title));
                }
                write(&step, &entry, entry.updated_at).map(|_| ())
            })();
            // Without `commit`, the step cancels itself.
            if written.is_ok() {
                step.commit()?;
            }
            report.push((title, written));
        }
        change.commit()?;
        Ok(report)
    }

    pub fn remove(&mut self, id: i64) -> Result<()> {
        self.remove_from(id, &AnimeIds::default(), &[])
    }

    /// Removes an entry from here, and notes that it has to be removed from each of the `services`,
    /// where `ids` names the anime. Both happen together or not at all.
    pub fn remove_from(&mut self, id: i64, ids: &AnimeIds, services: &[Service]) -> Result<()> {
        let now = now();
        let change = self.connection.transaction()?;
        change.execute(
            "INSERT INTO removed
             SELECT mal_id, anilist_id, nautiljon_slug, ?2 FROM entries WHERE id = ?1",
            params![id, now],
        )?;
        if !services.is_empty() {
            // A service can name the anime by an identifier that the entry did not have.
            change.execute(
                "INSERT INTO removed VALUES (?1, ?2, ?3, ?4)",
                params![ids.mal, ids.anilist, ids.nautiljon, now],
            )?;
        }
        for service in services {
            change.execute(
                "INSERT INTO removals (service, title, mal_id, anilist_id, nautiljon_slug,
                    attempts, next_at)
                 SELECT ?2, title, ?3, ?4, ?5, 0, ?6 FROM entries WHERE id = ?1",
                params![id, service.id(), ids.mal, ids.anilist, ids.nautiljon, now],
            )?;
        }
        // SQLite can give back this identifier: the upload would then be the one of another anime.
        change.execute("DELETE FROM uploads WHERE entry_id = ?1", [id])?;
        change.execute("DELETE FROM sent WHERE entry_id = ?1", [id])?;
        change.execute("DELETE FROM scores WHERE entry_id = ?1", [id])?;
        change.execute("DELETE FROM viewings WHERE entry_id = ?1", [id])?;
        change.execute("DELETE FROM recents WHERE entry_id = ?1", [id])?;
        match change.execute("DELETE FROM entries WHERE id = ?1", [id])? {
            0 => Err(WatchlistError::Missing),
            _ => Ok(change.commit()?),
        }
    }

    /// The anime to remove from the services, the oldest first.
    pub fn removals(&self) -> Result<Vec<Removal>> {
        let mut query = self.connection.prepare(
            "SELECT id, service, title, mal_id, anilist_id, nautiljon_slug, attempts, next_at,
                problem FROM removals ORDER BY id",
        )?;
        let rows = query.query_map([], |row| {
            let service: String = row.get("service")?;
            let problem: Option<String> = row.get("problem")?;
            Ok(Service::from_id(&service).map(|service| {
                Ok(Removal {
                    id: row.get("id")?,
                    service,
                    title: row.get("title")?,
                    ids: AnimeIds {
                        mal: row.get("mal_id")?,
                        anilist: row.get("anilist_id")?,
                        anidb: None,
                        nautiljon: row.get("nautiljon_slug")?,
                    },
                    attempts: row.get("attempts")?,
                    next_at: row.get("next_at")?,
                    problem: problem.and_then(|text| serde_json::from_str(&text).ok()),
                })
            }))
        })?;
        rows.filter_map(|row| row.and_then(Option::transpose).transpose())
            .map(|row| row.map_err(WatchlistError::from))
            .collect()
    }

    /// What has to be done first on `service`, perhaps later. A removal goes before the uploads of
    /// the same moment; without `sends`, there are only removals.
    pub fn next_work(&self, service: Service, sends: bool) -> Result<Option<Work>> {
        let removals = self.removals()?.into_iter();
        let removal = removals
            .filter(|removal| removal.service == service && removal.next_at.is_some())
            .min_by_key(|removal| removal.next_at)
            .map(Work::Remove);
        let upload = match sends {
            true => self.next_upload(service)?,
            false => None,
        };
        let upload = upload.map(|upload| Work::Send(Box::new(upload)));
        Ok(removal.into_iter().chain(upload).min_by_key(Work::next_at))
    }

    /// Forgets a removal that is done, or no longer needed.
    pub fn removal_done(&mut self, removal: &Removal) -> Result<()> {
        self.connection
            .execute("DELETE FROM removals WHERE id = ?1", [removal.id])?;
        Ok(())
    }

    /// Forgets everything that was to be removed from `service`, whose account is no longer there.
    pub fn drop_removals(&mut self, service: Service) -> Result<()> {
        self.connection
            .execute("DELETE FROM removals WHERE service = ?1", [service.id()])?;
        Ok(())
    }

    /// Records the failure of `work`, like [`Self::upload_failed`] for an upload.
    pub fn work_failed(
        &mut self,
        work: &Work,
        problem: &Problem,
        next_at: Option<i64>,
        counted: bool,
    ) -> Result<()> {
        let removal = match work {
            Work::Send(upload) => return self.upload_failed(upload, problem, next_at, counted),
            Work::Remove(removal) => removal,
        };
        self.connection.execute(
            "UPDATE removals SET problem = ?2, next_at = ?3, attempts = attempts + ?4
             WHERE id = ?1",
            params![removal.id, told(problem)?, next_at, counted],
        )?;
        Ok(())
    }

    /// When this anime was removed from the list, if it was.
    pub fn removed_at(&self, ids: &AnimeIds) -> Result<Option<i64>> {
        Ok(self.connection.query_row(
            "SELECT MAX(removed_at) FROM removed
             WHERE mal_id = ?1 OR anilist_id = ?2 OR nautiljon_slug = ?3",
            params![ids.mal, ids.anilist, ids.nautiljon],
            |row| row.get(0),
        )?)
    }

    /// Puts an entry in the upload queue of `service`, to be sent as soon as possible. Already in
    /// the queue, it stays there only once and what was changed locally is added to what was
    /// already there.
    pub fn queue_upload(&mut self, service: Service, entry_id: i64, hand: ByHand) -> Result<()> {
        let now = now();
        self.connection.execute(
            // `score_by_hand` and `dates_by_hand` are no longer used: the entry keeps when its
            // score changed, and the dates follow the episodes.
            "INSERT INTO uploads (service, entry_id, status_by_hand, score_by_hand,
                dates_by_hand, revision, attempts, next_at)
             VALUES (?1, ?2, ?3, 0, 0, ?4, 0, ?4)
             ON CONFLICT (service, entry_id) DO UPDATE SET
                status_by_hand = max(status_by_hand, excluded.status_by_hand),
                revision = max(revision + 1, excluded.revision),
                attempts = 0, next_at = excluded.next_at, problem = NULL",
            params![service.id(), entry_id, hand.status, now],
        )?;
        Ok(())
    }

    /// The next upload to `service`, which may be due later.
    pub fn next_upload(&self, service: Service) -> Result<Option<Upload>> {
        let mut query = self.connection.prepare(&format!(
            "SELECT {COLUMNS}, status_by_hand, revision, attempts, next_at
             FROM uploads JOIN entries ON id = entry_id
             WHERE service = ?1 AND next_at IS NOT NULL ORDER BY next_at, entry_id LIMIT 1"
        ))?;
        let next = query
            .query_row([service.id()], |row| {
                Ok(Upload {
                    service,
                    entry: read(row)?,
                    hand: ByHand {
                        status: row.get("status_by_hand")?,
                    },
                    known: Known::default(),
                    revision: row.get("revision")?,
                    attempts: row.get("attempts")?,
                    next_at: row.get("next_at")?,
                })
            })
            .optional()?;
        next.map(|next| {
            let known = self.known_of(service, next.entry.id)?;
            Ok(Upload { known, ..next })
        })
        .transpose()
    }

    fn known_of(&self, service: Service, entry_id: i64) -> Result<Known> {
        let key = params![service.id(), entry_id];
        let seen_at = self
            .connection
            .query_row(
                "SELECT seen_at FROM sent WHERE service = ?1 AND entry_id = ?2",
                key,
                |row| row.get(0),
            )
            .optional()?;
        let score = self
            .connection
            .query_row(
                "SELECT score, at FROM scores WHERE service = ?1 AND entry_id = ?2",
                key,
                |row| {
                    Ok(SeenScore {
                        score: row.get(0)?,
                        at: row.get(1)?,
                    })
                },
            )
            .optional()?;
        Ok(Known { seen_at, score })
    }

    /// Removes an upload that is done, and keeps the `seen_at` date that the service gives to what
    /// we have just written there. The entry changed since stays in the queue.
    pub fn upload_done(&mut self, upload: &Upload, seen_at: Option<i64>) -> Result<()> {
        let change = self.connection.transaction()?;
        let (service, id) = (upload.service.id(), upload.entry.id);
        change.execute(
            "DELETE FROM uploads WHERE service = ?1 AND entry_id = ?2 AND revision = ?3",
            params![service, id, upload.revision],
        )?;
        if let Some(seen_at) = seen_at {
            change.execute(
                "INSERT OR REPLACE INTO sent (service, entry_id, seen_at) VALUES (?1, ?2, ?3)",
                params![service, id, seen_at],
            )?;
        }
        Ok(change.commit()?)
    }

    /// What is kept of each entry on `service`: the date it gave it after our last write, and its
    /// score.
    pub fn known(&self, service: Service) -> Result<HashMap<i64, Known>> {
        let mut known: HashMap<i64, Known> = HashMap::new();
        let mut query = self
            .connection
            .prepare("SELECT entry_id, seen_at FROM sent WHERE service = ?1")?;
        for row in query.query_map([service.id()], |row| Ok((row.get(0)?, row.get(1)?)))? {
            let (id, seen_at): (i64, i64) = row?;
            known.entry(id).or_default().seen_at = Some(seen_at);
        }
        let mut query = self
            .connection
            .prepare("SELECT entry_id, score, at FROM scores WHERE service = ?1")?;
        for row in query.query_map([service.id()], |row| {
            let seen = SeenScore {
                score: row.get(1)?,
                at: row.get(2)?,
            };
            Ok((row.get(0)?, seen))
        })? {
            let (id, seen): (i64, SeenScore) = row?;
            known.entry(id).or_default().score = Some(seen);
        }
        Ok(known)
    }

    /// Keeps the scores that `service` has just given, per entry, compared with ours: this is what
    /// will say which side a score changed on next.
    pub fn see_scores(&mut self, service: Service, looks: &[(i64, Scored)]) -> Result<()> {
        let known = self.known(service)?;
        let now = now();
        let change = self.connection.transaction()?;
        for (id, its) in looks {
            let mine = change
                .query_row(
                    "SELECT score, scored_at, updated_at FROM entries WHERE id = ?1",
                    [id],
                    |row| {
                        Ok(Scored {
                            score: row.get(0)?,
                            at: row.get(1)?,
                            entry_at: row.get(2)?,
                        })
                    },
                )
                .optional()?;
            let Some(mine) = mine else {
                continue;
            };
            let known = known.get(id).copied().unwrap_or_default();
            // Our own upload does not make its score more recent.
            let its = match is_ours(known.seen_at, its.entry_at) {
                true => Scored {
                    entry_at: its.entry_at.min(mine.entry_at),
                    ..*its
                },
                false => *its,
            };
            let verdict = latest(service, mine, its, known.score);
            let settled = known
                .score
                .is_some_and(|seen| seen.score == its.score && seen.at >= mine.at);
            if verdict == Latest::Same && settled {
                continue;
            }
            let seen = SeenScore::after(verdict, mine, its, now);
            change.execute(
                "INSERT OR REPLACE INTO scores (service, entry_id, score, at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![service.id(), id, seen.score, seen.at],
            )?;
        }
        Ok(change.commit()?)
    }

    /// Records the failure of an upload: it goes again at `next_at`, or waits for the user.
    /// `counted` says whether the attempt counts among those it is entitled to. Nothing changes if
    /// the entry has been put back in the queue since.
    pub fn upload_failed(
        &mut self,
        upload: &Upload,
        problem: &Problem,
        next_at: Option<i64>,
        counted: bool,
    ) -> Result<()> {
        let problem = told(problem)?;
        self.connection.execute(
            "UPDATE uploads SET problem = ?4, next_at = ?5, attempts = attempts + ?6
             WHERE service = ?1 AND entry_id = ?2 AND revision = ?3",
            params![
                upload.service.id(),
                upload.entry.id,
                upload.revision,
                problem,
                next_at,
                counted
            ],
        )?;
        Ok(())
    }

    /// The whole queue, by title.
    pub fn uploads(&self) -> Result<Vec<Queued>> {
        let mut query = self.connection.prepare(
            "SELECT service, entry_id, title, next_at, problem
             FROM uploads JOIN entries ON id = entry_id
             ORDER BY title COLLATE NOCASE, entry_id",
        )?;
        let rows = query.query_map([], |row| {
            let service: String = row.get("service")?;
            let problem: Option<String> = row.get("problem")?;
            let next_at: Option<i64> = row.get("next_at")?;
            Ok(Service::from_id(&service).map(|service| {
                Ok(Queued {
                    service,
                    entry_id: row.get("entry_id")?,
                    title: row.get("title")?,
                    waiting: next_at.is_some(),
                    next_at,
                    problem: problem.and_then(|text| serde_json::from_str(&text).ok()),
                })
            }))
        })?;
        rows.filter_map(|row| row.and_then(Option::transpose).transpose())
            .map(|row| row.map_err(WatchlistError::from))
            .collect()
    }

    /// Immediately makes the uploads and removals of `service` that failed go again, but not those
    /// the user set aside.
    pub fn retry_uploads(&mut self, service: Service) -> Result<()> {
        for table in ["uploads", "removals"] {
            self.connection.execute(
                &format!(
                    "UPDATE {table} SET next_at = ?2, attempts = 0, problem = NULL
                     WHERE service = ?1 AND next_at IS NULL AND problem IS NOT ?3"
                ),
                params![service.id(), now(), told(&Problem::Skipped)?],
            )?;
        }
        Ok(())
    }

    /// Sets an upload aside to `service`: it does not leave any more, as long as its entry does not
    /// change.
    pub fn skip_upload(&mut self, service: Service, entry_id: i64) -> Result<()> {
        self.connection.execute(
            "UPDATE uploads SET problem = ?3, next_at = NULL, attempts = 0
             WHERE service = ?1 AND entry_id = ?2",
            params![service.id(), entry_id, told(&Problem::Skipped)?],
        )?;
        Ok(())
    }

    /// Empties the queue of `service`, removals included, without forgetting anything written
    /// there.
    pub fn clear_uploads(&mut self, service: Service) -> Result<()> {
        self.connection
            .execute("DELETE FROM uploads WHERE service = ?1", [service.id()])?;
        self.drop_removals(service)
    }

    /// Stops the uploads to `service`, even after a restart, or resumes them.
    pub fn pause(&mut self, service: Service, pause: Option<&Pause>) -> Result<()> {
        let pause = pause
            .map(serde_json::to_string)
            .transpose()
            .map_err(|error| WatchlistError::Storage(error.to_string()))?;
        self.connection.execute(
            "INSERT INTO services (service, paused) VALUES (?1, ?2)
             ON CONFLICT (service) DO UPDATE SET paused = excluded.paused",
            params![service.id(), pause],
        )?;
        Ok(())
    }

    /// The stopped services, with why. An unreadable reason remains a stop.
    pub fn pauses(&self) -> Result<HashMap<Service, Pause>> {
        let mut query = self
            .connection
            .prepare("SELECT service, paused FROM services WHERE paused IS NOT NULL")?;
        let rows = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let mut pauses = HashMap::new();
        for row in rows {
            let (service, pause): (String, String) = row?;
            if let Some(service) = Service::from_id(&service) {
                pauses.insert(service, serde_json::from_str(&pause).unwrap_or(Pause::User));
            }
        }
        Ok(pauses)
    }

    /// What the database knows about the pace of `service`.
    pub fn turns(&self, service: Service) -> Result<Turns> {
        let known = self
            .connection
            .query_row(
                "SELECT next_at, pulled_at FROM services WHERE service = ?1",
                [service.id()],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let (next_at, pulled_at) = known.unwrap_or_default();
        let mut query = self
            .connection
            .prepare("SELECT at FROM turns WHERE service = ?1")?;
        let recent = query
            .query_map([service.id()], |row| row.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Turns {
            next_at,
            recent,
            pulled_at,
        })
    }

    /// Counts an action started at `now` on `service`. Recorded before the first request: an
    /// application shut off midway does not start again straight away.
    pub fn take_turn(&mut self, service: Service, now: i64, next_at: i64) -> Result<()> {
        let change = self.connection.transaction()?;
        change.execute(
            // Future dates come from a clock that has gone backwards.
            "DELETE FROM turns WHERE service = ?1 AND (at <= ?2 OR at > ?3)",
            params![service.id(), now - TURNS_KEPT, now],
        )?;
        change.execute(
            "INSERT INTO turns (service, at) VALUES (?1, ?2)",
            params![service.id(), now],
        )?;
        rest(&change, service, next_at)?;
        Ok(change.commit()?)
    }

    /// Leaves `service` alone until `next_at`.
    pub fn rest_until(&mut self, service: Service, next_at: i64) -> Result<()> {
        rest(&self.connection, service, next_at)
    }

    /// Records that the account's list has just been read in full.
    pub fn pulled(&mut self, service: Service, now: i64) -> Result<()> {
        self.connection.execute(
            "INSERT INTO services (service, pulled_at) VALUES (?1, ?2)
             ON CONFLICT (service) DO UPDATE SET pulled_at = excluded.pulled_at",
            params![service.id(), now],
        )?;
        Ok(())
    }

    /// Records the address of the anime on Nautiljon, known for certain. The entry is not more
    /// recent for it. Nothing changes if it already has one, or if another has this one.
    pub fn set_page(&mut self, entry_id: i64, slug: &str) -> Result<()> {
        self.connection.execute(
            "UPDATE OR IGNORE entries SET nautiljon_slug = ?2
             WHERE id = ?1 AND nautiljon_slug IS NULL",
            params![entry_id, slug],
        )?;
        Ok(())
    }

    /// Empties the queue of `service`: nothing that was waiting will leave. What was written there
    /// is forgotten too, the next account possibly being another one.
    pub fn drop_uploads(&mut self, service: Service) -> Result<()> {
        let change = self.connection.transaction()?;
        change.execute("DELETE FROM uploads WHERE service = ?1", [service.id()])?;
        change.execute("DELETE FROM sent WHERE service = ?1", [service.id()])?;
        change.execute("DELETE FROM scores WHERE service = ?1", [service.id()])?;
        if !service.is_unofficial() {
            // Its list has not been read yet. A site without an API, on the other hand, has just
            // been contacted.
            change.execute(
                "UPDATE services SET pulled_at = NULL WHERE service = ?1",
                [service.id()],
            )?;
        }
        Ok(change.commit()?)
    }
}

fn rest(change: &Connection, service: Service, next_at: i64) -> Result<()> {
    change.execute(
        "INSERT INTO services (service, next_at) VALUES (?1, ?2)
         ON CONFLICT (service) DO UPDATE SET next_at = excluded.next_at",
        params![service.id(), next_at],
    )?;
    Ok(())
}

/// A problem, as the database keeps it.
fn told(problem: &Problem) -> Result<String> {
    serde_json::to_string(problem).map_err(|error| WatchlistError::Storage(error.to_string()))
}

/// The title of another entry that already carries one of the identifiers of this one.
fn taken(change: &Connection, entry: &Entry) -> Result<Option<String>> {
    Ok(change
        .query_row(
            "SELECT title FROM entries
             WHERE id <> ?1 AND (mal_id = ?2 OR anilist_id = ?3 OR nautiljon_slug = ?4)
             LIMIT 1",
            params![
                entry.id,
                entry.ids.mal,
                entry.ids.anilist,
                entry.ids.nautiljon
            ],
            |row| row.get(0),
        )
        .optional()?)
}

/// Writes an entry, new or known, and returns its identifier. Further watched episodes were marked
/// as seen at `at`.
fn write(change: &Connection, entry: &Entry, at: i64) -> Result<i64> {
    // The anime is back in the list: it is no longer to be removed anywhere.
    change.execute(
        "DELETE FROM removals WHERE mal_id = ?1 OR anilist_id = ?2 OR nautiljon_slug = ?3",
        params![entry.ids.mal, entry.ids.anilist, entry.ids.nautiljon],
    )?;
    if entry.id == 0 {
        let id = insert(change, entry)?;
        // An end date entered tells better when it was watched than the moment it was entered.
        if entry.progress > 0 && entry.finished_on.is_none() {
            viewed(change, id, at)?;
            recent(change, id, entry.progress, entry.progress, at)?;
        }
        return Ok(id);
    }
    let before = change
        .query_row(
            "SELECT progress, rewatches, updated_at, finished_on,
                EXISTS (SELECT 1 FROM viewings WHERE entry_id = id)
             FROM entries WHERE id = ?1",
            [entry.id],
            |row| {
                Ok((
                    row.get::<_, u32>(0)?,
                    row.get::<_, u32>(1)?,
                    row.get::<_, i64>(2)?,
                    row.get::<_, Option<String>>(3)?.is_some(),
                    row.get::<_, bool>(4)?,
                ))
            },
        )
        .optional()?;
    update(change, entry)?;
    let Some((progress, rewatches, updated_at, finished, known)) = before else {
        return Ok(entry.id);
    };
    if entry.progress > progress {
        recent(change, entry.id, progress + 1, entry.progress, at)?;
    } else if entry.progress < progress && entry.status != Status::Rewatching {
        // The number of watched episodes was corrected: the extra ones were not watched.
        change.execute(
            "DELETE FROM recents WHERE entry_id = ?1 AND first > ?2 AND id =
                (SELECT max(id) FROM recents WHERE entry_id = ?1)",
            params![entry.id, entry.progress],
        )?;
        change.execute(
            "UPDATE recents SET last = ?2 WHERE entry_id = ?1 AND last > ?2 AND first <= ?2
                AND id = (SELECT max(id) FROM recents WHERE entry_id = ?1)",
            params![entry.id, entry.progress],
        )?;
    }
    if entry.progress > progress || entry.rewatches > rewatches {
        viewed(change, entry.id, at)?;
    } else if progress > 0 && !known && !finished {
        // The date of the entry was the only one known, and this write has just changed it.
        viewed(change, entry.id, updated_at)?;
    }
    Ok(entry.id)
}

/// Records that the entry was watched at `at`, if the date is known and more recent.
fn viewed(change: &Connection, entry_id: i64, at: i64) -> Result<()> {
    if at > 0 {
        change.execute(
            "INSERT INTO viewings (entry_id, at) VALUES (?1, ?2)
             ON CONFLICT (entry_id) DO UPDATE SET at = max(at, excluded.at)",
            params![entry_id, at],
        )?;
    }
    Ok(())
}

/// Adds to the recent ones the episodes from `first` to `last`, watched at `at` if the date is
/// known.
fn recent(change: &Connection, entry_id: i64, first: u32, last: u32, at: i64) -> Result<()> {
    if at > 0 {
        change.execute(
            "INSERT INTO recents (entry_id, first, last, at) VALUES (?1, ?2, ?3, ?4)",
            params![entry_id, first, last, at],
        )?;
    }
    Ok(())
}

fn insert(change: &Connection, entry: &Entry) -> Result<i64> {
    change.execute(
        "INSERT INTO entries (title, mal_id, anilist_id, anidb_id, nautiljon_slug, status,
            progress, total, score, started_on, finished_on, rewatches, notes, updated_at,
            scored_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
        params![
            entry.title,
            entry.ids.mal,
            entry.ids.anilist,
            entry.ids.anidb,
            entry.ids.nautiljon,
            entry.status.id(),
            entry.progress,
            entry.total,
            entry.score,
            entry.started_on.map(|day| day.to_string()),
            entry.finished_on.map(|day| day.to_string()),
            entry.rewatches,
            entry.notes,
            entry.updated_at,
            entry.scored_at,
        ],
    )?;
    Ok(change.last_insert_rowid())
}

fn update(change: &Connection, entry: &Entry) -> Result<()> {
    let changed = change.execute(
        "UPDATE entries SET title = ?2, mal_id = ?3, anilist_id = ?4, anidb_id = ?5,
            nautiljon_slug = ?6, status = ?7, progress = ?8, total = ?9, score = ?10,
            started_on = ?11, finished_on = ?12, rewatches = ?13, notes = ?14, updated_at = ?15,
            scored_at = ?16
         WHERE id = ?1",
        params![
            entry.id,
            entry.title,
            entry.ids.mal,
            entry.ids.anilist,
            entry.ids.anidb,
            entry.ids.nautiljon,
            entry.status.id(),
            entry.progress,
            entry.total,
            entry.score,
            entry.started_on.map(|day| day.to_string()),
            entry.finished_on.map(|day| day.to_string()),
            entry.rewatches,
            entry.notes,
            entry.updated_at,
            entry.scored_at,
        ],
    )?;
    match changed {
        0 => Err(WatchlistError::Missing),
        _ => Ok(()),
    }
}

fn read(row: &Row<'_>) -> rusqlite::Result<Entry> {
    let text = |name: &str| row.get::<_, Option<String>>(name);
    let status: String = row.get("status")?;
    Ok(Entry {
        id: row.get("id")?,
        title: row.get("title")?,
        ids: AnimeIds {
            mal: row.get("mal_id")?,
            anilist: row.get("anilist_id")?,
            anidb: row.get("anidb_id")?,
            nautiljon: text("nautiljon_slug")?,
        },
        status: Status::from_id(&status).unwrap_or_default(),
        progress: row.get("progress")?,
        total: row.get("total")?,
        score: row.get("score")?,
        started_on: text("started_on")?.and_then(|day| day.parse().ok()),
        finished_on: text("finished_on")?.and_then(|day| day.parse().ok()),
        rewatches: row.get("rewatches")?,
        notes: row.get("notes")?,
        updated_at: row.get("updated_at")?,
        scored_at: row.get("scored_at")?,
    })
}

/// The time, as the entries and the uploads keep it.
pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::sync::Field;

    fn memory() -> Watchlist {
        Watchlist::prepared(Connection::open_in_memory().expect("memory")).expect("schema")
    }

    fn entry(title: &str, mal: Option<u32>) -> Entry {
        Entry {
            title: title.to_owned(),
            ids: AnimeIds {
                mal,
                ..AnimeIds::default()
            },
            ..Entry::default()
        }
    }

    #[test]
    fn an_entry_comes_back_as_it_was_saved() {
        let mut list = memory();
        let full = Entry {
            ids: AnimeIds {
                mal: Some(1),
                anilist: Some(2),
                anidb: Some(3),
                nautiljon: Some("some-show".into()),
            },
            status: Status::OnHold,
            progress: 4,
            total: Some(12),
            score: Some(85),
            started_on: Some("2026-01-02".parse().expect("date")),
            finished_on: None,
            rewatches: 1,
            notes: "légende — « a, b »\n2".into(),
            ..entry("Some Show", None)
        };
        let saved = list.save(full).expect("saved");
        assert!(saved.id > 0 && saved.updated_at > 0);
        assert_eq!(list.entries().expect("read"), std::slice::from_ref(&saved));

        let changed = list
            .save(Entry {
                progress: 5,
                ..saved.clone()
            })
            .expect("changed");
        assert_eq!((changed.id, changed.progress), (saved.id, 5));
        list.remove(saved.id).expect("removed");
        assert!(matches!(
            list.remove(saved.id),
            Err(WatchlistError::Missing)
        ));
        assert!(list.removed_at(&saved.ids).expect("read").is_some());
        assert_eq!(list.removed_at(&AnimeIds::default()).expect("read"), None);
        assert!(matches!(list.save(saved), Err(WatchlistError::Missing)));
    }

    #[test]
    fn a_viewing_is_dated_by_its_episode_and_not_by_a_later_note() {
        let mut list = memory();
        let old = Entry {
            progress: 3,
            updated_at: 42,
            ..entry("Imported", Some(1))
        };
        list.import(vec![old, entry("Planned", Some(2))])
            .expect("import");
        let of = |list: &Watchlist, id: i64| list.viewings().expect("dates").get(&id).copied();
        let read = list.entries().expect("read");
        assert_eq!(
            (of(&list, read[0].id), of(&list, read[1].id)),
            (Some(42), None)
        );

        let noted = Entry {
            score: Some(80),
            ..read[0].clone()
        };
        let noted = list.save(noted).expect("saved");
        assert_eq!(of(&list, noted.id), Some(42));
        let next = Entry {
            progress: 4,
            ..noted
        };
        let next = list.save(next).expect("saved");
        assert_eq!(of(&list, next.id), Some(next.updated_at));

        // An entry from before the dates were kept has only its own, saved before it moves.
        list.connection
            .execute_batch("DELETE FROM viewings; UPDATE entries SET updated_at = 7")
            .expect("older list");
        list.save(Entry {
            notes: "good".into(),
            ..next.clone()
        })
        .expect("saved");
        assert_eq!(of(&list, next.id), Some(7));
        list.remove(next.id).expect("removed");
        assert_eq!(of(&list, next.id), None);
    }

    #[test]
    fn the_recents_hold_each_episode_seen_until_they_are_cleared() {
        let mut list = memory();
        let seen = |list: &Watchlist| -> Vec<(u32, u32)> {
            let recents = list.recents().expect("recents");
            recents.iter().map(|row| (row.first, row.last)).collect()
        };
        let at = |progress, known: &Entry| Entry {
            progress,
            ..known.clone()
        };
        let show = list.save(entry("Show", Some(1))).expect("saved");
        assert!(seen(&list).is_empty());
        list.save(at(1, &show)).expect("saved");
        let noted = Entry {
            notes: "good".into(),
            ..at(1, &show)
        };
        list.save(noted).expect("saved");
        list.save(at(5, &show)).expect("saved");
        assert_eq!(seen(&list), [(2, 5), (1, 1)]);
        // Corrected by hand, then wholly taken back.
        list.save(at(3, &show)).expect("saved");
        assert_eq!(seen(&list), [(2, 3), (1, 1)]);
        list.save(at(1, &show)).expect("saved");
        assert_eq!(seen(&list), [(1, 1)]);
        // Watching it again starts over, which takes nothing back.
        let again = Entry {
            status: Status::Rewatching,
            ..at(0, &show)
        };
        list.save(again.clone()).expect("saved");
        list.save(at(1, &again)).expect("saved");
        assert_eq!(seen(&list), [(1, 1), (1, 1)]);

        list.clear_recents().expect("cleared");
        assert!(seen(&list).is_empty());
        assert_eq!(list.entries().expect("read")[0].progress, 1);
        list.save(at(2, &again)).expect("saved");
        list.remove(show.id).expect("removed");
        assert!(seen(&list).is_empty());
    }

    #[test]
    fn a_list_from_before_the_recents_starts_them_with_what_it_knows() {
        let mut list = memory();
        let show = Entry {
            progress: 4,
            ..entry("Show", Some(1))
        };
        let show = list.save(show).expect("saved");
        list.connection
            .execute_batch("DROP TABLE recents")
            .expect("older list");
        let list = Watchlist::prepared(list.connection).expect("opened");
        let recents = list.recents().expect("recents");
        assert_eq!(recents.len(), 1);
        assert_eq!((recents[0].entry_id, recents[0].last), (show.id, 4));
        // Once cleared, opening the list again does not bring them back.
        let mut list = list;
        list.clear_recents().expect("cleared");
        let list = Watchlist::prepared(list.connection).expect("opened");
        assert!(list.recents().expect("recents").is_empty());
    }

    #[test]
    fn the_same_anime_is_never_twice_in_the_list() {
        let mut list = memory();
        list.save(entry("First", Some(7))).expect("saved");
        assert!(matches!(
            list.save(entry("Second", Some(7))),
            Err(WatchlistError::Duplicate(title)) if title == "First"
        ));
        // Entries with no id at all are the user's business.
        list.save(entry("Loose", None)).expect("saved");
        list.save(entry("Loose", None)).expect("saved");
        assert_eq!(list.entries().expect("read").len(), 3);
    }

    #[test]
    fn several_entries_are_saved_together_or_not_at_all() {
        let mut list = memory();
        let batch = vec![entry("Good", Some(1)), entry(" ", Some(2))];
        assert!(matches!(
            list.save_all(batch),
            Err(WatchlistError::Invalid(EntryError::Title))
        ));
        assert!(list.entries().expect("read").is_empty());
    }

    #[test]
    fn one_refused_line_of_an_import_leaves_the_others_in() {
        let mut list = memory();
        list.save(entry("Known", Some(1))).expect("saved");
        let dated = Entry {
            updated_at: 42,
            ..entry("Good", Some(2))
        };
        let report = list
            .import(vec![entry("Clash", Some(1)), dated, entry(" ", None)])
            .expect("import");
        let went: Vec<bool> = report.iter().map(|(_, result)| result.is_ok()).collect();
        assert_eq!(went, [false, true, false]);
        let entries = list.entries().expect("read");
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].updated_at, 42);
    }

    #[test]
    fn a_list_of_the_first_version_is_kept_and_brought_up_to_date() {
        let connection = Connection::open_in_memory().expect("memory");
        connection.execute_batch(SCHEMA).expect("schema");
        connection
            .pragma_update(None, "user_version", 1)
            .expect("version");
        connection
            .execute(
                "INSERT INTO entries (title, status, progress, rewatches, notes, updated_at)
                 VALUES ('Old', 'watching', 3, 0, '', 1)",
                [],
            )
            .expect("entry");
        let mut list = Watchlist::prepared(connection).expect("opened");
        let entries = list.entries().expect("entries");
        assert_eq!((entries.len(), entries[0].progress), (1, 3));
        list.remove(entries[0].id).expect("removed");
    }

    #[test]
    fn a_list_of_the_second_version_keeps_its_entries_and_what_was_removed() {
        let connection = Connection::open_in_memory().expect("memory");
        connection.execute_batch(SCHEMA).expect("schema");
        connection.execute_batch(REMOVED).expect("schema");
        connection
            .pragma_update(None, "user_version", 2)
            .expect("version");
        connection
            .execute_batch(
                "INSERT INTO entries (title, status, progress, rewatches, notes, updated_at)
                    VALUES ('Old', 'watching', 3, 0, '', 1);
                 INSERT INTO removed (mal_id, removed_at) VALUES (9, 77);",
            )
            .expect("rows");
        let mut list = Watchlist::prepared(connection).expect("opened");
        let entries = list.entries().expect("entries");
        assert_eq!((entries.len(), entries[0].progress), (1, 3));
        let gone = AnimeIds {
            mal: Some(9),
            ..AnimeIds::default()
        };
        assert_eq!(list.removed_at(&gone).expect("read"), Some(77));
        // Nothing is queued by the upgrade, and the queue works.
        assert!(list.uploads().expect("queue").is_empty());
        list.queue_upload(Service::AniList, entries[0].id, ByHand::default())
            .expect("queued");
        assert_eq!(list.uploads().expect("queue").len(), 1);
    }

    fn queued(list: &Watchlist, service: Service) -> Upload {
        list.next_upload(service).expect("queue").expect("queued")
    }

    #[test]
    fn a_list_of_the_third_version_and_its_exports_have_scores_with_no_date() {
        let folder = std::env::temp_dir().join(format!("teto-v3-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).expect("folder");
        let path = folder.join("list.db");
        let old = Connection::open(&path).expect("file");
        for part in [SCHEMA, REMOVED, UPLOADS] {
            old.execute_batch(part).expect("schema");
        }
        old.execute_batch(
            "INSERT INTO entries (title, status, progress, score, rewatches, notes, updated_at)
                VALUES ('Old', 'watching', 3, 80, 0, '', 9);
             INSERT INTO uploads VALUES ('anilist', 1, 0, 1, 0, 5, 2, 7, NULL);
             INSERT INTO sent VALUES ('anilist', 1, 42);
             PRAGMA user_version = 3;",
        )
        .expect("rows");
        drop(old);
        // An export of that version is read as it is, without being changed.
        let read = Watchlist::read_copy(&path).expect("read");
        assert_eq!((read[0].score, read[0].scored_at), (Some(80), 0));

        let list = Watchlist::open(&path).expect("opened");
        assert_eq!(list.entries().expect("entries"), read);
        let waiting = queued(&list, Service::AniList);
        assert_eq!((waiting.attempts, waiting.known.seen_at), (2, Some(42)));
        assert_eq!(waiting.known.score, None);
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_score_a_service_had_tells_later_which_side_changed() {
        let mut list = memory();
        let service = Service::AniList;
        let scored = Entry {
            score: Some(80),
            scored_at: 100,
            ..entry("Show", Some(1))
        };
        let saved = list.save(scored).expect("saved");
        let look = |list: &mut Watchlist, score, entry_at| {
            let looked = Scored {
                score,
                at: 0,
                entry_at,
            };
            list.see_scores(service, &[(saved.id, looked), (999, looked)])
                .expect("seen");
            list.known(service).expect("known")[&saved.id].score
        };
        // Rated here after anything there: it still is once their date moves on.
        let first = look(&mut list, Some(50), 50).expect("seen");
        assert_eq!((first.score, first.at), (Some(50), 99));
        assert_eq!(look(&mut list, Some(50), 500), Some(first));
        // Both the same: this is what later changes are told from.
        let same = look(&mut list, Some(80), 600).expect("seen");
        assert!(same.score == Some(80) && same.at >= 100);
        assert_eq!(list.known(service).expect("known").len(), 1);
        list.remove(saved.id).expect("removed");
        assert!(list.known(service).expect("known").is_empty());
    }

    const STATUS: ByHand = ByHand { status: true };

    #[test]
    fn an_upload_survives_a_restart_and_is_queued_once_with_the_latest_values() {
        let folder = std::env::temp_dir().join(format!("teto-queue-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("list.db");
        let mut list = Watchlist::open(&path).expect("opened");
        let saved = list.save(entry("Show", Some(1))).expect("saved");
        list.queue_upload(Service::MyAnimeList, saved.id, STATUS)
            .expect("queued");
        list.save(Entry {
            progress: 4,
            ..saved.clone()
        })
        .expect("saved");
        list.queue_upload(Service::MyAnimeList, saved.id, ByHand::default())
            .expect("queued again");
        drop(list);

        let list = Watchlist::open(&path).expect("opened again");
        assert_eq!(list.uploads().expect("queue").len(), 1);
        let upload = queued(&list, Service::MyAnimeList);
        // The entry as it is now, and what was changed by hand is not forgotten.
        assert_eq!((upload.entry.progress, upload.hand), (4, STATUS));
        assert_eq!(list.next_upload(Service::AniList).expect("queue"), None);
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_change_made_while_its_upload_leaves_is_sent_next() {
        let mut list = memory();
        let saved = list.save(entry("Show", Some(1))).expect("saved");
        let queue = |list: &mut Watchlist| {
            list.queue_upload(Service::AniList, saved.id, ByHand::default())
                .expect("queued");
        };
        queue(&mut list);
        let leaving = queued(&list, Service::AniList);
        queue(&mut list);
        list.upload_done(&leaving, Some(42)).expect("done");
        let next = queued(&list, Service::AniList);
        assert_eq!(next.known.seen_at, Some(42));
        // Its failure is not the failure of the newer one either.
        list.upload_failed(&leaving, &Problem::Refused(400), None, true)
            .expect("failed");
        assert_eq!(queued(&list, Service::AniList), next);
        list.upload_done(&next, Some(43)).expect("done");
        assert!(list.uploads().expect("queue").is_empty());
        list.upload_done(&next, None).expect("nothing left");

        // The date of our last write outlives the queue, but neither the entry nor the account.
        queue(&mut list);
        assert_eq!(queued(&list, Service::AniList).known.seen_at, Some(43));
        let marks = |list: &Watchlist, service| list.known(service).expect("known").len();
        assert_eq!(marks(&list, Service::AniList), 1);
        assert_eq!(marks(&list, Service::MyAnimeList), 0);
        list.drop_uploads(Service::AniList).expect("dropped");
        assert_eq!(marks(&list, Service::AniList), 0);
        list.upload_done(&next, Some(44)).expect("done");
        list.remove(saved.id).expect("removed");
        assert_eq!(marks(&list, Service::AniList), 0);
    }

    #[test]
    fn a_failed_upload_waits_its_turn_or_the_user() {
        let mut list = memory();
        for (title, mal) in [("First", 1), ("Second", 2)] {
            let saved = list.save(entry(title, Some(mal))).expect("saved");
            for service in Service::ALL {
                list.queue_upload(service, saved.id, ByHand::default())
                    .expect("queued");
            }
        }
        let first = queued(&list, Service::AniList);
        list.upload_failed(&first, &Problem::Busy, Some(i64::MAX), true)
            .expect("failed");
        let second = queued(&list, Service::AniList);
        assert_ne!(second.entry.id, first.entry.id);
        let length = Problem::Length {
            here: 12,
            there: 13,
        };
        list.upload_failed(&second, &length, None, true)
            .expect("failed");
        // The one that waits is now the next, with its attempt counted.
        let waiting = queued(&list, Service::AniList);
        assert_eq!((waiting.entry.id, waiting.attempts), (first.entry.id, 1));
        let rows = list.uploads().expect("queue");
        let stopped: Vec<_> = rows.iter().filter(|row| !row.waiting).collect();
        assert_eq!(stopped.len(), 1);
        assert_eq!(stopped[0].problem, Some(length));

        list.retry_uploads(Service::AniList).expect("retried");
        let again = queued(&list, Service::AniList);
        assert_eq!((again.entry.id, again.attempts), (second.entry.id, 0));

        // One service is emptied without the other, and an anime removed here is sent nowhere.
        let others = Service::ALL.len() - 1;
        list.drop_uploads(Service::AniList).expect("dropped");
        assert_eq!(list.uploads().expect("queue").len(), 2 * others);
        list.remove(first.entry.id).expect("removed");
        let left = list.uploads().expect("queue");
        assert_eq!((left.len(), left[0].entry_id), (others, second.entry.id));
    }

    #[test]
    fn a_skipped_upload_waits_for_the_next_change_of_its_entry() {
        let mut list = memory();
        let service = Service::Nautiljon;
        let ids: Vec<i64> = [1, 2]
            .map(|mal| {
                list.save(entry(&format!("Show {mal}"), Some(mal)))
                    .expect("saved")
                    .id
            })
            .to_vec();
        for id in &ids {
            list.queue_upload(service, *id, ByHand::default())
                .expect("queued");
            let upload = queued(&list, service);
            list.upload_failed(&upload, &Problem::Garbled, None, true)
                .expect("noted");
        }
        list.skip_upload(service, ids[0]).expect("skipped");
        list.retry_uploads(service).expect("retried");
        let rows = list.uploads().expect("queue");
        assert_eq!(
            (rows[0].waiting, &rows[0].problem),
            (false, &Some(Problem::Skipped))
        );
        assert_eq!((rows[1].waiting, &rows[1].problem), (true, &None));
        assert_eq!(queued(&list, service).entry.id, ids[1]);

        list.queue_upload(service, ids[0], ByHand::default())
            .expect("queued");
        assert!(list.uploads().expect("queue").iter().all(|row| row.waiting));
    }

    #[test]
    fn a_pause_and_the_turns_of_a_service_outlive_a_restart() {
        let folder = std::env::temp_dir().join(format!("teto-turns-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let path = folder.join("list.db");
        let service = Service::Nautiljon;
        let mut list = Watchlist::open(&path).expect("opened");
        let saved = list.save(entry("Show", Some(1))).expect("saved");
        list.queue_upload(service, saved.id, STATUS)
            .expect("queued");
        assert_eq!(list.turns(service).expect("turns"), Turns::default());
        let start = 1_790_000_000_000;
        for turn in [0, 10, 20] {
            list.take_turn(service, start + turn, start + turn + 5)
                .expect("turn");
        }
        let why = Pause::Problem(Problem::Differs(vec![Field::Progress]));
        list.pause(service, Some(&why)).expect("paused");
        list.pulled(service, start + 30).expect("pulled");
        list.rest_until(service, start + 99).expect("rested");
        drop(list);

        let mut list = Watchlist::open(&path).expect("opened");
        assert_eq!(
            list.pauses().expect("pauses"),
            HashMap::from([(service, why)])
        );
        let turns = Turns {
            next_at: start + 99,
            recent: vec![start, start + 10, start + 20],
            pulled_at: Some(start + 30),
        };
        assert_eq!(list.turns(service).expect("turns"), turns);
        // Only the last hour is kept, and nothing from a clock that was set back.
        let later = start + TURNS_KEPT + 10;
        list.take_turn(service, later, later).expect("turn");
        let recent = |list: &Watchlist| list.turns(service).expect("turns").recent;
        assert_eq!(recent(&list), [start + 20, later]);
        list.take_turn(service, start, start).expect("turn");
        assert_eq!(recent(&list), [start]);

        // Cleared, the queue is empty and the service is still paused until it is resumed.
        list.clear_uploads(service).expect("cleared");
        assert!(list.uploads().expect("queue").is_empty());
        assert_eq!(list.pauses().expect("pauses").len(), 1);
        list.pause(service, None).expect("resumed");
        assert!(list.pauses().expect("pauses").is_empty());
        drop(list);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_page_that_was_found_is_kept_without_making_the_entry_newer() {
        let mut list = memory();
        let first = list.save(entry("Show", Some(1))).expect("saved");
        let second = list.save(entry("Other", Some(2))).expect("saved");
        list.set_page(first.id, "some+show").expect("set");
        // Another entry cannot take it, and one that has a page keeps it.
        list.set_page(second.id, "some+show").expect("ignored");
        list.set_page(first.id, "another+show").expect("ignored");
        let entries = list.entries().expect("entries");
        let find = |id| entries.iter().find(|entry| entry.id == id).expect("entry");
        assert_eq!(find(first.id).ids.nautiljon.as_deref(), Some("some+show"));
        assert_eq!(find(first.id).updated_at, first.updated_at);
        assert_eq!(find(second.id).ids.nautiljon, None);
    }

    #[test]
    fn a_removal_outlives_its_entry_until_it_is_done_or_the_anime_comes_back() {
        let mut list = memory();
        let whole = AnimeIds {
            mal: Some(1),
            anilist: Some(101),
            ..AnimeIds::default()
        };
        let both = [Service::MyAnimeList, Service::AniList];
        let saved = list.save(entry("Show", Some(1))).expect("saved");
        list.queue_upload(Service::MyAnimeList, saved.id, STATUS)
            .expect("queued");
        list.remove_from(saved.id, &whole, &both).expect("removed");
        assert!(list.entries().expect("entries").is_empty());
        assert!(list.uploads().expect("queue").is_empty());
        // The entry had no AniList id, and its list there must not bring it back.
        let there = AnimeIds {
            anilist: Some(101),
            ..AnimeIds::default()
        };
        assert!(list.removed_at(&there).expect("read").is_some());

        let Some(Work::Remove(first)) = list.next_work(both[0], false).expect("work") else {
            panic!("a removal waits");
        };
        assert_eq!((first.title.as_str(), &first.ids), ("Show", &whole));
        let work = Work::Remove(first.clone());
        list.work_failed(&work, &Problem::Refused(400), None, true)
            .expect("failed");
        assert_eq!(list.next_work(both[0], true).expect("work"), None);
        assert_eq!(
            list.removals().expect("removals")[0].problem,
            Some(Problem::Refused(400))
        );
        list.retry_uploads(both[0]).expect("retried");
        assert!(list.next_work(both[0], false).expect("work").is_some());

        // Added again, whatever id it is known by: it is not removed anywhere any more.
        let back = Entry {
            ids: there,
            ..entry("Show", None)
        };
        let back = list.save(back).expect("saved");
        assert!(list.removals().expect("removals").is_empty());
        // The end of the removal that was on its way says nothing of the next one.
        list.remove_from(back.id, &whole, &both[..1])
            .expect("removed");
        list.removal_done(&first).expect("late answer");
        assert_eq!(list.removals().expect("removals").len(), 1);
        list.clear_uploads(both[0]).expect("cleared");
        assert!(list.removals().expect("removals").is_empty());

        // Removed here only, as before: nothing waits.
        let alone = list.save(entry("Other", Some(2))).expect("saved");
        list.remove(alone.id).expect("removed");
        assert!(list.removals().expect("removals").is_empty());
        assert!(list.removed_at(&alone.ids).expect("read").is_some());
    }

    #[test]
    fn a_database_from_a_newer_version_is_refused() {
        let connection = Connection::open_in_memory().expect("memory");
        connection
            .pragma_update(None, "user_version", VERSION + 1)
            .expect("version");
        assert!(matches!(
            Watchlist::prepared(connection),
            Err(WatchlistError::TooNew(_))
        ));
    }
}
