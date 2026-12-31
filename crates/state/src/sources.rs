//! Where viewings come from, and how the ones of several sources live side by side.
//!
//! Jellyfin and every tracking site of the user feed the same path: a source yields a `Reading`,
//! `resolve_reading` runs it through the recognizer and the saved corrections, and `Viewings`
//! keeps what is live and the history of the session. Everything here is plain data (no gpui),
//! so the rules are tested without a window.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use teto_core::data::detection_cases::DetectionCases;
use teto_core::domain::file_name::{
    MediaKind, Refusal, media_kind, read_path, read_title, without_release,
};
use teto_core::domain::odb::OfflineDb;
use teto_core::domain::recognition::{
    DEFAULT_MIN_SIMILARITY, PlaybackContext, ResolvedEpisode, resolve_episode,
};
use teto_core::domain::relations::RelationsDb;
use teto_core::domain::resume::{Numbered, Place};
use teto_core::domain::scan::{ScanValues, Viewed};
use teto_core::domain::site::{
    CompiledSite, Extracted, PageAddress, Pattern, RuleError, RuleTarget, SiteError, SiteId,
    SiteRule, compile_rule, extract, same_page,
};
use teto_core::domain::spoken::Spoken;
use teto_core::platform::browsers::{BrowserScan, BrowserWindow, MediaSession, MediaState};
use teto_core::platform::players::OpenVideo;

use crate::detection::corrected;
use crate::teto::TetoNow;

/// How many readings in a row may be late before the time between them stops counting as watched.
const MISSED_READINGS: u32 = 3;

/// How many viewings the session's history keeps.
const HISTORY_LIMIT: usize = 50;

/// The Jellyfin source's name, a brand and so the same in every language.
const JELLYFIN_NAME: &str = "Jellyfin";

/// How close the title of any video at all has to be to an anime's to be taken for it. Jellyfin
/// and the tracking sites only show anime, so they are read with less.
const SURE: f64 = 0.85;

/// The very same title, but for how it is written.
const SAME: f64 = 0.999;

/// How many years apart the file and the anime it is taken for may be.
const YEARS_APART: i32 = 1;

/// Where a viewing was detected.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum DetectionSource {
    Jellyfin,
    /// One of the user's tracking sites, with the name it had then.
    Site {
        id: SiteId,
        name: String,
    },
    /// A media player of this computer.
    Player {
        name: String,
    },
}

impl DetectionSource {
    /// The name to show for the source.
    pub fn name(&self) -> &str {
        match self {
            Self::Jellyfin => JELLYFIN_NAME,
            Self::Site { name, .. } | Self::Player { name } => name,
        }
    }

    /// The tracking site it is, or `None` for Jellyfin and a player.
    pub(crate) fn site(&self) -> Option<SiteId> {
        match self {
            Self::Jellyfin | Self::Player { .. } => None,
            Self::Site { id, .. } => Some(*id),
        }
    }

    pub(crate) fn is_player(&self) -> bool {
        matches!(self, Self::Player { .. })
    }

    /// Whether both are the same place, whatever name a site has now.
    fn same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Site { id, .. }, Self::Site { id: other, .. }) => id == other,
            _ => self == other,
        }
    }
}

/// Whether a detected viewing is moving, as far as its source tells. A later one outranks an
/// earlier one when several viewings are live.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum PlayState {
    Paused,
    /// The page is open and its browser makes no sound.
    Silent,
    /// The page is open, but nothing said whether its video plays.
    Unknown,
    Playing,
}

/// One viewing with the source it was detected by.
#[derive(Clone, Debug, PartialEq)]
pub struct Seen {
    pub now: TetoNow,
    pub source: DetectionSource,
    pub state: PlayState,
    /// How long it was seen playing this session. A page that says nothing of its state counts
    /// as playing while it is open.
    pub watched: Duration,
    /// Whether it has been watched enough to count, as the settings of its source say. Once it
    /// counts, it keeps counting.
    pub counted: bool,
    /// The voices that are heard, when the source says it. They stay on this computer: `now`,
    /// which a session watched together and the Discord status read, knows nothing of them.
    pub spoken: Option<Spoken>,
    /// Where to find the episode again. It stays on this computer as well.
    pub(crate) place: Option<Place>,
}

impl PlayState {
    /// Whether the time spent in this state is time watched. A state nothing tells of counts,
    /// or a system that cannot hear the browser would never count anything.
    fn watching(self) -> bool {
        matches!(self, Self::Playing | Self::Unknown)
    }
}

impl Seen {
    /// A viewing as its source just read it, not yet measured.
    pub(crate) fn new(now: TetoNow, source: DetectionSource, state: PlayState) -> Self {
        Self {
            now,
            source,
            state,
            watched: Duration::ZERO,
            counted: false,
            spoken: None,
            place: None,
        }
    }

    /// The same, with the voices its source says are heard.
    pub(crate) fn spoken(self, spoken: Option<Spoken>) -> Self {
        Self { spoken, ..self }
    }

    /// The same, with where its source found it.
    pub(crate) fn placed(self, place: Option<Place>) -> Self {
        Self { place, ..self }
    }

    /// Carries over what `before`, the same viewing read earlier, had measured.
    fn follow(&mut self, before: &Self) {
        self.watched = before.watched;
        self.counted = before.counted;
        // A player says nothing of its track for a moment while it opens a file.
        self.spoken = self.spoken.or(before.spoken);
        if self.place.is_none() {
            self.place.clone_from(&before.place);
        }
        if self.now.poster_url.is_none() && self.now.anilist_id == before.now.anilist_id {
            self.now.poster_url = before.now.poster_url.clone();
        }
    }

