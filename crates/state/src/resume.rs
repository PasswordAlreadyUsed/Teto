//! Going on with an anime where it was watched last: which one can be, with which episode, and
//! what opens it again. The rules are in `teto_core::domain::resume`.
//!
//! What is watched is noted while it goes on, and kept in the vault. An anime is offered only once
//! what it was watched on was found to be there, off the UI thread.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{Context, Entity, Task};
use teto_core::domain::resume::{Left, Place, Support, Wanted};
use teto_core::domain::site::same_page;
use teto_core::domain::watchlist::{AnimeIds, Entry};
use teto_core::media::jellyfin::{EpisodePlace, JellyfinClient};
use teto_core::platform::launch;
use teto_core::together::Command;

use crate::pages::OwnPages;
use crate::sources::Seen;
use crate::teto::Teto;
use crate::together::OwnJellyfin;
use crate::watchlist::{Watchlist, WatchlistState};
use crate::{Outcome, Toasts};

/// How long an episode has to play before it is where the anime was left.
const STARTED: Duration = Duration::from_secs(15);
/// How often how far an episode is goes to the disk while it plays.
const KEEP_EVERY: Duration = Duration::from_secs(60);
/// How long what was found to be there is believed: a disk is unplugged, a server stops.
const BELIEVED: Duration = Duration::from_secs(60);
/// How long the user has to start a page that was opened, for it to go where it was left.
const ARRIVES: Duration = Duration::from_secs(5 * 60);
const LOOK: Duration = Duration::from_secs(4);
/// A page this close to where it was left, or past it, went there on its own.
const CLOSE: Duration = Duration::from_secs(20);

/// What is asked about an anime of the list: what to go on with, and where.
type Asked = (i64, Wanted, Place);

/// Where the anime of the list were left.
pub struct Resumes {
    teto: Entity<Teto>,
    list: Entity<Watchlist>,
    left: Vec<Left>,
    /// What each entry was watched on last.
    supports: HashMap<i64, (Support, String)>,
    /// What can be gone on with now, by entry.
    ready: HashMap<i64, Wanted>,
    asked: Vec<Asked>,
    asked_at: Option<Instant>,
    /// The ids of the list as it was read last, to tell what was removed from it.
    listed: HashMap<i64, AnimeIds>,
    kept_at: Instant,
    /// The entry that is being opened.
    opening: Option<i64>,
    _check: Task<()>,
    _keep: Task<()>,
    _open: Task<()>,
    _arrive: Task<()>,
}

impl Resumes {
    pub fn new(teto: Entity<Teto>, list: Entity<Watchlist>, cx: &mut Context<Self>) -> Self {
        cx.observe(&teto, |this, _, cx| this.note(cx)).detach();
        cx.observe(&list, |this, _, cx| this.follow(cx)).detach();
        let left = teto.read(cx).load_left();
        let mut resumes = Self {
            teto,
            list,
            left,
            supports: HashMap::new(),
            ready: HashMap::new(),
            asked: Vec::new(),
            asked_at: None,
            listed: HashMap::new(),
            kept_at: Instant::now(),
            opening: None,
            _check: Task::ready(()),
            _keep: Task::ready(()),
            _open: Task::ready(()),
            _arrive: Task::ready(()),
        };
        resumes.follow(cx);
        resumes
    }

    /// What the anime of that entry was watched on last, with its name.
    pub fn support(&self, entry: i64) -> Option<(Support, &str)> {
        let (support, name) = self.supports.get(&entry)?;
        Some((*support, name))
    }

    /// The episode a press goes on with, when it can be opened now.
    pub fn ready(&self, entry: i64) -> Option<u32> {
        self.ready.get(&entry).map(|wanted| wanted.episode)
    }

    /// Whether that one is being opened.
    pub fn is_opening(&self, entry: i64) -> bool {
        self.opening == Some(entry)
    }

    /// Notes where the episodes that play are.
    fn note(&mut self, cx: &mut Context<Self>) {
        let seen: Vec<Left> = {
            let live = self.teto.read(cx).all_live().iter();
            live.filter_map(left_of).collect()
        };
        let mut changed = false;
        for seen in seen {
            changed |= noted(&mut self.left, seen);
        }
        if changed || self.kept_at.elapsed() >= KEEP_EVERY {
            self.keep(cx);
        }
        self.check(cx);
    }

