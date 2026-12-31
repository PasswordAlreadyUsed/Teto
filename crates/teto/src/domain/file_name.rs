//! What a video's file name says: the series, its season and the episode.
//!
//! The rules look at the shape of a name only. No anime is known here, and a name that cannot be
//! read for sure is refused rather than guessed, since what is read moves the user's list.
//!
//! A season is taken out of the title it is written in ("Title S2 - 05" is season 2 of
//! "Title"), so that a file gives the recognizer the same thing Jellyfin does. When a file only
//! has a number, the title comes from the folder it is in.

use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::domain::title::{clean_detected_title, normalize_title};

/// The extensions of the videos players open.
const VIDEOS: &[&str] = &[
    "3gp", "asf", "avi", "divx", "f4v", "flv", "m2ts", "m2v", "m4v", "mk3d", "mkv", "mov", "mp4",
    "mpeg", "mpg", "mts", "ogm", "ogv", "rm", "rmvb", "ts", "vob", "webm", "wmv",
];
/// The extensions of the music the same players open.
const SOUNDS: &[&str] = &[
    "aac", "ac3", "aiff", "alac", "ape", "dts", "flac", "m4a", "m4b", "mid", "mka", "mp2", "mp3",
    "oga", "ogg", "opus", "ra", "tak", "tta", "wav", "wma", "wv",
];
/// Folders that sort files and never name a series.
const SHELVES: &[&str] = &[
    "anime",
    "animes",
    "bureau",
    "desktop",
    "documents",
    "download",
    "downloads",
    "film",
    "films",
    "media",
    "medias",
    "mes videos",
    "movie",
    "movies",
    "my videos",
    "new folder",
    "nouveau dossier",
    "serie",
    "series",
    "telechargement",
    "telechargements",
    "temp",
    "tmp",
    "torrent",
    "torrents",
    "tv",
    "tv shows",
    "video",
    "videos",
];
/// How many folders above a file may name its series.
const MAX_FOLDERS: usize = 3;
/// What surrounds a title once a part of the name was cut off.
const EDGES: &[char] = &[
    ' ', '-', '–', '—', '_', '.', ',', ':', '~', '(', ')', '[', ']',
];

/// Whether a file is a video or music, by its extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKind {
    Video,
    Sound,
}

/// What a file name, or the title of a player's window, says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileName {
    /// The series or the movie, without its season.
    pub title: String,
    /// `None` when neither the name nor its folder says it, 0 for the specials.
    pub season: Option<u32>,
    /// `None` for a movie.
    pub episode: Option<u32>,
    /// What follows the episode's number, when it reads like a title.
    pub episode_title: Option<String>,
    pub year: Option<i32>,
    pub movie: bool,
}

/// Why a name was not read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// A number and no title, in the name or in its folders.
    NoTitle,
    /// An opening, an ending, a trailer, a menu or a recap: not an episode.
    Extra,
    /// Several episodes in one file.
    Batch,
    /// A window title with nothing that tells a video.
    Unclear,
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Refusal::NoTitle => "the name has no title",
            Refusal::Extra => "the name is not the one of an episode",
            Refusal::Batch => "the name covers several episodes",
            Refusal::Unclear => "the title does not look like a video's",
        })
    }
}

impl std::error::Error for Refusal {}

/// Whether a file is a video or music, `None` when its extension is neither.
pub fn media_kind(name: &str) -> Option<MediaKind> {
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    if VIDEOS.contains(&extension.as_str()) {
        return Some(MediaKind::Video);
    }
    SOUNDS
        .contains(&extension.as_str())
        .then_some(MediaKind::Sound)
}

/// Reads the path of a video. Its folders give what its name does not say.
pub fn read_path(path: &Path) -> Result<FileName, Refusal> {
    let path = path.to_string_lossy();
    let mut parts = path
        .split(['/', '\\'])
        .filter(|part| !part.trim().is_empty() && *part != "?" && !part.ends_with(':'));
    let name = parts.next_back().ok_or(Refusal::NoTitle)?;
    let stem = match media_kind(name) {
        Some(_) => name.rsplit_once('.').map_or(name, |(stem, _)| stem),
        None => name,
    };
    let folders: Vec<&str> = parts.rev().take(MAX_FOLDERS).collect();
    read(stem, &Above::read(&folders))
}

/// Reads the title a player shows, which may be a file name. With no episode, no year and no
/// trace of a release, it is refused: any window has a title.
pub fn read_title(title: &str) -> Result<FileName, Refusal> {
    let title = title.trim();
    if media_kind(title).is_some() {
        return read_path(Path::new(title));
    }
    let found = read(title, &Above::default())?;
    let named = found.episode.is_some()
        || found.year.is_some()
        || Tidy::of(title).noisy
        || MOVIE.is_match(&found.title);
    match named {
        true => Ok(found),
        false => Err(Refusal::Unclear),
    }
}

/// The beginnings of a title that a release added words to, the longest first: "Title" for
/// "Title Remastered" and for "Title Somewhere Dub (Someone)". Each is only worth trying when
/// the whole title is nobody's.
pub fn without_release(title: &str) -> Vec<String> {
    let words: Vec<&str> = title.split_whitespace().collect();
    let bare = |word: &str| RELEASE_WORD.is_match(word.trim_matches(EDGES));
    let Some(last) = words.iter().rposition(|word| bare(word)) else {
        return Vec::new();
    };
    // One word alone is the title of too many things.
    (2..=last)
        .rev()
        .map(|count| words[..count].join(" "))
        .collect()
}

