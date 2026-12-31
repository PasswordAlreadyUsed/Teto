//! User-defined tracking sites: address and extraction rules.
//!
//! A site has a name, an address and a list of rules. Each rule is a regular expression applied to
//! the window title or to the page address; its named groups `title`, `season` and `episode` give
//! what is looked at. The rules are tried in order and the first one that gives a title wins. No
//! site is known in advance: everything comes from the user.
//!
//! The `regex` engine runs in linear time: a clumsy rule cannot block detection, and its compiled
//! size is bounded.

use std::ops::Range;

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use crate::domain::resume::Numbered;
use crate::domain::title::clean_detected_title;

/// A ready-to-use rule.
pub type Pattern = Regex;

/// Mandatory named group: the title of the anime.
pub const TITLE_GROUP: &str = "title";
/// Optional named groups.
pub const SEASON_GROUP: &str = "season";
pub const EPISODE_GROUP: &str = "episode";

/// Maximum size of a rule, as written and once compiled.
const MAX_PATTERN_CHARS: usize = 2000;
const MAX_COMPILED_BYTES: usize = 1024 * 1024;
/// Maximum length of the text submitted to the rules: beyond it, it is no longer a title.
const MAX_TEXT_CHARS: usize = 2000;

/// Internal identifier of a site, stable when its name or address changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SiteId(pub u64);

/// Text a rule applies to.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleTarget {
    /// The window title, without the browser name.
    #[default]
    Title,
    /// The page address, when the address bar could be read.
    Address,
}

/// An extraction rule.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteRule {
    #[serde(default)]
    pub target: RuleTarget,
    pub pattern: String,
}

/// A tracking site as saved.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackingSite {
    pub id: SiteId,
    pub name: String,
    /// Address or domain, with an optional start of path.
    pub address: String,
    #[serde(default = "enabled_by_default")]
    pub enabled: bool,
    pub rules: Vec<SiteRule>,
}

fn enabled_by_default() -> bool {
    true
}

/// What is wrong with a rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleError {
    Empty,
    /// Expression refused by the engine, with its explanation.
    Syntax(String),
    TooLarge,
    /// No `title` group: the rule could not name anything.
    NoTitleGroup,
}

/// What prevents a site from being saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SiteError {
    Name,
    Address,
    NoRule,
    /// The rule at this position (starting from 0) is invalid.
    Rule(usize, RuleError),
}

/// What a rule has read on a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extracted {
    pub title: String,
    pub season: Option<u32>,
    pub episode: Option<u32>,
}

/// An address reduced to what identifies a site: host, explicit port and path. The scheme, `www.`,
/// the query and the anchor are removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageAddress {
    host: String,
    port: Option<u16>,
    path: String,
}

impl PageAddress {
    /// Reads a full or shortened address, as browsers display it. `None` for a search, an internal
    /// page or any other text.
    pub fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() || text.chars().any(char::is_whitespace) {
            return None;
        }
        let rest = match text.split_once("://") {
            Some((scheme, rest)) => {
                let web =
                    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https");
                web.then_some(rest)?
            }
            None => text,
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (authority, tail) = rest.split_at(end);
        let (host, port) = match authority.split_once(':') {
            Some((host, port)) => (host, Some(port.parse().ok()?)),
            None => (authority, None),
        };
        let host = host.to_lowercase();
        let host = host.strip_prefix("www.").unwrap_or(&host);
        let shaped = host.split('.').all(|label| {
            !label.is_empty() && label.chars().all(|c| c.is_alphanumeric() || c == '-')
        });
        if !shaped || !(host.contains('.') || host == "localhost") {
            return None;
        }
        let path = tail.split(['?', '#']).next().unwrap_or_default();
        Some(Self {
            host: host.to_owned(),
            port,
            path: path.trim_end_matches('/').to_owned(),
        })
    }

