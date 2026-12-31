//! The pages of the user's tracking sites as something they watch and control: their video through
//! the media controls of the system, and the episode beside theirs by the address of the page.
//!
//! A page is told something only while its own site says it is one of theirs, and nothing else
//! could be its video. Nothing is ever pressed in the page itself: a video that has to be started
//! there is started by the user.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use teto_core::domain::site::{CompiledSite, same_page};
use teto_core::platform::browsers::{
    BrowserScan, BrowserScanner, BrowserWindow, MediaSession, MediaState, ScanError,
};
use teto_core::platform::players::{Order, OrderError};
use teto_core::together::{Able, Command, Way};

use crate::sources::{Reading, page_of};

/// Shorter than any episode: what plays is an advertisement before it.
const EPISODE: Duration = Duration::from_secs(60);
/// How many times shorter than the longest video of its page an advertisement is, at least.
const CUT: u32 = 2;
/// How many pages are remembered.
const PAGES: usize = 64;
/// What is remembered of the pages, by their title.
#[derive(Default)]
pub(crate) struct Memory {
    pages: HashMap<String, Remembered>,
    /// The page opened last, and when. What a browser said of its video before that is of the
    /// page before: one may go on saying that it plays.
    opened: Option<(String, Instant)>,
}

impl Memory {
    /// Whether what `media` says is said by the page of that address, not by the one before.
    fn is_its_own(&self, address: Option<&str>, media: &MediaSession) -> bool {
        let Some((opened, at)) = &self.opened else {
            return true;
        };
        !address.is_some_and(|address| same_page(address, opened))
            || media.told.is_none_or(|told| told <= at.elapsed())
    }
}

#[derive(Clone, Copy, Default)]
struct Remembered {
    /// The longest video it showed, and where that one was last.
    longest: Duration,
    position: Duration,
}

pub(crate) type PageMemory = Arc<Mutex<Memory>>;

/// What reads the browsers and gives them orders, all blocking.
pub(crate) trait Browsers: Send + Sync {
    fn scan(&self) -> Result<BrowserScan, ScanError>;
    fn order(&self, video: &MediaSession, order: Order) -> Result<(), OrderError>;
    /// Shows another page in the tab of `window`.
    fn go(&self, window: &BrowserWindow, to: &str) -> Result<(), OrderError>;
    /// Shows a page in a tab of its own, in place of the one of `window` where it can.
    fn open(&self, window: Option<&BrowserWindow>, to: &str) -> Result<(), OrderError>;
}

impl Browsers for BrowserScanner {
    fn scan(&self) -> Result<BrowserScan, ScanError> {
        Self::scan(self)
    }

    fn order(&self, video: &MediaSession, order: Order) -> Result<(), OrderError> {
        Self::order(self, video, order)
    }

    fn go(&self, window: &BrowserWindow, to: &str) -> Result<(), OrderError> {
        Self::go(self, window, to)
    }

    fn open(&self, window: Option<&BrowserWindow>, to: &str) -> Result<(), OrderError> {
        Self::open(self, window, to)
    }
}

/// The pages the user watches on their tracking sites.
#[derive(Clone)]
pub(crate) struct OwnPages {
    pub browsers: Arc<dyn Browsers>,
    pub sites: Vec<Arc<CompiledSite>>,
    pub memory: PageMemory,
}

/// A page and its video, as they were read.
pub(crate) struct OpenPage {
    site: Arc<CompiledSite>,
    window: Option<BrowserWindow>,
    /// `None` when the browser publishes nothing of it.
    media: Option<MediaSession>,
}

impl OpenPage {
    fn title(&self) -> Option<&str> {
        let shown = self.window.as_ref().map(|window| &window.title);
        shown
            .or_else(|| self.media.as_ref().map(|media| &media.title))
            .map(String::as_str)
    }

    /// The address its window shows, or else the one its video is published with.
    pub fn address(&self) -> Option<&str> {
        let shown = self.window.as_ref().map(|window| &window.address);
        let published = self.media.as_ref().map(|media| &media.address);
        [shown, published]
            .into_iter()
            .flatten()
            .find_map(Option::as_deref)
    }

    /// Where the episode beside this one is, when the address of the page says it.
    fn beside(&self, way: Way) -> Option<String> {
        self.site
            .beside(self.title()?, self.address()?, way == Way::Next)
    }
}

/// What one page plays.
pub(crate) struct PagePlayback {
    pub reading: Reading,
    pub position: Duration,
    pub paused: bool,
    pub length: Option<Duration>,
    pub able: Able,
    /// Whether the browser does not say where its video is: it was not started, or it is paused
    /// while another tab has the only place there is.
    pub idle: bool,
    /// What tells this site's page from the others, from one reading to the next.
    pub session: String,
    pub page: OpenPage,
}