/// The file of the episode right after `current`, or right before it, among `files`. When there
/// are several of them, it is the one whose name is the closest.
pub fn beside<'a>(current: &Path, files: &'a [PathBuf], next: bool) -> Option<&'a PathBuf> {
    let read = |path: &Path| {
        let name = read_path(path).ok()?;
        Some((normalize_title(&name.title), name.season, name.episode?))
    };
    let (title, season, episode) = read(current)?;
    let wanted = match next {
        true => episode.checked_add(1)?,
        false => episode.checked_sub(1)?,
    };
    let name = |path: &Path| {
        path.file_name()
            .map(|name| name.to_string_lossy().into_owned())
    };
    let own = name(current)?;
    let alike = |path: &PathBuf| {
        let name = name(path).unwrap_or_default();
        let same = |(one, other): &(char, char)| one == other;
        own.chars().zip(name.chars()).take_while(same).count()
            + own
                .chars()
                .rev()
                .zip(name.chars().rev())
                .take_while(same)
                .count()
    };
    files
        .iter()
        .filter(|path| name(path).as_deref().and_then(media_kind) == Some(MediaKind::Video))
        .filter(|path| read(path).as_ref() == Some(&(title.clone(), season, wanted)))
        .max_by_key(|path| (alike(path), std::cmp::Reverse(path.as_os_str().len())))
}

/// Whether a text holds a mark that only a release has, as "1080p".
pub(super) fn is_release_text(text: &str) -> bool {
    NOISE.is_match(text)
}

/// Whether a word on its own may be one of a release. Many are ordinary words too.
pub(super) fn is_release_word(word: &str) -> bool {
    NOISE.is_match(word) || SOFT_NOISE.is_match(word)
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("a pattern of this file")
}