    /// Follows the list. What was removed from it is forgotten.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let list = self.list.read(cx);
        if *list.state() != WatchlistState::Ready {
            return;
        }
        let entries = list.entries();
        let now: HashMap<i64, AnimeIds> = entries
            .iter()
            .map(|entry| (entry.id, entry.ids.clone()))
            .collect();
        let gone: Vec<AnimeIds> = std::mem::replace(&mut self.listed, now)
            .into_iter()
            .filter(|(id, ids)| {
                !self.listed.contains_key(id)
                    && !entries.iter().any(|entry| entry.ids.same_anime(ids))
            })
            .map(|(_, ids)| ids)
            .collect();
        let before = self.left.len();
        self.left
            .retain(|left| !gone.iter().any(|ids| ids.same_anime(&left.ids)));
        if self.left.len() != before {
            self.keep(cx);
        }
        self.check(cx);
    }

    fn keep(&mut self, cx: &mut Context<Self>) {
        self.kept_at = Instant::now();
        let (left, keep) = (self.left.clone(), self.teto.read(cx).left_keeper());
        self._keep = cx.background_executor().spawn(async move { keep(&left) });
    }

    /// Looks for what each anime of the list was watched on, when something changed or was
    /// looked for long ago.
    fn check(&mut self, cx: &mut Context<Self>) {
        let entries = self.list.read(cx).entries();
        let (supports, asked) = wishes(&self.left, &entries);
        if supports != self.supports {
            self.supports = supports;
            cx.notify();
        }
        let fresh = self.asked_at.is_some_and(|at| at.elapsed() < BELIEVED);
        if asked == self.asked && fresh {
            return;
        }
        // Another episode is not offered before it was found.
        self.ready.retain(|entry, wanted| {
            asked
                .iter()
                .any(|(id, now, _)| id == entry && now == wanted)
        });
        self.asked = asked.clone();
        self.asked_at = Some(Instant::now());
        if asked.is_empty() {
            return cx.notify();
        }
        let jellyfin = self.jellyfin(cx);
        self._check = cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { available(&asked, jellyfin.as_ref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.ready != found {
                    this.ready = found;
                    cx.notify();
                }
            });
        });
        cx.notify();
    }

    fn jellyfin(&self, cx: &Context<Self>) -> Option<OwnJellyfin> {
        self.teto.read(cx).own_player()?.jellyfin
    }

    /// Opens the episode the anime goes on with, where it was watched.
    pub fn open(&mut self, entry: i64, cx: &mut Context<Self>) {
        let asked = self.asked.iter().find(|(id, ..)| *id == entry).cloned();
        let ready = asked.filter(|(_, wanted, _)| self.ready.get(&entry) == Some(wanted));
        let Some((_, wanted, place)) = ready.filter(|_| self.opening.is_none()) else {
            return;
        };
        self.opening = Some(entry);
        cx.notify();
        let jellyfin = self.jellyfin(cx);
        self._open = cx.spawn(async move |this, cx| {
            let opened = cx
                .background_executor()
                .spawn(async move { launched(&place, wanted, jellyfin.as_ref()) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.opening = None;
                // It may be gone since: it is looked for again.
                this.asked_at = None;
                match opened {
                    Some(Opened::Page(address)) if wanted.position > 0 => {
                        this.arrive(address, Duration::from_secs(wanted.position), cx);
                    }
                    Some(_) => {}
                    None => Toasts::show(Outcome::Failed, "toast-resume-failed", cx),
                }
                cx.notify();
            });
        });
    }

    /// Takes the page at `address` to where its episode was left, once the user started it.
    fn arrive(&mut self, address: String, to: Duration, cx: &mut Context<Self>) {
        let teto = self.teto.clone();
        self._arrive = cx.spawn(async move |_, cx| {
            let began = Instant::now();
            while began.elapsed() < ARRIVES {
                cx.background_executor().timer(LOOK).await;
                let pages = cx.update(|cx| teto.read(cx).own_player()?.pages);
                let Some(pages) = pages else {
                    continue;
                };
                let address = address.clone();
                let done = cx
                    .background_executor()
                    .spawn(async move { taken_to(&pages, &address, to) })
                    .await;
                if done {
                    break;
                }
            }
        });
    }
}