    fn measure(&mut self, values: ScanValues) {
        self.counted |= values.counts(Viewed {
            progress: self.now.progress,
            duration_secs: self.now.duration_secs,
            watched: self.watched,
        });
    }

    /// Whether both are the same episode watched in the same place.
    fn same_viewing(&self, other: &Self) -> bool {
        self.source.same(&other.source)
            && self.now.series == other.now.series
            && self.now.season == other.now.season
            && self.now.episode == other.now.episode
            && self.now.user_name == other.now.user_name
    }
}

/// What a source read before anything is recognized.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Reading {
    pub series: String,
    pub episode_title: Option<String>,
    /// `None` when the source did not name a season.
    pub season: Option<u32>,
    pub episode: u32,
    pub is_movie: bool,
    pub progress: Option<f64>,
    pub duration_secs: Option<f64>,
    pub paused: bool,
    pub user_name: String,
    pub device_name: String,
    pub year: Option<i32>,
    pub anilist_id: Option<u32>,
    pub anidb_id: Option<u32>,
    /// Whether the source plays any video, so that nothing but its title says it is an anime.
    pub any_video: bool,
    /// The voices that are heard. Nothing is recognized by them.
    pub spoken: Option<Spoken>,
    /// Where to find it again. Nothing is recognized by it either.
    pub place: Option<Place>,
}

/// How many episodes are remembered so as not to be recognized at every reading.
const KNOWN: usize = 8;

/// The episodes recognized last, the newest first. Recognizing one goes through the whole
/// offline database, which is too much to do again at every poll while it is watched.
#[derive(Clone, Default)]
pub(crate) struct Known(Arc<Mutex<Vec<Recognized>>>);

/// What a reading was recognized as, and from what.
struct Recognized {
    reading: Reading,
    odb: Option<Arc<OfflineDb>>,
    relations: Option<Arc<RelationsDb>>,
    cases: Arc<DetectionCases>,
    now: TetoNow,
}

impl Known {
    /// What [`resolve_reading`] says of `reading`, remembered while nothing it was recognized
    /// from changes. How far the episode is and whether it is paused are always the reading's.
    pub(crate) fn recognize(
        &self,
        reading: Reading,
        odb: &Option<Arc<OfflineDb>>,
        relations: &Option<Arc<RelationsDb>>,
        cases: &Arc<DetectionCases>,
    ) -> TetoNow {
        let (progress, duration_secs) = (reading.progress, reading.duration_secs);
        let paused = reading.paused;
        // What changes from one reading to the next names no episode.
        let reading = Reading {
            progress: None,
            duration_secs: None,
            paused: false,
            spoken: None,
            place: None,
            ..reading
        };
        let mut known = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let same = |known: &&Recognized| {
            known.reading == reading
                && same_base(&known.odb, odb)
                && same_base(&known.relations, relations)
                && Arc::ptr_eq(&known.cases, cases)
        };
        let now = match known.iter().find(same) {
            Some(found) => found.now.clone(),
            None => {
                let (base, rules) = (odb.as_deref(), relations.as_deref());
                let now = resolve_reading(reading.clone(), base, rules, cases);
                let recognized = Recognized {
                    reading,
                    odb: odb.clone(),
                    relations: relations.clone(),
                    cases: cases.clone(),
                    now: now.clone(),
                };
                known.insert(0, recognized);
                known.truncate(KNOWN);
                now
            }
        };
        TetoNow {
            progress,
            duration_secs,
            paused,
            ..now
        }
    }
}

/// Whether a base is the very one something was recognized with.
fn same_base<T>(before: &Option<Arc<T>>, now: &Option<Arc<T>>) -> bool {
    match (before, now) {
        (Some(before), Some(now)) => Arc::ptr_eq(before, now),
        (None, None) => true,
        _ => false,
    }
}

/// Runs a reading through the recognizer, then through the corrections the user saved. Without
/// the offline database or the relations, only the ids the source gave are kept.
pub(crate) fn resolve_reading(
    reading: Reading,
    odb: Option<&OfflineDb>,
    relations: Option<&RelationsDb>,
    cases: &DetectionCases,
) -> TetoNow {
    let resolve = |series: &str, similarity: f64| {
        let (odb, relations) = odb.zip(relations)?;
        resolve_episode(
            odb,
            relations,
            series,
            reading.episode,
            PlaybackContext {
                season: reading.season.filter(|_| !reading.is_movie),
                year: reading.year,
                anilist_id: reading.anilist_id,
                anidb_id: reading.anidb_id,
                // It brings in anime whose series is called something else.
                episode_title: reading
                    .episode_title
                    .as_deref()
                    .filter(|_| !reading.any_video),
            },
            similarity,
        )
        .filter(|found| !reading.any_video || plausible(&reading, found))
    };
    let resolved = match reading.any_video {
        false => resolve(&reading.series, DEFAULT_MIN_SIMILARITY),
        // What a release added to the title is left out, for the very title of an anime only.
        true => resolve(&reading.series, SURE).or_else(|| {
            let shorter = without_release(&reading.series);
            shorter.iter().find_map(|series| resolve(series, SAME))
        }),
    };
    let (resolved_title, local_episode, mal_id, anilist_id, anidb_id) = match resolved {
        Some(found) => (
            Some(found.entry.title.clone()),
            Some(found.episode),
            found.mal_id,
            found.anilist_id,
            found.anidb_id,
        ),
        None => (None, None, None, reading.anilist_id, reading.anidb_id),
    };
    let guess = TetoNow {
        series: reading.series,
        episode_title: reading.episode_title,
        season: reading.season.unwrap_or(1),
        episode: reading.episode,
        is_movie: reading.is_movie,
        progress: reading.progress,
        paused: reading.paused,
        user_name: reading.user_name,
        device_name: reading.device_name,
        mal_id,
        anilist_id,
        anidb_id,
        resolved_title,
        local_episode,
        poster_url: None,
        duration_secs: reading.duration_secs,
        year: reading.year,
        jellyfin_anilist_id: reading.anilist_id,
        jellyfin_anidb_id: reading.anidb_id,
    };
    corrected(guess, cases, odb)
}

