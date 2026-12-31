//! Find the page of a work on Nautiljon, to show it.
//!
//! The site's search wants the exact text of a title: one word too many and it finds nothing. So we
//! type the family name, without subtitle or season number, and the page is chosen among the lines
//! received, by title, year and format (`docs/nautiljon.md`).
//!
//! A resemblance may be enough here, failing an equal title. To write into a list, it is never
//! enough: see [`Work::is`].

use std::collections::VecDeque;
use std::sync::LazyLock;

use regex::Regex;

use crate::domain::title::{normalize_title, normalized_similarity};
use crate::domain::work::{Format, Work};

/// How many searches at most for a work.
const SEARCHES: usize = 3;
/// A shorter title, other than the main one, brings back too many pages.
const SHORTEST: usize = 3;
/// A line of the right format and year whose title does not resemble it more than that is another
/// work of the same family.
const ALIKE: f64 = 0.5;

/// Where the subtitle begins.
static SUBTITLE: LazyLock<Regex> = LazyLock::new(|| regex(r":\s| - |\s[-–~～]|\s\("));
/// What numbers a work within its family, at the end of its title.
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    regex(concat!(
        r"(?i)\s*(?:\(?\d+(?:st|nd|rd|th)\s+(?:season|stage|cour)\)?",
        r"|(?:the\s+)?(?:final\s+)?season(?:\s+\d+)?|part\.?\s*\d+",
        r"|(?:the\s+)?movie(?:\s+\d+)?|\b[2-9]|\b(?:ii|iii|iv|v|vi))\s*$",
    ))
});

/// What says which version carries the title, as the year or the format already do.
static VERSION: LazyLock<Regex> = LazyLock::new(|| regex(r"(?i)\s*\((?:tv|\d{4})\)\s*$"));

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a valid pattern")
}

/// A line of the search. The first title of `work` is that of the page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The address of the page, as the site writes it.
    pub slug: String,
    pub work: Work,
}

/// What the search answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    pub rows: Vec<Row>,
    /// False when the site showed only its first results.
    pub whole: bool,
}

/// The page of `work`, whose main title is the first. `series` is the name given by the source;
/// `ask` makes a search.
pub fn find<E>(
    work: &Work,
    series: &str,
    mut ask: impl FnMut(&str) -> Result<Answer, E>,
) -> Result<Option<Row>, E> {
    let mut texts = texts(work, series);
    let mut asked: Vec<String> = Vec::new();
    while let Some(text) = texts.pop_front()
        && asked.len() < SEARCHES
    {
        let lower = text.to_lowercase();
        if asked.contains(&lower) {
            continue;
        }
        asked.push(lower);
        let answer = ask(&text)?;
        if let Some(row) = pick(work, &answer) {
            return Ok(Some(row.clone()));
        }
        // A family too large to be shown in full: the subtitle narrows it.
        if !answer.whole
            && let Some(title) = work.titles.first()
            && let Some(mark) = SUBTITLE.find(title)
        {
            let narrower = family(&title[mark.end()..]);
            if narrower.chars().count() >= SHORTEST {
                texts.push_front(narrower);
            }
        }
    }
    Ok(None)
}

/// What can be typed, the safest first.
fn texts(work: &Work, series: &str) -> VecDeque<String> {
    let main = work.titles.first().map(String::as_str);
    let others = std::iter::once(series).chain(work.titles.iter().skip(1).map(String::as_str));
    let others = others
        .filter(|title| title.chars().any(|c| c.is_ascii_alphabetic()) && is_latin(title))
        .map(family)
        .filter(|text| text.chars().count() >= SHORTEST);
    main.map(family)
        .filter(|text| !text.is_empty())
        .into_iter()
        .chain(others)
        .collect()
}

/// The family name: the title without its subtitle, without the numbering or the brackets.
fn family(title: &str) -> String {
    let end = SUBTITLE
        .find(title)
        .map_or(title.len(), |mark| mark.start());
    let mut name = title[..end].trim();
    while let Some(number) = NUMBER.find(name)
        && !name[..number.start()].trim().is_empty()
    {
        name = name[..number.start()].trim();
    }
    name.trim_matches(['[', ']', ' ']).to_owned()
}

