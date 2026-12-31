//! The anime of the local list as the pages that browse it read them: with the poster, the
//! studios and the tags the offline database gives, grouped by studio and by tag, and as Home
//! last took them.
//!
//! Everything comes from the local list and from the copy of the offline database on this
//! computer. No service is asked anything, AniDB least of all.

use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{Context, Entity, Task};
use teto_core::domain::details::{Details, Group, by_studio, by_tag};
use teto_core::domain::watchlist::{AnimeIds, Entry};

use crate::teto::Teto;
use crate::watchlist::{Watchlist, WatchlistState, is_watched};

/// How long Home keeps what it shows before a press on its row takes the list again.
const HOME_REST: Duration = Duration::from_secs(30);

/// An anime of the list, with when it was last watched, in seconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Anime {
    pub entry: Entry,
    pub viewed: Option<i64>,
}

/// What the details were read for: the database, and the ids of the list.
type Read = (usize, Vec<(i64, AnimeIds)>);

/// The anime of the local list, for the pages that browse them.
pub struct Catalog {
    list: Entity<Watchlist>,
    teto: Entity<Teto>,
    /// The anime of which something was watched, the latest first.
    watched: Rc<Vec<Anime>>,
    details: HashMap<i64, Details>,
    studios: Rc<Vec<Group>>,
    tags: Rc<Vec<Group>>,
    read: Option<Read>,
    /// The whole list as Home last took it, the latest watched first, and when.
    home: Rc<Vec<Anime>>,
    home_at: Option<Instant>,
    _details: Task<()>,
}

impl Catalog {
    pub fn new(list: Entity<Watchlist>, teto: Entity<Teto>, cx: &mut Context<Self>) -> Self {
        cx.observe(&list, |this, _, cx| this.follow(cx)).detach();
        // The offline database lands there once it was read.
        cx.observe(&teto, |this, _, cx| this.read_details(cx))
            .detach();
        let mut catalog = Self {
            list,
            teto,
            watched: Rc::default(),
            details: HashMap::new(),
            studios: Rc::default(),
            tags: Rc::default(),
            read: None,
            home: Rc::default(),
            home_at: None,
            _details: Task::ready(()),
        };
        catalog.follow(cx);
        catalog
    }

    /// The anime of which something was watched, the latest first.
    pub fn watched(&self) -> Rc<Vec<Anime>> {
        self.watched.clone()
    }

    /// The studios of the anime watched, by name. The members are places in [`Self::watched`].
    pub fn studios(&self) -> Rc<Vec<Group>> {
        self.studios.clone()
    }

    /// The tags of the anime watched, by name. The members are places in [`Self::watched`].
    pub fn tags(&self) -> Rc<Vec<Group>> {
        self.tags.clone()
    }

    /// The poster of an anime of the list, once the offline database was read.
    pub fn poster(&self, entry: &Entry) -> Option<&str> {
        self.details.get(&entry.id)?.picture.as_deref()
    }

    /// The poster of the anime of the list with these ids, if it is there.
    pub fn poster_of(&self, ids: &AnimeIds) -> Option<&str> {
        let anime = self
            .watched
            .iter()
            .find(|anime| anime.entry.ids.same_anime(ids))?;
        self.poster(&anime.entry)
    }

    /// Whether the studios and the tags are still being read.
    pub fn is_reading(&self) -> bool {
        self.read.is_none()
    }

    /// Every anime of the list as Home shows it, the latest watched first.
    pub fn home(&self) -> Rc<Vec<Anime>> {
        self.home.clone()
    }

    /// Takes the list again for Home, whose row was pressed, unless it was just taken.
    pub fn open_home(&mut self, cx: &mut Context<Self>) {
        let rested = self.home_at.is_none_or(|at| at.elapsed() >= HOME_REST);
        if rested || self.home.is_empty() {
            self.take_home(cx);
        }
    }

    fn take_home(&mut self, cx: &mut Context<Self>) {
        let list = self.list.read(cx);
        if *list.state() != WatchlistState::Ready {
            return;
        }
        self.home = Rc::new(latest_first(list, |_| true));
        self.home_at = Some(Instant::now());
        cx.notify();
    }

