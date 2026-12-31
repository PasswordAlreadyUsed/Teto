//! Recognizes an anime of which only the title is known, entered by the user or read from an
//! address.
//!
//! Nothing else confirms it: neither a season read separately, nor a year, nor an identifier. The
//! title goes through [`resolve_episode`], like that of a media player, and the answer is kept only
//! if no other work can carry this title. When in doubt, nothing.

use crate::domain::odb::{OdbEntry, OfflineDb};
use crate::domain::recognition::{PlaybackContext, explicit_seasons, resolve_episode, season_in};
use crate::domain::relations::RelationsDb;
use crate::domain::title::{levenshtein, normalize_title};

/// The same title, apart from case and punctuation.
const SAME: f64 = 0.999;
/// How many works of the same title are compared.
const LIMIT: usize = 64;

/// The work that `title` names for sure, if the ODB has one, within one typo. Blocking: the ODB is
/// scanned in full.
pub fn named(odb: &OfflineDb, title: &str) -> Option<OdbEntry> {
    named_exactly(odb, title).or_else(|| {
        let meant = homonyms(odb, title).is_empty().then(|| meant(odb, title))?;
        named_exactly(odb, meant?)
    })
}

/// `title` as the ODB writes it among those of `entry`: only case, punctuation and one typo change,
/// never the language. `None` if none is as close.
pub fn spelled<'a>(entry: &'a OdbEntry, title: &str) -> Option<&'a str> {
    let written = letters(title);
    let distance = |known: &str| levenshtein(&written, &letters(known));
    let titles = std::iter::once(&entry.title).chain(&entry.synonyms);
    titles
        .map(|known| (distance(known), known.as_str()))
        .filter(|(distance, _)| !written.is_empty() && *distance <= 2.min(written.len() / 8))
        .min_by_key(|(distance, known)| (*distance, known.chars().all(|c| !c.is_uppercase())))
        .map(|(_, known)| known)
}

/// The ODB title that a typo gave, if there is only one as close. One more or fewer word or number,
/// or a different one, is not a typo: it names a sequel.
fn meant<'a>(odb: &'a OfflineDb, title: &str) -> Option<&'a str> {
    let written = normalize_title(title);
    let allowed = match letters(title).len() {
        0..8 => return None,
        8..12 => 1,
        _ => 2,
    };
    let words = |title: &str| title.split(' ').count();
    let digits = |title: &str| -> String { title.chars().filter(char::is_ascii_digit).collect() };
    let entries = odb.entries().iter();
    let titles = entries.flat_map(|entry| std::iter::once(&entry.title).chain(&entry.synonyms));
    let mut closest = allowed + 1;
    let mut found: Option<(&str, String)> = None;
    for known in titles {
        // A typo changes the length little: most titles stop here.
        if known.len().abs_diff(title.len()) > written.len() / 2 + allowed {
            continue;
        }
        let other = normalize_title(known);
        if other.len().abs_diff(written.len()) > allowed
            || words(&other) != words(&written)
            || digits(&other) != digits(&written)
        {
            continue;
        }
        let distance = levenshtein(&written, &other);
        if distance < closest {
            closest = distance;
            found = Some((known, other));
        } else if distance == closest && found.as_ref().is_some_and(|(_, first)| *first != other) {
            found = None;
        }
    }
    found.map(|(known, _)| known)
}

fn named_exactly(odb: &OfflineDb, title: &str) -> Option<OdbEntry> {
    let season = season_in(title).unwrap_or(1);
    let context = PlaybackContext {
        season: Some(season),
        ..PlaybackContext::default()
    };
    let mut candidates = homonyms(odb, title);
    // The ODB sometimes keeps apart a page from another site that is still empty.
    let known = |entry: &&OdbEntry| entry.mal_id.is_some() || entry.anilist_id.is_some();
    if candidates.iter().any(known) {
        candidates.retain(known);
    }
    if let [one, other] = candidates[..]
        && let Some(whole) = joined(one, other).or_else(|| joined(other, one))
    {
        return Some(whole);
    }
    // The title names a work and not an episode: no numbering is to be corrected.
    let found = resolve_episode(odb, &RelationsDb::default(), title, 1, context, SAME);
    let written = letters(title);
    let own = |entry: &OdbEntry| !written.is_empty() && letters(&entry.title) == written;
    // What separates two works of the same title: the main title of only one of them, another says
    // itself that it is another season, or it is not a series.
    let apart = |entry: &OdbEntry, other: &OdbEntry| {
        let seasons = explicit_seasons(other);
        (own(entry) && !own(other))
            || (!own(other) && !seasons.is_empty() && !seasons.contains(&season))
            || (!own(other) && entry.kind == "TV" && other.kind != "TV")
    };
    let is = |a: &OdbEntry, b: &OdbEntry| std::ptr::eq(a, b);
    let found = found
        .map(|found| found.entry)
        .filter(|found| candidates.iter().any(|candidate| is(candidate, found)));
    let sure = found
        .into_iter()
        .chain(candidates.iter().copied())
        .find(|entry| {
            let mut others = candidates.iter().filter(|other| !is(other, entry));
            others.all(|other| apart(entry, other))
        });
    // A nickname that several works carry is read as that of a page or a player. A main title that
    // two works have says nothing.
    let shared = candidates.iter().filter(|candidate| own(candidate)).count() > 1;
    sure.or_else(|| found.filter(|_| !shared)).cloned()
}