fn is_latin(title: &str) -> bool {
    !title
        .chars()
        .any(|c| c.is_alphabetic() && u32::from(c) > 0x024F)
}

/// What two titles are compared by: "2nd Season", "Season 2", "Part 2" and "II" are all written
/// "2", and "OAD" like "OAV". Empty for a title in another script.
fn key(title: &str) -> String {
    if !is_latin(title) {
        return String::new();
    }
    let part = |word: Option<&&str>| {
        word.is_some_and(|word| ["season", "part", "cour", "stage"].contains(word))
    };
    let number = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    let title = normalize_title(&VERSION.replace(title, "").replace('×', " x "));
    let words: Vec<&str> = title.split(' ').collect();
    let mut key: Vec<&str> = Vec::new();
    let mut at = 0;
    while let Some(word) = words.get(at) {
        let next = words.get(at + 1);
        let ordinal = ["st", "nd", "rd", "th"]
            .iter()
            .find_map(|end| word.strip_suffix(end))
            .filter(|digits| number(digits) && part(next));
        let named = next.filter(|next| part(Some(word)) && number(next));
        at += match ordinal.is_some() || named.is_some() {
            true => 2,
            false => 1,
        };
        key.push(match ordinal.or_else(|| named.copied()).unwrap_or(word) {
            "oad" | "oav" => "ova",
            word => word,
        });
    }
    key.join(" ")
}

/// The line that is the page of `work`, if one stands out.
fn pick<'a>(work: &Work, answer: &'a Answer) -> Option<&'a Row> {
    let keys: Vec<String> = keys(work);
    let main = work.titles.first().map(|title| key(title))?;
    let titled = |row: &Row| {
        !main.is_empty() && row.work.titles.first().map(|t| key(t)).as_ref() == Some(&main)
    };

    let same = answer.rows.iter().filter_map(|row| {
        let format = fits(work.format, row.work.format);
        let named = titled(row);
        let near = match work.year.zip(row.work.year) {
            Some((year, its)) if year == its => {
                named || self::keys(&row.work).iter().any(|key| keys.contains(key))
            }
            // A year-end special or a preview: a one-year gap happens.
            Some((year, its)) => named && year.abs_diff(its) == 1,
            None => named && format,
        };
        near.then_some(((row.work.year == work.year, format, named), row))
    });
    if let Some(row) = first(same.collect(), |a, b| a.cmp(b)) {
        return Some(row.1);
    }
    // A page not shown might resemble it more.
    if !answer.whole {
        return None;
    }
    let near = answer.rows.iter().filter_map(|row| {
        let fits =
            work.year.is_some() && work.year == row.work.year && fits(work.format, row.work.format);
        let its = self::keys(&row.work);
        let alike = its
            .iter()
            .flat_map(|its| keys.iter().map(|key| normalized_similarity(key, its)))
            .fold(0.0, f64::max);
        let title = row.work.titles.first().map(|title| key(title))?;
        fits.then(|| ((alike, normalized_similarity(&main, &title)), row))
    });
    let ((alike, _), row) = first(near.collect(), |a, b| {
        a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
    })?;
    // A number at the end that the other does not have: another part of the same work.
    let its = self::keys(&row.work);
    if !holds_number(&main, &its) || !holds_number(its.first()?, &keys) {
        return None;
    }
    // A page may add a subtitle to the title, but not carry a different one.
    let title = row.work.titles.first().map(|title| key(title))?;
    let extends = !main.is_empty()
        && main
            .split(' ')
            .all(|word| title.split(' ').any(|its| its == word));
    (alike > ALIKE || extends).then_some(row)
}

/// True if the number ending `key`, neither a first nor a year, is in one of the `others` titles.
fn holds_number(key: &str, others: &[String]) -> bool {
    let last = key.rsplit(' ').next().unwrap_or_default();
    let number =
        (1..4).contains(&last.len()) && last != "1" && last.bytes().all(|b| b.is_ascii_digit());
    !number
        || others
            .iter()
            .any(|other| other.split(' ').any(|word| word == last))
}

/// The largest, if it is the only one to be.
fn first<K, T>(
    mut found: Vec<(K, T)>,
    order: impl Fn(&K, &K) -> std::cmp::Ordering,
) -> Option<(K, T)> {
    found.sort_by(|a, b| order(&a.0, &b.0));
    let best = found.pop()?;
    let alone = found
        .last()
        .is_none_or(|next| order(&next.0, &best.0).is_lt());
    alone.then_some(best)
}

