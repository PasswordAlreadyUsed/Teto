//! Community base of episode redirections `anime-relations`.
//!
//! Source: <https://github.com/erengy/anime-relations>. It describes the matches between parts of
//! one franchise (split-cour) and the offsets of continuous numbering. Faithful port of
//! `src/track/recognition_relations.cpp` from Taiga, including the meaning of the `!` suffix
//! (self-redirection of the destination).
//!
//! Syntax of a rule:
//!
//! ```text
//! - MAL|Kitsu|AniList:min-max -> MAL|Kitsu|AniList:min[-max][!]
//! ```
//!
//! - `?`: unknown identifier;
//! - `~`: takes over the source identifier;
//! - `!`: also adds a rule where the destination is redirected to itself (continuous numbering of a
//!   part).
//!
//! This module performs no input or output: downloading and caching live in `services::relations`
//! and `data::relations`.

use std::collections::{HashMap, HashSet};

/// Tracking service for which a redirection is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Service {
    Mal,
    AniList,
}

/// A redirection rule, for a given service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelationRule {
    pub src_mal: Option<u32>,
    pub src_anilist: Option<u32>,
    pub dst_mal: Option<u32>,
    pub dst_anilist: Option<u32>,
    /// Inclusive source range (`u32::MAX` = open bound).
    pub src_min: u32,
    pub src_max: u32,
    /// Inclusive destination range (`u32::MAX` = open bound).
    pub dst_min: u32,
    pub dst_max: u32,
}

/// Metadata of the `::meta` section.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RelationsMeta {
    pub version: Option<String>,
    pub last_modified: Option<String>,
}

/// In-memory redirection base, indexed by source identifier.
#[derive(Debug, Default)]
pub struct RelationsDb {
    rules: Vec<RelationRule>,
    by_mal: HashMap<u32, Vec<usize>>,
    by_anilist: HashMap<u32, Vec<usize>>,
    meta: RelationsMeta,
}

impl RelationsDb {
    /// Parses an `anime-relations.txt` document.
    ///
    /// Invalid lines are ignored: an unreadable rule must not prevent the use of the others.
    pub fn parse(text: &str) -> Self {
        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Section {
            Unknown,
            Meta,
            Rules,
        }

        let mut db = RelationsDb::default();
        let mut section = Section::Unknown;

        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(name) = line.strip_prefix("::") {
                section = match name.trim() {
                    "meta" => Section::Meta,
                    "rules" => Section::Rules,
                    _ => Section::Unknown,
                };
                continue;
            }

            match section {
                Section::Meta => {
                    if let Some(rest) = line.strip_prefix('-')
                        && let Some((key, value)) = rest.split_once(':')
                    {
                        let value = Some(value.trim().to_string()).filter(|v| !v.is_empty());
                        match key.trim() {
                            "version" => db.meta.version = value,
                            "last_modified" => db.meta.last_modified = value,
                            _ => {}
                        }
                    }
                }
                Section::Rules => {
                    if let Some((rule, bang)) = line.strip_prefix('-').and_then(parse_rule) {
                        db.push_with_bang(rule, bang);
                    }
                }
                Section::Unknown => {}
            }
        }