/// How a viewing would be left now, once it played for a moment.
fn left_of(seen: &Seen) -> Option<Left> {
    let now = &seen.now;
    let ids = now.ids();
    let place = seen.place.clone()?;
    if seen.watched < STARTED || ids.mal.is_none() && ids.anilist.is_none() {
        return None;
    }
    let position = now.progress.zip(now.duration_secs);
    Some(Left {
        ids,
        name: seen.source.name().to_owned(),
        episode: match now.is_movie {
            true => 1,
            false => now.local_episode.unwrap_or(now.episode),
        },
        movie: now.is_movie,
        position: position.map_or(0, |(share, length)| (share * length) as u64),
        counted: seen.counted,
        place,
        at: teto_core::data::watchlist::now(),
    })
}

/// Files `seen` in the place of what was known of its anime. Whether more than how far it is
/// changed.
fn noted(left: &mut Vec<Left>, seen: Left) -> bool {
    match left
        .iter_mut()
        .find(|known| known.ids.same_anime(&seen.ids))
    {
        Some(known) => {
            let same = known.same_but_position(&seen);
            *known = seen;
            !same
        }
        None => {
            left.push(seen);
            true
        }
    }
}

/// What the anime of the list were watched on, and what each would go on with.
fn wishes(left: &[Left], entries: &[Entry]) -> (HashMap<i64, (Support, String)>, Vec<Asked>) {
    let mut supports = HashMap::new();
    let mut asked = Vec::new();
    for entry in entries {
        let Some(left) = left.iter().find(|left| left.ids.same_anime(&entry.ids)) else {
            continue;
        };
        supports.insert(entry.id, (left.place.support(), left.name.clone()));
        if let Some(wanted) = left.wanted(entry) {
            asked.push((entry.id, wanted, left.place.clone()));
        }
    }
    (supports, asked)
}

/// What can be opened among what is `asked`. Blocking.
fn available(asked: &[Asked], jellyfin: Option<&OwnJellyfin>) -> HashMap<i64, Wanted> {
    // A server that does not answer is not asked for each of its anime.
    let mut answers = true;
    let there = asked.iter().filter(|(_, wanted, place)| match place {
        Place::Page { page, .. } => page.moved(wanted.by).is_some(),
        Place::File { path, program } => {
            launch::takes_a_video(program) && launch::beside(path, wanted.by).is_some()
        }
        Place::Stream { video, program } => {
            launch::takes_a_video(program) && video.moved(wanted.by).is_some()
        }
        Place::Jellyfin { .. } => jellyfin.filter(|_| answers).is_some_and(|jellyfin| {
            let found = on_jellyfin(jellyfin, place, wanted.by);
            answers = found.is_ok();
            matches!(found, Ok(Some(_)))
        }),
    });
    there.map(|(entry, wanted, _)| (*entry, *wanted)).collect()
}

/// The item `by` episodes after a place on Jellyfin. `Err` when the server does not answer.
fn on_jellyfin(jellyfin: &OwnJellyfin, place: &Place, by: i64) -> Result<Option<String>, ()> {
    let Place::Jellyfin {
        item, series, user, ..
    } = place
    else {
        return Ok(None);
    };
    let place = EpisodePlace {
        item_id: item.clone(),
        series_id: series.clone(),
        user_id: user.clone(),
    };
    JellyfinClient::new()
        .episode_after(&jellyfin.settings, &jellyfin.api_key, &place, by)
        .map_err(|error| log::warn!("resume: Jellyfin did not answer ({error})"))
}

/// What was opened.
enum Opened {
    /// A page, which starts from its beginning when the user presses play in it.
    Page(String),
    Video,
}

/// Opens what `wanted` says from `place`. Blocking.
fn launched(place: &Place, wanted: Wanted, jellyfin: Option<&OwnJellyfin>) -> Option<Opened> {
    let said = |error: std::io::Error| log::warn!("resume: nothing was opened ({})", error.kind());
    match place {
        Place::Page { page, browser } => {
            let address = page.moved(wanted.by)?;
            launch::open_page(browser, &address).map_err(said).ok()?;
            Some(Opened::Page(address))
        }
        Place::File { path, program } => {
            let file = launch::beside(path, wanted.by)?;
            let file = file.to_str()?;
            launch::play(program, file, wanted.position)
                .map_err(said)
                .ok()?;
            Some(Opened::Video)
        }
        Place::Stream { video, program } => {
            let address = video.moved(wanted.by)?;
            launch::play(program, &address, wanted.position)
                .map_err(said)
                .ok()?;
            Some(Opened::Video)
        }
        Place::Jellyfin { device, .. } => {
            let jellyfin = jellyfin?;
            let item = on_jellyfin(jellyfin, place, wanted.by).ok()??;
            let (settings, key) = (&jellyfin.settings, &jellyfin.api_key);
            let position = Duration::from_secs(wanted.position);
            let played = JellyfinClient::new().play_on(settings, key, device, &item, position);
            if !played.unwrap_or(false) {
                // The device is off: the server's own page plays it, from where it was left.
                let page = JellyfinClient::web_page(settings, &item)?;
                launch::open_page("", &page).map_err(said).ok()?;
            }
            Some(Opened::Video)
        }
    }
}

