//! Where an anime was watched last, and which episode a press on "play" goes on with.
//!
//! What is kept names pages, files and items of a server, and an address may hold a key: it only
//! lives in the vault (`data::resume`), and no `Debug` shows it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::domain::site::{number_in, with_number};
use crate::domain::watchlist::{AnimeIds, Entry, Status};

/// The address of an episode, and where its number is written in it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Numbered {
    pub address: String,
    /// Where the number begins, how long it is, and the number.
    number: Option<(usize, usize, u32)>,
}

impl Numbered {
    /// `at` is where a rule read the number, when one did. Else it is the last number of the
    /// address that is `episode`.
    pub fn new(address: &str, episode: u32, at: Option<std::ops::Range<usize>>) -> Self {
        let at = at.or_else(|| number_in(address, episode));
        Self {
            address: address.to_owned(),
            number: at.map(|at| (at.start, at.len(), episode)),
        }
    }

    /// The address of the episode `by` episodes further.
    pub fn moved(&self, by: i64) -> Option<String> {
        if by == 0 {
            return Some(self.address.clone());
        }
        let (start, long, episode) = self.number?;
        let wanted = u32::try_from(i64::from(episode) + by).ok()?;
        (wanted > 0).then(|| with_number(&self.address, start..start + long, wanted))?
    }
}

/// Where an episode was watched.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// A page of a tracking site, in a browser of that name.
    Page { page: Numbered, browser: String },
    /// An item of the user's Jellyfin, on a device of that name. A film has no series.
    Jellyfin {
        item: String,
        series: String,
        user: String,
        device: String,
    },
    /// A file, in the player that had it open.
    File { path: PathBuf, program: PathBuf },
    /// A video of the web, in a media player.
    Stream { video: Numbered, program: PathBuf },
}

/// Nothing of where it is: only what it is.
impl std::fmt::Debug for Place {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Page { .. } => "Page",
            Self::Jellyfin { .. } => "Jellyfin",
            Self::File { .. } => "File",
            Self::Stream { .. } => "Stream",
        })
    }
}

/// What shows where an anime was watched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Support {
    Site,
    Jellyfin,
    Player,
}

impl Place {
    pub fn support(&self) -> Support {
        match self {
            Self::Page { .. } => Support::Site,
            Self::Jellyfin { .. } => Support::Jellyfin,
            Self::File { .. } | Self::Stream { .. } => Support::Player,
        }
    }
}

/// How an anime was left.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Left {
    pub ids: AnimeIds,
    /// The site, "Jellyfin" or the player, as it is shown.
    pub name: String,
    /// The episode, as the list counts them.
    pub episode: u32,
    pub movie: bool,
    /// How far in it, in seconds.
    pub position: u64,
    /// Whether it was watched enough to count.
    pub counted: bool,
    pub place: Place,
    /// When, in milliseconds since 1970.
    pub at: i64,
}

/// What to go on with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wanted {
    pub episode: u32,
    /// How many episodes after the one that was left.
    pub by: i64,
    /// Where to start, in seconds.
    pub position: u64,
}

impl Left {
    /// What a press on "play" goes on with, for the entry of the anime as the list has it: the
    /// episode that was left in the middle, else the first one that was not seen. `None` when
    /// nothing is left to see.
    pub fn wanted(&self, entry: &Entry) -> Option<Wanted> {
        let ended = entry.status == Status::Completed;
        let seen_since = !ended && entry.progress >= self.episode;
        if !self.counted && !seen_since {
            return Some(Wanted {
                episode: self.episode,
                by: 0,
                position: self.position,
            });
        }
        if self.movie || ended {
            return None;
        }
        // A rewatch counts its episodes again.
        let episode = self.episode.max(entry.progress).checked_add(1)?;
        let there = entry.total.is_none_or(|total| episode <= total);
        there.then(|| Wanted {
            episode,
            by: i64::from(episode) - i64::from(self.episode),
            position: 0,
        })
    }

    /// Whether both say the same but for how far in the episode it is.
    pub fn same_but_position(&self, other: &Self) -> bool {
        self.episode == other.episode
            && self.counted == other.counted
            && self.place == other.place
            && self.name == other.name
            && self.ids == other.ids
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(episode: u32, counted: bool) -> Left {
        Left {
            ids: AnimeIds::default(),
            name: "mpv".to_owned(),
            episode,
            movie: false,
            position: 300,
            counted,
            place: Place::File {
                path: "/v/Some Show - 05.mkv".into(),
                program: "/bin/mpv".into(),
            },
            at: 0,
        }
    }

    fn entry(status: Status, progress: u32) -> Entry {
        Entry {
            status,
            progress,
            total: Some(12),
            ..Entry::default()
        }
    }

    #[test]
    fn it_goes_on_with_what_was_left_or_with_the_first_one_not_seen() {
        use Status::*;
        let of = |left: Left, status, progress| {
            let wanted = left.wanted(&entry(status, progress))?;
            Some((wanted.episode, wanted.by, wanted.position))
        };
        // Left in the middle, then seen to the end.
        assert_eq!(of(left(5, false), Watching, 4), Some((5, 0, 300)));
        assert_eq!(of(left(5, true), Watching, 5), Some((6, 1, 0)));
        // Counted on this computer or elsewhere since.
        assert_eq!(of(left(5, true), Watching, 7), Some((8, 3, 0)));
        assert_eq!(of(left(5, false), Watching, 7), Some((8, 3, 0)));
        // Nothing after the last one, nor after a film.
        assert_eq!(of(left(12, true), Completed, 12), None);
        assert_eq!(of(left(12, true), Watching, 12), None);
        let film = Left {
            movie: true,
            ..left(1, true)
        };
        assert_eq!(of(film, Completed, 1), None);
        // An ended anime that is seen again is left in the middle as well.
        assert_eq!(of(left(3, false), Completed, 12), Some((3, 0, 300)));
        assert_eq!(of(left(3, true), Rewatching, 3), Some((4, 1, 0)));
    }

    #[test]
    fn an_address_leads_to_the_episodes_after() {
        let page = Numbered::new("example.com/show-2026/show-2026-05-vf/", 5, None);
        assert_eq!(
            page.moved(0).as_deref(),
            Some("example.com/show-2026/show-2026-05-vf/")
        );
        assert_eq!(
            page.moved(3).as_deref(),
            Some("example.com/show-2026/show-2026-08-vf/")
        );
        assert_eq!(page.moved(-5), None);
        // Where a rule read it, whatever else is the same number.
        let ruled = Numbered::new("https://example.com/ep-5/part-5", 5, Some(23..24));
        assert_eq!(
            ruled.moved(5).as_deref(),
            Some("https://example.com/ep-10/part-5")
        );
        let nowhere = Numbered::new("https://example.com/watch/98765", 5, None);
        assert_eq!(nowhere.moved(1), None);
        assert!(nowhere.moved(0).is_some());
    }

    #[test]
    fn a_log_says_nothing_of_the_place() {
        let text = format!("{:?}", left(5, true));
        assert!(
            !text.contains("Some Show") && !text.contains("bin"),
            "{text}"
        );
    }
}