macro_rules! patterns {
    ($($(#[$note:meta])* $name:ident = $text:expr;)*) => {
        $($(#[$note])* static $name: LazyLock<Regex> = LazyLock::new(|| pattern($text));)*
    };
}

patterns! {
    /// Words of a release that are never a part of a title.
    NOISE = concat!(
        r"(?i)(?:^|[\s\-(+])(?:\d{3,4}[pi]|[48]k|\d{3,4}\s?x\s?\d{3,4}|[xh][ .]?26[45]|hevc|avc",
        r"|av1|xvid|divx|(?:8|10|12)[ \-]?bits?|hi10p?|web[ \-]?(?:dl|rip)|blu[ \-]?ray",
        r"|bd[ \-]?(?:rip|remux)|brrip|dvd[ \-]?rip|hdtv|tv[ \-]?rip|remux|aac|flac|e?ac3",
        r"|ddp?[ ]?[257][ .][01]|vostfr|vosta?|subfrench|truefrench|dual[ \-]?audio",
        r"|multi[ \-]?subs?|hdr10)(?:$|[\s\-).+])",
    );
    /// Words that are noise only in brackets or in a name written with dots.
    SOFT_NOISE = concat!(
        r"(?i)(?:^|[\s\-,+])(?:web|bd|dvd|multi|proper|repack|nf|amzn|cr|adn|dsnp|french|vf|vff",
        r"|vfi|vo|sub|subs|subbed|dub|dubbed|raw|uncensored|uncut|batch|complete|int[ée]grale|eng",
        r"|english|fr|jap?|hd|fhd|uhd|v\d)(?:$|[\s\-,+])",
    );
    CHECKSUM = r"^[0-9A-Fa-f]{8}$";
    YEAR = r"^(?:19|20)\d{2}$";
    LAST_YEAR = r"^(.*\S)\s+\(?((?:19|20)\d{2})\)?$";
    BRACKET_NUMBER = r"(?i)^(\d{1,4})(?:v\d+)?(?:\s?(?:end|fin))?$";
    RANGE = r"(?:^|\s)(\d{1,4})(\s?[~～]\s?|-)(\d{1,4})(?:$|\s)";
    SEASON_EPISODE = concat!(
        r"(?i)(?:^|[^\p{L}\d])s(\d{1,2})\s*[-._]?\s*e(?:p|pisode)?\s*[-._]?\s*(\d{1,4})(?:v\d+)?",
        r"(?:(?:\s*-\s*|\s*)ep?(\d{1,4})|-(\d{1,4}))?(?:$|[^\p{L}\d])",
    );
    CROSS = r"(?i)(?:^|[\s\-(])(\d{1,2})x(\d{2,3})(?:v\d+)?(?:$|[^\p{L}\d])";
    WORD = concat!(
        r"(?i)(?:^|[\s\-,(])(?:(?:[ée]pisodes?|[ée]ps?|episod(?:io|ul|e)?s?|epis[óo]dios?|folgen?",
        r"|cap[íi]tulos?|puntata|odcinek|epizod[ay]?|b[öo]l[üu]m|avsnitt|aflevering|jakso|tập",
        r"|эпизод|серия|серія|الحلقة|حلقة|ตอนที่|ตอน)\s*\.?\s*|#\s?)(\d{1,4})",
        r"(?:\s*[-~]\s*(\d{1,4}))?(?:v\d+)?(?:$|[^\p{L}\d])",
    );
    SHORT_WORD = r"(?i)(?:^|[\s\-(])e(\d{2,4})(?:v\d+)?(?:$|[^\p{L}\d])";
    KANJI = r"第\s*(\d{1,4})\s*[話话集回]";
    /// "5화", "5. Bölüm": the word comes after its number.
    WORD_AFTER = r"(?i)(?:^|[\s\-(])(\d{1,4})\s?(?:[화회]|\.?\s?(?:b[öo]l[üu]m|серия|серія))(?:$|[^\p{L}\d])";
    /// "Title 0005 - Episode title".
    NUMBER_THEN_TITLE = r"^(.*\S)\s+(\d{2,4})(?:v\d+)?\s+[-–—]\s+\D";
    /// Where the release part of a name starts, when it has dots for spaces and its title does
    /// not: "Some Title.E05.1080p".
    DOTTED_END = concat!(
        r"(?i)\.(?:(?:s\d{1,2})?e\d{1,4}|s\d{1,2}|\d{3,4}[pi]|web[ \-]?(?:dl|rip)?|blu[ \-]?ray|hdtv)",
        r"(?:\.|$)",
    );
    /// A word that tells one release of a series from another.
    RELEASE_WORD = r"(?i)^(?:remaster(?:ed)?|dub(?:bed)?|sub(?:bed|s)?|raw|uncut|uncensored)$";
    DASH = r"(?i)(?:^|\s)[-–—]\s*(\d{1,4})(?:v\d+)?(?:\s(?:end|fin))?(?:$|[\s\-–—,.])";
    LEADING = r"(?i)^(\d{1,4})(?:v\d+)?(?:(\s*[-–—.]\s*|\s+)(\S.*))?$";
    TRAILING = r"(?i)^(.*\S)??(?:^|[\s\-])(\d{1,4})(?:v\d+)?(?:\s(?:end|fin))?$";
    /// Words whose number is not an episode's.
    COUNTED = concat!(
        r"(?i)(?:^|[\s\-])(?:movies?|films?|parts?|parties?|cours?|season|saison|no\.?|n°|vol\.?",
        r"|volume|tome|arc|act|chapter|chapitre)$",
    );
    MOVIE = r"(?i)(?:^|\s)(?:movie|film|gekijou?ban)(?:$|\s)";
    MOVIE_END = r"(?i)(?:^|\s)(?:movie|film|gekijou?ban)$";
    /// A special numbered on its own.
    SPECIAL = r"(?i)^(?:(.*\S)[\s\-]+)?(?:sp[ée]cial|sp)\s*(\d{1,3})$";
    OVA = r"(?i)^(.*\S)\s+(ova|oav|oad|ona)\s*(\d{1,3})$";
    CREDITLESS = r"(?i)(?:^|[\s\-])(?:nc[ \-]?(?:op|ed)|creditless)(?:$|[\s\-\d])";
    /// Openings and the like, at the end of a name.
    EXTRA = concat!(
        r"(?:^|[\s\-])(?:OP|ED|PV|CM)\s*\d{0,2}[a-z]?(?:v\d+)?$",
        r"|(?i:(?:^|[\-–—]\s*)(?:openings?|endings?|trailers?|teasers?|previews?|menus?|bonus|",
        r"samples?|making[ \-]of|interviews?|clips?)\s*\d{0,2}$)",
        r"|(?i:(?:^|\s)(?:opening|ending|trailer|teaser|preview|menu|bonus|sample|clip)\s*\d{1,2}$)",
    );
    EXTRA_FOLDER = concat!(
        r"(?i)^(?:nc(?:op|ed)?s?|extras?|bonus|menus?|creditless.*|op\s*[&+\-]?\s*ed|pvs?|cms?",
        r"|trailers?|samples?|featurettes?|scans?|openings?|endings?|interviews?)$",
    );
    SEASON_FOLDER = concat!(
        r"(?i)^(?:(?:season|saison|s)\s*(\d{1,2})|(\d{1,2})(?:st|nd|rd|th|e|[eè]me|[eè]re)\s+",
        r"(?:season|saison))(?:\s*[-:].*)?$",
    );
    SPECIALS_FOLDER = r"(?i)^(?:specials?|sp[ée]cial|sp[ée]ciaux|sps?)$";
    LAST_SEASON = concat!(
        r"(?i)^(?:(.*\S)??[\s\-–—,:(]+|^)(?:(?:season|saison|s)\s*(\d{1,2})",
        r"|(\d{1,2})(?:st|nd|rd|th|e|[eè]me|[eè]re)\s+(?:season|saison)|第\s*(\d{1,2})\s*期",
        r"|(\d{1,2})\s*(?:기|期))\)?$",
    );
    INNER_SEASON = concat!(
        r"(?i)(?:^|\s)(?:(?:season|saison)\s*(\d{1,2})|(\d{1,2})(?:st|nd|rd|th|e|[eè]me|[eè]re)",
        r"\s+(?:season|saison))(?:$|\s)",
    );
    /// What a folder says of the episodes it holds.
    LAST_EPISODES = r"(?i)[\s\-]+(?:\d{1,4}\s*[-~]\s*\d{1,4}|batch|complete|int[ée]grale)$";
    ABSOLUTE = r"^(.*\S)\s+[-–—]\s*\d{1,4}$";
}

/// A name without its brackets, its separators and its release words.
#[derive(Debug, Default)]
struct Tidy {
    text: String,
    year: Option<i32>,
    /// A number alone in square brackets.
    number: Option<u32>,
    /// The other square brackets, in order: the release group first.
    groups: Vec<String>,
    /// Whether it held words of a release.
    noisy: bool,
    /// Whether it covers several episodes.
    batch: bool,
}

impl Tidy {
    fn of(name: &str) -> Self {
        let mut tidy = Self::default();
        let mut name = name.replace('_', " ");
        // "Title.S01E05.1080p" has dots for spaces, "Title no. 8 - 05" does not.
        let dotted = !outside_brackets(&name).trim().contains(char::is_whitespace);
        if dotted {
            name = name.replace('.', " ");
        } else if let Some(found) = DOTTED_END.find(&name) {
            let end = name.split_off(found.start());
            name.push_str(&end.replace('.', " "));
        }
        let mut text = String::with_capacity(name.len());
        let mut rest = name.as_str();
        while let Some((before, open, inside, after)) = next_bracket(rest) {
            text.push_str(before);
            text.push(' ');
            tidy.bracket(open, inside.trim(), &mut text);
            rest = after;
        }
        text.push_str(rest);
        let mut text = spaced(&text);
        let noise = match dotted {
            // A name without spaces is a release's: its soft words are not its title's.
            true => [NOISE.find(&text), SOFT_NOISE.find(&text)]
                .into_iter()
                .flatten()
                .map(|found| found.start())
                .filter(|at| *at > 0)
                .min(),
            false => NOISE.find(&text).map(|found| found.start()),
        };
        if let Some(at) = noise {
            text.truncate(at);
            tidy.noisy = true;
        }
        text = clean_detected_title(&text);
        if (dotted || tidy.noisy)
            && let Some(found) = LAST_YEAR.captures(&text)
        {
            tidy.year = tidy.year.or_else(|| found[2].parse().ok());
            text = found[1].to_owned();
        }
        tidy.text = text.trim_end_matches(['-', '–', '—', ' ']).to_owned();
        tidy
    }

    /// Files what a pair of brackets holds. What belongs to the title goes back to `text`.
    fn bracket(&mut self, open: char, inside: &str, text: &mut String) {
        if inside.is_empty() || open == '{' {
            return;
        }
        if YEAR.is_match(inside) {
            self.year = self.year.or_else(|| inside.parse().ok());
        } else if range(inside).is_some() {
            self.batch = true;
        } else if CHECKSUM.is_match(inside) && inside.contains(|c: char| c.is_ascii_digit())
            || NOISE.is_match(inside)
            || SOFT_NOISE.is_match(inside)
        {
            self.noisy = true;
        } else if open != '(' {
            match BRACKET_NUMBER.captures(inside) {
                Some(found) => self.number = self.number.or_else(|| found[1].parse().ok()),
                None => self.groups.push(inside.to_owned()),
            }
        } else {
            text.push('(');
            text.push_str(inside);
            text.push_str(") ");
        }
    }
}

/// What the folders of a file say of it.
#[derive(Debug, Default)]
struct Above {
    title: Option<String>,
    season: Option<u32>,
    year: Option<i32>,
    /// Whether the file is in a folder of openings, trailers or the like.
    extra: bool,
}

impl Above {
    /// Reads the folders of a file, the nearest first.
    fn read(folders: &[&str]) -> Self {
        let mut above = Self::default();
        for (at, folder) in folders.iter().enumerate() {
            let tidy = Tidy::of(folder);
            if at == 0 && EXTRA_FOLDER.is_match(&tidy.text) {
                above.extra = true;
                return above;
            }
            if let Some(found) = SEASON_FOLDER.captures(&tidy.text) {
                above.season = above.season.or_else(|| first_number(&found));
                continue;
            }
            if SPECIALS_FOLDER.is_match(&tidy.text) {
                above.season = above.season.or(Some(0));
                continue;
            }
            let text = LAST_EPISODES.replace(&tidy.text, "").into_owned();
            let (title, season) = without_season(&text);
            let title = title.trim_matches(EDGES);
            let known = SHELVES.contains(&normalize_title(title).as_str());
            if title.chars().any(char::is_alphanumeric) && !known {
                above.title = Some(title.to_owned());
                above.season = above.season.or(season);
                above.year = tidy.year;
            }
            break;
        }
        above
    }

    /// Whether a text is the title of the folder.
    fn names(&self, text: &str) -> bool {
        self.title
            .as_ref()
            .is_some_and(|title| normalize_title(title) == normalize_title(text))
    }
}

/// Where the number of an episode was found in a name.
struct Marker<'a> {
    before: &'a str,
    season: Option<u32>,
    episode: u32,
    after: &'a str,
}

fn read(name: &str, above: &Above) -> Result<FileName, Refusal> {
    let tidy = Tidy::of(name);
    let text = tidy.text.as_str();
    let creditless = tidy.groups.iter().any(|group| CREDITLESS.is_match(group));
    if above.extra || creditless || CREDITLESS.is_match(text) {
        return Err(Refusal::Extra);
    }
    if let Some(marker) = written(text)? {
        return finish(&tidy, above, marker);
    }
    if EXTRA.is_match(text) {
        return Err(Refusal::Extra);
    }
    if let Some(marker) = guessed(&tidy, above)? {
        return finish(&tidy, above, marker);
    }
    if tidy.batch {
        return Err(Refusal::Batch);
    }
    movie(&tidy, above)
}

/// An episode announced as one: "S01E05", "1x05", "Episode 5".
fn written(text: &str) -> Result<Option<Marker<'_>>, Refusal> {
    if let Some(found) = SEASON_EPISODE.captures(text) {
        let last = found.get(3).or_else(|| found.get(4));
        let marker = Marker::at(text, &found, Some(1), 2)?;
        return several(marker, last.map(|last| last.as_str())).map(Some);
    }
    if let Some(found) = CROSS.captures(text) {
        return Marker::at(text, &found, Some(1), 2).map(Some);
    }
    if let Some(found) = WORD.captures(text) {
        let last = found.get(2).map(|last| last.as_str());
        return several(Marker::at(text, &found, None, 1)?, last).map(Some);
    }
    for pattern in [&SHORT_WORD, &KANJI, &WORD_AFTER] {
        if let Some(found) = pattern.captures(text) {
            return Marker::at(text, &found, None, 1).map(Some);
        }
    }
    Ok(None)
}

/// An episode that is only a number, by its place in the name.
fn guessed<'a>(tidy: &'a Tidy, above: &Above) -> Result<Option<Marker<'a>>, Refusal> {
    let text = tidy.text.as_str();
    // "Title 2-05" is not a range: one is written with as many digits on both sides.
    if let Some(found) = range(text).filter(|found| &found[2] != "-" || found[1].len() > 1) {
        return several(Marker::at(text, &found, None, 1)?, Some(&found[3])).map(Some);
    }
    if let Some(marker) = after_dash(text)? {
        return Ok(Some(marker));
    }
    if let Some(marker) = before_title(text, above) {
        return Ok(Some(marker));
    }
    if let Some(found) = SPECIAL.captures(text) {
        return Ok(number(&found[2]).map(|episode| Marker {
            before: found.get(1).map_or("", |before| before.as_str()),
            season: Some(0),
            episode,
            after: "",
        }));
    }
    if let Some(found) = OVA.captures(text) {
        let kind = found.get(2).map_or(0, |kind| kind.end());
        return Ok(number(&found[3]).map(|episode| Marker {
            before: &text[..kind],
            season: None,
            episode,
            after: "",
        }));
    }
    if let Some(episode) = tidy.number {
        return Ok(Some(Marker {
            before: text,
            season: None,
            episode,
            after: "",
        }));
    }
    if let Some(marker) = leading(text) {
        return Ok(Some(marker));
    }
    Ok(trailing(text, above))
}