    /// True if `page` belongs to this site: same host or subdomain, same port if one is specified,
    /// and a path starting with the site's path.
    pub fn covers(&self, page: &Self) -> bool {
        let host = page.host == self.host
            || page
                .host
                .strip_suffix(&self.host)
                .is_some_and(|sub| sub.ends_with('.'));
        let port = self.port.is_none() || self.port == page.port;
        let path = page
            .path
            .strip_prefix(&self.path)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
        host && port && path
    }

    pub fn host(&self) -> &str {
        &self.host
    }
}

/// Compiles a rule after checking it.
pub fn compile_rule(pattern: &str) -> Result<Regex, RuleError> {
    let pattern = pattern.trim();
    if pattern.is_empty() {
        return Err(RuleError::Empty);
    }
    if pattern.chars().count() > MAX_PATTERN_CHARS {
        return Err(RuleError::TooLarge);
    }
    let regex = RegexBuilder::new(pattern)
        .case_insensitive(true)
        .size_limit(MAX_COMPILED_BYTES)
        .build()
        .map_err(|error| match error {
            regex::Error::CompiledTooBig(_) => RuleError::TooLarge,
            other => RuleError::Syntax(reason(&other.to_string())),
        })?;
    match regex
        .capture_names()
        .flatten()
        .any(|name| name == TITLE_GROUP)
    {
        true => Ok(regex),
        false => Err(RuleError::NoTitleGroup),
    }
}

/// The last line of an engine error, which carries the explanation; the preceding lines copy the
/// rule and underline it.
fn reason(message: &str) -> String {
    let last = message.lines().last().unwrap_or(message).trim();
    last.strip_prefix("error:")
        .unwrap_or(last)
        .trim()
        .to_owned()
}

/// A site whose rules are ready to use.
#[derive(Debug, Clone)]
pub struct CompiledSite {
    pub site: TrackingSite,
    address: PageAddress,
    rules: Vec<(RuleTarget, Regex)>,
}

impl CompiledSite {
    /// Checks a site and compiles its rules.
    pub fn new(site: TrackingSite) -> Result<Self, SiteError> {
        if site.name.trim().is_empty() {
            return Err(SiteError::Name);
        }
        let address = PageAddress::parse(&site.address).ok_or(SiteError::Address)?;
        if site.rules.is_empty() {
            return Err(SiteError::NoRule);
        }
        let rules = site
            .rules
            .iter()
            .enumerate()
            .map(|(index, rule)| {
                compile_rule(&rule.pattern)
                    .map(|regex| (rule.target, regex))
                    .map_err(|error| SiteError::Rule(index, error))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self {
            site,
            address,
            rules,
        })
    }

    /// True if the page is on this site. The address is authoritative when known; otherwise the
    /// title must cite the site's name or its domain.
    pub fn holds(&self, title: &str, address: Option<&str>) -> bool {
        match address.and_then(PageAddress::parse) {
            Some(page) => self.address.covers(&page),
            None => mentions(title, self.site.name.trim()) || mentions(title, self.address.host()),
        }
    }

    /// Applies the rules in order and returns the first reading, with the position of the rule that
    /// gave it.
    pub fn read(&self, title: &str, address: Option<&str>) -> Option<(usize, Extracted)> {
        self.rules
            .iter()
            .enumerate()
            .find_map(|(index, (target, regex))| {
                extract(regex, *target, title, address).map(|found| (index, found))
            })
    }
}

impl CompiledSite {
    /// The address of the episode just after that of the page, or just before: the same one, where
    /// only the number changes. The number is the one a rule reads in the address, otherwise the
    /// last number of the address that equals the episode read. `None` when nothing says where it
    /// is, and before the first episode.
    pub fn beside(&self, title: &str, address: &str, next: bool) -> Option<String> {
        let (_, found) = self.read(title, Some(address))?;
        let episode = found.episode?;
        let wanted = match next {
            true => episode.checked_add(1)?,
            false => episode.checked_sub(1).filter(|episode| *episode > 0)?,
        };
        let place = self.place_of(address, episode)?;
        with_number(address, place, wanted)
    }