/// Whether a file may be the anime its title was found for: nothing it says of its year speaks
/// against it. A later season often has the year of its own.
fn plausible(reading: &Reading, found: &ResolvedEpisode<'_>) -> bool {
    let later = reading.season.is_some_and(|season| season > 1);
    let years = reading.year.zip(found.entry.year);
    later || years.is_none_or(|(file, anime)| (file - anime).abs() <= YEARS_APART)
}

/// What is open in a media player, by the name of its file, else by the one in the address it is
/// streamed from, else by its window's title. `None` for what is no episode and no film, and for a special: its number is not one of the series.
pub(crate) fn read_video(
    path: Option<&Path>,
    streamed: Option<&Path>,
    title: Option<&str>,
) -> Option<Reading> {
    let name = match path {
        Some(path) => read_path(path),
        // Many addresses name nothing: only a video's name is read there.
        None => match streamed.filter(|path| is_video(path)).map(read_path) {
            Some(Ok(name)) => Ok(name),
            refused => title.map_or_else(|| refused.unwrap_or(Err(Refusal::NoTitle)), read_title),
        },
    };
    let name = name.ok().filter(|name| name.season != Some(0))?;
    let spoken = said_by_names(path.or(streamed), title, &name.title);
    Some(Reading {
        series: name.title,
        episode_title: name.episode_title,
        season: name.season,
        episode: name.episode.filter(|episode| *episode > 0).unwrap_or(1),
        is_movie: name.movie,
        year: name.year,
        any_video: true,
        spoken,
        ..Reading::default()
    })
}

/// The user's own rules for mpv, ready to be used, in the order they are tried.
pub(crate) type MpvRules = Arc<[(RuleTarget, Pattern)]>;

/// `rules` made ready, or the first that cannot be used.
pub(crate) fn compiled(rules: &[SiteRule]) -> Result<MpvRules, SiteError> {
    let rules = rules.iter().enumerate().map(|(at, rule)| {
        let regex = compile_rule(&rule.pattern).map_err(|error| SiteError::Rule(at, error))?;
        Ok((rule.target, regex))
    });
    rules.collect()
}

/// What a media player has open: in mpv, by the first of the user's own `rules` that finds a
/// title, else by the names of the file and of the window.
pub(crate) fn read_open(video: &OpenVideo, rules: &MpvRules) -> Option<Reading> {
    let reading = read_names(video, rules)?;
    let place = video.program.clone().and_then(|program| {
        if let Some(path) = &video.path {
            let path = path.clone();
            return Some(Place::File { path, program });
        }
        let video = Numbered::new(&video.web.as_ref()?.0, reading.episode, None);
        Some(Place::Stream { video, program })
    });
    Some(Reading { place, ..reading })
}

fn read_names(video: &OpenVideo, rules: &MpvRules) -> Option<Reading> {
    let (path, streamed) = (video.path.as_deref(), video.streamed.as_deref());
    let title = video.title.as_deref();
    let ruled = rules.iter().filter(|_| video.is_mpv());
    let file = path.or(streamed).map(slashed);
    let mut ruled = ruled.filter_map(|(target, regex)| {
        let text = match target {
            RuleTarget::Title => title?,
            RuleTarget::Address => file.as_deref()?,
        };
        extract(regex, RuleTarget::Title, text, None)
    });
    let Some(found) = ruled.next() else {
        return read_video(path, streamed, title);
    };
    let spoken = said_by_names(path.or(streamed), title, &found.title);
    Some(Reading {
        series: found.title,
        season: found.season,
        episode: found.episode.unwrap_or(1),
        is_movie: found.episode.is_none(),
        any_video: true,
        spoken,
        ..Reading::default()
    })
}

/// The whole path of a file, written the same way on every system.
fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// How many folders above a file may tell the voices of what they hold.
const TELLING_FOLDERS: usize = 2;

/// The voices the name of a video says it has, else its folders, else the title of its window.
fn said_by_names(path: Option<&Path>, window: Option<&str>, series: &str) -> Option<Spoken> {
    let parts = path.into_iter().flat_map(Path::iter).rev();
    let parts = parts.take(1 + TELLING_FOLDERS);
    let names = parts.map(|part| part.to_string_lossy());
    names
        .chain(window.map(Into::into))
        .find_map(|name| Spoken::of_text(&name, series, &[]))
}

fn is_video(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    media_kind(&name) == Some(MediaKind::Video)
}

/// What is being watched on `site`, out of everything the browsers showed.
pub(crate) fn read_site(site: &CompiledSite, scan: &BrowserScan) -> Option<(Reading, PlayState)> {
    page_of(site, scan).map(|page| (page.reading, page.state))
}

/// A page of a tracking site, with what it can be controlled by.
pub(crate) struct Page<'a> {
    pub reading: Reading,
    pub state: PlayState,
    pub window: Option<&'a BrowserWindow>,
    pub media: Option<&'a MediaSession>,
    /// Whether nothing else the browsers showed could be this page's video.
    pub sure: bool,
}

