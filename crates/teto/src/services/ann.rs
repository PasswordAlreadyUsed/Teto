//! The casts of Anime News Network's encyclopedia, by its public API
//! (<https://www.animenewsnetwork.com/encyclopedia/api.php>): the voice actors of every dub.
//!
//! Its terms ask to name it, with a link to the page of the anime, wherever its data shows, to
//! keep to one request a second, and to keep what was answered for a week (`data::casts`).
//! Nothing of the user goes there: only the number or the names of an anime.

use std::time::Duration;

use quick_xml::events::{BytesStart, Event};

use crate::domain::cast::{Dubs, VoiceActor};
use crate::domain::odb::OdbEntry;
use crate::domain::spoken::Language;
use crate::domain::title::normalize_title;
use crate::services::limit::Limiter;
use crate::services::tls;

const API_URL: &str = "https://cdn.animenewsnetwork.com/encyclopedia/api.xml";
const SITE_URL: &str = "https://www.animenewsnetwork.com/encyclopedia";
static LIMITER: Limiter = Limiter::new(Duration::from_millis(1100), None);
const ANSWER_WAIT: Duration = Duration::from_secs(20);
/// A long series takes a few hundred kilobytes, and a name can be the one of many.
const MAX_BYTES: u64 = 16 * 1024 * 1024;
/// How many names of an anime are searched, all in one request, which may hold fifty.
const NAMES: usize = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnnError {
    /// It did not answer, or refused.
    Unreachable,
    /// It answered something else than its documented XML.
    Garbled,
}

impl std::fmt::Display for AnnError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Unreachable => "no answer",
            Self::Garbled => "an unknown answer",
        })
    }
}

/// The page of an anime there.
pub fn anime_page(id: u32) -> String {
    format!("{SITE_URL}/anime.php?id={id}")
}

fn person_page(id: u32) -> String {
    format!("{SITE_URL}/people.php?id={id}")
}

/// The voices of an anime: by its number there when the offline database has it, else by its
/// names, for the only anime that has one of them and is of the same year. It blocks.
pub fn dubs(id: Option<u32>, anime: Option<&OdbEntry>) -> Result<Dubs, AnnError> {
    if let Some(id) = id {
        let found = ask(&[("anime", id.to_string())])?;
        return Ok(found
            .into_iter()
            .find(|page| page.id == id)
            .map(Page::dubs)
            .unwrap_or_default());
    }
    let Some(anime) = anime else {
        return Ok(Dubs::default());
    };
    let names: Vec<(&str, String)> = searched(anime)
        .into_iter()
        .map(|name| ("anime", format!("~{name}")))
        .collect();
    if names.is_empty() {
        return Ok(Dubs::default());
    }
    Ok(only(ask(&names)?, anime)
        .map(Page::dubs)
        .unwrap_or_default())
}

/// The names to look for. It finds a page whose main name, mostly the English one, holds the text
/// searched: a page is often named without the subtitle, which is then left out as well.
fn searched(anime: &OdbEntry) -> Vec<&str> {
    let names = || std::iter::once(&anime.title).chain(&anime.synonyms);
    let heads = names().filter_map(|name| {
        let (head, _) = name.split_once(": ").or_else(|| name.split_once(" - "))?;
        // One word is a part of too many other names.
        head.trim().contains(' ').then_some(head.trim())
    });
    let mut seen: Vec<String> = Vec::new();
    std::iter::once(anime.title.as_str())
        .chain(heads)
        .chain(anime.synonyms.iter().map(String::as_str))
        .filter(|name| {
            let latin = |c: char| c.is_ascii() || c.is_alphabetic() && c < '\u{250}';
            let same = normalize_title(name);
            let new = name.chars().all(latin) && same.len() > 3 && !seen.contains(&same);
            if new {
                seen.push(same);
            }
            new
        })
        .take(NAMES)
        .collect()
}

/// The only one of `pages` that is `anime`: it has one of its names, its year, and is a film
/// when it is one.
fn only(pages: Vec<Page>, anime: &OdbEntry) -> Option<Page> {
    let own: Vec<String> = std::iter::once(&anime.title)
        .chain(&anime.synonyms)
        .map(|name| normalize_title(name))
        .filter(|name| !name.is_empty())
        .collect();
    let is = |page: &Page| {
        let named = page
            .names
            .iter()
            .any(|name| own.contains(&normalize_title(name)));
        let years = page.year.zip(anime.year);
        named && years.is_none_or(|(a, b)| a == b) && page.film == (anime.kind == "MOVIE")
    };
    let mut same = pages.into_iter().filter(is);
    let found = same.next()?;
    same.all(|other| other.id == found.id).then_some(found)
}

/// One anime of an answer.
#[derive(Debug, Default)]
struct Page {
    id: u32,
    names: Vec<String>,
    year: Option<i32>,
    film: bool,
    actors: Vec<VoiceActor>,
}

