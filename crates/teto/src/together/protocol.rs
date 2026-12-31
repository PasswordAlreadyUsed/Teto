//! What the two sides may say. Each type checks itself while it is read, so a message that was
//! read holds nothing out of bounds, and there is no field a Jellyfin address, user, key or item
//! could go into.

use std::num::NonZeroU32;
use std::time::{Duration, Instant};

use serde::{Deserialize, Deserializer, Serialize};

use super::clock;
use crate::domain::watchlist::AnimeIds;

/// The version of these messages, said first by the guest.
pub(super) const VERSION: u16 = 2;
/// How old a reading may be and still be worth following, in milliseconds.
const AGE: u64 = 60_000;
const DAY: u64 = 24 * 60 * 60 * 1000;
/// The last instant that can be said, in milliseconds since 1970: the year 9999.
const LAST: u64 = 253_402_300_799_999;

/// A whole number from 0 to `MAX`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u64", into = "u64")]
pub struct Bounded<const MAX: u64>(u64);

impl<const MAX: u64> Bounded<MAX> {
    pub fn new(value: u64) -> Option<Self> {
        (value <= MAX).then_some(Self(value))
    }

    /// `value`, or the bound when it is past it.
    pub fn clamped(value: u64) -> Self {
        Self(value.min(MAX))
    }

    pub fn get(self) -> u64 {
        self.0
    }
}

impl<const MAX: u64> TryFrom<u64> for Bounded<MAX> {
    type Error = &'static str;

    fn try_from(value: u64) -> Result<Self, Self::Error> {
        Self::new(value).ok_or("a number out of bounds")
    }
}

impl<const MAX: u64> From<Bounded<MAX>> for u64 {
    fn from(value: Bounded<MAX>) -> Self {
        value.0
    }
}

/// Tells a guest's wishes apart, so that an answer finds its question.
pub(super) type Count = Bounded<{ u32::MAX as u64 }>;
/// A season or an episode.
pub type Number = Bounded<100_000>;

/// One line of text from someone else, from 1 to `MAX` characters, without anything that is
/// invisible or changes how the text around it reads.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Text<const MAX: usize>(String);

/// What a person calls themselves. It proves nothing.
pub type Name = Text<32>;
/// An anime's title.
pub type Title = Text<100>;

impl<const MAX: usize> Text<MAX> {
    /// `text` cleaned and cut to the length, or `None` when nothing is left of it.
    pub fn new(text: &str) -> Option<Self> {
        let mut clean = String::new();
        let mut marks = 0;
        let mut kept = |c: &char| {
            marks = match stacks(*c) {
                true => marks + 1,
                false => 0,
            };
            !hidden(*c) && marks <= MARKS
        };
        let words = text
            .split(|c: char| c.is_whitespace() || c.is_control())
            .map(|word| word.chars().filter(&mut kept).collect::<String>())
            .filter(|word| !word.is_empty());
        for word in words {
            if !clean.is_empty() {
                clean.push(' ');
            }
            clean.push_str(&word);
        }
        let cut: String = clean.chars().take(MAX).collect();
        let cut = cut.trim_end();
        (!cut.is_empty()).then(|| Self(cut.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<const MAX: usize> TryFrom<String> for Text<MAX> {
    type Error = &'static str;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        if text.chars().count() > MAX {
            return Err("a text that is too long");
        }
        Self::new(&text).ok_or("an empty text")
    }
}

impl<const MAX: usize> From<Text<MAX>> for String {
    fn from(text: Text<MAX>) -> Self {
        text.0
    }
}

/// Names never go into a log, not even by accident.
impl<const MAX: usize> std::fmt::Debug for Text<MAX> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Text(..)")
    }
}

/// Whether a character draws nothing, or changes the direction or the look of its neighbours.
fn hidden(c: char) -> bool {
    matches!(
        c,
        '\u{ad}'
            | '\u{34f}'
            | '\u{61c}'
            | '\u{115f}'..='\u{1160}'
            | '\u{17b4}'..='\u{17b5}'
            | '\u{180b}'..='\u{180f}'
            | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{feff}'
            | '\u{ffa0}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{600}'..='\u{605}'
            | '\u{6dd}'
            | '\u{70f}'
            | '\u{890}'..='\u{891}'
            | '\u{8e2}'
            | '\u{110bd}'
            | '\u{110cd}'
            | '\u{13430}'..='\u{13455}'
            | '\u{1bca0}'..='\u{1bca3}'
            | '\u{1d173}'..='\u{1d17a}'
            | '\u{e000}'..='\u{f8ff}'
            | '\u{e0000}'..='\u{e0fff}'
            | '\u{f0000}'..='\u{10ffff}'
    )
}

