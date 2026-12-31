//! The voice actors of the anime on show, for the right panel. They come from Anime News Network
//! and AniList's public data, asked only while the panel is open and once per anime, in every
//! language at once.
//!
//! The language shown is the one of the episode watched, else the original one of the anime, and
//! the panel offers these two alone. The languages of the app and of the user never count
//! (`docs/anime-pages.md`).

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{Context, Entity, Task};
use teto_core::domain::cast::Cast as Everyone;
use teto_core::domain::spoken::{Language, Spoken};
use teto_core::domain::watchlist::{AnimeIds, Entry};

use crate::teto::Teto;

/// The anime whose voice actors the panel shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cast {
    pub title: String,
    anilist: Option<u32>,
    mal: Option<u32>,
}

/// The AniList id of an anime and its MyAnimeList one.
type CastKey = (Option<u32>, Option<u32>);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VoicesState {
    /// There is no anime to show the voice actors of.
    Idle,
    Loading,
    /// The cast in every language, empty when none is known, or not even the anime.
    Ready(Rc<Everyone>),
    Failed,
}

/// Which voices of a cast are shown, and the others there are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Casting {
    pub language: Language,
    pub original: Language,
    /// What can be chosen: the original language, and the one watched when it is another.
    pub offered: Vec<Language>,
    /// The language watched, when no voice is known in it and the original ones take
    /// their place.
    pub missing: Option<Language>,
}

impl Casting {
    /// What to show of `cast` for an episode heard in `spoken`, unless the user `picked` a
    /// language.
    fn of(cast: &Everyone, spoken: Option<Spoken>, picked: Option<Language>) -> Self {
        let original = cast.original;
        let watched = spoken.unwrap_or(Spoken::Original).language(original);
        let missing = watched != original && cast.of(watched).next().is_none();
        let missing = missing.then_some(watched);
        let mut offered = vec![original];
        if watched != original && missing.is_none() {
            offered.push(watched);
        }
        let language = picked
            .filter(|language| offered.contains(language))
            .unwrap_or(match missing {
                Some(_) => original,
                None => watched,
            });
        Self {
            language,
            original,
            offered,
            missing: missing.filter(|_| picked.is_none()),
        }
    }
}

/// The voice actors of what is watched now, and of nothing once it is over. The user can choose
/// another anime, which holds until something else is detected or the panel closes, and another
/// language, which holds until another anime or another language is.
pub struct Voices {
    teto: Entity<Teto>,
    wanted: bool,
    detected: Option<Cast>,
    /// The voices heard in what was detected.
    spoken: Option<Spoken>,
    chosen: Option<Cast>,
    picked: Option<Language>,
    shown: Option<Cast>,
    state: VoicesState,
    known: HashMap<CastKey, Rc<Everyone>>,
    /// Whether the offline database, which finds the dubs, was there for the cast on show.
    based: bool,
    _load: Task<()>,
}

impl Cast {
    /// The page with the cast of the anime on MyAnimeList, else its page on AniList.
    pub fn page(&self) -> Option<String> {
        let mal = |id| format!("https://myanimelist.net/anime/{id}/_/characters");
        let anilist = |id| format!("https://anilist.co/anime/{id}");
        self.mal.map(mal).or_else(|| self.anilist.map(anilist))
    }

    fn new(title: &str, ids: &AnimeIds) -> Self {
        Self {
            title: title.to_owned(),
            anilist: ids.anilist,
            mal: ids.mal,
        }
    }

    fn key(&self) -> CastKey {
        (self.anilist, self.mal)
    }

    /// Whether both are the same anime, whatever title and ids each was given.
    fn same(&self, other: &Self) -> bool {
        let shared = |one: Option<u32>, other: Option<u32>| one.is_some() && one == other;
        self == other || shared(self.anilist, other.anilist) || shared(self.mal, other.mal)
    }
}

impl Voices {
    pub fn new(teto: Entity<Teto>, cx: &mut Context<Self>) -> Self {
        cx.observe(&teto, |this, _, cx| this.follow(cx)).detach();
        Self {
            teto,
            wanted: false,
            detected: None,
            spoken: None,
            chosen: None,
            picked: None,
            shown: None,
            state: VoicesState::Idle,
            known: HashMap::new(),
            based: false,
            _load: Task::ready(()),
        }
    }

    pub fn state(&self) -> &VoicesState {
        &self.state
    }

    pub fn shown(&self) -> Option<&Cast> {
        self.shown.as_ref()
    }

    /// Which of the voices to show, once they are known. An anime that is not the one detected is
    /// heard in no language, so its original voices are.
    pub fn casting(&self) -> Option<Casting> {
        let VoicesState::Ready(cast) = &self.state else {
            return None;
        };
        let watched = self.shown.as_ref().zip(self.detected.as_ref());
        let spoken = watched
            .filter(|(shown, detected)| shown.same(detected))
            .and(self.spoken);
        Some(Casting::of(cast, spoken, self.picked))
    }

    /// Shows the voices of another language. Nothing is asked: they are all known already.
    pub fn pick(&mut self, language: Language, cx: &mut Context<Self>) {
        self.picked = Some(language);
        cx.notify();
    }

