//! What the tests of the uploads and of the automatic sync run on: a list of its own, with the
//! services in memory and a clock that follows the timers of the test.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::{AppContext as _, Entity, TestAppContext};
use teto_core::data::import::{ImportFormat, Parsed};
use teto_core::data::paths::AppPaths;
use teto_core::data::watchlist::now;
use teto_core::domain::odb::OfflineDb;
use teto_core::domain::upload::{Answer, Change, Found, Problem, Service, There};
use teto_core::domain::watchlist::{AnimeIds, Entry, Status};
use teto_core::platform::dirs::PlatformDirs;
use teto_core::services::upload::{Failure, Job, ListWriter};
use teto_core::services::{anilist, mal, nautiljon};

use super::uploads::later;
use super::{Database, Watchlist, opened};
use crate::sync::{Fetched, Skipped, Unread};
use crate::upload::{UploadState, Uploaded};
use crate::{Io, Teto};

/// The accounts of both services, in memory, and what they were asked.
#[derive(Default)]
pub(super) struct World {
    pub(super) lists: HashMap<(Service, u32), Entry>,
    /// The services whose whole list was read, in order.
    read: Vec<Service>,
    asked: usize,
    failing: Vec<Failure>,
    /// What the next list that is read answers instead.
    unread: Option<Unread>,
    /// The network is away.
    away: bool,
}

#[derive(Clone)]
struct Account(Service, Arc<Mutex<World>>);

impl Account {
    fn anime(&self, job: &Job) -> u32 {
        let ids = &job.entry.ids;
        match self.0 {
            Service::AniList => ids.anilist.expect("an AniList id"),
            _ => ids.mal.expect("a MyAnimeList id"),
        }
    }

    fn asked(&self) -> Result<std::sync::MutexGuard<'_, World>, Failure> {
        let mut world = self.1.lock().expect("world");
        world.asked += 1;
        if world.away {
            return Err(Problem::Offline.into());
        }
        match world.failing.pop() {
            Some(failure) => Err(failure),
            None => Ok(world),
        }
    }
}

impl ListWriter for Account {
    fn find(&self, job: &Job) -> Result<Found, Failure> {
        let anime = self.anime(job);
        let world = self.asked()?;
        Ok(Found {
            there: world.lists.get(&(self.0, anime)).cloned().map(There::of),
            ..Found::default()
        })
    }

    fn write(&self, job: &Job, change: &Change) -> Result<Answer, Failure> {
        let anime = self.anime(job);
        let mut world = self.asked()?;
        let entry = world.lists.entry((self.0, anime)).or_default();
        *entry = Entry {
            updated_at: now(),
            ..change.over(entry)
        };
        Ok(Answer {
            entry: entry.clone(),
            silent: Vec::new(),
            expected: None,
            page: None,
        })
    }

    fn remove(&self, job: &Job) -> Result<(), Failure> {
        let anime = self.anime(job);
        let gone = self.asked()?.lists.remove(&(self.0, anime));
        gone.map(|_| ()).ok_or_else(|| Problem::Unknown.into())
    }
}

