//! Which anime of another site is the one MyAnimeList calls by an id.
//!
//! The public tables this is read from are made by people and by scripts: one line may be wrong,
//! and an anime split in two on one side has several lines. An id is only kept when nothing in
//! the tables speaks against it. A missing link is only a missing link; a wrong one would write
//! in a list about another anime.

use std::collections::{HashMap, HashSet};

use serde_json::Value;

/// A site whose own ids are looked up by MyAnimeList id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Table {
    Annict,
    Bangumi,
    AniSearch,
}

impl Table {
    pub const ALL: [Self; 3] = [Self::Annict, Self::Bangumi, Self::AniSearch];

    /// The name of its file in the cache.
    pub fn slug(self) -> &'static str {
        match self {
            Self::Annict => "annict",
            Self::Bangumi => "bangumi",
            Self::AniSearch => "anisearch",
        }
    }
}

/// One line of a table: a MyAnimeList id, and the id of the other site.
pub type Pair = (u32, u32);

/// The pairs of a JSON array of objects, from the fields that hold the two ids. A number may be
/// written as text; a line that lacks one of them says nothing.
pub fn json_pairs(lines: &[Value], mal: &str, other: &str) -> Vec<Pair> {
    let number = |value: &Value| -> Option<u32> {
        let id = match value {
            Value::String(text) => text.trim().parse().ok(),
            value => value.as_u64().and_then(|id| u32::try_from(id).ok()),
        };
        id.filter(|id| *id > 0)
    };
    lines
        .iter()
        .filter_map(|line| Some((number(&line[mal])?, number(&line[other])?)))
        .collect()
}

/// The pairs of a table of two columns as Wikidata answers it.
pub fn csv_pairs(text: &str) -> Vec<Pair> {
    let number = |cell: &str| cell.trim().trim_matches('"').parse().ok();
    text.lines()
        .filter_map(|line| {
            let (mal, other) = line.split_once(',')?;
            Some((number(mal)?, number(other)?))
        })
        .filter(|(mal, other): &Pair| *mal > 0 && *other > 0)
        .collect()
}

/// The ids that each MyAnimeList id has.
fn gathered(pairs: &[Pair]) -> HashMap<u32, HashSet<u32>> {
    let mut all: HashMap<u32, HashSet<u32>> = HashMap::new();
    for (mal, other) in pairs {
        all.entry(*mal).or_default().insert(*other);
    }
    all
}

/// The page of each anime, to open and no more: an anime that has several is left out, while a
/// page that covers several seasons is the page of each.
pub fn pages(pairs: &[Pair]) -> HashMap<u32, u32> {
    gathered(pairs)
        .into_iter()
        .filter(|(_, others)| others.len() == 1)
        .filter_map(|(mal, others)| Some((mal, others.into_iter().next()?)))
        .collect()
}

/// The entry of each anime in a list to read and write: one for one, whichever side it is looked
/// at from. `second` is another table about the same sites: it settles which of several ids is
/// meant, and an id it contradicts is left out.
pub fn entries(pairs: &[Pair], second: &[Pair]) -> HashMap<u32, u32> {
    let second = gathered(second);
    let chosen: Vec<Pair> = gathered(pairs)
        .into_iter()
        .filter_map(|(mal, others)| {
            let agreed: Vec<u32> = match second.get(&mal) {
                Some(known) => others.intersection(known).copied().collect(),
                None => others.into_iter().collect(),
            };
            match agreed.as_slice() {
                [one] => Some((mal, *one)),
                _ => None,
            }
        })
        .collect();
    let mut owners: HashMap<u32, usize> = HashMap::new();
    for (_, other) in &chosen {
        *owners.entry(*other).or_default() += 1;
    }
    chosen
        .into_iter()
        .filter(|(_, other)| owners[other] == 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn ids_are_read_as_numbers_or_text_and_half_a_line_says_nothing() {
        let lines = [
            json!({ "mal_id": 5, "annict_id": 50 }),
            json!({ "mal_id": "6", "annict_id": "60" }),
            json!({ "mal_id": 7 }),
            json!({ "mal_id": null, "annict_id": 80 }),
            json!({ "mal_id": 0, "annict_id": 90 }),
            json!({ "mal_id": "tv/3", "annict_id": 90 }),
        ];
        assert_eq!(
            json_pairs(&lines, "mal_id", "annict_id"),
            [(5, 50), (6, 60)]
        );
        let table = "mal,x\r\n5,50\r\n\"6\",\"60\"\r\nx,1\r\n7,\r\n";
        assert_eq!(csv_pairs(table), [(5, 50), (6, 60)]);
    }

    #[test]
    fn an_entry_is_kept_only_when_it_is_one_for_one() {
        let table = [
            (1, 10),
            (1, 10),
            (2, 20),
            (2, 21),
            (3, 30),
            (4, 30),
            (5, 50),
        ];
        assert_eq!(entries(&table, &[]), HashMap::from([(1, 10), (5, 50)]));
        // A second table settles which of several is meant, and stops one it contradicts.
        let second = [(2, 21), (5, 51), (9, 90)];
        assert_eq!(entries(&table, &second), HashMap::from([(1, 10), (2, 21)]));
        // What it settles must still be of one anime only.
        assert_eq!(
            entries(&[(1, 10), (2, 10), (2, 20)], &[(2, 10)]),
            HashMap::new()
        );
    }

    #[test]
    fn a_page_may_be_the_one_of_several_seasons() {
        let table = [(1, 10), (2, 10), (3, 30), (3, 31)];
        assert_eq!(pages(&table), HashMap::from([(1, 10), (2, 10)]));
    }
}