        db
    }

    fn push(&mut self, rule: RelationRule) {
        let index = self.rules.len();
        if let Some(id) = rule.src_mal {
            self.by_mal.entry(id).or_default().push(index);
        }
        if let Some(id) = rule.src_anilist {
            self.by_anilist.entry(id).or_default().push(index);
        }
        self.rules.push(rule);
    }

    /// Adds a rule and, if `!`, its self-redirected variant.
    ///
    /// The order reproduces Taiga: normal rule first, then self-redirection.
    fn push_with_bang(&mut self, rule: RelationRule, bang: bool) {
        if bang {
            let self_rule = RelationRule {
                src_mal: rule.dst_mal,
                src_anilist: rule.dst_anilist,
                dst_mal: rule.dst_mal,
                dst_anilist: rule.dst_anilist,
                src_min: rule.src_min,
                src_max: rule.src_max,
                dst_min: rule.dst_min,
                dst_max: rule.dst_max,
            };
            self.push(rule);
            self.push(self_rule);
        } else {
            self.push(rule);
        }
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn meta(&self) -> &RelationsMeta {
        &self.meta
    }

    /// Direct redirection (a single step).
    ///
    /// Returns the destination identifier and the local episode in this entry, or `None` if no rule
    /// applies.
    pub fn redirect(&self, service: Service, id: u32, episode: u32) -> Option<(u32, u32)> {
        if id == 0 || episode == 0 {
            return None;
        }
        let indices = match service {
            Service::Mal => self.by_mal.get(&id),
            Service::AniList => self.by_anilist.get(&id),
        }?;

        for &index in indices {
            let rule = &self.rules[index];
            if episode < rule.src_min || episode > rule.src_max {
                continue;
            }
            let dst_id = match service {
                Service::Mal => rule.dst_mal,
                Service::AniList => rule.dst_anilist,
            };
            let Some(dst_id) = dst_id else { continue };
            let offset = episode - rule.src_min;
            let Some(dst_episode) = rule.dst_min.checked_add(offset) else {
                continue;
            };
            if dst_episode > rule.dst_max {
                continue;
            }
            // An identity rule (`X:n -> X:n`) moves nothing; ignoring it avoids false "moved"
            // chains and loops.
            if dst_id == id && dst_episode == episode {
                continue;
            }
            return Some((dst_id, dst_episode));
        }
        None
    }

    /// Follows the redirections to the end of the chain of parts.
    ///
    /// Returns `None` if no rule applies at the starting point. Cycles are bounded by a set of
    /// states already visited and a limit of twelve hops.
    pub fn redirect_chain(&self, service: Service, id: u32, episode: u32) -> Option<(u32, u32)> {
        let mut current = (id, episode);
        let mut moved = false;
        let mut seen = HashSet::new();

        for _ in 0..12 {
            if !seen.insert(current) {
                break;
            }
            match self.redirect(service, current.0, current.1) {
                Some(next) => {
                    current = next;
                    moved = true;
                }
                None => break,
            }
        }

        moved.then_some(current)
    }

    /// True if this identifier appears as the source or destination of a rule.
    pub fn has_rules_for(&self, service: Service, id: u32) -> bool {
        if id == 0 {
            return false;
        }
        let matches = |rule: &RelationRule| match service {
            Service::Mal => rule.src_mal == Some(id) || rule.dst_mal == Some(id),
            Service::AniList => rule.src_anilist == Some(id) || rule.dst_anilist == Some(id),
        };
        self.rules.iter().any(matches)
    }
}

/// Parses a rule already stripped of its leading `-`.
fn parse_rule(line: &str) -> Option<(RelationRule, bool)> {
    let (left, right) = line.split_once("->")?;
    let right = right.trim();
    let (right, bang) = match right.strip_suffix('!') {
        Some(inner) => (inner.trim_end(), true),
        None => (right, false),
    };

    let (src_ids, src_range) = left.trim().split_once(':')?;
    let (dst_ids, dst_range) = right.split_once(':')?;

    let src_ids = parse_ids(src_ids)?;
    let dst_ids = parse_ids(dst_ids)?;
    let (src_min, src_max) = parse_range(src_range)?;
    let (dst_min, dst_max) = parse_range(dst_range)?;

    if src_min == 0 || dst_min == 0 || src_max < src_min || dst_max < dst_min {
        return None;
    }

    // In Taiga, `?` and `~` take over the source identifier.
    let dst_mal = dst_ids[0].or(src_ids[0]);
    let dst_anilist = dst_ids[2].or(src_ids[2]);

    Some((
        RelationRule {
            src_mal: src_ids[0],
            src_anilist: src_ids[2],
            dst_mal,
            dst_anilist,
            src_min,
            src_max,
            dst_min,
            dst_max,
        },
        bang,
    ))
}

/// Three positions `MAL|Kitsu|AniList`; `?`/`~` give `None`.
fn parse_ids(text: &str) -> Option<[Option<u32>; 3]> {
    let mut ids = [None; 3];
    let mut count = 0;
    for (index, token) in text.trim().split('|').enumerate() {
        if index >= 3 {
            return None;
        }
        ids[index] = parse_id(token);
        count += 1;
    }
    (count == 3).then_some(ids)
}

fn parse_id(token: &str) -> Option<u32> {
    let token = token.trim();
    if token.is_empty() || token == "?" || token == "~" {
        None
    } else {
        token.parse().ok().filter(|id| *id > 0)
    }
}

