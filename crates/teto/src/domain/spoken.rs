//! The language the voices of an episode are in.
//!
//! It is read from what is watched only: the audio track that plays, when its player says it,
//! else the tags of a name or of a page ("VOSTFR", "VF", "[English Dub]"). The languages of the
//! app and of the user never count. Nothing is guessed: a name that says nothing, or two
//! things at once, gives `None`, and the caller shows the original voices.

use crate::domain::file_name::{is_release_text, is_release_word};

/// A language voices are recorded in: those AniList files voice actors under, and a few more
/// that an audio track may be in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Language {
    Japanese,
    Chinese,
    Korean,
    English,
    French,
    German,
    Spanish,
    Portuguese,
    Italian,
    Arabic,
    Catalan,
    Dutch,
    Filipino,
    Finnish,
    Hebrew,
    Hindi,
    Hungarian,
    Indonesian,
    Malay,
    Nepali,
    Polish,
    Russian,
    Swedish,
    Thai,
    Turkish,
    Ukrainian,
    Urdu,
    Vietnamese,
}

/// Every language with the codes a track may give it (ISO 639-1 first, then 639-2 and 639-3),
/// and its names in English, AniList's own included.
const LANGUAGES: &[(Language, &[&str], &[&str])] = &[
    (Language::Japanese, &["ja", "jpn"], &["japanese"]),
    (
        Language::Chinese,
        &["zh", "zho", "chi", "cmn", "yue"],
        &["chinese", "mandarin", "cantonese"],
    ),
    (Language::Korean, &["ko", "kor"], &["korean"]),
    (Language::English, &["en", "eng"], &["english"]),
    (Language::French, &["fr", "fra", "fre"], &["french"]),
    (Language::German, &["de", "deu", "ger"], &["german"]),
    (Language::Spanish, &["es", "spa"], &["spanish"]),
    (Language::Portuguese, &["pt", "por", "pob"], &["portuguese"]),
    (Language::Italian, &["it", "ita"], &["italian"]),
    (Language::Arabic, &["ar", "ara"], &["arabic"]),
    (Language::Catalan, &["ca", "cat"], &["catalan"]),
    (Language::Dutch, &["nl", "nld", "dut"], &["dutch"]),
    (
        Language::Filipino,
        &["tl", "tgl", "fil"],
        &["filipino", "tagalog"],
    ),
    (Language::Finnish, &["fi", "fin"], &["finnish"]),
    (Language::Hebrew, &["he", "iw", "heb"], &["hebrew"]),
    (Language::Hindi, &["hi", "hin"], &["hindi"]),
    (Language::Hungarian, &["hu", "hun"], &["hungarian"]),
    (Language::Indonesian, &["id", "ind"], &["indonesian"]),
    (
        Language::Malay,
        &["ms", "msa", "may"],
        &["malay", "malaysian"],
    ),
    (Language::Nepali, &["ne", "nep"], &["nepali"]),
    (Language::Polish, &["pl", "pol"], &["polish"]),
    (Language::Russian, &["ru", "rus"], &["russian"]),
    (Language::Swedish, &["sv", "swe"], &["swedish"]),
    (Language::Thai, &["th", "tha"], &["thai"]),
    (Language::Turkish, &["tr", "tur"], &["turkish"]),
    (Language::Ukrainian, &["uk", "ukr"], &["ukrainian"]),
    (Language::Urdu, &["ur", "urd"], &["urdu"]),
    (Language::Vietnamese, &["vi", "vie"], &["vietnamese"]),
];