/// How many accents one letter may carry: some languages need two, and a pile of them draws over
/// the lines around.
const MARKS: usize = 3;

/// Whether a character draws on the one before it.
fn stacks(c: char) -> bool {
    matches!(
        c,
        '\u{300}'..='\u{36f}'
            | '\u{483}'..='\u{489}'
            | '\u{1ab0}'..='\u{1aff}'
            | '\u{1dc0}'..='\u{1dff}'
            | '\u{20d0}'..='\u{20ff}'
            | '\u{fe20}'..='\u{fe2f}'
    )
}

/// The episode before, or the one after.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Previous,
    Next,
}

/// The episode someone watches, by what the public databases call it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "EpisodeFields", into = "EpisodeFields")]
pub struct Episode(EpisodeFields);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EpisodeFields {
    #[serde(deserialize_with = "present")]
    mal: Option<NonZeroU32>,
    #[serde(deserialize_with = "present")]
    anilist: Option<NonZeroU32>,
    #[serde(deserialize_with = "present")]
    anidb: Option<NonZeroU32>,
    #[serde(deserialize_with = "present")]
    title: Option<Title>,
    season: Number,
    episode: Number,
    /// The episode's number inside the anime the ids name, when a season is split in parts.
    part: Number,
    movie: bool,
}

impl TryFrom<EpisodeFields> for Episode {
    type Error = &'static str;

    fn try_from(fields: EpisodeFields) -> Result<Self, Self::Error> {
        match (fields.mal, fields.anilist, fields.anidb) {
            (None, None, None) => Err("an episode without an id"),
            _ => Ok(Self(fields)),
        }
    }
}

impl From<Episode> for EpisodeFields {
    fn from(episode: Episode) -> Self {
        episode.0
    }
}

impl Episode {
    /// An episode of the anime `ids` names, or `None` when no database knows it: the app then
    /// has only the name of a file or of a library entry, which is not shared. `title` has to be
    /// the offline database's.
    pub fn new(
        ids: &AnimeIds,
        title: Option<&str>,
        season: u32,
        episode: u32,
        part: u32,
        movie: bool,
    ) -> Option<Self> {
        let number = |value: u32| Number::clamped(u64::from(value));
        Self::try_from(EpisodeFields {
            mal: ids.mal.and_then(NonZeroU32::new),
            anilist: ids.anilist.and_then(NonZeroU32::new),
            anidb: ids.anidb.and_then(NonZeroU32::new),
            title: title.and_then(Title::new),
            season: number(season),
            episode: number(episode),
            part: number(part),
            movie,
        })
        .ok()
    }

    /// Whether both are the same episode: the same anime by its ids, and the same number in it.
    /// Titles are not compared, since they are only there to be read.
    pub fn same(&self, other: &Self) -> bool {
        self.0.movie == other.0.movie
            && self.ids().same_anime(&other.ids())
            && (self.0.movie || self.0.part == other.0.part)
    }

    /// Which way `other` is from this episode, when it is the one right before or right after in
    /// the same anime. The first episode of another season has other ids: it is nobody's
    /// neighbour here.
    pub fn neighbour(&self, other: &Self) -> Option<Way> {
        if self.0.movie || other.0.movie || !self.ids().same_anime(&other.ids()) {
            return None;
        }
        let (here, there) = (self.0.part.get(), other.0.part.get());
        match there {
            _ if there == here + 1 => Some(Way::Next),
            _ if there + 1 == here => Some(Way::Previous),
            _ => None,
        }
    }

    pub fn title(&self) -> Option<&str> {
        self.0.title.as_ref().map(Text::as_str)
    }

    pub fn season(&self) -> u64 {
        self.0.season.get()
    }

    pub fn number(&self) -> u64 {
        self.0.episode.get()
    }

    pub fn is_movie(&self) -> bool {
        self.0.movie
    }