    /// Says whether the panel is open. Nothing is asked while it is not.
    pub fn want(&mut self, wanted: bool, cx: &mut Context<Self>) {
        if self.wanted != wanted {
            self.wanted = wanted;
            if !wanted {
                self.chosen = None;
            }
            self.follow(cx);
        }
    }

    /// Shows the voice actors of `entry`.
    pub fn choose(&mut self, entry: &Entry, cx: &mut Context<Self>) {
        self.chosen = Some(Cast::new(&entry.title, &entry.ids));
        self.follow(cx);
    }

    /// Asks again after a failure.
    pub fn retry(&mut self, cx: &mut Context<Self>) {
        self.shown = None;
        self.follow(cx);
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let seen = self.teto.read(cx).watched();
        let spoken = seen.and_then(|seen| seen.spoken);
        let detected = seen.map(|seen| {
            let now = &seen.now;
            let title = now.resolved_title.as_ref().unwrap_or(&now.series);
            let ids = AnimeIds {
                mal: now.mal_id,
                anilist: now.anilist_id,
                ..AnimeIds::default()
            };
            Cast::new(title, &ids)
        });
        if detected != self.detected {
            if detected.is_some() {
                self.chosen = None;
            }
            self.detected = detected;
        }
        if spoken != self.spoken {
            self.spoken = spoken;
            self.picked = None;
            cx.notify();
        }
        if !self.wanted {
            return;
        }
        let cast = self.chosen.clone().or_else(|| self.detected.clone());
        let based = self.teto.read(cx).odb_ready();
        if cast == self.shown && (self.based || !based) {
            return;
        }
        self.based = based;
        self.shown = cast.clone();
        self.picked = None;
        self._load = Task::ready(());
        self.state = match cast {
            None => VoicesState::Idle,
            Some(cast) if cast.key() == (None, None) => VoicesState::Ready(Rc::new(Everyone {
                original: Language::Japanese,
                actors: Vec::new(),
                characters: Vec::new(),
                dubs_page: None,
            })),
            Some(cast) => match self.known.get(&cast.key()) {
                Some(known) => VoicesState::Ready(known.clone()),
                None => {
                    self.load(cast, cx);
                    VoicesState::Loading
                }
            },
        };
        cx.notify();
    }

    fn load(&mut self, cast: Cast, cx: &mut Context<Self>) {
        let (anilist, mal) = cast.key();
        let ids = AnimeIds {
            mal,
            anilist,
            ..AnimeIds::default()
        };
        let look = self.teto.read(cx).cast_reader();
        self._load = cx.spawn(async move |this, cx| {
            let answer = cx
                .background_executor()
                .spawn(async move { look(&ids) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.state = match answer {
                    Ok(everyone) => {
                        let everyone = Rc::new(everyone);
                        if this.based {
                            this.known.insert(cast.key(), everyone.clone());
                        }
                        VoicesState::Ready(everyone)
                    }
                    Err(error) => {
                        log::warn!("voices: AniList did not answer ({error})");
                        VoicesState::Failed
                    }
                };
                cx.notify();
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use teto_core::domain::cast::VoiceActor;

    use super::*;

    fn cast(original: Language, voices: &[Language]) -> Everyone {
        let actors = voices.iter().zip(1..).map(|(language, id)| VoiceActor {
            id,
            name: format!("V{id}"),
            language: Some(*language),
            portrait: None,
            characters: Vec::new(),
            page: String::new(),
        });
        Everyone {
            original,
            actors: actors.collect(),
            characters: Vec::new(),
            dubs_page: None,
        }
    }

    #[test]
    fn only_the_voices_of_the_episode_and_the_original_ones_are_offered() {
        use Language::*;
        let cast = cast(Chinese, &[Japanese, Japanese, French, Chinese, English]);
        let casting = |spoken, picked| Casting::of(&cast, spoken, picked);
        for spoken in [None, Some(Spoken::Original), Some(Spoken::In(Chinese))] {
            let shown = casting(spoken, None);
            assert_eq!((shown.language, shown.missing), (Chinese, None));
            assert_eq!(shown.offered, [Chinese]);
            assert_eq!(casting(spoken, Some(French)).language, Chinese);
        }
        let dubbed = casting(Some(Spoken::In(French)), None);
        assert_eq!((dubbed.language, dubbed.missing), (French, None));
        assert_eq!(dubbed.offered, [Chinese, French]);
        assert_eq!(
            casting(Some(Spoken::In(French)), Some(Chinese)).language,
            Chinese
        );
    }

    #[test]
    fn a_dub_nobody_is_known_of_leaves_the_original_voices() {
        use Language::*;
        let cast = cast(Japanese, &[Japanese]);
        let shown = Casting::of(&cast, Some(Spoken::In(German)), None);
        assert_eq!((shown.language, shown.missing), (Japanese, Some(German)));
        assert_eq!(shown.offered, [Japanese]);
        // Once the user chose, there is nothing left to say about it.
        let picked = Casting::of(&cast, Some(Spoken::In(German)), Some(Japanese));
        assert_eq!(picked.missing, None);
    }
}