/// "Title - 05". The number the rest of the name leaves alone wins: in "Title - 2 Words - 05"
/// it is the last one.
fn after_dash(text: &str) -> Result<Option<Marker<'_>>, Refusal> {
    let mut weak = None;
    let mut from = 0;
    while let Some(found) = DASH.captures_at(text, from) {
        let digits = found.get(1).map_or("", |digits| digits.as_str());
        // The space after a number may be the one before the next dash.
        from = found.get(1).map_or(text.len(), |digits| digits.end());
        if number(digits).is_none_or(is_year) {
            continue;
        }
        let marker = Marker::at(text, &found, None, 1)?;
        let rest = marker.after.trim_start();
        if rest.is_empty() || rest.starts_with(['-', '–', '—']) {
            return Ok(Some(marker));
        }
        if digits.len() >= 2 && weak.is_none() {
            weak = Some(marker);
        }
    }
    Ok(weak)
}

/// "Title 0005 - Episode title". The folder has to be called "Title", unless the number is
/// written as only an episode's is: "Title 88 - Subtitle" is a film's name.
fn before_title<'a>(text: &'a str, above: &Above) -> Option<Marker<'a>> {
    let found = NUMBER_THEN_TITLE.captures(text)?;
    let (before, digits) = (found.get(1)?, found.get(2)?);
    let episode = number(digits.as_str())?;
    let padded = digits.as_str().starts_with('0') && digits.len() <= 3;
    let named = above.names(before.as_str());
    if is_year(episode) || COUNTED.is_match(before.as_str()) || !(named || padded) {
        return None;
    }
    Some(Marker {
        before: before.as_str(),
        season: None,
        episode,
        after: &text[digits.end()..],
    })
}