/// The short ways to write a language beside "dub" or "sub". Not every code is there: "it",
/// "por" or "may" are ordinary words too.
const SPELLINGS: &[(&str, Language)] = &[
    ("jap", Language::Japanese),
    ("jpn", Language::Japanese),
    ("kor", Language::Korean),
    ("eng", Language::English),
    ("fr", Language::French),
    ("fre", Language::French),
    ("fra", Language::French),
    ("ger", Language::German),
    ("ita", Language::Italian),
    ("spa", Language::Spanish),
    ("es", Language::Spanish),
    ("pt", Language::Portuguese),
    ("pl", Language::Polish),
    ("ru", Language::Russian),
    ("rus", Language::Russian),
    ("tr", Language::Turkish),
    ("español", Language::Spanish),
    ("espanol", Language::Spanish),
    ("esp", Language::Spanish),
    ("castellano", Language::Spanish),
    ("latino", Language::Spanish),
    ("português", Language::Portuguese),
    ("portugues", Language::Portuguese),
    ("br", Language::Portuguese),
    ("ptbr", Language::Portuguese),
    ("deutsch", Language::German),
    ("français", Language::French),
    ("francais", Language::French),
    ("italiano", Language::Italian),
    ("indo", Language::Indonesian),
    ("japonais", Language::Japanese),
    ("chinois", Language::Chinese),
    ("coréen", Language::Korean),
    ("anglais", Language::English),
    ("allemand", Language::German),
    ("espagnol", Language::Spanish),
    ("portugais", Language::Portuguese),
    ("italien", Language::Italian),
    ("inglês", Language::English),
    ("inglés", Language::English),
    ("türkçe", Language::Turkish),
    ("turkce", Language::Turkish),
];

/// Languages that a release names alone only for its voices. The others ("English", "Spanish",
/// "Chinese"…) name its subtitles as often, so alone they say nothing.
const VOICED: &[&str] = &[
    "french",
    "german",
    "italian",
    "ita",
    "castellano",
    "latino",
    "hindi",
    "japanese",
    "jpn",
    "jap",
];

/// Words that name a dub and its language at once.
const DUBS: &[(&str, Language)] = &[
    ("vf", Language::French),
    ("vff", Language::French),
    ("vfq", Language::French),
    ("vfi", Language::French),
    ("truefrench", Language::French),
    ("dublado", Language::Portuguese),
    ("dublada", Language::Portuguese),
    ("doblado", Language::Spanish),
    ("doblada", Language::Spanish),
    ("dublaj", Language::Turkish),
    ("doppiato", Language::Italian),
    ("дубляж", Language::Russian),
    ("озвучка", Language::Russian),
    ("吹替", Language::Japanese),
    ("吹き替え", Language::Japanese),
    ("吹替え", Language::Japanese),
    ("吹替版", Language::Japanese),
    ("吹き替え版", Language::Japanese),
    ("日本語吹替", Language::Japanese),
    ("日本語吹替版", Language::Japanese),
    ("日本語吹き替え", Language::Japanese),
    ("日本語吹き替え版", Language::Japanese),
    ("더빙", Language::Korean),
    ("더빙판", Language::Korean),
    ("国语", Language::Chinese),
    ("國語", Language::Chinese),
    ("国配", Language::Chinese),
    ("中配", Language::Chinese),
    ("مدبلج", Language::Arabic),
    ("مدبلجة", Language::Arabic),
];
/// The same, short enough to be something else elsewhere: "VI" is a number too. They count only
/// among the words of a release, or alone beside the title.
const SHORT_DUBS: &[(&str, Language)] = &[
    ("ve", Language::Spanish),
    ("vi", Language::Italian),
    ("df", Language::German),
];
const DUBBED: &[&str] = &["dub", "dubs", "dubbed", "dubbing"];
const SUBBED: &[&str] = &[
    "sub",
    "subs",
    "subbed",
    "subtitled",
    "subtitles",
    "multisub",
    "multisubs",
    "subita",
    "subtitulado",
    "legendado",
    "субтитры",
    "مترجم",
    "مترجمة",
];
/// The word for "episode" in other languages than English: a lone "Dub" beside one of them is
/// not surely an English one.
const ELSEWHERE: &[&str] = &[
    "épisode",
    "folge",
    "folgen",
    "episodio",
    "episodios",
    "episódio",
    "capítulo",
    "capitulo",
    "capitulos",
    "puntata",
    "odcinek",
    "bölüm",
    "bolum",
    "avsnitt",
    "aflevering",
    "jakso",
];
/// Words of a release that `file_name` only knows as a part of a longer mark.
const MARKS: &[&str] = &[
    "audio",
    "episode",
    "ep",
    "season",
    "saison",
    "dl",
    "rip",
    "blu",
    "ray",
    "bit",
    "bits",
    "h",
    "x",
    "end",
    "fin",
    "final",
    "movie",
    "film",
    "ova",
    "streaming",
    "online",
    "mkv",
    "mp4",
    "avi",
];