    /// The ids of its anime.
    pub fn ids(&self) -> AnimeIds {
        AnimeIds {
            mal: self.0.mal.map(NonZeroU32::get),
            anilist: self.0.anilist.map(NonZeroU32::get),
            anidb: self.0.anidb.map(NonZeroU32::get),
            nautiljon: None,
        }
    }
}

/// Where the host is in an episode, as sent.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Playing {
    pub episode: Episode,
    pub position_ms: Bounded<DAY>,
    /// How long ago that position was read when this was sent.
    pub age_ms: Bounded<AGE>,
    /// When it was read, by the time servers, once they told: it counts the way too.
    #[serde(deserialize_with = "present")]
    pub at_ms: Option<Bounded<LAST>>,
    pub paused: bool,
}

/// Where someone was in an episode at one instant of this computer's clock.
#[derive(Clone, Debug, PartialEq)]
pub struct Moment {
    pub episode: Episode,
    pub position: Duration,
    pub paused: bool,
    pub at: Instant,
}

impl Moment {
    /// Where the playback must be by `now`, if nothing was touched.
    pub fn position_at(&self, now: Instant) -> Duration {
        match self.paused {
            true => self.position,
            false => self.position + now.saturating_duration_since(self.at),
        }
    }

    /// What is sent of it, or `None` once it is too old to be followed.
    pub(super) fn sent(&self, now: Instant) -> Option<Playing> {
        let age = now.saturating_duration_since(self.at).as_millis();
        Some(Playing {
            episode: self.episode.clone(),
            position_ms: Bounded::clamped(
                u64::try_from(self.position.as_millis()).unwrap_or(u64::MAX),
            ),
            age_ms: Bounded::new(u64::try_from(age).ok()?)?,
            at_ms: clock::shared_time(self.at).and_then(Bounded::new),
            paused: self.paused,
        })
    }

    pub(super) fn received(playing: Playing, now: Instant) -> Self {
        Self::received_at(playing, now, clock::shared_time(now))
    }

    /// The same, `hour` being what time it is for everyone.
    fn received_at(playing: Playing, now: Instant, hour: Option<u64>) -> Self {
        let position = Duration::from_millis(playing.position_ms.get());
        let age = Duration::from_millis(playing.age_ms.get());
        let age = clock::elapsed(playing.at_ms.map(Bounded::get), hour, age);
        Self {
            episode: playing.episode,
            position: match playing.paused {
                true => position,
                false => position + age,
            },
            paused: playing.paused,
            at: now,
        }
    }
}

/// How a guest is doing, for the host to see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Standing {
    InStep,
    /// A command was given and has not shown its effect yet.
    Adjusting,
    /// The guest took over their own playback.
    OnTheirOwn,
    OtherEpisode,
    #[default]
    NothingPlaying,
    /// Their player takes no command.
    NoControl,
}

/// Who decides when a guest pauses, resumes or jumps for everyone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Control {
    /// The host is asked each time.
    #[default]
    Ask,
    /// Anyone who is in does it at once.
    Anyone,
}

