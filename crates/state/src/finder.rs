//! The anime a typed title may be: those of the local list first, then those of the copy of the
//! offline database on this computer. No service is asked anything.

use std::rc::Rc;
use std::time::Duration;

use gpui::{Context, Entity, Task};
use teto_core::domain::watchlist::Entry;

use crate::catalog::Anime;
use crate::detection::AnimeChoice;
use crate::teto::Teto;
use crate::watchlist::Watchlist;

/// How long the field rests before the database is searched, so a title typed in one go is
/// searched once.
const PAUSE: Duration = Duration::from_millis(200);

/// An anime of the offline database, with its poster.
type Known = (AnimeChoice, Option<String>);

/// An anime a typed title may be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// One of the list.
    Listed(Anime),
    /// One the list does not have.
    Known {
        choice: AnimeChoice,
        poster: Option<String>,
    },
}

impl Found {
    pub fn title(&self) -> &str {
        match self {
            Self::Listed(anime) => &anime.entry.title,
            Self::Known { choice, .. } => &choice.title,
        }
    }

    /// What tells it from the others found.
    pub fn key(&self) -> String {
        match self {
            Self::Listed(anime) => format!("listed-{}", anime.entry.id),
            Self::Known { choice, .. } => format!(
                "known-{}-{}-{}",
                choice.mal_id.unwrap_or_default(),
                choice.anilist_id.unwrap_or_default(),
                choice.anidb_id.unwrap_or_default(),
            ),
        }
    }
}

/// One search field's answers.
pub struct Finder {
    list: Entity<Watchlist>,
    teto: Entity<Teto>,
    query: String,
    known: Vec<Known>,
    found: Rc<Vec<Found>>,
    /// Whether the database is still being searched for the query.
    searching: bool,
    /// Whether the query waits for the database to be read.
    waiting: bool,
    _search: Task<()>,
}

impl Finder {
    pub fn new(list: Entity<Watchlist>, teto: Entity<Teto>, cx: &mut Context<Self>) -> Self {
        cx.observe(&list, |this, _, cx| this.gather(cx)).detach();
        // The offline database lands there once it was read.
        cx.observe(&teto, |this, _, cx| {
            if this.waiting {
                this.look(cx);
            }
        })
        .detach();
        Self {
            list,
            teto,
            query: String::new(),
            known: Vec::new(),
            found: Rc::default(),
            searching: false,
            waiting: false,
            _search: Task::ready(()),
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn found(&self) -> Rc<Vec<Found>> {
        self.found.clone()
    }

    pub fn is_searching(&self) -> bool {
        self.searching
    }

    /// Whether only the list is searched, since the offline database was not read yet.
    pub fn is_waiting(&self) -> bool {
        self.waiting
    }

    /// Searches for `query`, or for nothing when it is blank.
    pub fn ask(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim();
        if self.query == query {
            return;
        }
        self.query = query.to_owned();
        if query.is_empty() {
            self.known.clear();
        }
        self.look(cx);
        self.gather(cx);
        cx.notify();
    }

    /// Searches the database once the field has rested. What it found before stays until then.
    fn look(&mut self, cx: &mut Context<Self>) {
        self.searching = false;
        self.waiting = false;
        self._search = Task::ready(());
        if self.query.is_empty() {
            return;
        }
        let Some(search) = self.teto.read(cx).anime_finder(&self.query) else {
            self.waiting = true;
            return;
        };
        self.searching = true;
        self._search = cx.spawn(async move |this, cx| {
            let executor = cx.background_executor().clone();
            executor.timer(PAUSE).await;
            let known = executor.spawn(async move { search() }).await;
            let _ = this.update(cx, |this, cx| {
                this.known = known;
                this.searching = false;
                this.gather(cx);
                cx.notify();
            });
        });
    }

    fn gather(&mut self, cx: &mut Context<Self>) {
        let list = self.list.read(cx);
        let viewed = |entry: &Entry| list.viewed_at(entry);
        let found = gathered(&self.query, &list.entries(), &self.known, viewed);
        if found != *self.found {
            self.found = Rc::new(found);
            cx.notify();
        }
    }
}

/// The anime of the list whose title holds every word of `query`, by title, then those the
/// database knows under another title it found, then what it found that is not in the list.
fn gathered(
    query: &str,
    entries: &[Entry],
    known: &[Known],
    viewed: impl Fn(&Entry) -> Option<i64>,
) -> Vec<Found> {
    let query = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.is_empty() {
        return Vec::new();
    }
    let holds = |entry: &&Entry| {
        let title = entry.title.to_lowercase();
        words.iter().all(|word| title.contains(word))
    };
    let mut listed: Vec<&Entry> = entries.iter().filter(holds).collect();
    listed.sort_by_key(|entry| entry.title.to_lowercase());
    let mut others = Vec::new();
    for (choice, poster) in known {
        let ids = choice.ids();
        match entries.iter().find(|entry| entry.ids.same_anime(&ids)) {
            Some(entry) if listed.iter().any(|known| known.id == entry.id) => {}
            Some(entry) => listed.push(entry),
            None => others.push(Found::Known {
                choice: choice.clone(),
                poster: poster.clone(),
            }),
        }
    }
    listed
        .into_iter()
        .map(|entry| {
            Found::Listed(Anime {
                viewed: viewed(entry),
                entry: entry.clone(),
            })
        })
        .chain(others)
        .collect()
}

#[cfg(test)]
mod tests {
    use teto_core::domain::watchlist::AnimeIds;

    use super::*;

    fn entry(id: i64, title: &str, mal: u32) -> Entry {
        Entry {
            id,
            title: title.to_owned(),
            ids: AnimeIds {
                mal: Some(mal),
                ..AnimeIds::default()
            },
            ..Entry::default()
        }
    }

    fn known(title: &str, mal: u32) -> Known {
        let choice = AnimeChoice {
            title: title.to_owned(),
            kind: "TV".to_owned(),
            year: None,
            episodes: None,
            mal_id: Some(mal),
            anilist_id: None,
            anidb_id: None,
        };
        (choice, None)
    }

    #[test]
    fn the_list_comes_before_what_only_the_database_knows() {
        let entries = [
            entry(1, "Second Tale", 10),
            entry(2, "A Tale", 11),
            entry(3, "Another Name", 12),
            entry(4, "Unrelated", 13),
        ];
        // The third is known to the database under a title the query finds.
        let known = [known("A Tale", 11), known("Tale", 12), known("Tales", 14)];
        let found = gathered("tale", &entries, &known, |_| None);
        let keys: Vec<String> = found.iter().map(Found::key).collect();
        assert_eq!(keys, ["listed-2", "listed-1", "listed-3", "known-14-0-0"]);
    }

    #[test]
    fn nothing_typed_finds_nothing() {
        let entries = [entry(1, "Tale", 10)];
        assert!(gathered("  ", &entries, &[known("Tale", 10)], |_| None).is_empty());
    }
}