impl Page {
    fn dubs(self) -> Dubs {
        Dubs {
            anime: Some(self.id),
            actors: self.actors,
        }
    }
}

fn ask(wanted: &[(&str, String)]) -> Result<Vec<Page>, AnnError> {
    LIMITER.wait();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(ANSWER_WAIT))
        .tls_config(tls::system_roots())
        .build()
        .into();
    let mut request = agent.get(API_URL);
    for (key, value) in wanted {
        request = request.query(*key, value);
    }
    let mut answer = request.call().map_err(|_| AnnError::Unreachable)?;
    let bytes = answer
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .map_err(|_| AnnError::Unreachable)?;
    read(&String::from_utf8_lossy(&bytes))
}

/// Every anime of an answer.
fn read(text: &str) -> Result<Vec<Page>, AnnError> {
    let garbled = |_| AnnError::Garbled;
    let mut reader = quick_xml::Reader::from_str(text);
    let mut pages = Vec::new();
    let mut page: Option<Page> = None;
    let mut known = false;
    let mut info = String::new();
    let mut voice = Voice::default();
    let mut value = String::new();
    loop {
        match reader.read_event().map_err(garbled)? {
            Event::Start(start) => {
                value.clear();
                match start.local_name().as_ref() {
                    b"ann" => known = true,
                    b"anime" => page = opened(&start),
                    b"info" => info = attribute(&start, b"type").unwrap_or_default(),
                    b"cast" => {
                        voice = Voice {
                            language: attribute(&start, b"lang"),
                            ..Voice::default()
                        }
                    }
                    b"person" => {
                        voice.person = attribute(&start, b"id").and_then(|id| id.parse().ok());
                    }
                    _ => {}
                }
            }
            Event::Text(part) => value.push_str(&part.xml10_content().unwrap_or_default()),
            Event::CData(part) => value.push_str(&String::from_utf8_lossy(&part)),
            Event::GeneralRef(entity) => {
                value.push_str(&crate::data::import::reference(&entity));
            }
            Event::End(end) => {
                let text = value.trim().to_owned();
                let name = end.local_name();
                match (name.as_ref(), &mut page) {
                    (b"info", Some(page)) => match info.as_str() {
                        "Main title" | "Alternative title" => page.names.push(text),
                        "Vintage" => {
                            let year = text.get(..4).and_then(|year| year.parse().ok());
                            page.year = page.year.or(year);
                        }
                        _ => {}
                    },
                    (b"role", _) => voice.role = text,
                    (b"person", _) => voice.name = text,
                    (b"cast", Some(page)) => {
                        std::mem::take(&mut voice).add_to(&mut page.actors);
                    }
                    (b"anime", _) => pages.extend(page.take()),
                    _ => {}
                }
                value.clear();
            }
            Event::Eof => break,
            _ => {}
        }
    }
    match known && page.is_none() {
        true => Ok(pages),
        false => Err(AnnError::Garbled),
    }
}

fn opened(start: &BytesStart<'_>) -> Option<Page> {
    let kind = attribute(start, b"type").unwrap_or_default();
    Some(Page {
        id: attribute(start, b"id")?.parse().ok()?,
        names: attribute(start, b"name").into_iter().collect(),
        film: kind.eq_ignore_ascii_case("movie"),
        ..Page::default()
    })
}

fn attribute(start: &BytesStart<'_>, name: &[u8]) -> Option<String> {
    let found = start
        .attributes()
        .flatten()
        .find(|attribute| attribute.key.local_name().as_ref() == name)?;
    let text = String::from_utf8_lossy(&found.value).into_owned();
    let plain = quick_xml::escape::unescape(&text).map(std::borrow::Cow::into_owned);
    Some(plain.unwrap_or(text))
}

/// One `<cast>`: who plays whom in which language.
#[derive(Default)]
struct Voice {
    language: Option<String>,
    person: Option<u32>,
    name: String,
    role: String,
}

