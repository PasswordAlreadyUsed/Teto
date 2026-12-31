//! Title normalization and similarity.
//!
//! Faithful port of `src/core/util.cpp` from the old Teto (functions `normalize_title` and
//! `normalized_similarity`). These rules decide the match between a detected title and an entry of
//! the Anime Offline Database: they must stay identical, except for an explicit, documented
//! correction.
//!
//! The strings handled after [`normalize_title`] are in ASCII: accented letters are folded, and any
//! other non-ASCII character becomes a word separator.

/// Folds a Latin-1 accented letter to its ASCII letter.
///
/// Reproduces exactly the table of the old Teto: only characters U+00C0..U+00FF are folded. Other
/// alphabets are not transliterated.
fn fold_accent(c: char) -> Option<char> {
    let folded = match c {
        'À'..='Å' | 'à'..='å' => 'a',
        'Ç' | 'ç' => 'c',
        'È'..='Ë' | 'è'..='ë' => 'e',
        'Ì'..='Ï' | 'ì'..='ï' => 'i',
        'Ñ' | 'ñ' => 'n',
        'Ò'..='Ö' | 'ò'..='ö' => 'o',
        'Ù'..='Ü' | 'ù'..='ü' => 'u',
        'Ý' | 'ý' | 'ÿ' => 'y',
        _ => return None,
    };
    Some(folded)
}

/// Converts a Roman numeral from I to X into a number, only for a whole word in lowercase.
fn roman_to_int(word: &str) -> Option<u8> {
    let value = match word {
        "x" => 10,
        "ix" => 9,
        "viii" => 8,
        "vii" => 7,
        "vi" => 6,
        "v" => 5,
        "iv" => 4,
        "iii" => 3,
        "ii" => 2,
        "i" => 1,
        _ => return None,
    };
    Some(value)
}

/// A title written in an alphabet that [`normalize_title`] does not keep, reduced to its letters
/// and digits. `None` when it keeps it whole.
pub fn script_title(input: &str) -> Option<String> {
    let lost = |c: char| c.is_alphabetic() && !c.is_ascii() && fold_accent(c).is_none();
    // A ligature or a rare Latin letter does not make another alphabet.
    let (lost, kept) =
        input
            .chars()
            .filter(|c| c.is_alphabetic())
            .fold((0usize, 0usize), |(others, latin), c| match lost(c) {
                true => (others + 1, latin),
                false => (others, latin + 1),
            });
    if lost < 2 || lost < kept {
        return None;
    }
    let kept = input.chars().filter(|c| c.is_alphanumeric());
    Some(kept.flat_map(char::to_lowercase).collect())
}

/// Normalizes a title for comparison.
///
/// Steps: folding of Latin-1 accents, punctuation and non-ASCII characters turned into spaces,
/// lowercase, multiple spaces merged, then Roman numerals from I to X converted to Arabic numerals
/// ("Part II" and "Part 2" match).
pub fn normalize_title(input: &str) -> String {
    let mut buffer = String::with_capacity(input.len());

    for original in input.chars() {
        let c = fold_accent(original).unwrap_or(original);
        if c.is_ascii_alphanumeric() {
            buffer.push(c.to_ascii_lowercase());
        } else if !buffer.is_empty() && !buffer.ends_with(' ') {
            buffer.push(' ');
        }
    }

    while buffer.ends_with(' ') {
        buffer.pop();
    }
    if buffer.is_empty() {
        return buffer;
    }

    let mut normalized = String::with_capacity(buffer.len());
    for token in buffer.split(' ') {
        let token = match roman_to_int(token) {
            Some(value) => value.to_string(),
            None => token.to_string(),
        };
        if !normalized.is_empty() {
            normalized.push(' ');
        }
        normalized.push_str(&token);
    }
    normalized
}