fn keys(work: &Work) -> Vec<String> {
    let keys = work.titles.iter().map(|title| key(title));
    keys.filter(|key| !key.is_empty()).collect()
}

/// The formats under which Nautiljon files what the database names `ours`.
fn fits(ours: Option<Format>, its: Option<Format>) -> bool {
    use Format::{Film, Ona, Ova, Series, Special};
    ours.zip(its).is_some_and(|pair| {
        matches!(
            pair,
            (Series, Series)
                | (Film, Film)
                | (Ona, Ona | Series | Special)
                | (Ova | Special, Ova | Special)
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work(titles: &[&str], year: impl Into<Option<i32>>, format: Format) -> Work {
        Work {
            titles: titles.iter().map(|title| (*title).to_owned()).collect(),
            year: year.into(),
            format: Some(format),
            episodes: None,
        }
    }

    fn answer(rows: &[(&str, Option<i32>, Format)]) -> Answer {
        let rows = rows.iter().map(|(title, year, format)| Row {
            slug: (*title).to_owned(),
            work: work(&[title], *year, *format),
        });
        Answer {
            rows: rows.collect(),
            whole: true,
        }
    }

    /// The page found when every search gives `answer`, and what was typed.
    fn run(work: &Work, answers: &[Answer]) -> (Option<String>, Vec<String>) {
        let mut typed = Vec::new();
        let found = find(work, "", |text| {
            typed.push(text.to_owned());
            let last = answers.len() - 1;
            Ok::<_, ()>(answers[(typed.len() - 1).min(last)].clone())
        });
        (found.expect("no failure").map(|row| row.slug), typed)
    }

    #[test]
    fn the_name_of_a_family_has_no_subtitle_and_no_number() {
        for title in [
            "Quartz Harbor",
            "Quartz Harbor 2",
            "Quartz Harbor III",
            "Quartz Harbor 2nd Season Part 2",
            "Quartz Harbor: The Final Season",
            "Quartz Harbor Season 3 Part 2",
            "Quartz Harbor Movie 1: The Tide",
            "Quartz Harbor - The Tide",
            "Quartz Harbor ~The Tide~",
            "Quartz Harbor (2016)",
            "[Quartz Harbor] 2nd Season",
        ] {
            assert_eq!(family(title), "Quartz Harbor", "{title}");
        }
        // A number that is the title stays.
        assert_eq!(family("Q2"), "Q2");
        assert_eq!(family("Part 2"), "Part 2");
        assert_eq!(family("Quartz 100"), "Quartz 100");
    }

    #[test]
    fn the_ways_to_number_a_season_are_one() {
        for title in [
            "Quartz 2nd Season",
            "Quartz Season 2",
            "Quartz II",
            "Quartz: Part 2",
        ] {
            assert_eq!(key(title), "quartz 2", "{title}");
        }
        assert_eq!(key("Quartz 2nd Season Part 3"), "quartz 2 3");
        assert_eq!(key("Quartz×Harbor OAD"), key("Quartz x Harbor OVA"));
        assert_eq!(key("Quartz (TV)"), key("Quartz (2016)"));
        assert_eq!(key("石英 2"), "");
    }

    #[test]
    fn a_part_is_told_from_the_others_of_its_year() {
        use Format::Series;
        let rows = answer(&[
            ("Quartz Harbor", Some(2020), Series),
            ("Quartz Harbor 2", Some(2022), Series),
            ("Quartz Harbor 2 Part 2", Some(2022), Series),
        ]);
        let page =
            |titles: &[&str], year| run(&work(titles, year, Series), std::slice::from_ref(&rows)).0;
        let first = page(&["Quartz Harbor 2nd Season"], 2022);
        assert_eq!(first.as_deref(), Some("Quartz Harbor 2"));
        let second = page(&["Quartz Harbor 2nd Season Part 2"], 2022);
        assert_eq!(second.as_deref(), Some("Quartz Harbor 2 Part 2"));
        // First aired at the turn of the year.
        assert_eq!(
            page(&["Quartz Harbor"], 2019).as_deref(),
            Some("Quartz Harbor")
        );
        // A part the site does not have is not another one.
        assert_eq!(page(&["Quartz Harbor 3rd Season"], 2022), None);
        assert_eq!(page(&["Quartz Harbor"], 2010), None);
    }

    #[test]
    fn a_story_arc_is_found_without_the_number_the_site_leaves_out() {
        use Format::{Ona, Series};
        let rows = answer(&[
            ("Quartz Harbor (2012)", Some(2012), Series),
            ("Quartz Harbor - Red Moon", Some(2014), Series),
            ("Quartz Harbor - Stone Bay", Some(2021), Series),
            ("Quartz Harbor - Stone Bay Part 2", Some(2022), Series),
            ("Quartz Harbor - Stone Bay Part 3", Some(2022), Series),
        ]);
        for (title, year, format, page) in [
            ("Quartz Harbor (TV)", 2012, Series, "Quartz Harbor (2012)"),
            (
                "Quartz Harbor Part 3: Red Moon",
                2014,
                Series,
                "Quartz Harbor - Red Moon",
            ),
            (
                "Quartz Harbor Part 6: Stone Bay",
                2021,
                Ona,
                "Quartz Harbor - Stone Bay",
            ),
            (
                "Quartz Harbor Part 6: Stone Bay Part 2",
                2022,
                Ona,
                "Quartz Harbor - Stone Bay Part 2",
            ),
            (
                "Quartz Harbor Part 6: Stone Bay Part 3",
                2022,
                Ona,
                "Quartz Harbor - Stone Bay Part 3",
            ),
        ] {
            let (found, typed) = run(&work(&[title], year, format), std::slice::from_ref(&rows));
            assert_eq!(found.as_deref(), Some(page), "{title}");
            assert_eq!(typed, ["Quartz Harbor"], "{title}");
        }
    }

    #[test]
    fn a_page_under_another_subtitle_is_another_anime() {
        let of = |title: &str, row: &str| {
            let rows = answer(&[(row, Some(2007), Format::Special)]);
            run(&work(&[title], 2007, Format::Special), &[rows]).0
        };
        assert_eq!(
            of(
                "Quartz Harbor: Blue Tide",
                "Quartz Harbor - Red Moon Specials"
            ),
            None
        );
        assert!(of("Quartz Harbor", "Quartz Harbor ~Red Moon over the Bay~").is_some());
        // Spelled another way.
        assert!(of("Quartz Harbor: Blue Tides", "Quartz Harbor - Blue Tide").is_some());
    }

    #[test]
    fn a_page_without_a_year_needs_the_same_title_and_format() {
        let rows = answer(&[("QUARTZ", None, Format::Film)]);
        let page =
            |title, format| run(&work(&[title], 2019, format), std::slice::from_ref(&rows)).0;
        assert!(page("Quartz", Format::Film).is_some());
        assert_eq!(page("Quartz", Format::Series), None);
        assert_eq!(page("Quartz Harbor", Format::Film), None);
    }

    #[test]
    fn a_family_shown_in_part_is_searched_by_the_subtitle() {
        let film = work(&["Quartz Movie 24: Blue Tide"], 2003, Format::Film);
        let part = Answer {
            whole: false,
            ..answer(&[("Quartz Movie 23 - Tide", Some(2003), Format::Film)])
        };
        let rest = answer(&[("Quartz Movie 24 - Blue Tide", Some(2003), Format::Film)]);
        let (page, typed) = run(&film, &[part, rest]);
        assert_eq!(typed, ["Quartz", "Blue Tide"]);
        assert_eq!(page.as_deref(), Some("Quartz Movie 24 - Blue Tide"));
    }

    #[test]
    fn the_searches_are_few_and_never_the_same() {
        let titles = [
            "H2",
            "H2 Season 2",
            "石英",
            "Quartz",
            "ab",
            "quartz II",
            "Harbor",
            "Bay",
        ];
        let nothing = answer(&[]);
        let (page, typed) = run(&work(&titles, 1995, Format::Series), &[nothing]);
        assert_eq!(
            (page, typed),
            (None, vec!["H2".into(), "Quartz".into(), "Harbor".into()])
        );
        let failed = find(&work(&titles, 1995, Format::Series), "", |_| Err("refused"));
        assert_eq!(failed, Err("refused"));
    }
}
