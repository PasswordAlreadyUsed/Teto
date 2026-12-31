//! The voice actors of an anime, as two sources give them: AniList knows the portraits and which
//! characters matter most, Anime News Network the casts of the dubs.

use std::collections::{HashMap, HashSet};

use crate::domain::spoken::Language;

/// A voice actor of an anime, with the characters they play in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VoiceActor {
    /// Their number on the site of [`Self::page`].
    pub id: u32,
    pub name: String,
    /// The language they are heard in. `None` for one that AniList would have added since.
    pub language: Option<Language>,
    pub portrait: Option<String>,
    /// The characters, the main ones first.
    pub characters: Vec<String>,
    /// The address of their page.
    pub page: String,
}

/// What Anime News Network knows of the voices of an anime.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dubs {
    /// The number of its page there, `None` when it has none.
    pub anime: Option<u32>,
    pub actors: Vec<VoiceActor>,
}

/// The voice actors of an anime in every language a source knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cast {
    /// The language the anime was first recorded in.
    pub original: Language,
    /// By how much their characters matter, every language together.
    pub actors: Vec<VoiceActor>,
    /// Every name of each character, the main ones first: two sources seldom choose the same.
    pub characters: Vec<Vec<String>>,
    /// The page of the anime on Anime News Network, which asks for a link where its data shows.
    pub dubs_page: Option<String>,
}

impl Cast {
    /// The voice actors of a language.
    pub fn of(&self, language: Language) -> impl Iterator<Item = &VoiceActor> {
        self.actors
            .iter()
            .filter(move |actor| actor.language == Some(language))
    }

    /// Adds what the other source knows. In a language both have, its actors come with the
    /// portraits known here, and those it does not name stay.
    pub fn with_dubs(mut self, dubs: Dubs, page: impl Fn(u32) -> String) -> Self {
        if dubs.actors.is_empty() {
            return self;
        }
        self.dubs_page = dubs.anime.map(page);
        // How much each character matters: AniList names the main ones first.
        let mut places: HashMap<String, usize> = HashMap::new();
        let named = self.actors.iter().flat_map(|actor| &actor.characters);
        let named = named.map(std::slice::from_ref);
        let characters = self.characters.iter().map(Vec::as_slice).chain(named);
        for (place, names) in characters.enumerate() {
            let known = names.iter().flat_map(|name| keys(name));
            let known = known.filter_map(|key| places.get(&key).copied()).min();
            let place = known.unwrap_or(place);
            for key in names.iter().flat_map(|name| keys(name)) {
                places.entry(key).or_insert(place);
            }
        }
        // The same character has the same role, whichever of its names it is called by.
        let role = |name: &str| {
            let place = keys(name).into_iter().find_map(|key| places.get(&key));
            place.map_or_else(|| folded(name), |place| format!("#{place}"))
        };
        let known: HashMap<(Option<Language>, String), usize> = (self.actors.iter().enumerate())
            .map(|(place, actor)| ((actor.language, folded(&actor.name)), place))
            .collect();
        // Two sources may spell a name in two ways: whoever alone plays a character is the same.
        let mut roles: HashMap<(Option<Language>, String), Option<usize>> = HashMap::new();
        for (place, actor) in self.actors.iter().enumerate() {
            for character in &actor.characters {
                let role = roles.entry((actor.language, role(character)));
                role.and_modify(|other| *other = None)
                    .or_insert(Some(place));
            }
        }
        let mut taken: HashSet<usize> = HashSet::new();
        let mut played: HashSet<(Option<Language>, String)> = HashSet::new();
        let mut actors = Vec::new();
        for mut actor in dubs.actors {
            for character in &actor.characters {
                played.insert((actor.language, role(character)));
            }
            let named = known.get(&(actor.language, folded(&actor.name))).copied();
            let same = named.or_else(|| {
                let mut roles = actor.characters.iter().map(|character| {
                    let role = roles.get(&(actor.language, role(character)));
                    role.copied().flatten()
                });
                roles.next().flatten()
            });
            if let Some(place) = same {
                taken.insert(place);
                let same = &self.actors[place];
                actor.portrait.clone_from(&same.portrait);
                for character in &same.characters {
                    let named = |other: &String| role(other) == role(character);
                    if !actor.characters.iter().any(named) {
                        actor.characters.push(character.clone());
                    }
                }
            }
            actors.push(actor);
        }
        // Whoever only plays characters that are there already is there too, under another name.
        let left = self.actors.into_iter().enumerate();
        actors.extend(left.filter_map(|(place, actor)| {
            let mut characters = actor.characters.iter();
            let there = characters.all(|name| played.contains(&(actor.language, role(name))));
            (!taken.contains(&place) && !(there && !actor.characters.is_empty())).then_some(actor)
        }));
        let place = |name: &String| {
            let place = keys(name).into_iter().find_map(|key| places.get(&key));
            place.copied().unwrap_or(usize::MAX)
        };
        for actor in &mut actors {
            actor.characters.sort_by_key(place);
        }
        actors.sort_by_key(|actor| actor.characters.first().map_or(usize::MAX, place));
        self.actors = actors;
        self
    }
}