/// The page of `site` that is being watched, out of everything the browsers showed. A window on the site
/// is read first. A video with no such window, as one playing in a background tab or on a
/// desktop that hides its windows, is found when its address is on the site or, with no address,
/// when its title names the site. One viewing per site: of the windows a playing one, else the one in
/// front, and a video without a window only when no window is on the site.
pub(crate) fn page_of<'a>(site: &CompiledSite, scan: &'a BrowserScan) -> Option<Page<'a>> {
    let windows = scan.windows.iter().filter_map(|window| {
        let (media, sure) = video_of(window, scan);
        let address = window
            .address
            .as_deref()
            .or_else(|| media.and_then(|media| media.address.as_deref()));
        if !site.holds(&window.title, address) {
            return None;
        }
        let (_, found) = site.read(&window.title, address)?;
        let video = media.map(|media| media.title.as_str());
        let spoken = said_by_page(site, &found.title, &window.title, address, video);
        // The browser gives its one place to another tab: the sound is that one's, and the video
        // of this page would have the place if it played.
        let elsewhere = media.is_none()
            && scan
                .media
                .iter()
                .any(|media| media.browser.as_ref() == Some(&window.browser));
        let audible = match elsewhere {
            true => Some(false),
            false => window.audible,
        };
        let (reading, state) = page_reading(found, &window.browser, media, audible);
        let place = window.address.as_deref().map(|address| Place::Page {
            page: site.numbered(&window.title, address),
            browser: window.browser.clone(),
        });
        Some(Page {
            reading: Reading {
                spoken,
                place,
                ..reading
            },
            state,
            window: Some(window),
            media,
            sure,
        })
    });
    let videos = scan.media.iter().filter_map(|media| {
        let address = media.address.as_deref();
        if !site.holds(&media.title, address) {
            return None;
        }
        let (_, found) = site.read(&media.title, address)?;
        let spoken = said_by_page(site, &found.title, &media.title, address, None);
        let (reading, state) = page_reading(found, "", Some(media), None);
        let twins = scan.media.iter().filter(|other| other.title == media.title);
        Some(Page {
            reading: Reading { spoken, ..reading },
            state,
            window: None,
            media: Some(media),
            sure: twins.count() == 1,
        })
    });
    // What the user looks at goes before what goes on in another tab.
    let state = |page: &Page<'a>| page.state;
    foremost(windows, state).or_else(|| foremost(videos, state))
}

/// The voices a page says it has: in its title, else in its address, else in the title of its
/// video. The name of the site is not one of its tags.
fn said_by_page(
    site: &CompiledSite,
    series: &str,
    title: &str,
    address: Option<&str>,
    video: Option<&str>,
) -> Option<Spoken> {
    let names = [site.site.name.as_str(), site.site.address.as_str()];
    let said = |text: &str| Spoken::of_text(text, series, &names);
    said(title)
        .or_else(|| Spoken::of_address(address?, series))
        .or_else(|| said(video?))
}

/// The video a window's page publishes, found by its title, and whether it can be no other one.
/// The browsers all publish in one place: a video that names another browser is not this one's.
pub(crate) fn video_of<'a>(
    window: &BrowserWindow,
    scan: &'a BrowserScan,
) -> (Option<&'a MediaSession>, bool) {
    let page = words(&window.title);
    let titled = |media: &&MediaSession| {
        let video = words(&media.title);
        let there = window.address.as_deref().zip(media.address.as_deref());
        there.is_some_and(|(page, video)| same_page(page, video))
            || !video.trim().is_empty() && (page.contains(&video) || video.contains(&page))
    };
    let named = |media: &&MediaSession| media.browser.as_ref() == Some(&window.browser);
    let nameless = |media: &&MediaSession| media.browser.is_none();
    let titled = || scan.media.iter().filter(titled);
    let mut own = titled().filter(named).peekable();
    if own.peek().is_some() {
        return (own.next(), own.next().is_none());
    }
    let mut own = titled().filter(nameless);
    (own.next(), own.next().is_none())
}

/// The words of a title, each between spaces. A player often names its video by its file: the
/// extension is left out, as is what stands between the words.
pub(crate) fn words(title: &str) -> String {
    let title = title.trim();
    let bare = title.rsplit_once('.').filter(|(name, end)| {
        let short = (2..=4).contains(&end.len()) && end.chars().all(char::is_alphanumeric);
        short && end.chars().any(char::is_alphabetic) && !name.trim().is_empty()
    });
    let title = bare.map_or(title, |(name, _)| name).to_lowercase();
    let words = title.split(|c: char| !c.is_alphanumeric());
    let words = words.filter(|word| !word.is_empty());
    words.fold(" ".to_owned(), |all, word| all + word + " ")
}

/// A page of the site as a reading. Its own video says best whether it plays; without one, a
/// browser that makes sound while the page is in front is taken to be playing it.
fn page_reading(
    found: Extracted,
    browser: &str,
    media: Option<&MediaSession>,
    audible: Option<bool>,
) -> (Reading, PlayState) {
    let state = match (media.map(|media| media.state), audible) {
        (Some(MediaState::Playing), _) => PlayState::Playing,
        (Some(MediaState::Paused), _) => PlayState::Paused,
        (None, Some(true)) => PlayState::Playing,
        (None, Some(false)) => PlayState::Silent,
        (None, None) => PlayState::Unknown,
    };
    let duration = media
        .and_then(|media| media.duration)
        .map(|duration| duration.as_secs_f64())
        .filter(|seconds| *seconds > 0.);
    let position = media
        .and_then(|media| media.position)
        .map(|position| position.as_secs_f64());
    let reading = Reading {
        series: found.title,
        season: found.season,
        episode: found.episode.filter(|episode| *episode > 0).unwrap_or(1),
        is_movie: found.episode.is_none(),
        progress: position
            .zip(duration)
            .map(|(position, duration)| (position / duration).clamp(0., 1.)),
        duration_secs: duration,
        paused: state == PlayState::Paused,
        device_name: browser.to_owned(),
        ..Reading::default()
    };
    (reading, state)
}