/// Removes the publication noise from a detected title before recognition.
///
/// Deliberately conservative rule, used for titles provided by Jellyfin (window titles will have
/// their own cleaning):
///
/// - bracketed groups (`[SubsPlease]`) are removed;
/// - parenthesized version suffixes (`(VF)`, `(VOSTFR)`) are removed;
/// - the trailing noise words (`VOSTFR`, `VF`, `HD`, `1080p`…) are removed;
/// - multiple spaces are merged.
///
/// Season and part suffixes (`Part 2`, `Saison 2`, `2nd Season`) are **kept**: the ODB uses them to
/// tell entries apart.
pub fn clean_detected_title(input: &str) -> String {
    let mut title = input.trim().to_string();

    // Publication groups in square brackets.
    while let Some(open) = title.find('[') {
        let Some(close) = title[open..].find(']') else {
            break;
        };
        title.replace_range(open..open + close + 1, "");
        title = collapse_spaces(&title);
    }

    // Parenthesized version suffix: "Title (VF)".
    loop {
        let trimmed = title.trim_end();
        let Some(open) = trimmed.rfind('(') else {
            break;
        };
        if !trimmed.ends_with(')') || open == 0 {
            break;
        }
        let inner = &trimmed[open + 1..trimmed.len() - 1];
        if !is_noise_word(inner) {
            break;
        }
        title = trimmed[..open].trim_end().to_string();
    }

    // Trailing noise words separated by spaces.
    loop {
        let trimmed = title.trim_end();
        if trimmed.is_empty() {
            title.clear();
            break;
        }
        let start = trimmed
            .char_indices()
            .rev()
            .find(|(_, character)| character.is_whitespace())
            .map(|(index, character)| index + character.len_utf8())
            .unwrap_or(0);
        if !is_noise_word(&trimmed[start..]) {
            break;
        }
        title = trimmed[..start].trim_end().to_string();
    }

    collapse_spaces(&title)
}

const NOISE_WORDS: &[&str] = &[
    "vostfr",
    "vf",
    "vfi",
    "sub",
    "dub",
    "hd",
    "fhd",
    "4k",
    "1080p",
    "720p",
    "multi",
    "french",
    "truefrench",
    "uncut",
    "uncensored",
];

fn is_noise_word(word: &str) -> bool {
    let normalized: String = word
        .trim()
        .trim_matches(|character: char| {
            matches!(
                character,
                '(' | ')' | '[' | ']' | '{' | '}' | '.' | '-' | ','
            )
        })
        .to_ascii_lowercase();
    NOISE_WORDS.contains(&normalized.as_str())
}