impl Voice {
    fn add_to(self, actors: &mut Vec<VoiceActor>) {
        let language = self.language.as_deref().and_then(Language::read);
        let (Some(id), Some(_)) = (self.person, language) else {
            return;
        };
        if self.name.is_empty() {
            return;
        }
        let same = |actor: &VoiceActor| actor.id == id && actor.language == language;
        let place = actors.iter().position(same).unwrap_or_else(|| {
            actors.push(VoiceActor {
                id,
                name: self.name,
                language,
                portrait: None,
                characters: Vec::new(),
                page: person_page(id),
            });
            actors.len() - 1
        });
        let characters = &mut actors[place].characters;
        if !self.role.is_empty() && !characters.contains(&self.role) {
            characters.push(self.role);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANSWER: &str = r#"<ann><warning>no results for anime=~Unheard</warning>
<anime id="7" type="TV" name="Sea Voyagers: The Tide&#039;s End">
<info gid="1" type="Main title" lang="EN">Sea Voyagers: The Tide&#039;s End</info>
<info gid="2" type="Alternative title" lang="JA">Umi no Tabi</info>
<info gid="3" type="Vintage">2026-10-04 to 2026-12-20</info>
<info gid="4" type="Vintage">2027-01-01 (Somewhere)</info>
<cast gid="5" lang="FR"><role>Lead</role><person id="70">Marie Voix</person></cast>
<cast gid="6" lang="FR"><role>Friend &amp; Foe</role><person id="70">Marie Voix</person></cast>
<cast gid="7" lang="JA"><role>Lead</role><person id="71">Yūko Ōtani</person></cast>
<cast gid="8" lang="XX"><role>Lead</role><person id="72">Nobody</person></cast>
<cast gid="9" lang="PT"><role>Lead</role><person id="70">Marie Voix</person></cast>
</anime>
<anime id="8" type="movie" name="Umi no Tabi"><info type="Vintage">2026-03-01</info></anime>
<anime id="9" type="TV" name="Umi no Tabi"><info type="Vintage">2003</info></anime>
</ann>"#;

    fn anime(title: &str, kind: &str, year: Option<i32>) -> OdbEntry {
        OdbEntry {
            mal_id: Some(1),
            anilist_id: None,
            anidb_id: None,
            title: title.to_owned(),
            synonyms: vec!["海の旅".to_owned(), "Umi".to_owned()],
            kind: kind.to_owned(),
            episodes: Some(12),
            year,
            season: None,
            related: Vec::new(),
        }
    }

    #[test]
    fn a_cast_is_read_by_language_with_every_character() {
        let pages = read(ANSWER).expect("pages");
        assert_eq!(pages.len(), 3);
        let voices: Vec<_> = pages[0]
            .actors
            .iter()
            .map(|actor| {
                (
                    actor.id,
                    actor.language.expect("known"),
                    actor.characters.len(),
                )
            })
            .collect();
        use Language::*;
        assert_eq!(
            voices,
            [(70, French, 2), (71, Japanese, 1), (70, Portuguese, 1)]
        );
        assert_eq!(pages[0].actors[0].characters[1], "Friend & Foe");
        assert_eq!(pages[0].names[0], "Sea Voyagers: The Tide's End");
        assert_eq!(pages[0].year, Some(2026));
        for text in [
            "",
            "<html><body>Busy</body></html>",
            "<ann><anime id=\"7\">",
        ] {
            assert_eq!(read(text).err(), Some(AnnError::Garbled), "{text}");
        }
        assert!(read("<ann><warning>no result</warning></ann>").is_ok_and(|it| it.is_empty()));
    }

    #[test]
    fn a_name_finds_the_anime_of_that_year_and_kind_or_none() {
        let of = |title: &str, kind: &str, year| {
            let pages = read(ANSWER).expect("pages");
            only(pages, &anime(title, kind, year)).map(|page| page.id)
        };
        assert_eq!(of("Umi no Tabi", "TV", Some(2026)), Some(7));
        assert_eq!(of("Umi no Tabi", "MOVIE", Some(2026)), Some(8));
        assert_eq!(of("Umi no Tabi", "TV", Some(2015)), None);
        assert_eq!(of("Umi no Tabi", "TV", None), None, "it could be two");
        assert_eq!(of("Sea Voyagers", "TV", Some(2026)), None, "not its name");
    }

    #[test]
    fn a_few_latin_names_are_searched() {
        let mut anime = anime("Umi no Tabi", "TV", None);
        assert_eq!(searched(&anime), ["Umi no Tabi"]);
        // A page is often named without the subtitle.
        anime.synonyms = vec![
            "Sea Voyagers: The Tide's End".to_owned(),
            "Umi: Tabi".to_owned(),
        ];
        assert_eq!(
            searched(&anime),
            [
                "Umi no Tabi",
                "Sea Voyagers",
                "Sea Voyagers: The Tide's End",
                "Umi: Tabi"
            ]
        );
        anime.synonyms = (1..=30).map(|n| format!("Sea {n:02}")).collect();
        assert_eq!(searched(&anime).len(), NAMES);
    }

    /// Asks the real site twice.
    #[test]
    #[ignore = "asks animenewsnetwork.com"]
    fn the_real_site_knows_french_voices() {
        let by_id = dubs(Some(26334), None).expect("an answer");
        let wanted = OdbEntry {
            title: "Hero Without a Class: Who Even Needs Skills?!".to_owned(),
            year: Some(2025),
            ..anime("", "TV", None)
        };
        let by_name = dubs(None, Some(&wanted)).expect("an answer");
        for found in [by_id, by_name] {
            let french = |actor: &&VoiceActor| actor.language == Some(Language::French);
            println!("{:?}", found.anime);
            assert!(found.actors.iter().filter(french).count() > 5);
        }
    }
}