/// The first of the items whose state is the highest.
fn foremost<T>(items: impl Iterator<Item = T>, state: impl Fn(&T) -> PlayState) -> Option<T> {
    items.reduce(|best, next| match state(&next) > state(&best) {
        true => next,
        false => best,
    })
}

/// What is live on every source, and what the session saw.
#[derive(Default)]
pub(crate) struct Viewings {
    /// The latest started first.
    live: Vec<Seen>,
    history: Vec<Seen>,
}

impl Viewings {
    /// Takes `found` as everything live on the sources `covers` answers for: the others keep
    /// theirs. A viewing already live is updated where it stands, a new one goes first. `scan`
    /// gives the settings of a source, and `since` how long ago it was read before, which is
    /// what a viewing seen both times has been watched for.
    pub(crate) fn replace(
        &mut self,
        covers: impl Fn(&DetectionSource) -> bool,
        found: Vec<Seen>,
        scan: impl Fn(&DetectionSource) -> ScanValues,
        since: Duration,
    ) {
        self.live
            .retain(|seen| !covers(&seen.source) || found.iter().any(|new| new.same_viewing(seen)));
        for mut new in found {
            let known = self.history.iter().position(|seen| seen.same_viewing(&new));
            if let Some(at) = known {
                new.follow(&self.history[at]);
            }
            let values = scan(&new.source);
            match self.live.iter_mut().find(|seen| seen.same_viewing(&new)) {
                Some(live) => {
                    if live.state.watching() && new.state.watching() {
                        // A longer gap is the computer asleep, not someone watching.
                        new.watched += since.min(values.interval() * MISSED_READINGS);
                    }
                    new.measure(values);
                    if let Some(at) = known {
                        self.history[at] = new.clone();
                    }
                    *live = new;
                }
                None => {
                    new.measure(values);
                    if let Some(at) = known {
                        self.history.remove(at);
                    }
                    self.history.insert(0, new.clone());
                    self.history.truncate(HISTORY_LIMIT);
                    self.live.insert(0, new);
                }
            }
        }
    }

    /// The one viewing to show, and whether it is live: a playing one before one whose state is
    /// unknown before a paused one, then the latest of the session.
    pub(crate) fn shown(&self) -> Option<(&Seen, bool)> {
        self.live()
            .map(|seen| (seen, true))
            .or_else(|| self.history.first().map(|seen| (seen, false)))
    }

    /// The live viewing to show, if any.
    pub(crate) fn live(&self) -> Option<&Seen> {
        foremost(self.live.iter(), |seen| seen.state)
    }

    /// Every live viewing.
    pub(crate) fn all_live(&self) -> &[Seen] {
        &self.live
    }

    pub(crate) fn history(&self) -> &[Seen] {
        &self.history
    }

    /// Every viewing kept, live or past, for a change that reaches all of them.
    pub(crate) fn each_mut(&mut self) -> impl Iterator<Item = &mut Seen> {
        self.live.iter_mut().chain(self.history.iter_mut())
    }
}

/// What trying the rules of a site on a sample gave.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleTrial {
    /// The rule at this index cannot be used.
    Invalid(usize, RuleError),
    /// Every rule is valid and none reads the sample.
    NoMatch,
    /// The rule at this index reads the sample.
    Match(usize, Extracted),
}

/// Tries `rules` in order on `sample`, a window title or a page address: a sample shaped like an
/// address is given to the address rules, any other to the title rules.
pub fn try_rules(rules: &[SiteRule], sample: &str) -> RuleTrial {
    let sample = sample.trim();
    let address = PageAddress::parse(sample).map(|_| sample);
    let title = match address {
        Some(_) => "",
        None => sample,
    };
    trial(rules, |target, regex| {
        extract(regex, target, title, address)
    })
}

/// The same for mpv: a sample with folders is the path of a file, any other the title of a
/// window or the name of a file alone.
pub fn try_mpv_rules(rules: &[SiteRule], sample: &str) -> RuleTrial {
    let sample = slashed(Path::new(sample.trim()));
    let folders = sample.contains('/');
    trial(rules, |target, regex| {
        let fits = target == RuleTarget::Address || !folders;
        fits.then(|| extract(regex, RuleTarget::Title, &sample, None))?
    })
}