    /// The address of the page, and where the number of the episode read is in it.
    pub fn numbered(&self, title: &str, address: &str) -> Numbered {
        let read = self.read(title, Some(address));
        let episode = read.and_then(|(_, found)| found.episode);
        let place = episode.and_then(|episode| self.place_of(address, episode));
        Numbered::new(address, episode.unwrap_or_default(), place)
    }

    /// Where `episode` is in the address: where a rule reads it, otherwise see [`number_in`].
    fn place_of(&self, address: &str, episode: u32) -> Option<Range<usize>> {
        let ruled = self.rules.iter().find_map(|(target, regex)| {
            let number = (*target == RuleTarget::Address)
                .then(|| regex.captures(address))
                .flatten()?
                .name(EPISODE_GROUP)?;
            Some(number.range()).filter(|at| address[at.clone()].parse() == Ok(episode))
        });
        ruled.or_else(|| number_in(address, episode))
    }
}

/// Where `episode` is written in an address: the last of its numbers that equals it, in the path
/// first, since the query often talks about something else.
pub fn number_in(address: &str, episode: u32) -> Option<Range<usize>> {
    // A browser often hides the scheme.
    let start = address.find("://").map_or(0, |at| at + 3);
    let host = start + address[start..].find(['/', '?', '#'])?;
    let page = address.find('#').unwrap_or(address.len());
    let query = address[..page].find('?').unwrap_or(page);
    [host..query, query..page].into_iter().find_map(|part| {
        let from = part.start;
        numbers(address.get(part)?)
            .map(|at| at.start + from..at.end + from)
            .filter(|at| address[at.clone()].parse() == Ok(episode))
            .last()
    })
}

/// The address with another number at that spot: "02" becomes "03", and "9" becomes "10".
pub fn with_number(address: &str, place: Range<usize>, wanted: u32) -> Option<String> {
    let width = place.len();
    let (before, after) = (address.get(..place.start)?, address.get(place.end..)?);
    Some(format!("{before}{wanted:0width$}{after}"))
}

/// An address without what browsers hide or add when displaying it.
pub fn shown_address(address: &str) -> &str {
    let rest = address
        .split_once("://")
        .map_or(address, |(_, rest)| rest)
        .trim();
    rest.strip_prefix("www.")
        .unwrap_or(rest)
        .trim_end_matches('/')
}

/// True if two displayed addresses are those of the same page.
pub fn same_page(one: &str, other: &str) -> bool {
    // One may come from a bar that shows accents, the other from a page that encodes them.
    percent_decoded(shown_address(one)) == percent_decoded(shown_address(other))
}

/// Where the numbers of a text are, each as an integer. The `%XX` ones are not.
fn numbers(text: &str) -> impl Iterator<Item = Range<usize>> {
    let bytes = text.as_bytes();
    let mut at = 0;
    std::iter::from_fn(move || {
        while at < bytes.len() {
            if bytes[at] == b'%' {
                at += 3;
            } else if bytes[at].is_ascii_digit() {
                let start = at;
                while at < bytes.len() && bytes[at].is_ascii_digit() {
                    at += 1;
                }
                return Some(start..at);
            } else {
                at += 1;
            }
        }
        None
    })
}

/// Applies a rule to the text it targets.
pub fn extract(
    regex: &Regex,
    target: RuleTarget,
    title: &str,
    address: Option<&str>,
) -> Option<Extracted> {
    let text = match target {
        RuleTarget::Title => title.to_owned(),
        RuleTarget::Address => percent_decoded(address?),
    };
    if text.chars().count() > MAX_TEXT_CHARS {
        return None;
    }
    let groups = regex.captures(&text)?;
    let raw = groups.name(TITLE_GROUP)?.as_str();
    // In an address, the words of a title are joined by separators.
    let raw = match target {
        RuleTarget::Title => raw.to_owned(),
        RuleTarget::Address => raw.replace(['-', '_', '+'], " "),
    };
    let title = clean_detected_title(&raw);
    if title.trim().is_empty() {
        return None;
    }
    let number = |group: &str| groups.name(group)?.as_str().trim().parse::<u32>().ok();
    Some(Extracted {
        title,
        season: number(SEASON_GROUP),
        episode: number(EPISODE_GROUP),
    })
}

/// Decodes the `%XX` of an address; an invalid sequence is left as it is.
pub fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let pair = bytes
            .get(at + 1..at + 3)
            .filter(|_| bytes[at] == b'%')
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match pair {
            Some(byte) => {
                decoded.push(byte);
                at += 3;
            }
            None => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// True if `text` contains `words` as a whole, ignoring case: a short name must not be found in the
/// middle of a word.
fn mentions(text: &str, words: &str) -> bool {
    let (text, words) = (text.to_lowercase(), words.to_lowercase());
    if words.is_empty() {
        return false;
    }
    text.match_indices(&words).any(|(at, found)| {
        let before = text[..at].chars().next_back();
        let after = text[at + found.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(target: RuleTarget, pattern: &str) -> SiteRule {
        SiteRule {
            target,
            pattern: pattern.to_owned(),
        }
    }

    fn site(name: &str, address: &str, rules: Vec<SiteRule>) -> TrackingSite {
        TrackingSite {
            id: SiteId(1),
            name: name.to_owned(),
            address: address.to_owned(),
            enabled: true,
            rules,
        }
    }

    const TITLE_RULE: &str = r"^(?<title>.+?) (?:Season (?<season>\d+) )?Episode (?<episode>\d+)";

    #[test]
    fn rules_are_tried_in_order_and_the_first_title_wins() {
        let site = CompiledSite::new(site(
            "Example",
            "example.com",
            vec![
                rule(RuleTarget::Title, TITLE_RULE),
                rule(RuleTarget::Title, r"^Watch (?<title>.+)$"),
            ],
        ))
        .expect("valid site");

        assert_eq!(
            site.read("Some Show Season 2 Episode 07 - Example", None),
            Some((
                0,
                Extracted {
                    title: "Some Show".into(),
                    season: Some(2),
                    episode: Some(7)
                }
            ))
        );
        assert_eq!(
            site.read("Watch Some Film", None),
            Some((
                1,
                Extracted {
                    title: "Some Film".into(),
                    season: None,
                    episode: None
                }
            ))
        );
        assert_eq!(site.read("Home", None), None);
    }

    #[test]
    fn an_address_rule_reads_the_slug_and_needs_an_address() {
        let site = CompiledSite::new(site(
            "Example",
            "example.com",
            vec![rule(
                RuleTarget::Address,
                r"/watch/(?<title>[^/]+)/(?<episode>\d+)",
            )],
        ))
        .expect("valid site");
        let page = "https://example.com/watch/some-l%C3%A9gende/12?autoplay=1";
        let (_, found) = site.read("anything", Some(page)).expect("read");
        assert_eq!(found.title, "some légende");
        assert_eq!(found.episode, Some(12));
        assert_eq!(site.read("anything", None), None);
    }

    #[test]
    fn the_page_beside_is_the_same_address_with_another_number() {
        let site = |rules| CompiledSite::new(site("Example", "example.com", rules)).expect("valid");
        let titled = site(vec![rule(RuleTarget::Title, TITLE_RULE)]);
        let next = |title: &str, address: &str| titled.beside(title, address, true);
        // The number is found by what the title says, whatever else is in the address.
        assert_eq!(
            next(
                "Some Show Episode 2",
                "https://example.com/a/some-show-2026-vf/some-show-2026-02-vf/"
            )
            .as_deref(),
            Some("https://example.com/a/some-show-2026-vf/some-show-2026-03-vf/")
        );
        assert_eq!(
            next("Some Show Episode 9", "example.com/s2/e9?host=P%209#top").as_deref(),
            Some("example.com/s2/e10?host=P%209#top")
        );
        assert_eq!(
            next("Some Show Episode 2", "https://example.com/watch/98765"),
            None
        );
        assert_eq!(next("Some Show Episode 2", "https://example.com"), None);
        assert_eq!(next("Home", "https://example.com/2"), None);
        let back = |episode: u32| {
            let title = format!("Some Show Episode {episode}");
            titled.beside(
                &title,
                &format!("https://example.com/e/{episode:02}"),
                false,
            )
        };
        assert_eq!(back(10).as_deref(), Some("https://example.com/e/09"));
        assert_eq!(back(1), None);

        // A rule on the address says where the number is, even when another one is the same.
        let ruled = site(vec![rule(
            RuleTarget::Address,
            r"/(?<title>[a-z-]+)/ep-(?<episode>\d+)/",
        )]);
        assert_eq!(
            ruled
                .beside("", "https://example.com/show/ep-3/part-3", true)
                .as_deref(),
            Some("https://example.com/show/ep-4/part-3")
        );
    }

    #[test]
    fn invalid_rules_say_what_is_wrong() {
        assert_eq!(compile_rule("  ").unwrap_err(), RuleError::Empty);
        assert_eq!(
            compile_rule(r"(?<episode>\d+)").unwrap_err(),
            RuleError::NoTitleGroup
        );
        assert!(matches!(
            compile_rule(r"(?<title>.+").unwrap_err(),
            RuleError::Syntax(reason) if reason.contains("unclosed group")
        ));
        assert_eq!(
            compile_rule(r"(?<title>(\w{500}){500})").unwrap_err(),
            RuleError::TooLarge
        );
        let broken = site(
            "Example",
            "example.com",
            vec![
                rule(RuleTarget::Title, TITLE_RULE),
                rule(RuleTarget::Title, "("),
            ],
        );
        assert!(matches!(
            CompiledSite::new(broken).unwrap_err(),
            SiteError::Rule(1, RuleError::Syntax(_))
        ));
    }

    #[test]
    fn a_site_covers_its_subdomains_and_path_but_not_lookalikes() {
        let covers = |site: &str, page: &str| {
            let (Some(site), Some(page)) = (PageAddress::parse(site), PageAddress::parse(page))
            else {
                return false;
            };
            site.covers(&page)
        };
        assert!(covers("example.com", "https://www.example.com/a?b#c"));
        assert!(covers("https://example.com/", "beta.example.com/watch"));
        assert!(covers("example.com/anime", "example.com/anime/12"));
        assert!(!covers("example.com/anime", "example.com/animes/12"));
        assert!(!covers("example.com", "notexample.com"));
        assert!(!covers("example.com", "example.com.evil.net"));
        assert!(!covers("localhost:8080", "localhost:9090/a"));
        assert!(!covers("example.com", "https://search.net/?q=example.com"));
    }

    #[test]
    fn what_is_not_an_address_is_not_read_as_one() {
        for text in [
            "",
            "some search words",
            "word",
            "about:blank",
            "chrome://settings",
            "file:///c:/a.b",
            "http://",
        ] {
            assert_eq!(PageAddress::parse(text), None, "{text}");
        }
    }

    #[test]
    fn without_an_address_the_title_has_to_name_the_site() {
        let site = CompiledSite::new(site(
            "VO",
            "vo.example",
            vec![rule(RuleTarget::Title, "(?<title>.+)")],
        ))
        .expect("valid site");
        assert!(site.holds("Some Show - VO", None));
        assert!(site.holds("Some Show | vo.example", None));
        assert!(!site.holds("Voyage", None));
        // A readable address outranks what the title says.
        assert!(!site.holds("Some Show - VO", Some("https://elsewhere.net/")));
        assert!(site.holds("Some Show", Some("vo.example/a")));
    }
}