pub(super) struct Bench {
    /// When the clock of the test started.
    start: Instant,
    pub(super) list: Entity<Watchlist>,
    pub(super) teto: Entity<Teto>,
    pub(super) world: Arc<Mutex<World>>,
    pub(super) heard: Arc<Mutex<Vec<Uploaded>>>,
    root: std::path::PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Bench {
    /// A list of its own, signed in to every service, that does nothing without being asked.
    pub(super) fn new(name: &str, cx: &mut TestAppContext) -> Self {
        Self::build(name, false, cx)
    }

    /// The same, keeping itself in sync.
    pub(super) fn automatic(name: &str, cx: &mut TestAppContext) -> Self {
        Self::build(name, true, cx)
    }

    fn build(name: &str, automatic: bool, cx: &mut TestAppContext) -> Self {
        let root = std::env::temp_dir().join(format!("teto-loop-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let paths = AppPaths::from_roots(PlatformDirs {
            config_root: root.join("config"),
            data_root: root.join("data"),
            cache_root: root.join("cache"),
        });
        let world = Arc::new(Mutex::new(World::default()));
        let accounts = world.clone();
        let teto = cx.new(|_| {
            let mut teto = Teto::still(paths, Io::new().expect("runtime"));
            for key in [
                mal::ACCESS_TOKEN_SECRET,
                anilist::ACCESS_TOKEN_SECRET,
                nautiljon::USERNAME_SECRET,
                nautiljon::PASSWORD_SECRET,
            ] {
                teto.store_secret(key, "a token").expect("stored");
            }
            teto.take_odb(OfflineDb::from_entries(Vec::new()));
            teto.set_automatic(automatic).expect("saved");
            let readers = accounts.clone();
            teto.lists = Some(Arc::new(move |service| {
                let mut world = readers.lock().expect("world");
                world.read.push(service);
                if world.away {
                    return Err(Unread::Said("away".to_owned()));
                }
                if let Some(unread) = world.unread.take() {
                    return Err(unread);
                }
                let theirs = world.lists.iter().filter(|((of, _), _)| *of == service);
                Ok(Fetched::from(Parsed {
                    format: match service {
                        Service::MyAnimeList => ImportFormat::MyAnimeList,
                        Service::AniList => ImportFormat::AniList,
                        Service::Nautiljon => ImportFormat::Nautiljon,
                        other => ImportFormat::Account(other),
                    },
                    entries: theirs
                        .map(|((_, id), entry)| told(service, *id, entry))
                        .collect(),
                    refused: Vec::new(),
                }))
            }));
            teto.stand_in = Some(Arc::new(move |service| {
                Box::new(Account(service, accounts.clone()))
            }));
            teto
        });
        let start = cx.executor().now();
        let list = open(&teto, start, cx);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let hears = heard.clone();
        cx.update(|cx| {
            cx.subscribe(&list, move |_, event: &Uploaded, _| {
                hears.lock().expect("events").push(*event);
            })
            .detach();
        });
        cx.run_until_parked();
        Self {
            start,
            list,
            teto,
            world,
            heard,
            root,
        }
    }

    /// Closes the app and opens it again on the same files.
    pub(super) fn restart(&mut self, cx: &mut TestAppContext) {
        self.list = open(&self.teto, self.start, cx);
        cx.run_until_parked();
    }

    /// Lets time go by, and tells how many minutes went before each request.
    pub(super) fn pass(&self, minutes: u64, cx: &mut TestAppContext) -> Vec<f64> {
        let mut asked = Vec::new();
        for step in 1..=minutes * 6 {
            let before = self.asked();
            cx.executor().advance_clock(Duration::from_secs(10));
            cx.run_until_parked();
            // Reading and writing one anime follow each other.
            if self.asked() > before {
                asked.push(step as f64 / 6.);
            }
        }
        asked
    }

    /// Puts `entry` in the account's list on `service`, under its id there.
    pub(super) fn put(&self, service: Service, id: u32, entry: Entry) {
        let mut world = self.world.lock().expect("world");
        world.lists.insert((service, id), entry);
    }

    /// Puts entries in the local list as a file would, which queues nothing.
    pub(super) fn keep(&self, entries: Vec<Entry>, cx: &mut TestAppContext) {
        self.list.update(cx, |list, cx| {
            let import = move |database: &mut Option<Database>| {
                opened(database)?.import(entries).map(|_| ())
            };
            list.run(cx, import, |_, result, _| result.expect("kept"));
        });
        cx.run_until_parked();
    }

    /// Closes the app and opens it again without its list.
    pub(super) fn lose_list(&mut self, cx: &mut TestAppContext) {
        let path = self.list.update(cx, |list, _| {
            *list.database.lock().expect("database") = None;
            list.path.clone()
        });
        std::fs::remove_dir_all(path.parent().expect("folder")).expect("lost");
        self.restart(cx);
    }

    pub(super) fn sign_in(&self, service: Service, cx: &mut TestAppContext) {
        self.store(service, "another token", cx);
    }

    pub(super) fn sign_out(&self, service: Service, cx: &mut TestAppContext) {
        self.store(service, "", cx);
    }

    fn store(&self, service: Service, secret: &str, cx: &mut TestAppContext) {
        let key = match service {
            Service::MyAnimeList => mal::ACCESS_TOKEN_SECRET,
            Service::AniList => anilist::ACCESS_TOKEN_SECRET,
            Service::Nautiljon => nautiljon::PASSWORD_SECRET,
            other => crate::accounts::token_key(other)[0],
        };
        self.teto.update(cx, |teto, cx| {
            teto.store_secret(key, secret).expect("stored");
            cx.notify();
        });
        cx.run_until_parked();
    }

    /// Takes the network away, or gives it back.
    pub(super) fn away(&self, away: bool) {
        self.world.lock().expect("world").away = away;
    }

    pub(super) fn refuse_reading(&self, unread: Unread) {
        self.world.lock().expect("world").unread = Some(unread);
    }

    /// What the user was told of the anime that were sent.
    pub(super) fn heard(&self) -> Vec<Uploaded> {
        self.heard.lock().expect("events").clone()
    }

    /// How many anime the last report asks about for `service`.
    pub(super) fn ahead(&self, service: Service, cx: &mut TestAppContext) -> usize {
        self.list.read_with(cx, |list, _| {
            let report = list.synced().expect("report");
            let mut parts = report.services.iter();
            let part = parts.find(|part| part.service == Some(service));
            part.map_or(0, |part| part.ahead.len())
        })
    }

    pub(super) fn sync(&self, cx: &mut TestAppContext) -> Vec<Option<Skipped>> {
        self.list.update(cx, |list, cx| list.sync(cx));
        cx.run_until_parked();
        self.list.read_with(cx, |list, _| {
            let report = list.synced().expect("report");
            report.services.iter().map(|s| s.skipped).collect()
        })
    }

    /// The services whose list was read since the last call.
    pub(super) fn read(&self) -> Vec<Service> {
        std::mem::take(&mut self.world.lock().expect("world").read)
    }

    pub(super) fn allow(&self, service: Service, on: bool, cx: &mut TestAppContext) {
        self.list
            .update(cx, |list, cx| list.set_upload(service, on, cx));
        cx.run_until_parked();
    }

    pub(super) fn save(&self, entry: Entry, cx: &mut TestAppContext) {
        self.list
            .update(cx, |list, cx| list.save(entry, |_, _| {}, cx));
        cx.run_until_parked();
    }

    /// Removes the anime `id` from the local list, and from the services in `from`.
    pub(super) fn remove(&self, id: u32, from: &[Service], cx: &mut TestAppContext) {
        self.list.update(cx, |list, cx| {
            let entries = list.entries();
            let mut entries = entries.iter();
            let entry = entries.find(|entry| entry.ids.mal == Some(id));
            list.remove(entry.expect("listed").clone(), from.to_vec(), cx);
        });
        cx.run_until_parked();
    }

    pub(super) fn state(&self, service: Service, cx: &mut TestAppContext) -> UploadState {
        self.list
            .read_with(cx, |list, cx| list.upload_state(service, cx))
    }

    pub(super) fn there(&self, service: Service, anime: u32) -> Option<(Status, u32)> {
        let world = self.world.lock().expect("world");
        let entry = world.lists.get(&(service, anime))?;
        Some((entry.status, entry.progress))
    }

    pub(super) fn asked(&self) -> usize {
        self.world.lock().expect("world").asked
    }

    pub(super) fn fail(&self, problem: Problem) {
        let mut world = self.world.lock().expect("world");
        world.failing.push(problem.into());
    }
}

/// An entry as `service` gives it: with the id the anime has there, and no other.
fn told(service: Service, id: u32, entry: &Entry) -> Entry {
    let ids = match service {
        Service::MyAnimeList => AnimeIds {
            mal: Some(id),
            ..AnimeIds::default()
        },
        Service::AniList => AnimeIds {
            mal: id.checked_sub(100),
            anilist: Some(id),
            ..AnimeIds::default()
        },
        Service::Nautiljon => AnimeIds {
            nautiljon: Some(format!("show+{id}")),
            ..AnimeIds::default()
        },
        _ => AnimeIds {
            mal: Some(id),
            ..AnimeIds::default()
        },
    };
    Entry {
        title: format!("Show {id}"),
        ids,
        ..entry.clone()
    }
}

/// The list of `teto`, whose clock follows the timers of the test.
fn open(teto: &Entity<Teto>, start: Instant, cx: &mut TestAppContext) -> Entity<Watchlist> {
    cx.new(|cx| {
        let mut list = Watchlist::new(teto.clone(), cx);
        list.clock = std::rc::Rc::new(move |cx| {
            let gone = cx.background_executor().now().duration_since(start);
            later(now(), gone)
        });
        list
    })
}

pub(super) const MAL: Service = Service::MyAnimeList;
/// The site without an API.
pub(super) const SITE: Service = Service::Nautiljon;

pub(super) fn anime(id: u32, progress: u32) -> Entry {
    Entry {
        title: format!("Show {id}"),
        ids: AnimeIds {
            mal: Some(id),
            anilist: Some(id + 100),
            ..AnimeIds::default()
        },
        status: Status::Watching,
        progress,
        total: Some(12),
        ..Entry::default()
    }
}
