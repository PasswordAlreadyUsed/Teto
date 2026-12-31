//! The poster, studios and tags of a work, as the Anime Offline Database publishes them, and the
//! grouping of the anime in a list by studio or by tag.
//!
//! The ODB gathers the tags of AniDB and those of other sites, without saying who each comes from.
//! Nothing is asked of AniDB itself, which quickly bans chatty applications.

use std::collections::HashMap;

/// What the ODB says about a work beyond what identifies it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Details {
    /// The address of its poster.
    pub picture: Option<String>,
    pub studios: Vec<String>,
    pub tags: Vec<String>,
    /// Its number in the Anime News Network encyclopedia.
    pub ann: Option<u32>,
}

/// What several anime have in common: a studio or a tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// What designates it, whatever way a work writes it.
    pub key: String,
    pub name: String,
    /// The anime of the group, by their place in the given list.
    pub members: Vec<usize>,
}

/// What tells the form of a company and not its name.
const COMPANY: [&str; 9] = [
    "co",
    "ltd",
    "coltd",
    "inc",
    "kk",
    "llc",
    "corp",
    "corporation",
    "limited",
];

/// The studios of `animes`, which write them in several ways ("white fox" and "white fox co.,
/// ltd."), by name.
pub fn by_studio<'a>(animes: impl IntoIterator<Item = &'a Details>) -> Vec<Group> {
    let named = |details: &'a Details| details.studios.iter().map(|studio| company(studio));
    grouped(animes.into_iter().map(named), studio_key, title_case)
}

/// The tags of `animes`, by name.
pub fn by_tag<'a>(animes: impl IntoIterator<Item = &'a Details>) -> Vec<Group> {
    let named = |details: &'a Details| details.tags.iter().cloned();
    grouped(animes.into_iter().map(named), folded, sentence_case)
}

fn grouped<N: Iterator<Item = String>>(
    animes: impl Iterator<Item = N>,
    key: impl Fn(&str) -> String,
    shown: impl Fn(&str) -> String,
) -> Vec<Group> {
    /// The ways of writing a name, with how many times each is used, and the anime.
    #[derive(Default)]
    struct Found {
        spelled: HashMap<String, usize>,
        members: Vec<usize>,
    }
    let mut groups: HashMap<String, Found> = HashMap::new();
    for (place, names) in animes.enumerate() {
        for name in names {
            let key = key(&name);
            if key.is_empty() {
                continue;
            }
            let found = groups.entry(key).or_default();
            *found.spelled.entry(name).or_default() += 1;
            if found.members.last() != Some(&place) {
                found.members.push(place);
            }
        }
    }
    let mut groups: Vec<Group> = groups
        .into_iter()
        .map(|(key, found)| {
            // The most common one; on a tie, the first in alphabetical order, so that the name does
            // not change from one time to the next.
            let name = found
                .spelled
                .iter()
                .min_by_key(|(name, count)| (std::cmp::Reverse(**count), (*name).clone()))
                .map(|(name, _)| shown(name))
                .unwrap_or_default();
            Group {
                key,
                name,
                members: found.members,
            }
        })
        .collect();
    groups.sort_by(|a, b| {
        let lower = |group: &Group| group.name.to_lowercase();
        lower(a).cmp(&lower(b)).then_with(|| a.key.cmp(&b.key))
    });
    groups
}

/// The letters and digits of a name, in lowercase: "sci-fi" and "sci fi" are the same.
fn folded(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// A studio name without the form of its company, or as it is if nothing would remain of it.
fn company(name: &str) -> String {
    let mut words: Vec<&str> = name.split_whitespace().collect();
    while words.len() > 1
        && words
            .last()
            .is_some_and(|word| COMPANY.contains(&folded(word).as_str()))
    {
        words.pop();
    }
    words.join(" ").trim_end_matches(',').to_owned()
}

/// A studio, which some write with "studio" in front and others without.
fn studio_key(name: &str) -> String {
    match name
        .split_once(' ')
        .filter(|(first, _)| first.eq_ignore_ascii_case("studio"))
    {
        Some((_, rest)) if !folded(rest).is_empty() => folded(rest),
        _ => folded(name),
    }
}

/// The ODB only has lowercase: an uppercase letter at the start of each word.
fn title_case(name: &str) -> String {
    let mut starts = true;
    name.chars()
        .flat_map(|c| {
            let upper = starts && c.is_alphabetic();
            // "brain's base" does not become "Brain'S Base".
            starts = !c.is_alphanumeric() && c != '\'' && c != '’';
            match upper {
                true => c.to_uppercase().collect::<Vec<_>>(),
                false => vec![c],
            }
        })
        .collect()
}

fn sentence_case(name: &str) -> String {
    let mut letters = name.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn anime(studios: &[&str], tags: &[&str]) -> Details {
        let owned = |names: &[&str]| names.iter().map(|name| (*name).to_owned()).collect();
        Details {
            picture: None,
            studios: owned(studios),
            tags: owned(tags),
            ann: None,
        }
    }

    fn named(groups: &[Group]) -> Vec<(&str, &[usize])> {
        groups
            .iter()
            .map(|group| (group.name.as_str(), group.members.as_slice()))
            .collect()
    }

    #[test]
    fn a_studio_is_one_however_it_is_written() {
        let animes = [
            anime(&["white fox co., ltd."], &[]),
            anime(&["white fox", "j.c.staff co., ltd."], &[]),
            anime(&["j.c. staff", "studio pierrot"], &[]),
            anime(&["pierrot co.,ltd.", "brain's base"], &[]),
            anime(&["co., ltd."], &[]),
        ];
        assert_eq!(
            named(&by_studio(&animes)),
            [
                ("Brain's Base", &[3][..]),
                ("Co.", &[4]),
                ("J.C. Staff", &[1, 2]),
                ("Pierrot", &[2, 3]),
                ("White Fox", &[0, 1]),
            ]
        );
    }

    #[test]
    fn a_tag_is_listed_once_with_each_of_its_animes_once() {
        let animes = [
            anime(&[], &["sci fi", "sci-fi", "time travel"]),
            anime(&[], &["sci-fi", "!"]),
        ];
        let tags = by_tag(&animes);
        assert_eq!(
            named(&tags),
            [("Sci-fi", &[0, 1][..]), ("Time travel", &[0])]
        );
        assert_eq!(tags[0].key, "scifi");
    }
}