impl Language {
    /// Every language there is.
    pub fn all() -> impl Iterator<Item = Self> {
        LANGUAGES.iter().map(|(language, _, _)| *language)
    }

    /// A language as an audio track or AniList names it: "fr", "fre", "fr-CA" or "French".
    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        let bare = text.split(['-', '_']).next().unwrap_or_default();
        LANGUAGES
            .iter()
            .find(|(_, codes, names)| codes.contains(&bare) || names.contains(&text.as_str()))
            .map(|(language, _, _)| *language)
    }

    /// The language in the description of an audio track, as "A: French [fre] (aac, 48000 Hz)".
    pub fn of_track(name: &str) -> Option<Self> {
        let coded = name.split(['[', ']']).skip(1).step_by(2);
        coded.into_iter().find_map(Self::read).or_else(|| {
            name.split(|c: char| !c.is_alphanumeric())
                .filter(|word| word.chars().count() > 3)
                .find_map(Self::read)
        })
    }

    /// The language anime of a country are first recorded in, by its ISO 3166 code.
    pub fn of_country(code: &str) -> Option<Self> {
        Some(match code {
            "JP" => Self::Japanese,
            "CN" | "TW" | "HK" | "MO" | "SG" => Self::Chinese,
            "KR" => Self::Korean,
            "US" | "GB" | "CA" | "AU" | "IE" | "NZ" => Self::English,
            "FR" => Self::French,
            "DE" | "AT" => Self::German,
            "ES" | "MX" | "AR" | "CL" | "CO" => Self::Spanish,
            "BR" | "PT" => Self::Portuguese,
            "IT" => Self::Italian,
            "PH" => Self::Filipino,
            "ID" => Self::Indonesian,
            "MY" => Self::Malay,
            "RU" => Self::Russian,
            "TH" => Self::Thai,
            "TR" => Self::Turkish,
            "VN" => Self::Vietnamese,
            _ => return None,
        })
    }

    /// Its ISO 639-1 code, which names it in the texts of the app too.
    pub fn code(self) -> &'static str {
        LANGUAGES
            .iter()
            .find(|(language, _, _)| *language == self)
            .map_or("", |(_, codes, _)| codes[0])
    }

    /// The language a word of a name stands for, beside "dub" or "sub".
    fn of_word(word: &str) -> Option<Self> {
        SPELLINGS
            .iter()
            .find(|(spelling, _)| *spelling == word)
            .map(|(_, language)| *language)
            .or_else(|| {
                let named = LANGUAGES
                    .iter()
                    .find(|(_, _, names)| names.contains(&word))?;
                Some(named.0)
            })
    }
}

/// What is known of the voices of an episode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Spoken {
    /// The ones it was first recorded with, whatever their language.
    Original,
    /// The ones of a language, which may be the original one.
    In(Language),
}

/// What one word of a name says of the voices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tag {
    /// A dub in a known language.
    Dub(Language),
    /// "Dub", whose language is beside it or nowhere.
    Dubbed,
    /// The original voices.
    Original,
    /// Subtitles, so the original voices unless a dub is named too.
    Subbed,
    /// Several audio tracks: nothing says which one plays.
    Several,
}

struct Word {
    text: String,
    /// Which part of the text it is in. Brackets, bars and dashes between spaces make parts.
    part: usize,
    /// Whether it belongs to the anime's title or to the site's name.
    named: bool,
}

impl Spoken {
    /// The language it stands for in an anime first recorded in `original`.
    pub fn language(self, original: Language) -> Language {
        match self {
            Self::Original => original,
            Self::In(language) => language,
        }
    }