fn trial(
    rules: &[SiteRule],
    read_by: impl Fn(RuleTarget, &Pattern) -> Option<Extracted>,
) -> RuleTrial {
    let mut read = None;
    for (index, rule) in rules.iter().enumerate() {
        let regex = match compile_rule(&rule.pattern) {
            Ok(regex) => regex,
            Err(error) => return RuleTrial::Invalid(index, error),
        };
        if read.is_none() {
            read = read_by(rule.target, &regex).map(|found| (index, found));
        }
    }
    match read {
        Some((index, found)) => RuleTrial::Match(index, found),
        None => RuleTrial::NoMatch,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use teto_core::domain::odb::OdbEntry;
    use teto_core::domain::site::TrackingSite;
    use teto_core::platform::players::Abilities;

    const RULE: &str = r"^(?<title>.+?) S(?<season>\d+) E(?<episode>\d+)";

    fn site() -> CompiledSite {
        CompiledSite::new(TrackingSite {
            id: SiteId(7),
            name: "Example".to_owned(),
            address: "example.com".to_owned(),
            enabled: true,
            rules: vec![SiteRule {
                target: RuleTarget::Title,
                pattern: RULE.to_owned(),
            }],
        })
        .expect("valid site")
    }

    #[test]
    fn the_tab_in_front_goes_before_the_one_that_plays_behind() {
        let mut shown = window("Some Show S1 E4", Some("https://example.com/4"));
        shown.audible = Some(true);
        let mut behind = media("Some Show S1 E9 - Example", MediaState::Playing);
        behind.browser = Some("Browser".to_owned());
        let both = scan(vec![shown], vec![behind.clone()]);
        let page = page_of(&site(), &both).expect("the tab in front");
        assert_eq!((page.reading.episode, page.state), (4, PlayState::Silent));
        assert!(
            page.media.is_none(),
            "the sound and the video are the other tab's"
        );
        // Without a page of the site in front, what plays is what is watched.
        let elsewhere = window("Something else", Some("https://elsewhere.net/"));
        let alone = scan(vec![elsewhere], vec![behind]);
        let page = page_of(&site(), &alone).expect("the tab behind");
        assert_eq!((page.reading.episode, page.state), (9, PlayState::Playing));
    }

    #[test]
    fn the_voices_are_read_in_the_title_then_in_the_address() {
        use teto_core::domain::spoken::Language;
        let spoken = |title: &str, address: &str| {
            let scan = scan(vec![window(title, Some(address))], Vec::new());
            page_of(&site(), &scan).expect("a page").reading.spoken
        };
        let french = Some(Spoken::In(Language::French));
        let page = "https://example.com/some-show-04";
        assert_eq!(spoken("Some Show S1 E4 VF - Example", page), french);
        assert_eq!(
            spoken("Some Show S1 E4 - Example", &format!("{page}-vf")),
            french
        );
        assert_eq!(
            spoken("Some Show S1 E4 VOSTFR - Example", &format!("{page}-vf")),
            Some(Spoken::Original)
        );
        assert_eq!(spoken("Some Show S1 E4 - Example", page), None);

        let file = |path: &str| read_video(Some(Path::new(path)), None, None)?.spoken;
        assert_eq!(file("/v/Some Show VF/Some Show - 05.mkv"), french);
        assert_eq!(file("/v/French/French - 05.mkv"), None);
    }

    #[test]
    fn a_video_named_by_its_file_is_still_the_one_of_its_page() {
        let page = "Some Show (2026) (VF) - Some Show (2026) - 02 VF - 02 - Example";
        let found = |title: &str| {
            let scan = scan(
                vec![window(page, Some("https://example.com/a/some-show-02"))],
                vec![media(title, MediaState::Paused)],
            );
            let (video, sure) = video_of(&scan.windows[0], &scan);
            video.is_some() && sure
        };
        for title in [
            page,
            "Some Show (2026) - 02 VF.mp4",
            "Some.Show.2026.02.VF.mkv",
        ] {
            assert!(found(title), "{title}");
        }
        for title in [
            "",
            " ",
            ".mp4",
            "Some Show (2026) - 03 VF.mp4",
            "Other",
            "Some Sho",
        ] {
            assert!(!found(title), "{title}");
        }
    }

    #[test]
    fn a_remembered_episode_keeps_time_and_follows_a_correction() {
        use teto_core::data::detection_cases::{DetectionCase, ExpectedIds, VERDICT_WRONG};

        let anime = |title: &str, id| OdbEntry {
            mal_id: Some(id),
            anilist_id: None,
            anidb_id: None,
            title: title.to_owned(),
            synonyms: Vec::new(),
            kind: "TV".to_owned(),
            episodes: Some(12),
            year: Some(2020),
            season: None,
            related: Vec::new(),
        };
        let bases = vec![anime("Quartz Harbor", 1), anime("Another Shore", 2)];
        let odb = Some(Arc::new(OfflineDb::from_entries(bases)));
        let relations = Some(Arc::new(RelationsDb::parse("")));
        let mut cases = Arc::new(DetectionCases::default());
        let known = Known::default();
        let at = |progress, paused| Reading {
            series: "Quartz Harbor".to_owned(),
            season: Some(1),
            episode: 3,
            progress: Some(progress),
            paused,
            ..Reading::default()
        };
        let first = known.recognize(at(0.1, false), &odb, &relations, &cases);
        let later = known.recognize(at(0.5, true), &odb, &relations, &cases);
        assert_eq!((first.mal_id, later.mal_id), (Some(1), Some(1)));
        assert_eq!((later.progress, later.paused), (Some(0.5), true));
        assert_eq!(known.0.lock().expect("known").len(), 1);

        Arc::make_mut(&mut cases).record(DetectionCase {
            key: teto_core::data::detection_cases::case_key("Quartz Harbor", 1, 3, false),
            series: "Quartz Harbor".to_owned(),
            season: 1,
            episode: 3,
            kind: "episode".to_owned(),
            year: None,
            episode_title: None,
            jellyfin_anilist_id: None,
            jellyfin_anidb_id: None,
            retained: Default::default(),
            verdict: VERDICT_WRONG.to_owned(),
            expected: ExpectedIds {
                mal_id: Some(2),
                ..ExpectedIds::default()
            },
            labeled_at_unix: 1,
        });
        let corrected = known.recognize(at(0.6, false), &odb, &relations, &cases);
        assert_eq!(corrected.mal_id, Some(2));
    }

    fn window(title: &str, address: Option<&str>) -> BrowserWindow {
        BrowserWindow {
            title: title.to_owned(),
            address: address.map(str::to_owned),
            browser: "Browser".to_owned(),
            ..BrowserWindow::default()
        }
    }

    fn media(title: &str, state: MediaState) -> MediaSession {
        MediaSession {
            title: title.to_owned(),
            address: None,
            state,
            position: Some(Duration::from_secs(300)),
            duration: Some(Duration::from_secs(1200)),
            told: None,
            app: String::new(),
            browser: None,
            can: Abilities::default(),
        }
    }

    fn scan(windows: Vec<BrowserWindow>, media: Vec<MediaSession>) -> BrowserScan {
        BrowserScan {
            windows,
            media,
            ..BrowserScan::default()
        }
    }

    fn seen(source: DetectionSource, series: &str, episode: u32, state: PlayState) -> Seen {
        let reading = Reading {
            series: series.to_owned(),
            episode,
            ..Reading::default()
        };
        let now = resolve_reading(reading, None, None, &DetectionCases::default());
        Seen::new(now, source, state)
    }

    /// Files `found` as everything live on `covers`, ten seconds after the last reading.
    fn file(viewings: &mut Viewings, covers: impl Fn(&DetectionSource) -> bool, found: Vec<Seen>) {
        let values = ScanValues {
            poll_secs: 10,
            min_percent: 0,
            min_minutes: 1,
            ..ScanValues::default()
        };
        viewings.replace(covers, found, |_| values, Duration::from_secs(10));
    }

    fn on_any_site(source: &DetectionSource) -> bool {
        source.site().is_some()
    }

    fn on_site() -> DetectionSource {
        DetectionSource::Site {
            id: SiteId(7),
            name: "Example".to_owned(),
        }
    }

    #[test]
    fn a_page_of_the_site_is_read_with_the_state_of_its_own_video() {
        let scan = scan(
            vec![
                window("Other S1 E9", Some("https://elsewhere.net/a")),
                window("Some Show S2 E3 and 1 more page", Some("example.com/w")),
            ],
            vec![
                media("Some music", MediaState::Playing),
                media("Some Show S2 E3", MediaState::Paused),
            ],
        );
        let (reading, state) = read_site(&site(), &scan).expect("read");
        assert_eq!(reading.series, "Some Show");
        assert_eq!((reading.season, reading.episode), (Some(2), 3));
        assert_eq!(state, PlayState::Paused);
        assert_eq!(reading.progress, Some(0.25));
        assert_eq!(reading.device_name, "Browser");
    }

    #[test]
    fn a_page_with_no_video_session_is_seen_with_an_unknown_state() {
        let scan = scan(
            vec![window("Some Show S1 E1", Some("example.com"))],
            vec![media("Some music", MediaState::Playing)],
        );
        let (reading, state) = read_site(&site(), &scan).expect("read");
        assert_eq!(state, PlayState::Unknown);
        assert_eq!(reading.progress, None);
    }

    #[test]
    fn the_sound_of_the_browser_tells_when_the_video_does_not() {
        let state = |audible: Option<bool>, media: Vec<MediaSession>| {
            let mut page = window("Some Show S1 E1", Some("example.com"));
            page.audible = audible;
            read_site(&site(), &scan(vec![page], media))
                .expect("read")
                .1
        };
        let paused = || vec![media("Some Show S1 E1", MediaState::Paused)];
        assert_eq!(state(Some(true), Vec::new()), PlayState::Playing);
        assert_eq!(state(Some(false), Vec::new()), PlayState::Silent);
        // The sound is the whole browser's: a video known to be paused is not what is heard.
        assert_eq!(state(Some(true), paused()), PlayState::Paused);
    }

    #[test]
    fn a_video_without_a_window_needs_its_address_or_its_title_to_name_the_site() {
        let read = |title: &str, address: Option<&str>| {
            let mut video = media(title, MediaState::Playing);
            video.address = address.map(str::to_owned);
            let scan = scan(vec![window("Mail", Some("mail.net"))], vec![video]);
            read_site(&site(), &scan).is_some()
        };
        assert!(read("Some Show S1 E1 - Example", None));
        assert!(read("Some Show S1 E1", Some("https://example.com/w")));
        assert!(!read("Some Show S1 E1", None));
        assert!(!read("Some Show S1 E1 - Example", Some("other.net")));
    }

    #[test]
    fn a_site_reading_is_recognized_like_a_jellyfin_one() {
        let odb = OfflineDb::from_entries(vec![OdbEntry {
            mal_id: Some(10),
            anilist_id: Some(20),
            anidb_id: Some(30),
            title: "Some Show".to_owned(),
            synonyms: Vec::new(),
            kind: "TV".to_owned(),
            episodes: Some(12),
            year: Some(2020),
            season: None,
            related: Vec::new(),
        }]);
        let scan = scan(
            vec![window("Some Show S1 E3", Some("example.com"))],
            Vec::new(),
        );
        let (reading, _) = read_site(&site(), &scan).expect("read");
        let now = resolve_reading(
            reading,
            Some(&odb),
            Some(&RelationsDb::parse("")),
            &DetectionCases::default(),
        );
        assert_eq!(now.mal_id, Some(10));
        assert_eq!(now.resolved_title.as_deref(), Some("Some Show"));
    }

    #[test]
    fn sources_do_not_erase_each_other_and_playing_wins() {
        let jellyfin = |source: &DetectionSource| *source == DetectionSource::Jellyfin;
        let shown = |viewings: &Viewings| {
            let (seen, live) = viewings.shown().expect("shown");
            (seen.now.series.clone(), live)
        };
        let mut viewings = Viewings::default();
        file(
            &mut viewings,
            jellyfin,
            vec![seen(DetectionSource::Jellyfin, "A", 1, PlayState::Playing)],
        );
        file(
            &mut viewings,
            on_any_site,
            vec![seen(on_site(), "B", 1, PlayState::Unknown)],
        );
        assert_eq!(shown(&viewings), ("A".to_owned(), true));

        // An empty answer from one source leaves the other's viewing live.
        file(&mut viewings, jellyfin, Vec::new());
        assert_eq!(shown(&viewings), ("B".to_owned(), true));

        file(&mut viewings, on_any_site, Vec::new());
        assert_eq!(shown(&viewings), ("B".to_owned(), false));
        assert_eq!(viewings.history().len(), 2);
    }

    #[test]
    fn the_history_keeps_one_entry_per_viewing_and_follows_its_progress() {
        let mut viewings = Viewings::default();
        for progress in [0.1, 0.2] {
            let mut playing = seen(on_site(), "A", 1, PlayState::Playing);
            playing.now.progress = Some(progress);
            file(&mut viewings, on_any_site, vec![playing]);
        }
        file(
            &mut viewings,
            on_any_site,
            vec![seen(on_site(), "A", 2, PlayState::Playing)],
        );
        let kept: Vec<_> = viewings
            .history()
            .iter()
            .map(|seen| (seen.now.episode, seen.now.progress))
            .collect();
        assert_eq!(kept, [(2, None), (1, Some(0.2))]);
    }

    #[test]
    fn a_viewing_counts_once_it_was_watched_long_enough_and_pauses_do_not_add() {
        let mut viewings = Viewings::default();
        let mut read = |state: PlayState| {
            let found = vec![seen(on_site(), "A", 1, state)];
            file(&mut viewings, on_any_site, found);
            let seen = viewings.live().expect("live");
            (seen.watched.as_secs(), seen.counted)
        };
        assert_eq!(read(PlayState::Unknown), (0, false));
        for tens in 1..=5 {
            assert_eq!(read(PlayState::Playing), (tens * 10, false));
        }
        assert_eq!(read(PlayState::Silent), (50, false));
        assert_eq!(read(PlayState::Paused), (50, false));
        assert_eq!(read(PlayState::Playing), (50, false));
        assert_eq!(read(PlayState::Playing), (60, true));

        // Leaving and coming back in the session keeps both.
        file(&mut viewings, on_any_site, Vec::new());
        let found = vec![seen(on_site(), "A", 1, PlayState::Paused)];
        file(&mut viewings, on_any_site, found);
        let seen = viewings.live().expect("live");
        assert_eq!((seen.watched.as_secs(), seen.counted), (60, true));
    }

    #[test]
    fn a_trial_checks_every_rule_and_reports_the_first_that_reads() {
        let title = |pattern: &str| SiteRule {
            target: RuleTarget::Title,
            pattern: pattern.to_owned(),
        };
        let rules = [title("^nothing (?<title>x)$"), title(RULE)];
        assert!(matches!(
            try_rules(&rules, "Some Show S1 E2 - Example"),
            RuleTrial::Match(1, found) if found.title == "Some Show" && found.episode == Some(2)
        ));
        assert_eq!(try_rules(&rules, "Home"), RuleTrial::NoMatch);
        // A broken rule is reported even when an earlier one reads the sample.
        assert!(matches!(
            try_rules(&[title(RULE), title("(")], "Some Show S1 E2"),
            RuleTrial::Invalid(1, _)
        ));
        let address = [SiteRule {
            target: RuleTarget::Address,
            pattern: r"/(?<title>[a-z-]+)-(?<episode>\d+)$".to_owned(),
        }];
        assert!(matches!(
            try_rules(&address, "https://example.com/some-show-4"),
            RuleTrial::Match(0, found) if found.title == "some show" && found.episode == Some(4)
        ));
    }

    /// To run by hand on real names, one path or address a line in `TETO_TEST_NAMES`, with the
    /// databases of the folder `TETO_TEST_BASE`.
    #[test]
    #[ignore = "reads files given by hand"]
    fn what_real_names_are_recognized_as() {
        let var = |name| std::env::var(name).expect(name);
        let base = std::path::PathBuf::from(var("TETO_TEST_BASE"));
        let odb = std::fs::read(base.join("odb/odb.json")).expect("the offline database");
        let odb = OfflineDb::from_json_slice(&odb).expect("read");
        let rules = std::fs::read_to_string(base.join("relations/anime-relations.txt"));
        let relations = RelationsDb::parse(&rules.expect("the relations"));
        for line in std::fs::read_to_string(var("TETO_TEST_NAMES"))
            .expect("names")
            .lines()
        {
            let path = teto_core::domain::site::percent_decoded(line);
            let path = path.split_once("://").map_or(&*path, |(_, rest)| {
                rest.split_once('/').map_or(rest, |(_, path)| path)
            });
            let Some(reading) = read_video(Some(Path::new(path)), None, None) else {
                println!("NOT READ | {path}");
                continue;
            };
            let read = format!(
                "{} | {:?} | {}",
                reading.series, reading.season, reading.episode
            );
            let now = resolve_reading(
                reading,
                Some(&odb),
                Some(&relations),
                &DetectionCases::default(),
            );
            let found = now.resolved_title.zip(now.local_episode);
            println!("{read} => {found:?} mal {:?}", now.mal_id);
        }
    }
}