fn collapse_spaces(input: &str) -> String {
    input.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Similarity between two **already normalized** strings.
///
/// Reproduces the algorithm of the old Teto:
///
/// 1. Jaccard similarity on the words, with a small table of synonyms (`dr`/`doctor`,
///    `the`/`a`/`an` ignored, etc.);
/// 2. fallback to the normalized Levenshtein distance for short or single-word titles.
///
/// The result is in `[0, 1]`.
pub fn normalized_similarity(a: &str, b: &str) -> f64 {
    if a.is_empty() && b.is_empty() {
        return 1.0;
    }

    let tokens_a: Vec<&str> = a.split(' ').filter(|token| !token.is_empty()).collect();
    let tokens_b: Vec<&str> = b.split(' ').filter(|token| !token.is_empty()).collect();

    if !tokens_a.is_empty() && !tokens_b.is_empty() {
        let keys_a: Vec<&str> = tokens_a
            .iter()
            .map(|token| synonym_key(token))
            .filter(|key| !key.is_empty())
            .collect();
        let keys_b: Vec<&str> = tokens_b
            .iter()
            .map(|token| synonym_key(token))
            .filter(|key| !key.is_empty())
            .collect();

        let mut used = vec![false; keys_b.len()];
        let mut intersection = 0usize;
        for left in &keys_a {
            for (index, right) in keys_b.iter().enumerate() {
                if !used[index] && left == right {
                    used[index] = true;
                    intersection += 1;
                    break;
                }
            }
        }

        let union = keys_a.len() + keys_b.len() - intersection;
        if union > 0 {
            let jaccard = intersection as f64 / union as f64;
            // An exact Jaccard is enough; for multi-word titles, the value is kept as it is
            // (including 0), as in the old project.
            if jaccard >= 0.60 || (keys_a.len() >= 2 && keys_b.len() >= 2) {
                return jaccard;
            }
        }
    }

    let distance = levenshtein(a, b);
    let longest = a.len().max(b.len());
    1.0 - distance as f64 / longest as f64
}

/// Reduces a word to its synonym key. Empty string = ignored word.
fn synonym_key(token: &str) -> &str {
    match token {
        "dr" | "doctor" => "doctor",
        "mr" | "mister" => "mister",
        "saint" | "st" => "st",
        "vs" | "versus" => "versus",
        "op" => "op",
        "ed" => "ed",
        "the" | "a" | "an" => "",
        _ => token,
    }
}

/// Edit distance between two ASCII strings (one row of memory).
pub(crate) fn levenshtein(a: &str, b: &str) -> usize {
    let a = a.as_bytes();
    let b = b.as_bytes();
    if a.is_empty() {
        return b.len();
    }
    if b.is_empty() {
        return a.len();
    }

    let mut previous: Vec<usize> = (0..=b.len()).collect();
    let mut current = vec![0usize; b.len() + 1];

    for (i, left) in a.iter().enumerate() {
        current[0] = i + 1;
        for (j, right) in b.iter().enumerate() {
            let cost = usize::from(left != right);
            current[j + 1] = (previous[j + 1] + 1)
                .min(current[j] + 1)
                .min(previous[j] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }

    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    #[test]
    fn accents_and_punctuation_are_folded() {
        assert_eq!(normalize_title("Café, l'été !"), "cafe l ete");
        assert_eq!(normalize_title("ÉCOLE"), "ecole");
        assert_eq!(normalize_title("Sousou no Frieren"), "sousou no frieren");
    }

    #[test]
    fn punctuation_becomes_word_separator() {
        assert_eq!(
            normalize_title("Dr. Stone: New World Part 2"),
            "dr stone new world part 2"
        );
        assert_eq!(normalize_title("  Foo -- Bar  "), "foo bar");
        assert_eq!(normalize_title("Kaiju No. 8"), "kaiju no 8");
    }

    #[test]
    fn roman_numerals_are_folded() {
        assert_eq!(normalize_title("Part II"), "part 2");
        assert_eq!(normalize_title("Saison III"), "saison 3");
        assert_eq!(normalize_title("Kaiju No. VIII"), "kaiju no 8");
        assert_eq!(normalize_title("Solo Leveling IV"), "solo leveling 4");
    }

    #[test]
    fn non_latin_titles_normalize_to_empty() {
        // Inherited behavior: other alphabets are not transliterated.
        assert_eq!(normalize_title("進撃の巨人"), "");
        assert_eq!(normalize_title("葬送のフリーレン"), "");
    }

    #[test]
    fn identical_normalized_titles_are_fully_similar() {
        close(normalized_similarity("dr stone", "dr stone"), 1.0);
        close(normalized_similarity("", ""), 1.0);
    }

    #[test]
    fn synonyms_and_articles_are_ignored() {
        close(
            normalized_similarity("dr stone new world", "doctor stone new world"),
            1.0,
        );
        close(
            normalized_similarity("the promised neverland", "promised neverland"),
            1.0,
        );
    }

    #[test]
    fn word_order_does_not_matter() {
        close(
            normalized_similarity("new world dr stone", "dr stone new world"),
            1.0,
        );
    }

    #[test]
    fn extra_season_words_lower_the_score() {
        close(normalized_similarity("dr stone", "dr stone new world"), 0.5);
    }

    #[test]
    fn single_words_fall_back_to_edit_distance() {
        close(normalized_similarity("naruto", "naruto shippuden"), 0.375);
    }

    #[test]
    fn unrelated_titles_score_low() {
        assert!(normalized_similarity("one piece", "naruto") < 0.2);
    }

    #[test]
    fn detected_titles_drop_release_noise() {
        assert_eq!(
            clean_detected_title("[SubsPlease] Sousou no Frieren - 01"),
            "Sousou no Frieren - 01"
        );
        assert_eq!(
            clean_detected_title("Sousou no Frieren VOSTFR"),
            "Sousou no Frieren"
        );
        assert_eq!(clean_detected_title("Kaiju No. 8 (VF)"), "Kaiju No. 8");
        assert_eq!(clean_detected_title("Frieren HD"), "Frieren");
        assert_eq!(clean_detected_title("   "), "");
        assert_eq!(clean_detected_title("  Foo   Bar  "), "Foo Bar");
    }

    #[test]
    fn detected_titles_keep_season_and_part_suffixes() {
        assert_eq!(
            clean_detected_title("Dr. Stone: New World Part 2"),
            "Dr. Stone: New World Part 2"
        );
        assert_eq!(
            clean_detected_title("Sousou no Frieren Saison 2"),
            "Sousou no Frieren Saison 2"
        );
        assert_eq!(
            clean_detected_title("Kaiju No. 8 2nd Season"),
            "Kaiju No. 8 2nd Season"
        );
    }
}