    /// What the tags of `text` say, a file name or the title of a page. The words of `title`,
    /// the anime's as it was read there, and of the other `names` are never tags.
    pub fn of_text(text: &str, title: &str, names: &[&str]) -> Option<Self> {
        let mut words = split(text);
        let titled = name(&mut words, title);
        for other in names {
            name(&mut words, other);
        }
        let mut dubs: Vec<Language> = Vec::new();
        // Languages that may be the subtitles' and still make a bare one doubtful.
        let mut others: Vec<Language> = Vec::new();
        let (mut original, mut subbed, mut dubbed) = (false, false, false);
        let sound = sound_words(&words, titled);
        for (at, word) in words.iter().enumerate().filter(|(_, word)| !word.named) {
            let tag_at = |other: usize| tag(&words.get(other)?.text);
            match tag(&word.text) {
                Some(Tag::Dub(language)) => dubs.push(language),
                Some(Tag::Dubbed) => {
                    let around = [at.checked_sub(1), Some(at + 1)];
                    // "Sub/Dub" is a page that has both.
                    if around
                        .into_iter()
                        .flatten()
                        .any(|other| tag_at(other) == Some(Tag::Subbed))
                    {
                        return None;
                    }
                    match language_beside(&words, at) {
                        Some(language) => dubs.push(language),
                        None => dubbed = true,
                    }
                }
                Some(Tag::Original) => original = true,
                Some(Tag::Subbed) => subbed = true,
                Some(Tag::Several) => {
                    // "Multi Subs" speaks of the subtitles.
                    match tag_at(at + 1) == Some(Tag::Subbed) {
                        true => subbed = true,
                        false => return None,
                    }
                }
                None if !sound[at] => {}
                None if matches!(word.text.as_str(), "vo" | "raw") => original = true,
                None => {
                    if let Some(language) = short_dub(&words, at) {
                        dubs.push(language);
                        continue;
                    }
                    // The language of a "dub" or a "sub" was read with it.
                    let taken = (at.saturating_sub(1)..=at + 1)
                        .filter(|other| *other != at)
                        .any(|other| matches!(tag_at(other), Some(Tag::Dubbed | Tag::Subbed)));
                    match Language::of_word(&word.text) {
                        Some(_) if taken => {}
                        Some(language) if VOICED.contains(&word.text.as_str()) => {
                            dubs.push(language);
                            others.push(language);
                        }
                        Some(language) => others.push(language),
                        None => {}
                    }
                }
            }
        }
        dubs.sort_unstable();
        dubs.dedup();
        match dubs.as_slice() {
            [language] => {
                let alone = others.iter().all(|other| other == language);
                (alone && !original).then_some(Self::In(*language))
            }
            [] if dubbed => {
                let english = others.iter().all(|other| *other == Language::English);
                (english && !original && !subbed && !elsewhere(&words))
                    .then_some(Self::In(Language::English))
            }
            [] if original || subbed => Some(Self::Original),
            _ => None,
        }
    }

    /// What the address of a page says, by its path. Its site's own name is left out.
    pub fn of_address(address: &str, title: &str) -> Option<Self> {
        let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
        let path = &rest[rest.find(['/', '?'])?..];
        Self::of_text(&crate::domain::site::percent_decoded(path), title, &[])
    }
}

/// What a word says on its own, wherever it is outside the title.
fn tag(word: &str) -> Option<Tag> {
    if let Some((_, language)) = DUBS.iter().find(|(dub, _)| *dub == word) {
        return Some(Tag::Dub(*language));
    }
    if DUBBED.contains(&word) {
        return Some(Tag::Dubbed);
    }
    if SUBBED.contains(&word) || word == "subfrench" {
        return Some(Tag::Subbed);
    }
    if word.starts_with("vost") {
        return Some(Tag::Original);
    }
    if matches!(word, "multi" | "multiaudio" | "dual") {
        return Some(Tag::Several);
    }
    // "GerDub", "EngSub".
    let joined = |ends: &[&str]| {
        let bare = ends.iter().find_map(|end| word.strip_suffix(end))?;
        Language::of_word(bare)
    };
    if let Some(language) = joined(&["dub", "dubbed"]) {
        return Some(Tag::Dub(language));
    }
    joined(&["sub", "subs", "subbed"]).map(|_| Tag::Subbed)
}