/// Moves the page at `address` on to where it was left. Whether there is nothing more to do.
fn taken_to(pages: &OwnPages, address: &str, to: Duration) -> bool {
    let Some(read) = pages.read() else {
        return false;
    };
    let own = read.iter().find(|playback| {
        let shown = playback.page.address();
        shown.is_some_and(|shown| same_page(shown, address))
    });
    let Some(playback) = own.filter(|own| !own.idle && !own.paused && own.able.seek) else {
        return false;
    };
    // What plays before its length is known may be an advertisement.
    if playback.length.is_none_or(|length| length <= to) {
        return false;
    }
    if playback.position + CLOSE < to {
        pages.give(&playback.page, Command::Seek(to));
    }
    true
}

#[cfg(test)]
mod tests {
    use teto_core::domain::resume::Numbered;
    use teto_core::domain::watchlist::Status;

    use super::*;

    fn left(mal: u32, episode: u32, counted: bool, place: Place) -> Left {
        Left {
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            name: "Example".to_owned(),
            episode,
            movie: false,
            position: 300,
            counted,
            place,
            at: 1,
        }
    }

    fn page(address: &str, episode: u32) -> Place {
        Place::Page {
            page: Numbered::new(address, episode, None),
            browser: "Browser".to_owned(),
        }
    }

    fn entry(id: i64, mal: u32, progress: u32) -> Entry {
        Entry {
            id,
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            status: Status::Watching,
            progress,
            total: Some(12),
            ..Entry::default()
        }
    }

    #[test]
    fn an_anime_is_offered_only_where_it_can_be_opened() {
        let gone = Place::File {
            path: "/nowhere/Some Show - 05.mkv".into(),
            program: "/nowhere/mpv".into(),
        };
        let left = [
            left(1, 5, true, page("example.com/show-05/", 5)),
            left(2, 5, true, page("example.com/watch/abc/", 5)),
            left(3, 5, false, page("example.com/watch/abc/", 5)),
            left(4, 5, false, gone),
        ];
        // The last one was never watched anywhere.
        let seen = [(1, 5), (2, 5), (3, 4), (4, 4), (5, 4)];
        let entries = seen.map(|(n, progress)| entry(n.into(), n, progress));
        let (supports, asked) = wishes(&left, &entries);
        assert_eq!(supports.len(), 4);
        assert_eq!(supports[&1], (Support::Site, "Example".to_owned()));
        assert_eq!(supports[&4].0, Support::Player);
        let ready = available(&asked, None);
        let of = |id: i64| {
            ready
                .get(&id)
                .map(|wanted| (wanted.episode, wanted.position))
        };
        assert_eq!(of(1), Some((6, 0)));
        assert_eq!(of(2), None, "its address names no episode");
        assert_eq!(of(3), Some((5, 300)));
        assert_eq!((of(4), of(5)), (None, None));
    }

    #[test]
    fn an_anime_is_left_in_one_place_at_a_time() {
        let mut known = Vec::new();
        assert!(noted(
            &mut known,
            left(1, 5, false, page("example.com/5", 5))
        ));
        let further = Left {
            position: 400,
            ..left(1, 5, false, page("example.com/5", 5))
        };
        assert!(!noted(&mut known, further), "only further in it");
        assert_eq!(known[0].position, 400);
        assert!(noted(
            &mut known,
            left(1, 5, true, page("example.com/5", 5))
        ));
        assert!(noted(
            &mut known,
            left(2, 1, true, page("example.com/1", 1))
        ));
        assert_eq!(known.len(), 2);
    }
}