/// True if two ODB entries are the two halves of the same work: they share a title, and nothing
/// else tells them apart except the service that knows them.
pub fn are_halves(mal: &OdbEntry, anilist: &OdbEntry) -> bool {
    let titles = |entry: &OdbEntry| -> Vec<String> {
        let titles = std::iter::once(&entry.title).chain(&entry.synonyms);
        titles.map(|title| letters(title)).collect()
    };
    let known = titles(mal);
    let shared = titles(anilist)
        .iter()
        .any(|title| !title.is_empty() && known.contains(title));
    shared && joined(mal, anilist).is_some()
}

/// The two halves of a work that the ODB has not yet joined: one is known only to MyAnimeList, the
/// other only to AniList, and everything else says they are alike.
fn joined(mal: &OdbEntry, anilist: &OdbEntry) -> Option<OdbEntry> {
    let halves = mal.anilist_id.is_none() && anilist.mal_id.is_none();
    let same = mal.year.is_some()
        && (mal.year, &mal.season, &mal.kind) == (anilist.year, &anilist.season, &anilist.kind);
    let whole = OdbEntry {
        mal_id: Some(mal.mal_id?),
        anilist_id: Some(anilist.anilist_id?),
        ..mal.clone()
    };
    (halves && same).then_some(whole)
}

/// The title that the slug of a Nautiljon page lets one read.
pub fn title_of_slug(slug: &str) -> String {
    slug.replace('+', " ")
}

/// The works that carry this title, or failing that the one with the same letters and the same
/// digits: a forgotten apostrophe does not change the anime. One more word or letter can name
/// another.
fn homonyms<'a>(odb: &'a OfflineDb, title: &str) -> Vec<&'a OdbEntry> {
    let written = odb.find_by_script(title);
    let same = match written.is_empty() {
        true => odb.find_by_title(&normalize_title(title), SAME, LIMIT),
        false => written,
    };
    if !same.is_empty() {
        return same.into_iter().map(|found| found.entry).collect();
    }
    let written = letters(title);
    if written.is_empty() {
        return Vec::new();
    }
    let named = |entry: &&OdbEntry| {
        let mut titles = std::iter::once(&entry.title).chain(&entry.synonyms);
        titles.any(|title| letters(title) == written)
    };
    odb.entries().iter().filter(named).take(LIMIT).collect()
}