/// The language named beside the "dub" at `at`: before it, as "German Dub", else after it.
fn language_beside(words: &[Word], at: usize) -> Option<Language> {
    let of = |other: usize| {
        let word = words.get(other)?;
        // A title read with a release's words may have kept the language of the dub.
        let free = other < at || !word.named;
        (free && word.part == words[at].part).then(|| Language::of_word(&word.text))?
    };
    // "DUB (Portuguese)": a bracket that holds the language alone.
    let bracket = || {
        let word = words.get(at + 1)?;
        let alone = words.get(at + 2).is_none_or(|next| next.part != word.part);
        let own = word.part == words[at].part + 1 && alone && !word.named;
        own.then(|| Language::of_word(&word.text))?
    };
    // "Dub PT-BR", "PT-BR Dub".
    at.checked_sub(1)
        .and_then(of)
        .or_else(|| of(at + 1))
        .or_else(bracket)
}

/// The language of a short tag, as "VI" for the Italian voices. It is read past the number of the
/// episode only: before it, "VI" is the number of a season.
fn short_dub(words: &[Word], at: usize) -> Option<Language> {
    let (_, language) = SHORT_DUBS.iter().find(|(dub, _)| *dub == words[at].text)?;
    let number = |word: &Word| !word.named && word.text.starts_with(|c: char| c.is_ascii_digit());
    words[..at].iter().any(number).then_some(*language)
}

/// Which words can be trusted to be a release's though they are ordinary ones ("French",
/// "Raw"): those between others of a release, up to a mark that no title has ("1080p"), or
/// that fill a whole part of a name whose title is known.
fn sound_words(words: &[Word], titled: bool) -> Vec<bool> {
    let known = |word: &Word| {
        let text = word.text.as_str();
        is_release_word(text)
            || MARKS.contains(&text)
            || tag(text).is_some()
            || ELSEWHERE.contains(&text)
            || SHORT_DUBS.iter().any(|(dub, _)| *dub == text)
            || Language::of_word(text).is_some()
            || text.starts_with(|c: char| c.is_ascii_digit())
            || numbered(text)
    };
    let mut sound = Vec::with_capacity(words.len());
    for part in words.chunk_by(|a, b| a.part == b.part && a.named == b.named) {
        let whole = titled && part.iter().all(known);
        for run in part.chunk_by(|a, b| known(a) == known(b)) {
            let texts: Vec<&str> = run.iter().map(|word| word.text.as_str()).collect();
            let marked = known(&run[0]) && is_release_text(&texts.join(" "));
            sound.extend(run.iter().map(|word| !word.named && (whole || marked)));
        }
    }
    sound
}

/// "S01", "E05" or "S01E05".
fn numbered(word: &str) -> bool {
    word.starts_with(['s', 'e'])
        && word.chars().any(|c| c.is_ascii_digit())
        && word
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, 's' | 'e' | 'p' | 'v'))
}

/// Whether the words around the title are of a language that is surely not English.
fn elsewhere(words: &[Word]) -> bool {
    words.iter().filter(|word| !word.named).any(|word| {
        ELSEWHERE.contains(&word.text.as_str())
            || word
                .text
                .chars()
                .any(|c| c.is_alphabetic() && !c.is_ascii())
    })
}