impl OwnPages {
    /// The page of each site, with its video when it says where it is. `None` when the browsers
    /// did not answer.
    pub fn read(&self) -> Option<Vec<PagePlayback>> {
        let scan = self.scan()?;
        let read = self.sites.iter().filter_map(|site| {
            let page = page_of(site, &scan)?;
            let window = page.window.cloned();
            let address = window.as_ref().and_then(|window| window.address.as_deref());
            let media = page
                .media
                .filter(|media| self.memory().is_its_own(address, media))
                .cloned();
            let title = window
                .as_ref()
                .map(|window| window.title.clone())
                .or_else(|| media.as_ref().map(|media| media.title.clone()))?;
            let known = self.remember(&title, media.as_ref());
            let (position, paused, length) = match &media {
                Some(media) => {
                    if !is_episode(media.duration, known) {
                        return None;
                    }
                    let paused = media.state == MediaState::Paused;
                    let position = media.position.unwrap_or(known.position);
                    (position, paused, media.duration)
                }
                // A video that plays is published, whatever sound the browser makes: this one
                // waits for the user to start it in the page.
                None => {
                    window.as_ref()?.handle?;
                    let length = Some(known.longest).filter(|length| !length.is_zero());
                    (known.position, true, length)
                }
            };
            let can = media.as_ref().filter(|_| page.sure).map(|media| media.can);
            let sure = page.sure || media.is_none();
            let reading = page.reading;
            let page = OpenPage {
                site: site.clone(),
                window,
                media,
            };
            let leads = |way| sure && page.beside(way).is_some();
            Some(PagePlayback {
                reading,
                position,
                paused,
                length,
                able: Able {
                    toggle: can.is_some_and(|can| can.pause && can.resume),
                    seek: can.is_some_and(|can| can.seek),
                    previous: leads(Way::Previous),
                    next: leads(Way::Next),
                },
                idle: page
                    .media
                    .as_ref()
                    .is_none_or(|media| media.position.is_none()),
                session: format!("page {:?}", site.site.id),
                page,
            })
        });
        Some(read.collect())
    }

    fn scan(&self) -> Option<BrowserScan> {
        self.browsers
            .scan()
            .inspect_err(|error| log::warn!("together: the browsers are not read ({error})"))
            .ok()
    }

    fn memory(&self) -> MutexGuard<'_, Memory> {
        self.memory.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes what the video of a page says of itself, and gives what is known of that page.
    fn remember(&self, title: &str, media: Option<&MediaSession>) -> Remembered {
        let mut memory = self.memory();
        let pages = &mut memory.pages;
        let Some(media) = media else {
            return pages.get(title).copied().unwrap_or_default();
        };
        if pages.len() >= PAGES && !pages.contains_key(title) {
            pages.clear();
        }
        let known = pages.entry(title.to_owned()).or_default();
        let length = media.duration.unwrap_or_default();
        known.longest = known.longest.max(length);
        if is_episode(media.duration, *known)
            && let Some(position) = media.position
        {
            known.position = position;
        }
        *known
    }

    /// Gives a page one command. `None` when it could not be done, and `false` when nothing says
    /// where the episode beside this one is.
    pub fn give(&self, page: &OpenPage, command: Command) -> Option<bool> {
        let order = match command {
            Command::Pause => Order::Pause,
            Command::Resume => Order::Resume,
            Command::Seek(position) => Order::Seek(position),
            Command::Skip(way) => return self.skip(page, way),
        };
        // Nothing of a video that was not started yet can be told to it.
        let media = page.media.as_ref()?;
        self.browsers
            .order(media, order)
            .inspect_err(|error| log::warn!("together: a page refused a command ({error})"))
            .ok()
            .map(|()| true)
    }

    fn skip(&self, page: &OpenPage, way: Way) -> Option<bool> {
        let Some(to) = page.beside(way) else {
            return Some(false);
        };
        let browsers = &self.browsers;
        let shown = page
            .window
            .as_ref()
            .filter(|window| window.address.is_some());
        let gone = shown.map_or(Err(OrderError::Unsupported), |window| {
            browsers.go(window, &to)
        });
        let done = match gone {
            // The page of that tab cannot be changed: the episode gets its own, and the one left
            // behind must not go on.
            Err(OrderError::Unsupported | OrderError::Refused) => {
                if let Some(media) = &page.media {
                    let _ = browsers.order(media, Order::Pause);
                }
                browsers.open(page.window.as_ref(), &to)
            }
            done => done,
        };
        done.inspect_err(|error| log::warn!("together: a page could not be changed ({error})"))
            .ok()?;
        self.memory().opened = Some((to, Instant::now()));
        Some(true)
    }
}

/// Whether the video of a page is its episode, and not an advertisement before or in it.
fn is_episode(length: Option<Duration>, known: Remembered) -> bool {
    length.is_none_or(|length| length >= EPISODE && length * CUT >= known.longest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_said_before_a_page_was_opened_is_not_of_its_video() {
        let page = "https://example.com/show-05/";
        let media = |told| MediaSession {
            title: String::new(),
            address: None,
            state: MediaState::Playing,
            position: None,
            duration: None,
            told,
            app: String::new(),
            browser: None,
            can: Default::default(),
        };
        let long_ago = media(Some(Duration::from_secs(20)));
        let mut memory = Memory::default();
        assert!(memory.is_its_own(Some(page), &long_ago));
        memory.opened = Some((page.to_owned(), Instant::now()));
        assert!(!memory.is_its_own(Some("example.com/show-05"), &long_ago));
        assert!(memory.is_its_own(Some(page), &media(Some(Duration::ZERO))));
        assert!(memory.is_its_own(Some(page), &media(None)));
        assert!(memory.is_its_own(Some("example.com/other"), &long_ago));
    }
}