/// A title without anything that separates its words.
fn letters(title: &str) -> String {
    normalize_title(title).replace(' ', "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(mal: u32, kind: &str, titles: &[&str]) -> OdbEntry {
        OdbEntry {
            mal_id: Some(mal),
            anilist_id: None,
            anidb_id: None,
            title: titles[0].to_owned(),
            synonyms: titles[1..]
                .iter()
                .map(|title| (*title).to_owned())
                .collect(),
            kind: kind.to_owned(),
            episodes: Some(12),
            year: None,
            season: None,
            related: Vec::new(),
        }
    }

    #[test]
    fn a_title_names_an_anime_only_when_no_other_could_have_it() {
        let odb = OfflineDb::from_entries(vec![
            entry(1, "TV", &["Umi no Tabi", "Sea Voyagers", "海の旅"]),
            // Sequels and specials that also answer to the name of the whole.
            entry(
                2,
                "TV",
                &[
                    "Umi no Tabi 2nd Season",
                    "Sea Voyagers Season 2",
                    "Sea Voyagers",
                ],
            ),
            entry(3, "SPECIAL", &["Umi no Tabi: Omake", "Sea Voyagers"]),
            // Two unrelated series under one name, and two that share a translation.
            entry(4, "TV", &["Lantern"]),
            entry(5, "TV", &["Lantern"]),
            entry(6, "TV", &["Kaze no Uta", "Wind Song"]),
            entry(7, "TV", &["Wind Song", "Fuukyoku"]),
            entry(8, "TV", &["The Long Road to the Northern Harbor 2"]),
        ]);
        let of = |title: &str| named(&odb, title).and_then(|entry| entry.mal_id);
        assert_eq!(of("umi no tabi"), Some(1));
        assert_eq!(of("Sea Voyagers"), Some(1));
        assert_eq!(of("海の旅"), Some(1));
        assert_eq!(of("Sea Voyagers Season 2"), Some(2));
        assert_eq!(of("Seavoyagers, Season-2"), Some(2));
        assert_eq!(of("Wind Song"), Some(7));
        // A typing mistake, when only one title is that close.
        assert_eq!(of("Umi no Tabbi"), Some(1));
        assert_eq!(of("Sea Voyagres Season 2"), Some(2));
        for doubtful in [
            "Lantern",
            // Almost the title of another part of an anime, or too short to tell.
            "Lanterm",
            "Sea Voyagers Season 3",
            "Umi no",
            "The Long Road to the Northern Harbor",
            "The Long Road to the Northern Harbor 3",
            "Umi",
            "",
        ] {
            assert_eq!(of(doubtful), None, "{doubtful}");
        }
    }

    /// To run by hand on titles as someone types them, one a line in `TETO_TEST_NAMES`, with
    /// the databases of the folder `TETO_TEST_BASE`.
    #[test]
    #[ignore = "reads files given by hand"]
    fn what_typed_titles_are_recognized_as() {
        let var = |name| std::env::var(name).expect(name);
        let base = std::path::PathBuf::from(var("TETO_TEST_BASE"));
        let odb = std::fs::read(base.join("odb/odb.json")).expect("the offline database");
        let odb = OfflineDb::from_json_slice(&odb).expect("read");
        let titles = std::fs::read_to_string(var("TETO_TEST_NAMES")).expect("names");
        for title in titles.lines() {
            let start = std::time::Instant::now();
            let found = named(&odb, title);
            let found = found.map(|entry| (entry.title, entry.mal_id, entry.anilist_id));
            println!("{title} => {found:?} ({:?})", start.elapsed());
        }
    }

    #[test]
    fn the_two_halves_of_an_anime_are_joined() {
        let half = |mal: Option<u32>, anilist: Option<u32>, title: &str| OdbEntry {
            mal_id: mal,
            anilist_id: anilist,
            year: Some(2026),
            season: Some("FALL".to_owned()),
            ..entry(1, "TV", &[title, "Sea Voyagers"])
        };
        let halves = vec![
            half(None, None, "Sea Voyagers"),
            half(Some(7), None, "Umi no Tabi"),
            half(None, Some(8), "Umino Tabi"),
        ];
        let ids = |entries| {
            let found = named(&OfflineDb::from_entries(entries), "Sea Voyagers");
            found.map(|entry| (entry.mal_id, entry.anilist_id))
        };
        assert_eq!(ids(halves.clone()), Some((Some(7), Some(8))));
        // Of another year, they are two anime.
        let mut apart = halves;
        apart[2].year = Some(2020);
        assert_ne!(ids(apart), Some((Some(7), Some(8))));
    }

    #[test]
    fn a_title_takes_the_spelling_of_the_database_and_keeps_its_language() {
        let show = entry(1, "TV", &["Umi no Tabi", "sea voyagers", "Sea Voyagers!"]);
        assert_eq!(spelled(&show, "umi no tabi"), Some("Umi no Tabi"));
        assert_eq!(spelled(&show, "SEA VOYAGERS"), Some("Sea Voyagers!"));
        assert_eq!(spelled(&show, "sea voyagrs"), Some("Sea Voyagers!"));
        assert_eq!(spelled(&show, "Voyage en mer"), None);
        assert_eq!(spelled(&show, "海"), None);
    }

    #[test]
    fn a_slug_is_read_as_the_title_it_was_made_from() {
        let odb = OfflineDb::from_entries(vec![entry(1, "TV", &["Dr. Lantern: Dawn"])]);
        let title = title_of_slug("dr.+lantern:+dawn");
        assert_eq!(named(&odb, &title).and_then(|entry| entry.mal_id), Some(1));
    }
}