fn split(text: &str) -> Vec<Word> {
    let mut words: Vec<Word> = Vec::new();
    let (mut part, mut word) = (0, String::new());
    let mut chars = text.chars().peekable();
    let mut before = ' ';
    while let Some(c) = chars.next() {
        if c.is_alphanumeric() {
            word.extend(c.to_lowercase());
        } else {
            if !word.is_empty() {
                words.push(Word {
                    text: std::mem::take(&mut word),
                    part,
                    named: false,
                });
            }
            let dash = matches!(c, '-' | '–' | '—');
            let apart = before.is_whitespace() && chars.peek().is_none_or(|c| c.is_whitespace());
            if "[](){}【】|/\\,:•·?".contains(c) || dash && apart {
                part += 1;
            }
        }
        before = c;
    }
    if !word.is_empty() {
        words.push(Word {
            text: word,
            part,
            named: false,
        });
    }
    words
}

/// Marks the words of `name` wherever they follow each other. Whether they were found.
fn name(words: &mut [Word], name: &str) -> bool {
    let name = split(name);
    if name.is_empty() || name.len() > words.len() {
        return false;
    }
    let mut found = false;
    for at in 0..=words.len() - name.len() {
        let here = &mut words[at..at + name.len()];
        if here.iter().zip(&name).all(|(a, b)| a.text == b.text) {
            here.iter_mut().for_each(|word| word.named = true);
            found = true;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRENCH: Option<Spoken> = Some(Spoken::In(Language::French));
    const ENGLISH: Option<Spoken> = Some(Spoken::In(Language::English));
    const GERMAN: Option<Spoken> = Some(Spoken::In(Language::German));
    const SPANISH: Option<Spoken> = Some(Spoken::In(Language::Spanish));
    const ITALIAN: Option<Spoken> = Some(Spoken::In(Language::Italian));
    const PORTUGUESE: Option<Spoken> = Some(Spoken::In(Language::Portuguese));
    const JAPANESE: Option<Spoken> = Some(Spoken::In(Language::Japanese));
    const ORIGINAL: Option<Spoken> = Some(Spoken::Original);

    fn check(title: &str, cases: &[(&str, Option<Spoken>)]) {
        for (text, spoken) in cases {
            assert_eq!(Spoken::of_text(text, title, &[]), *spoken, "{text}");
        }
    }

    #[test]
    fn tags_say_which_voices_are_heard() {
        check(
            "Some Show",
            &[
                ("Some Show (2026) (VF) - 02 VF - 02", FRENCH),
                ("Some Show Episode 5 VOSTFR en streaming HD", ORIGINAL),
                ("[Group] Some Show - 05 [VFF 1080p]", FRENCH),
                ("Some.Show.S01E05.FRENCH.1080p.WEB.H264-GROUP", FRENCH),
                ("Some.Show.S01E05.SUBFRENCH.1080p.WEB.H264-GROUP", ORIGINAL),
                ("Some.Show.S01E05.TRUEFRENCH.DVDRip", FRENCH),
                ("Some Show 05 FRENCH.mkv", FRENCH),
                ("Some.Show.E05.GERMAN.DL.1080p.WEB.x264-GROUP", GERMAN),
                ("Some_Show_-_05_[English_Dub][720p]", ENGLISH),
                (
                    "Some Show Episode 5 English Dubbed Online for Free",
                    ENGLISH,
                ),
                ("Some Show - 05 [Eng Dub][Eng Sub]", ENGLISH),
                ("Some Show Folge 5 Ger Dub", GERMAN),
                ("Some Show - 05 GerDub 1080p", GERMAN),
                ("Some Show Capítulo 5 Latino", SPANISH),
                ("Some Show - 05 [Castellano]", SPANISH),
                ("Some Show 05 ITA", ITALIAN),
                ("Some Show 05 SUB ITA", ORIGINAL),
                (
                    "Some Show Episódio 5 Dublado",
                    Some(Spoken::In(Language::Portuguese)),
                ),
                ("Some Show - 05 VE", SPANISH),
                ("Some Show 05 VI - 05", ITALIAN),
                ("[Group] Some Show - 05 [DF 1080p]", GERMAN),
                ("Some Show - 05 DUB (Portugais)", PORTUGUESE),
                ("Some Show - 05 DUB (Anglais)", ENGLISH),
                ("Some Show 05 Dub [Portuguese]", PORTUGUESE),
                ("Some Show 第5話 吹替", JAPANESE),
                ("Some Show 第5話【日本語吹き替え版】", JAPANESE),
                ("[Raws] Some Show - 05 RAW", ORIGINAL),
                ("[Group] Some Show - 05 (1080p) [Multi-Subs]", ORIGINAL),
            ],
        );
    }

    #[test]
    fn nothing_is_guessed_when_a_name_says_nothing_or_two_things() {
        check(
            "Some Show",
            &[
                ("[Group] Some Show - 05 [1080p][ABCD1234]", None),
                ("Some Show - 05 [Dual Audio 1080p]", None),
                ("Some.Show.S01E05.MULTi.VFF.1080p.WEB-GROUP", None),
                ("Some Show 05 VF et VOSTFR", None),
                // The sixth of a series, not its Italian voices.
                ("Some Show VI - 05", None),
                ("Some Show - 05 - Vi and the Sea", None),
                ("Some Show Episode 5 English Sub/Dub", None),
                ("Some Show - 05 [ITA ENG]", None),
                ("Some Show - 05 [English]", None),
                // An episode has a title of its own.
                ("Some Show - 05 - The French Teacher", None),
                ("Some.Show.S01E05.Raw.Deal.1080p.WEB", None),
                ("Some Show - 05 - Dubious Subway Multitude", None),
            ],
        );
    }

    #[test]
    fn a_word_of_the_title_is_never_a_tag() {
        assert_eq!(Spoken::of_text("French - 05 [1080p]", "French", &[]), None);
        assert_eq!(
            Spoken::of_text("Latino Raw - 05 VOSTFR", "Latino Raw", &[]),
            ORIGINAL
        );
        assert_eq!(Spoken::of_text("The French Dream", "Le Rêve", &[]), None);
        assert_eq!(
            Spoken::of_address("site.example/french-05", "Le Rêve"),
            None
        );
        // Nor is one of the site's name.
        assert_eq!(
            Spoken::of_text("Some Show 05 VOSTFR - Mon VF", "Some Show", &["Mon VF"]),
            ORIGINAL
        );
    }

    #[test]
    fn a_dub_without_a_language_is_english_unless_the_name_is_not() {
        check(
            "Some Show",
            &[
                ("Some Show - 05 (Dub)", ENGLISH),
                ("Some Show Episode 5 Dubbed", ENGLISH),
                ("Watch it dubbed: Some Show Episode 5", ENGLISH),
                ("Some Show Folge 5 (Dub)", None),
                ("Some Show الحلقة 05 Dub", None),
            ],
        );
        // The title the file-name reader gives may have kept the language.
        assert_eq!(
            Spoken::of_text("Some Show German Dub - 05", "Some Show German", &[]),
            GERMAN
        );
    }

    #[test]
    fn an_address_is_read_past_its_site() {
        let read = |address| Spoken::of_address(address, "Some Show");
        assert_eq!(read("https://vf.example/a/some-show-02-vostfr/"), ORIGINAL);
        assert_eq!(read("vf.example/anime/some-show-02-vf"), FRENCH);
        assert_eq!(read("vf.example/some-show/s1/02"), None);
        assert_eq!(read("vf.example"), None);
    }

    #[test]
    fn a_track_s_language_is_read_by_code_or_by_name() {
        for (text, language) in [
            ("jpn", Some(Language::Japanese)),
            ("fr-CA", Some(Language::French)),
            ("FRE", Some(Language::French)),
            ("Chinese", Some(Language::Chinese)),
            ("und", None),
            ("", None),
        ] {
            assert_eq!(Language::read(text), language, "{text}");
        }
        assert_eq!(
            Language::of_track("A: Commentary [ger] (aac, 48000 Hz, stereo)"),
            Some(Language::German)
        );
        assert_eq!(
            Language::of_track("French, AAC 2.0"),
            Some(Language::French)
        );
        assert_eq!(Language::of_track("Audio 1"), None);
    }
}