    /// Keeps the rows of Home where they stand, with what the list says of them now: an entry
    /// that was just changed shows as it is, and one that was removed is gone.
    fn keep_home(&mut self, cx: &mut Context<Self>) {
        let list = self.list.read(cx);
        let kept = kept(&self.home, &latest_first(list, |_| true));
        if kept != *self.home {
            self.home = Rc::new(kept);
            cx.notify();
        }
    }

    /// Takes the anime watched from the list, which tells of far more than its anime.
    fn follow(&mut self, cx: &mut Context<Self>) {
        match self.home_at {
            None => self.take_home(cx),
            Some(_) => self.keep_home(cx),
        }
        let watched = latest_first(self.list.read(cx), is_watched);
        if watched != *self.watched {
            self.watched = Rc::new(watched);
            self.group();
            cx.notify();
        }
        self.read_details(cx);
    }

    /// Reads the details of the list's anime again when the list has others, or when the
    /// database is another.
    fn read_details(&mut self, cx: &mut Context<Self>) {
        let Some((database, reader)) = self.teto.read(cx).details_reader() else {
            return;
        };
        let list = self.list.read(cx);
        if *list.state() != WatchlistState::Ready {
            return;
        }
        let entries = list.entries();
        let same = self.read.as_ref().is_some_and(|(known, ids)| {
            let listed = entries.iter().map(|entry| (entry.id, &entry.ids));
            *known == database && ids.iter().map(|(id, ids)| (*id, ids)).eq(listed)
        });
        if same {
            return;
        }
        let ids: Vec<_> = entries
            .iter()
            .map(|entry| (entry.id, entry.ids.clone()))
            .collect();
        self.read = Some((database, ids.clone()));
        self._details = cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move {
                    let (places, wanted): (Vec<i64>, Vec<AnimeIds>) = ids.into_iter().unzip();
                    let found = places.into_iter().zip(reader(wanted));
                    found
                        .filter_map(|(id, details)| Some((id, details?)))
                        .collect::<HashMap<_, _>>()
                })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.details = found;
                this.group();
                cx.notify();
            });
        });
    }

    fn group(&mut self) {
        let none = Details::default();
        let details: Vec<&Details> = self
            .watched
            .iter()
            .map(|anime| self.details.get(&anime.entry.id).unwrap_or(&none))
            .collect();
        self.studios = Rc::new(by_studio(details.iter().copied()));
        self.tags = Rc::new(by_tag(details));
    }
}

/// The anime of `shown` that are still in `listed`, in the order of `shown` and as `listed` has
/// them.
fn kept(shown: &[Anime], listed: &[Anime]) -> Vec<Anime> {
    let now: HashMap<i64, &Anime> = listed.iter().map(|anime| (anime.entry.id, anime)).collect();
    shown
        .iter()
        .filter_map(|anime| now.get(&anime.entry.id).copied().cloned())
        .collect()
}

/// The anime of `list` that `keeps` keeps, the latest watched first and then by title, as the
/// list has them.
fn latest_first(list: &Watchlist, keeps: impl Fn(&Entry) -> bool) -> Vec<Anime> {
    let mut animes: Vec<Anime> = list
        .entries()
        .iter()
        .filter(|entry| keeps(entry))
        .map(|entry| Anime {
            viewed: list.viewed_at(entry),
            entry: entry.clone(),
        })
        .collect();
    animes.sort_by_key(|anime| std::cmp::Reverse(anime.viewed));
    animes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_of_home_follows_its_entry_without_moving() {
        let anime = |id, progress| Anime {
            entry: Entry {
                id,
                progress,
                ..Entry::default()
            },
            viewed: None,
        };
        let shown = [anime(1, 3), anime(2, 5), anime(3, 1)];
        // The second was watched further, the first removed and a fourth added.
        let listed = [anime(4, 1), anime(2, 6), anime(3, 1)];
        assert_eq!(kept(&shown, &listed), [anime(2, 6), anime(3, 1)]);
    }
}