/// `12-22`, `13`, `1-?` → inclusive bounds (`?` = `u32::MAX`).
fn parse_range(text: &str) -> Option<(u32, u32)> {
    let text = text.trim();
    let (min_text, max_text) = match text.split_once('-') {
        Some((min, max)) => (min.trim(), max.trim()),
        None => (text, text),
    };
    let min = min_text.parse::<u32>().ok()?;
    let max = if max_text == "?" {
        u32::MAX
    } else {
        max_text.parse::<u32>().ok()?
    };
    Some((min, max))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
# This file includes anime relation data for Taiga.
#   10001|10002|10003:14-26 -> 20001|20002|20003:1-13!
::meta

- version: 1.3.0
- last_modified: 2026-10-19

::rules

# Dr. Stone New World -> ~ Part 2
- 48549|44289|131518:12-22 -> 55644|47246|162670:1-11!

# Continuous numbering within the same entry
- 58749|48796|177175:17-26 -> ~|~|~:1-10

# AniList-only identifier
- ?|?|21648:51-100 -> ?|?|98542:1-50

# Malformed lines must be ignored
- not a rule
- 1|2|3:4-5 -> 6|7|8
"#;

    fn db() -> RelationsDb {
        RelationsDb::parse(SAMPLE)
    }

    #[test]
    fn metadata_is_parsed() {
        let meta = db().meta().clone();
        assert_eq!(meta.version.as_deref(), Some("1.3.0"));
        assert_eq!(meta.last_modified.as_deref(), Some("2026-10-19"));
    }

    #[test]
    fn malformed_rules_are_skipped() {
        // 3 valid rules (including the self-redirection of the first).
        assert_eq!(db().len(), 4);
    }

    #[test]
    fn split_cour_redirects_to_next_part() {
        let db = db();
        assert_eq!(db.redirect(Service::Mal, 48549, 12), Some((55644, 1)));
        assert_eq!(db.redirect(Service::Mal, 48549, 17), Some((55644, 6)));
        assert_eq!(db.redirect(Service::Mal, 48549, 22), Some((55644, 11)));
        assert_eq!(db.redirect(Service::Mal, 48549, 23), None);
    }

    #[test]
    fn bang_creates_self_redirect_for_continuous_numbering() {
        let db = db();
        // Continuous episode 12 detected on part 2 → local episode 1.
        assert_eq!(db.redirect(Service::Mal, 55644, 12), Some((55644, 1)));
        assert_eq!(db.redirect(Service::Mal, 55644, 22), Some((55644, 11)));
        assert_eq!(db.redirect(Service::Mal, 55644, 11), None);
    }

    #[test]
    fn tilde_repeats_source_identifier() {
        let db = db();
        assert_eq!(db.redirect(Service::Mal, 58749, 17), Some((58749, 1)));
        assert_eq!(db.redirect(Service::Mal, 58749, 26), Some((58749, 10)));
        assert_eq!(db.redirect(Service::Mal, 58749, 27), None);
    }

    #[test]
    fn anilist_identifiers_are_indexed_independently() {
        let db = db();
        assert_eq!(db.redirect(Service::AniList, 21648, 51), Some((98542, 1)));
        assert_eq!(db.redirect(Service::AniList, 21648, 100), Some((98542, 50)));
        assert_eq!(db.redirect(Service::Mal, 21648, 51), None);
    }

    #[test]
    fn redirect_chain_follows_multiple_parts() {
        let text = r#"
::rules
- 100|?|1000:1-12 -> 200|?|2000:13-24!
- 200|?|2000:13-24 -> 300|?|3000:1-12!
"#;
        let db = RelationsDb::parse(text);
        assert_eq!(db.redirect(Service::Mal, 100, 1), Some((200, 13)));
        assert_eq!(db.redirect(Service::Mal, 200, 13), Some((300, 1)));
        // Chain: 100 ep 1 -> 200 ep 13 -> 300 ep 1.
        assert_eq!(db.redirect_chain(Service::Mal, 100, 1), Some((300, 1)));
        assert_eq!(db.redirect_chain(Service::Mal, 100, 12), Some((300, 12)));
        // No rule: no move.
        assert_eq!(db.redirect_chain(Service::Mal, 999, 1), None);
    }

    #[test]
    fn open_ended_destination_is_supported() {
        let db = RelationsDb::parse("::rules\n- 1|?|?:1-? -> 2|?|?:1-?\n");
        assert_eq!(db.redirect(Service::Mal, 1, 500), Some((2, 500)));
    }

    #[test]
    fn has_rules_checks_source_and_destination() {
        let db = db();
        assert!(db.has_rules_for(Service::Mal, 48549));
        assert!(db.has_rules_for(Service::Mal, 55644));
        assert!(db.has_rules_for(Service::AniList, 131518));
        assert!(!db.has_rules_for(Service::Mal, 999_999));
        assert!(!db.has_rules_for(Service::Mal, 0));
    }
}