/// "05 - Episode title", or the number alone.
fn leading(text: &str) -> Option<Marker<'_>> {
    let found = LEADING.captures(text)?;
    let digits = found.get(1)?.as_str();
    let after = found.get(3).map_or("", |after| after.as_str());
    let episode = number(digits)?;
    let spaced = found
        .get(2)
        .is_some_and(|separator| separator.as_str().trim().is_empty());
    // "86 Something" is a title, "05 Something" an episode.
    if spaced && !digits.starts_with('0') || is_year(episode) {
        return None;
    }
    Some(Marker {
        before: "",
        season: None,
        episode,
        after,
    })
}

/// "Title 05". A lone digit is a sequel's, unless the folder is called "Title".
fn trailing<'a>(text: &'a str, above: &Above) -> Option<Marker<'a>> {
    let found = TRAILING.captures(text)?;
    let before = found.get(1)?.as_str();
    let digits = found.get(2)?.as_str();
    let episode = number(digits)?;
    let sequel = digits.len() < 2 && !above.names(before);
    if is_year(episode) || sequel || above.names(text) || COUNTED.is_match(before) {
        return None;
    }
    Some(Marker {
        before,
        season: None,
        episode,
        after: "",
    })
}

impl<'a> Marker<'a> {
    /// The marker a pattern found, whose groups give the season and the episode. A number with
    /// a decimal is a recap's, which no list counts.
    fn at(
        text: &'a str,
        found: &Captures<'a>,
        season: Option<usize>,
        episode: usize,
    ) -> Result<Self, Refusal> {
        let whole = found.get(0).ok_or(Refusal::NoTitle)?;
        let digits = found.get(episode).ok_or(Refusal::NoTitle)?;
        let after = &text[digits.end()..];
        let mut next = after.chars();
        if next.next() == Some('.') && next.next().is_some_and(|c| c.is_ascii_digit()) {
            return Err(Refusal::Extra);
        }
        // What follows starts where the pattern ends, but for the character it looked at.
        let end = whole
            .as_str()
            .char_indices()
            .next_back()
            .filter(|(_, last)| !last.is_alphanumeric())
            .map_or_else(|| whole.end(), |(at, _)| whole.start() + at)
            .max(digits.end());
        Ok(Self {
            before: &text[..whole.start()],
            season: season
                .and_then(|group| found.get(group))
                .and_then(|season| number(season.as_str())),
            episode: number(digits.as_str()).ok_or(Refusal::NoTitle)?,
            after: &text[end..],
        })
    }
}

/// Two episodes in a row in one file count as the first. More is a batch.
fn several<'a>(marker: Marker<'a>, last: Option<&str>) -> Result<Marker<'a>, Refusal> {
    match last.and_then(number) {
        Some(last) if last > marker.episode + 1 => Err(Refusal::Batch),
        _ => Ok(marker),
    }
}

fn finish(tidy: &Tidy, above: &Above, marker: Marker<'_>) -> Result<FileName, Refusal> {
    let mut before = marker.before.trim_end_matches(['(', '-', '–', '—', ' ']);
    // "Title - 17 (S02E05)" counts from the start of the series too.
    if marker.season.is_some()
        && let Some(found) = ABSOLUTE.captures(before)
    {
        before = found.get(1).map_or(before, |title| title.as_str());
    }
    let mut year = tidy.year;
    if let Some(found) = LAST_YEAR.captures(before)
        && (tidy.noisy || !tidy.text.contains(" - "))
    {
        year = year.or_else(|| found[2].parse().ok());
        before = found.get(1).map_or(before, |title| title.as_str());
    }
    let (title, written) = without_season(before);
    let mut title = title.trim_matches(EDGES).to_owned();
    let mut season = marker.season.or(written);
    if !title.chars().any(char::is_alphanumeric) {
        // "[Group][Title][05]", else the folder.
        if let Some(group) = tidy.groups.get(1) {
            let (group, written) = without_season(group);
            title = clean_detected_title(group.trim_matches(EDGES));
            season = season.or(written);
        } else {
            title = above.title.clone().ok_or(Refusal::NoTitle)?;
            year = year.or(above.year);
        }
    }
    let title = balanced(clean_detected_title(&title));
    if title.is_empty() {
        return Err(Refusal::NoTitle);
    }
    Ok(FileName {
        movie: marker.episode <= 1 && MOVIE_END.is_match(&title),
        season: season.or(above.season),
        episode: Some(marker.episode),
        episode_title: episode_title(marker.after),
        year,
        title,
    })
}

/// A name with no episode is a movie, or a season in one file.
fn movie(tidy: &Tidy, above: &Above) -> Result<FileName, Refusal> {
    let text = match tidy.text.chars().any(char::is_alphanumeric) {
        true => tidy.text.as_str(),
        false => tidy.groups.get(1).map_or("", String::as_str),
    };
    let (title, season) = without_season(text);
    if season.is_some() {
        return Err(Refusal::Batch);
    }
    let title = balanced(title.trim_matches(EDGES).to_owned());
    if title.is_empty() {
        return Err(Refusal::NoTitle);
    }
    Ok(FileName {
        year: tidy
            .year
            .or_else(|| above.year.filter(|_| above.names(&title))),
        title,
        movie: true,
        ..FileName::default()
    })
}