/// Why a guest is out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Farewell {
    Refused,
    Removed,
    Ended,
    Expired,
    Full,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum FromGuest {
    Hello {
        version: Bounded<65_535>,
        name: Name,
    },
    Report {
        standing: Standing,
    },
    /// Wishes that everyone were where the guest is. Only the host judges it.
    Ask {
        number: Count,
        playing: Playing,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum FromHost {
    /// The host has not answered yet. It is all someone waiting ever hears.
    Waiting {},
    Welcome {
        name: Name,
    },
    Now {
        #[serde(deserialize_with = "present")]
        playing: Option<Playing>,
        control: Control,
    },
    /// What became of the guest's wish of that number.
    Answer {
        number: Count,
        accepted: bool,
    },
    Bye {
        reason: Farewell,
    },
}

impl FromGuest {
    pub fn hello(name: Name) -> Self {
        Self::Hello {
            version: Bounded::clamped(u64::from(VERSION)),
            name,
        }
    }
}

/// Reads a field that may be empty but has to be there.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(from: D) -> Result<Option<T>, D::Error> {
    Option::deserialize(from)
}

#[cfg(test)]
mod tests {
    use super::super::secure::MESSAGE;
    use super::*;

    fn ids(mal: u32, anilist: u32, anidb: u32) -> AnimeIds {
        let known = |id: u32| (id > 0).then_some(id);
        AnimeIds {
            mal: known(mal),
            anilist: known(anilist),
            anidb: known(anidb),
            nautiljon: None,
        }
    }

    fn episode(ids: AnimeIds, part: u32) -> Episode {
        Episode::new(&ids, Some("Some Show"), 1, part, part, false).expect("an episode")
    }

    fn playing() -> Playing {
        Playing {
            episode: episode(ids(1, 2, 3), 4),
            position_ms: Bounded::clamped(61_500),
            age_ms: Bounded::clamped(250),
            at_ms: Some(Bounded::clamped(1_800_000_000_000)),
            paused: false,
        }
    }

    #[test]
    fn what_a_message_took_to_come_is_counted_when_everyone_has_the_same_time() {
        let now = Instant::now();
        let sent = playing();
        let at = |hour| {
            Moment::received_at(sent.clone(), now, hour)
                .position
                .as_millis()
        };
        assert_eq!(at(None), 61_750, "only its age is known");
        assert_eq!(at(Some(1_800_000_001_400)), 62_900);
        assert_eq!(at(Some(1_800_000_060_000)), 61_750, "a wrong clock");
        let paused = Playing {
            paused: true,
            ..playing()
        };
        let moment = Moment::received_at(paused, now, Some(1_800_000_001_400));
        assert_eq!(moment.position.as_millis(), 61_500);
    }

    /// Every message there is. A new one has to be added here for this to compile.
    fn every_message() -> Vec<String> {
        let name = || Name::new("Someone").expect("a name");
        let guest = [
            FromGuest::hello(name()),
            FromGuest::Report {
                standing: Standing::InStep,
            },
            FromGuest::Ask {
                number: Bounded::clamped(1),
                playing: playing(),
            },
        ];
        let host = [
            FromHost::Waiting {},
            FromHost::Welcome { name: name() },
            FromHost::Now {
                playing: None,
                control: Control::Ask,
            },
            FromHost::Now {
                playing: Some(playing()),
                control: Control::Anyone,
            },
            FromHost::Answer {
                number: Bounded::clamped(1),
                accepted: true,
            },
            FromHost::Bye {
                reason: Farewell::Ended,
            },
        ];
        let mut all = Vec::new();
        for message in guest {
            match &message {
                FromGuest::Hello { .. } | FromGuest::Report { .. } | FromGuest::Ask { .. } => {}
            }
            let text = serde_json::to_string(&message).expect("JSON");
            assert_eq!(
                serde_json::from_str::<FromGuest>(&text).expect("reads back"),
                message
            );
            all.push(text);
        }
        for message in host {
            match &message {
                FromHost::Waiting {}
                | FromHost::Welcome { .. }
                | FromHost::Now { .. }
                | FromHost::Answer { .. }
                | FromHost::Bye { .. } => {}
            }
            let text = serde_json::to_string(&message).expect("JSON");
            assert_eq!(
                serde_json::from_str::<FromHost>(&text).expect("reads back"),
                message
            );
            all.push(text);
        }
        all
    }

    /// The names of every field, at every depth.
    fn fields(value: &serde_json::Value, found: &mut Vec<String>) {
        if let serde_json::Value::Object(object) = value {
            for (key, value) in object {
                found.push(key.clone());
                fields(value, found);
            }
        }
    }

    #[test]
    fn the_messages_have_these_fields_and_no_other() {
        let mut found = Vec::new();
        for message in every_message() {
            fields(
                &serde_json::from_str(&message).expect("JSON value"),
                &mut found,
            );
        }
        found.sort();
        found.dedup();
        // Nothing here can hold a Jellyfin address, user, key, item, server, device or file. A
        // field added to this list is a decision for `docs/watch-together.md`.
        assert_eq!(
            found,
            [
                "accepted",
                "age_ms",
                "anidb",
                "anilist",
                "answer",
                "ask",
                "at_ms",
                "bye",
                "control",
                "episode",
                "hello",
                "mal",
                "movie",
                "name",
                "now",
                "number",
                "part",
                "paused",
                "playing",
                "position_ms",
                "reason",
                "report",
                "season",
                "standing",
                "title",
                "version",
                "waiting",
                "welcome",
            ]
        );
    }

    #[test]
    fn unknown_repeated_missing_and_out_of_bounds_values_are_errors() {
        let good = serde_json::to_string(&FromHost::Now {
            playing: Some(playing()),
            control: Control::Ask,
        })
        .expect("JSON");
        assert!(serde_json::from_str::<FromHost>(&good).is_ok());
        for (from, to) in [
            ("\"paused\":false", "\"paused\":false,\"server\":\"x\""),
            ("\"movie\":false", "\"movie\":false,\"path\":\"x\""),
            ("\"paused\":false", "\"paused\":false,\"paused\":true"),
            (",\"paused\":false", ""),
            ("\"title\":\"Some Show\",", ""),
            ("\"paused\":false", "\"paused\":0"),
            ("\"position_ms\":61500", "\"position_ms\":86400001"),
            ("\"position_ms\":61500", "\"position_ms\":-1"),
            ("\"position_ms\":61500", "\"position_ms\":1.5"),
            ("\"position_ms\":61500", "\"position_ms\":1e3"),
            ("\"age_ms\":250", "\"age_ms\":60001"),
            ("\"at_ms\":1800000000000", "\"at_ms\":253402300800000"),
            ("\"at_ms\":1800000000000,", ""),
            ("\"part\":4", "\"part\":100001"),
            ("\"mal\":1", "\"mal\":0"),
            ("\"mal\":1", "\"mal\":4294967296"),
            ("Some Show", ""),
            ("Some Show", "\\u202e"),
            (",\"control\":\"ask\"", ""),
            ("\"control\":\"ask\"", "\"control\":\"host\""),
        ] {
            let bad = good.replacen(from, to, 1);
            assert_ne!(bad, good, "{from}");
            assert!(serde_json::from_str::<FromHost>(&bad).is_err(), "{bad}");
        }
        let long = good.replacen("Some Show", &"a".repeat(101), 1);
        assert!(serde_json::from_str::<FromHost>(&long).is_err());
        let nameless = good
            .replacen("\"mal\":1", "\"mal\":null", 1)
            .replacen("\"anilist\":2", "\"anilist\":null", 1)
            .replacen("\"anidb\":3", "\"anidb\":null", 1);
        assert!(serde_json::from_str::<FromHost>(&nameless).is_err());

        for bad in [
            "",
            "null",
            "[]",
            "{}",
            "\"waiting\"",
            "{\"waiting\":{\"host\":\"x\"}}",
            "{\"waiting\":{},\"bye\":{\"reason\":\"ended\"}}",
            "{\"now\":{}}",
            "{\"pause\":{}}",
            "{\"bye\":{\"reason\":\"because\"}}",
            "{\"answer\":{}}",
            "{\"answer\":{\"accepted\":true}}",
            "{\"answer\":{\"number\":1,\"accepted\":1}}",
            "{\"answer\":{\"number\":4294967296,\"accepted\":true}}",
            "{\"answer\":{\"number\":1,\"accepted\":true,\"name\":\"x\"}}",
            "{\"waiting\":{}}{\"waiting\":{}}",
        ] {
            assert!(serde_json::from_str::<FromHost>(bad).is_err(), "{bad}");
        }
        for bad in [
            "{\"hello\":{\"version\":1}}",
            "{\"hello\":{\"version\":65536,\"name\":\"a\"}}",
            "{\"hello\":{\"version\":1,\"name\":\"a\",\"user\":\"b\"}}",
            "{\"report\":{\"standing\":\"in_step\",\"device\":\"b\"}}",
            // a guest has no way to command
            "{\"now\":{\"playing\":null}}",
            "{\"now\":{\"playing\":null,\"control\":\"anyone\"}}",
            "{\"seek\":{\"position_ms\":1}}",
            // nor to wish for nothing, or for less than a whole place in an episode
            "{\"ask\":{}}",
            "{\"ask\":{\"number\":1,\"playing\":null}}",
            "{\"ask\":{\"number\":1,\"playing\":{\"position_ms\":1,\"age_ms\":0,\"paused\":true}}}",
        ] {
            assert!(serde_json::from_str::<FromGuest>(bad).is_err(), "{bad}");
        }
        // Nested without end: an error, not an overflow.
        let deep = format!("{{\"now\":{{\"playing\":{}", "[".repeat(MESSAGE));
        assert!(serde_json::from_str::<FromHost>(&deep).is_err());
    }

    #[test]
    fn a_text_loses_what_is_hidden_and_what_is_too_long() {
        let clean = |text: &str| Name::new(text).map(String::from);
        assert_eq!(clean("  Ann \r\n Bee\t"), Some("Ann Bee".to_owned()));
        assert_eq!(
            clean("ab\u{202e}cd\u{200b}\u{7}ef"),
            Some("abcd ef".to_owned())
        );
        assert_eq!(clean("\u{2066}\u{feff}\u{0}\u{1b}\u{2028}"), None);
        assert_eq!(clean(""), None);
        assert_eq!(clean("Éléonore 花子"), Some("Éléonore 花子".to_owned()));
        assert_eq!(clean(&"x".repeat(500)).map(|name| name.len()), Some(32));
        assert_eq!(
            clean("a\u{1d173}n\u{1bca0}n\u{13430}"),
            Some("ann".to_owned())
        );
        let piled = format!("a{}b", "\u{301}".repeat(31));
        assert_eq!(clean(&piled), Some("a\u{301}\u{301}\u{301}b".to_owned()));
        // Read from someone else, a long one is not cut but refused.
        assert!(Name::try_from("x".repeat(33)).is_err());
        assert_eq!(format!("{:?}", Name::new("Ann")), "Some(Text(..))");
    }

    #[test]
    fn the_longest_message_fits_in_a_frame() {
        // Quotes are doubled by JSON, and the widest characters take four bytes.
        for widest in ["\"", "\\", "\u{1f600}", "花"] {
            let most = AnimeIds {
                mal: Some(u32::MAX),
                anilist: Some(u32::MAX),
                anidb: Some(u32::MAX),
                nautiljon: None,
            };
            let title = widest.repeat(500);
            let episode = Episode::new(&most, Some(&title), u32::MAX, u32::MAX, u32::MAX, false);
            let message = FromHost::Now {
                playing: Some(Playing {
                    episode: episode.expect("an episode"),
                    position_ms: Bounded::clamped(u64::MAX),
                    age_ms: Bounded::clamped(u64::MAX),
                    at_ms: Some(Bounded::clamped(LAST)),
                    paused: false,
                }),
                control: Control::Anyone,
            };
            let length = serde_json::to_vec(&message).expect("JSON").len();
            assert!(length <= MESSAGE, "{length}");
        }
    }

    #[test]
    fn episodes_are_the_same_by_their_ids_and_number_only() {
        let here = episode(ids(1, 2, 3), 4);
        assert!(here.same(&episode(ids(1, 2, 3), 4)));
        assert!(here.same(&episode(ids(1, 0, 0), 4)));
        assert!(!here.same(&episode(ids(1, 2, 3), 5)));
        assert!(!here.same(&episode(ids(1, 9, 3), 4)));
        assert!(!here.same(&episode(ids(8, 0, 0), 4)));
        // Nothing in common: the title alone is not enough.
        assert!(!episode(ids(1, 0, 0), 4).same(&episode(ids(0, 2, 0), 4)));

        let movie = |number: u32| {
            Episode::new(&ids(1, 0, 0), None, 1, number, number, true).expect("a movie")
        };
        assert!(movie(1).same(&movie(2)));
        assert!(!movie(1).same(&episode(ids(1, 0, 0), 1)));
        // A video no database knows has no name but the library's: it cannot be shared.
        assert!(Episode::new(&ids(0, 0, 0), Some("file.mkv"), 1, 1, 1, false).is_none());
    }

    #[test]
    fn a_moment_goes_on_while_it_plays_and_stops_being_sent_when_old() {
        let start = Instant::now();
        let seconds = Duration::from_secs;
        let mut moment = Moment {
            episode: episode(ids(1, 0, 0), 1),
            position: seconds(100),
            paused: false,
            at: start,
        };
        let sent = moment.sent(start + seconds(10)).expect("recent");
        assert_eq!(
            (sent.position_ms.get(), sent.age_ms.get()),
            (100_000, 10_000)
        );
        let received = Moment::received(sent, start);
        assert_eq!(received.position_at(start + seconds(5)), seconds(115));
        assert!(moment.sent(start + seconds(61)).is_none());

        moment.paused = true;
        let sent = moment.sent(start + seconds(10)).expect("recent");
        let received = Moment::received(sent, start);
        assert_eq!(received.position_at(start + seconds(5)), seconds(100));
    }
}