/// What a name is looked up by: its words in any order, and its letters alone ("Yu-Ra" is "Yura").
/// What stands in brackets is the same name in another script.
fn keys(name: &str) -> [String; 2] {
    let name = name.split(['(', '（']).next().unwrap_or(name);
    let letters: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
    [folded(name), folded(&letters)]
}

/// A name as both sources would write it: no accent, no long vowel, no order between its words.
fn folded(name: &str) -> String {
    let mut words: Vec<String> = name
        .split(|c: char| !c.is_alphanumeric() && c != '\'')
        .map(|word| {
            let mut plain = String::new();
            for c in word.chars().flat_map(char::to_lowercase) {
                let c = unaccented(c);
                let long = matches!(
                    (plain.chars().last(), c),
                    (Some('o'), 'u' | 'o') | (Some('u'), 'u')
                );
                if c != '\'' && !long {
                    plain.push(c);
                }
            }
            plain
        })
        .filter(|word| !word.is_empty())
        .collect();
    words.sort_unstable();
    words.join(" ")
}

fn unaccented(c: char) -> char {
    match c {
        'à'..='å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' => 'c',
        'è'..='ë' | 'ē' | 'ę' | 'ě' => 'e',
        'ì'..='ï' | 'ī' | 'ı' => 'i',
        'ñ' | 'ń' | 'ň' => 'n',
        'ò'..='ö' | 'ō' | 'ő' | 'ø' => 'o',
        'ś' | 'š' | 'ş' => 's',
        'ù'..='ü' | 'ū' | 'ű' | 'ů' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        'ł' => 'l',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor(
        id: u32,
        name: &str,
        language: Language,
        portrait: bool,
        characters: &[&str],
    ) -> VoiceActor {
        VoiceActor {
            id,
            name: name.to_owned(),
            language: Some(language),
            portrait: portrait.then(|| format!("https://pictures.example/{id}.jpg")),
            characters: characters.iter().map(|name| (*name).to_owned()).collect(),
            page: format!("https://people.example/{id}"),
        }
    }

    #[test]
    fn two_sources_make_one_cast_without_repeating_anyone() {
        use Language::*;
        let cast = Cast {
            original: Japanese,
            actors: vec![
                actor(1, "Yuuko Ootani", Japanese, true, &["Lead"]),
                actor(2, "Ann Dub", English, true, &["Lead"]),
                actor(3, "Shou Itou", Japanese, true, &["Friend"]),
                actor(4, "Someone Else", Japanese, true, &["Cook"]),
            ],
            // The lead has another name in the dubs.
            characters: vec![
                vec!["Lead".to_owned(), "Hero (英雄)".to_owned()],
                vec!["Fri-End".to_owned(), "Friend".to_owned()],
            ],
            dubs_page: None,
        };
        let dubs = Dubs {
            anime: Some(9),
            actors: vec![
                actor(20, "Marie Voix", French, false, &["Friend"]),
                actor(21, "Jean Voix", French, false, &["Hero"]),
                // The same people, spelled as that source does.
                actor(22, "Yūko Ōtani", Japanese, false, &["Lead"]),
                actor(23, "A Pen Name", Japanese, false, &["Friend"]),
            ],
        };
        let whole = cast
            .clone()
            .with_dubs(dubs, |id| format!("https://ann.example/{id}"));
        let names = |language| -> Vec<(u32, bool)> {
            let actors = whole.of(language);
            actors.map(|it| (it.id, it.portrait.is_some())).collect()
        };
        assert_eq!(names(French), [(21, false), (20, false)], "the lead first");
        assert_eq!(names(Japanese), [(22, true), (23, true), (4, true)]);
        assert_eq!(names(English), [(2, true)]);
        assert_eq!(whole.dubs_page.as_deref(), Some("https://ann.example/9"));

        let alone = cast.clone().with_dubs(Dubs::default(), |_| String::new());
        assert_eq!(alone, cast);
    }
}