/// The first and the last of several episodes, "01-12", which years are not.
fn range(text: &str) -> Option<Captures<'_>> {
    let found = RANGE.captures(text)?;
    let (from, to) = (number(&found[1])?, number(&found[3])?);
    (from < to && !is_year(from) && !is_year(to)).then_some(found)
}

fn episode_title(after: &str) -> Option<String> {
    let after = after.trim_start_matches(EDGES);
    let title = balanced(clean_detected_title(after));
    title.chars().any(char::is_alphabetic).then_some(title)
}

/// Takes the season off the end of a title. One written further in stays there, since what
/// follows it may be a part of the title.
fn without_season(title: &str) -> (&str, Option<u32>) {
    if let Some(found) = LAST_SEASON.captures(title.trim_end()) {
        let season = (2..=5).find_map(|group| number(found.get(group)?.as_str()));
        return (found.get(1).map_or("", |title| title.as_str()), season);
    }
    let inner = INNER_SEASON.captures(title);
    (title, inner.and_then(|found| first_number(&found)))
}

/// Closes the parenthesis that trimming opened: "Title (TV" is "Title (TV)".
fn balanced(mut title: String) -> String {
    if title.contains('(') && !title.contains(')') {
        title.push(')');
    }
    title
}

fn first_number(found: &Captures<'_>) -> Option<u32> {
    found
        .iter()
        .skip(1)
        .flatten()
        .find_map(|group| number(group.as_str()))
}

fn number(digits: &str) -> Option<u32> {
    digits.parse().ok()
}

fn is_year(number: u32) -> bool {
    (1950..2100).contains(&number)
}

fn spaced(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The next pair of brackets: what is before it, its kind, what it holds, what is after it.
fn next_bracket(text: &str) -> Option<(&str, char, &str, &str)> {
    let (at, open) = text
        .char_indices()
        .find(|(_, c)| matches!(c, '[' | '(' | '{' | '【'))?;
    let close = match open {
        '[' => ']',
        '(' => ')',
        '{' => '}',
        _ => '】',
    };
    let inside = &text[at + open.len_utf8()..];
    let end = inside.find(close)?;
    Some((
        &text[..at],
        open,
        &inside[..end],
        &inside[end + close.len_utf8()..],
    ))
}

fn outside_brackets(mut text: &str) -> String {
    let mut outside = String::new();
    while let Some((before, _, _, after)) = next_bracket(text) {
        outside.push_str(before);
        text = after;
    }
    outside.push_str(text);
    outside
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Title, season and episode of a path.
    fn path(path: &str) -> (String, Option<u32>, Option<u32>) {
        let found = read_path(Path::new(path)).unwrap_or_else(|e| panic!("{path}: {e}"));
        (found.title, found.season, found.episode)
    }

    fn check(cases: &[(&str, &str, Option<u32>, Option<u32>)]) {
        for (name, title, season, episode) in cases {
            assert_eq!(
                path(name),
                ((*title).to_owned(), *season, *episode),
                "{name}"
            );
        }
    }

    #[test]
    fn the_file_of_the_episode_beside_is_found_by_what_the_names_say() {
        let files: Vec<PathBuf> = [
            "[A] Show - 04 [1080p].mkv",
            "[A] Show - 05 [1080p].mkv",
            "[A] Show - 06 [720p].mkv",
            "[A] Show - 06 [1080p].mkv",
            "[A] Show - 06 [1080p].ass",
            "Show Two - 06.mkv",
            "Show S2E06.mkv",
        ]
        .map(|name| Path::new("/v").join(name))
        .into();
        let from = |at: usize, next| beside(&files[at], &files, next);
        assert_eq!(from(1, true), Some(&files[3]));
        assert_eq!(from(1, false), Some(&files[0]));
        assert_eq!(from(0, false), None);
        assert_eq!(from(3, true), None);
    }

    #[test]
    fn a_number_before_the_title_of_the_episode_is_the_episode_s() {
        check(&[
            (
                "Some Show (TV WEB-DL) [me]/Some Show 0005 - The Long Way (TV WEB-DL).mkv",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "Some Show 005 - The Long Way.mkv",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "Some Show/Some Show 112 - The Way.mkv",
                "Some Show",
                None,
                Some(112),
            ),
        ]);
        for film in [
            "Area 88 - The Way.mkv",
            "Suit 0083 - The Way.mkv",
            "Show/Area 88 - The Way.mkv",
        ] {
            assert_eq!(
                read_path(Path::new(film)).map(|found| found.episode),
                Ok(None),
                "{film}"
            );
        }
    }

    #[test]
    fn an_episode_is_read_in_other_languages() {
        check(&[
            (
                "Some Show Dub (Team)/الحلقة 06.mp4",
                "Some Show Dub (Team)",
                None,
                Some(6),
            ),
            ("Some Show - Folge 12.mkv", "Some Show", None, Some(12)),
            ("Some Show Capítulo 3.mkv", "Some Show", None, Some(3)),
            ("Some Show 5. Bölüm.mkv", "Some Show", None, Some(5)),
            ("어떤 만화 12화.mp4", "어떤 만화", None, Some(12)),
            (
                "어떤 만화 04기 1~52화/어떤 만화 04기.E04.1080p.WEB-DL.x264.AAC.mp4",
                "어떤 만화",
                Some(4),
                Some(4),
            ),
            ("Some Show.S02E07.720p.mkv", "Some Show", Some(2), Some(7)),
            ("Dr. Somebody.E07.720p.mkv", "Dr. Somebody", None, Some(7)),
        ]);
    }

    #[test]
    fn what_a_release_adds_to_a_title_can_be_left_out() {
        assert_eq!(without_release("Some Show Remastered"), ["Some Show"]);
        assert_eq!(
            without_release("Some Show Somewhere Dub (Someone Else)"),
            ["Some Show Somewhere", "Some Show"]
        );
        assert!(without_release("Some Show Zero").is_empty());
        assert!(without_release("Dub").is_empty());
    }

    #[test]
    fn release_names_give_the_title_and_the_episode() {
        check(&[
            (
                "[Group] Some Show - 05 (1080p) [1A2B3C4D].mkv",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "[Group] Some Show - 05v2 (1080p) [1A2B3C4D].mkv",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "[Group]_Some_Show_-_05_[720p].mp4",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "[Group] Some Show - 12 END [BD 1080p].mkv",
                "Some Show",
                None,
                Some(12),
            ),
            (
                "[Group][Some Show][05][1080p].mkv",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "[Group] Some Show [05][WEB-DL].mkv",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "Some.Show.S01E05.1080p.WEB.x264-GRP.mkv",
                "Some Show",
                Some(1),
                Some(5),
            ),
            ("Some.Show.S02E05.mkv", "Some Show", Some(2), Some(5)),
            (
                "Some.Show.E05.MULTI.1080p.WEB.H.264.mkv",
                "Some Show",
                None,
                Some(5),
            ),
            ("Some Show S02E05.mkv", "Some Show", Some(2), Some(5)),
            (
                "Some Show - s02e05 - Name.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            ("Some Show S2 E5.mkv", "Some Show", Some(2), Some(5)),
            ("Some Show 2x05.mkv", "Some Show", Some(2), Some(5)),
            ("Some Show - Episode 5.mkv", "Some Show", None, Some(5)),
            ("Some Show Ep. 05.mkv", "Some Show", None, Some(5)),
            ("Some Show #05.mkv", "Some Show", None, Some(5)),
            ("Some Show 05.mkv", "Some Show", None, Some(5)),
            ("Some Show 05 VOSTFR.mkv", "Some Show", None, Some(5)),
            ("Some_Show_05_VF.avi", "Some Show", None, Some(5)),
            ("Some Show 第05話.mkv", "Some Show", None, Some(5)),
        ]);
    }

    #[test]
    fn a_season_leaves_the_title_it_is_written_in() {
        check(&[
            (
                "Some Show 2nd Season - 05.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            ("Some Show Season 2 - 05.mkv", "Some Show", Some(2), Some(5)),
            ("Some Show S2 - 05.mkv", "Some Show", Some(2), Some(5)),
            (
                "[Group] Some Show (Season 2) - 05 [1080p].mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            ("Some Show Saison 2 - 05.mkv", "Some Show", Some(2), Some(5)),
            (
                "Some Show 2ème Saison Épisode 5 VOSTFR.mp4",
                "Some Show",
                Some(2),
                Some(5),
            ),
            (
                "Some Show - Saison 2 - épisode 05.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            ("Some Show 第2期 第05話.mkv", "Some Show", Some(2), Some(5)),
            // What follows the season may belong to the title.
            (
                "Some Show Season 2 Part 2 - 05.mkv",
                "Some Show Season 2 Part 2",
                Some(2),
                Some(5),
            ),
            (
                "Some Show Part 2 - 05.mkv",
                "Some Show Part 2",
                None,
                Some(5),
            ),
        ]);
    }

    #[test]
    fn the_numbers_of_a_title_stay_in_it() {
        check(&[
            ("Some Show 86 - 03.mkv", "Some Show 86", None, Some(3)),
            ("86 - 03.mkv", "86", None, Some(3)),
            ("[Group] 86 - 03 [1080p].mkv", "86", None, Some(3)),
            ("Some Show No. 8 - 05.mkv", "Some Show No. 8", None, Some(5)),
            ("Some Show 2 - 05.mkv", "Some Show 2", None, Some(5)),
            ("Some Show 2-05.mkv", "Some Show 2", None, Some(5)),
            (
                "Some Show 12 - 05 - Name.mkv",
                "Some Show 12",
                None,
                Some(5),
            ),
            (
                "Dr. Some Vs. Show - 05.mkv",
                "Dr. Some Vs. Show",
                None,
                Some(5),
            ),
            ("Some.Show.86.-.05.1080p.mkv", "Some Show 86", None, Some(5)),
            (
                "[Group] Some-Show - 05 [E5D4C3B2].mkv",
                "Some-Show",
                None,
                Some(5),
            ),
            ("Some Show 1999 - 05.mkv", "Some Show 1999", None, Some(5)),
            (
                "Some Show - 3 Words - 05.mkv",
                "Some Show - 3 Words",
                None,
                Some(5),
            ),
            (
                "Some.Show.100.S01E05.720p.mkv",
                "Some Show 100",
                Some(1),
                Some(5),
            ),
            (
                "[Group] Some Show (TV) - 05.mkv",
                "Some Show (TV)",
                None,
                Some(5),
            ),
            // Counted from the first season on.
            ("Some Show - 1071.mkv", "Some Show", None, Some(1071)),
            (
                "[Group] Some Show - 17 (S02E05) [1080p].mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
        ]);
    }

    #[test]
    fn a_file_with_only_a_number_is_named_by_its_folder() {
        check(&[
            (
                r"D:\Videos\Some Show\Season 2\05 - Episode title.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            (
                "/home/me/Some Show/Saison 2/05.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            ("/a/Some Show/S01E05.mkv", "Some Show", Some(1), Some(5)),
            (
                "/a/Some Show/Season 02/Episode 05.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            (
                "/a/[Group] Some Show (01-12) [BD 1080p]/05.mkv",
                "Some Show",
                None,
                Some(5),
            ),
            (
                "/a/Some.Show.S02.1080p.WEB.x264-GRP/05.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            (
                "/a/Some Show/Specials/01 - Name.mkv",
                "Some Show",
                Some(0),
                Some(1),
            ),
            (
                "/a/Some Show/Season 2/Some Show - 05.mkv",
                "Some Show",
                Some(2),
                Some(5),
            ),
            // A lone digit is an episode only beside the folder of the same name.
            ("/a/Some Show/Some Show 3.mkv", "Some Show", None, Some(3)),
            (r"\\?\C:\Some Show\05.mkv", "Some Show", None, Some(5)),
            (
                r"\\server\share\Some Show\05.mkv",
                "Some Show",
                None,
                Some(5),
            ),
        ]);
        for shelf in [
            r"D:\Anime\05.mkv",
            r"D:\05.mkv",
            "/home/me/Téléchargements/S01E05.mkv",
        ] {
            assert_eq!(
                read_path(Path::new(shelf)),
                Err(Refusal::NoTitle),
                "{shelf}"
            );
        }
    }

    #[test]
    fn a_name_without_an_episode_is_a_movie() {
        for (name, title, year) in [
            (
                "[Group] Some Movie (2019) [BD 1080p].mkv",
                "Some Movie",
                Some(2019),
            ),
            (
                "Some.Title.2019.1080p.BluRay.x265-GRP.mkv",
                "Some Title",
                Some(2019),
            ),
            ("Some Show Movie 3.mkv", "Some Show Movie 3", None),
            ("Some Show Film 02.mkv", "Some Show Film 02", None),
            ("Some Title 2.mkv", "Some Title 2", None),
            ("/a/Some Title 86/Some Title 86.mkv", "Some Title 86", None),
        ] {
            let found = read_path(Path::new(name)).expect(name);
            assert_eq!(found.title, title, "{name}");
            assert_eq!(found.year, year, "{name}");
            assert_eq!((found.movie, found.episode), (true, None), "{name}");
        }
    }

    #[test]
    fn years_and_episode_titles_are_kept_apart() {
        let read = |name: &str| read_path(Path::new(name)).expect(name);
        let found = read("Some Show (2019) - S01E05 - The Name [1080p].mkv");
        assert_eq!(found.title, "Some Show");
        assert_eq!(found.year, Some(2019));
        assert_eq!(found.episode_title.as_deref(), Some("The Name"));
        let found = read("Some.Show.2019.S01E05.The.Name.1080p.WEB.mkv");
        assert_eq!(
            (found.title.as_str(), found.year),
            ("Some Show", Some(2019))
        );
        assert_eq!(found.episode_title.as_deref(), Some("The Name"));
        let found = read("/a/Some Show (2019)/05 - The Name.mkv");
        assert_eq!(
            (found.title.as_str(), found.year),
            ("Some Show", Some(2019))
        );
        assert_eq!(found.episode_title.as_deref(), Some("The Name"));
        assert_eq!(read("Some Show - 05 (1080p).mkv").episode_title, None);
    }

    #[test]
    fn what_is_not_one_episode_is_refused() {
        for (name, refusal) in [
            ("[Group] Some Show - NCOP1 [1080p].mkv", Refusal::Extra),
            ("[Group] Some Show NCED 02 [1080p].mkv", Refusal::Extra),
            ("Some Show - OP 01.mkv", Refusal::Extra),
            ("Some Show - ED2.mkv", Refusal::Extra),
            ("Some Show - PV.mkv", Refusal::Extra),
            ("Some Show - Menu 1.mkv", Refusal::Extra),
            ("Some Show - Creditless Opening.mkv", Refusal::Extra),
            ("Some Show - Trailer.mkv", Refusal::Extra),
            ("/a/Some Show/Extras/Something 01.mkv", Refusal::Extra),
            ("Some Show - 12.5.mkv", Refusal::Extra),
            ("[Group] Some Show - 01-12 [1080p].mkv", Refusal::Batch),
            ("[Group] Some Show (01~12) [1080p].mkv", Refusal::Batch),
            ("[Group] Some Show (1-12) [1080p].mkv", Refusal::Batch),
            ("Some Show Episodes 1-12.mkv", Refusal::Batch),
            ("Some.Show.S01E01-E12.1080p.mkv", Refusal::Batch),
            ("Some.Show.S01.1080p.WEB.mkv", Refusal::Batch),
            ("[Group][1080p].mkv", Refusal::NoTitle),
        ] {
            assert_eq!(read_path(Path::new(name)), Err(refusal), "{name}");
        }
        // Words of a title that look like them, and two episodes in one file.
        check(&[
            (
                "Some Show - S01E05 - The Ending.mkv",
                "Some Show",
                Some(1),
                Some(5),
            ),
            ("The Menu Show - 05.mkv", "The Menu Show", None, Some(5)),
            ("Some.Show.S01E05E06.mkv", "Some Show", Some(1), Some(5)),
        ]);
    }

    #[test]
    fn specials_and_ovas_are_numbered_on_their_own() {
        check(&[
            ("Some Show SP1.mkv", "Some Show", Some(0), Some(1)),
            ("Some Show - Special 2.mkv", "Some Show", Some(0), Some(2)),
            ("Some Show OVA 2.mkv", "Some Show OVA", None, Some(2)),
            ("Some Show OVA - 02.mkv", "Some Show OVA", None, Some(2)),
        ]);
    }

    #[test]
    fn a_window_title_needs_to_look_like_a_video() {
        let read = |title: &str| read_title(title).map(|found| (found.title, found.episode));
        let show = |episode| Ok(("Some Show".to_owned(), Some(episode)));
        assert_eq!(read("Some Show - 05"), show(5));
        assert_eq!(read("Some Show - 05.mkv"), show(5));
        assert_eq!(read(r"D:\Videos\Some Show\05.mkv"), show(5));
        assert_eq!(read("Some Show S01E05 - Name"), show(5));
        assert_eq!(
            read("Some Movie (2019)"),
            Ok(("Some Movie".to_owned(), None))
        );
        assert_eq!(read("Preferences"), Err(Refusal::Unclear));
        assert_eq!(read("Some home video"), Err(Refusal::Unclear));
        assert_eq!(read(""), Err(Refusal::NoTitle));
    }

    #[test]
    fn videos_and_music_are_told_apart() {
        assert_eq!(media_kind("a.MKV"), Some(MediaKind::Video));
        assert_eq!(media_kind("a.flac"), Some(MediaKind::Sound));
        assert_eq!(media_kind("a.ass"), None);
        assert_eq!(media_kind("mkv"), None);
    }
}
