//! Resolution of an episode from a detected title.
//!
//! First step of the offline recognition: the Anime Offline Database provides the work and its
//! identifiers, then `anime-relations` corrects the part and the episode (split-cour, continuous
//! numbering). No input or output here: both databases are loaded by `services`.

use crate::domain::odb::{OdbEntry, OfflineDb, TitleMatch};
use crate::domain::relations::{RelationsDb, Service};
use crate::domain::title::normalize_title;

/// Default similarity threshold for the first ODB match.
///
/// The finer thresholds (season, fallback) will be set with the full pipeline; this value is the
/// one used by Jellyfin detection.
pub const DEFAULT_MIN_SIMILARITY: f64 = 0.42;

/// Number of ODB entries examined to break a tie within a franchise.
///
/// A same localized title ("The Seven Deadly Sins", for example) can be a synonym of several
/// seasons and several specials. The threshold alone is therefore not enough: we keep a margin of
/// candidates and rank them with the reading context.
const CANDIDATE_LIMIT: usize = 32;

/// Context of a playback, used to break ties between several ODB entries.
///
/// No title is hard-coded: only the metadata provided by the source (season, production year,
/// AniList/AniDB identifiers and episode title) guides the selection.
///
/// The current source is Jellyfin. Browser detection, later, will only read the window title, so
/// all the fields stay optional and the resolution must work without any identifier (series title +
/// episode title + season/year extracted from the title).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlaybackContext<'a> {
    /// Season read from Jellyfin; `None` for a film.
    pub season: Option<u32>,
    /// Production year reported by Jellyfin (item or broadcast date).
    pub year: Option<i32>,
    /// AniList identifier provided by Jellyfin, if it concerns exactly the work read (film or
    /// season).
    pub anilist_id: Option<u32>,
    /// AniDB identifier provided by Jellyfin, if it concerns exactly the work read (film or
    /// season). An episode AniDB identifier is never used.
    pub anidb_id: Option<u32>,
    /// Title of the episode read (Jellyfin episode name; later on, extracted from the window
    /// title). Breaks ties between specials of the same franchise.
    pub episode_title: Option<&'a str>,
}

/// Result of [`resolve_episode`].
#[derive(Debug)]
pub struct ResolvedEpisode<'a> {
    /// Final ODB entry (part possibly redirected).
    pub entry: &'a OdbEntry,
    /// Local episode number in this entry.
    pub episode: u32,
    /// Similarity of the title with the entry found.
    pub similarity: f64,
    /// True if `anime-relations` changed the part or the episode.
    pub redirected: bool,
    /// True if the work was chosen directly by its AniDB identifier.
    pub matched_anidb: bool,
    /// **Hybrid** identifiers kept, per service: those of the chosen work, completed by those of
    /// the anchor entry (franchise) when the work does not provide any (specials without their own
    /// AniDB, parts without MAL...).
    pub mal_id: Option<u32>,
    pub anilist_id: Option<u32>,
    pub anidb_id: Option<u32>,
}

/// Looks for the work matching `raw_title`, then applies the part redirections.
///
/// The title is normalized by [`normalize_title`]. ODB entries whose best similarity reaches
/// `min_similarity` are ranked with [`candidate_score`]: the season and year of [`PlaybackContext`]
/// break ties between franchise synonyms, and the episode number discards works that are too short.
/// An AniDB identifier provided by the source is authoritative: it designates the work read without
/// depending on the localized title or on a divergent AniList. The `anime-relations` rules are then
/// searched on the MAL side, then on the AniList side (some rules only provide one of the two
/// services). If no redirection applies, or if the target part is missing from the ODB, the
/// original entry is kept.
///
/// Hybrid choice (two steps): the AniDB identifier, otherwise the title, first anchors the
/// **franchise** (base entry). Within the family of this entry (seasons, specials, parts whose
/// titles are contained in one another), the precise work is then chosen by context (year, episode
/// coverage, season marker, episode title): a special from another year can thus win over the main
/// series while inheriting its AniDB identifier, when the ODB does not give it one. The final
/// identifiers are therefore hybrid, per service (see [`ResolvedEpisode`]). Nothing is hard-coded:
/// neither the works, nor the years, nor the relations between them.
pub fn resolve_episode<'a>(
    odb: &'a OfflineDb,
    relations: &RelationsDb,
    raw_title: &str,
    episode: u32,
    context: PlaybackContext<'_>,
    min_similarity: f64,
) -> Option<ResolvedEpisode<'a>> {
    if episode == 0 {
        return None;
    }
    // A Korean or Arabic title leaves nothing to compare: it is searched as written, then the work
    // is compared to the others by its own title.
    let written = odb.find_by_script(raw_title);
    let normalized = match written.first() {
        Some(found) => normalize_title(&found.entry.title),
        None => normalize_title(raw_title),
    };
    let has_provider_ids = context.anilist_id.is_some() || context.anidb_id.is_some();
    if normalized.is_empty() && !has_provider_ids {
        return None;
    }

    let mut candidates = if !written.is_empty() {
        written
    } else if normalized.is_empty() {
        Vec::new()
    } else {
        odb.find_by_title(&normalized, min_similarity, CANDIDATE_LIMIT)
    };

    // Pool widened to the episode title (window-title channel for future browser detection, and
    // named specials on the Jellyfin side): a work whose title contains the episode's title can be
    // the right answer even when the series title alone ranks it poorly.
    if let Some(episode_title) = context.episode_title {
        let normalized_episode = normalize_title(episode_title);
        if !normalized_episode.is_empty() && normalized_episode != normalized {
            for found in odb.find_by_title(&normalized_episode, min_similarity, CANDIDATE_LIMIT) {
                if candidates
                    .iter()
                    .any(|candidate| std::ptr::eq(candidate.entry, found.entry))
                {
                    continue;
                }
                // The similarity carried by this candidate is recomputed against the series title
                // (not the episode title, which would inflate generic homonyms), with a floor:
                // without at least a family resemblance on the series side, it is discarded.
                let similarity = best_title_similarity(&normalized, found.entry);
                if !normalized.is_empty() && similarity < 0.30 {
                    continue;
                }
                candidates.push(TitleMatch {
                    entry: found.entry,
                    similarity,
                });
            }
        }
    }

    // The identifiers provided by the source do not depend on the localized title and remain valid
    // when the ODB does not contain that title.
    let identified = [
        context.anilist_id.and_then(|id| odb.by_anilist_id(id)),
        context.anidb_id.and_then(|id| odb.by_anidb_id(id)),
    ];
    for entry in identified.into_iter().flatten() {
        if !candidates
            .iter()
            .any(|candidate| std::ptr::eq(candidate.entry, entry))
        {
            candidates.push(TitleMatch {
                entry,
                similarity: 1.0,
            });
        }
    }

    // The AniDB of a season/film is the most reliable identifier provided by Jellyfin: when it
    // exists in the ODB, it directly designates the work read. We do not let it be lost against a
    // localized title or a divergent AniList (plugins are not always consistent across levels).
    let anidb_match = context
        .anidb_id
        .and_then(|id| odb.by_anidb_id(id))
        .map(|entry| {
            let similarity = candidates
                .iter()
                .find(|candidate| std::ptr::eq(candidate.entry, entry))
                .map(|candidate| candidate.similarity)
                // Title absent from the ODB: the similarity has no meaning, it is the AniDB
                // identifier that chose the work.
                .unwrap_or(0.0);
            TitleMatch { entry, similarity }
        });

    let matched_anidb = anidb_match.is_some();

    let best = if let Some(anidb_match) = anidb_match {
        anidb_match
    } else {
        let mut best: Option<TitleMatch<'a>> = None;
        let mut best_score = f64::NEG_INFINITY;
        for candidate in candidates {
            let score = candidate_score(&candidate, context, episode);
            if score > best_score {
                best_score = score;
                best = Some(candidate);
            }
        }
        best?
    };
    // Second hybrid step: within the family of the anchor entry, the context (year, episode
    // covered, season, episode title) chooses the precise work: series, season, special or part.
    let base_entry = best.entry;
    let mut relatives = odb.family_candidates(base_entry);
    // Episode beyond the total of the anchor: the direct sequel may carry the source's continuous
    // numbering (see [`continuation_target`]).
    let continuation = continuation_target(odb, relations, base_entry, &relatives, episode);
    if let Some(target) = continuation
        && !relatives
            .iter()
            .any(|relative| std::ptr::eq(*relative, target.entry))
    {
        relatives.push(target.entry);
    }
    let chosen = choose_family_entry(
        base_entry,
        best.similarity,
        &relatives,
        &normalized,
        context,
        episode,
        Evidence {
            relations,
            continuation,
        },
    );
    let entry = chosen.entry;
    let chosen_similarity = chosen.similarity;

    // Hybrid identifiers: those of the final work, completed by the anchor when the work has none
    // (specials without their own AniDB...).
    let hybrid_ids = |final_entry: &OdbEntry| {
        (
            final_entry.mal_id.or(base_entry.mal_id),
            final_entry.anilist_id.or(base_entry.anilist_id),
            final_entry
                .anidb_id
                .or(base_entry.anidb_id)
                .or(context.anidb_id),
        )
    };

    let redirect = |service: Service, id: u32| {
        let (destination_id, destination_episode) =
            relations.redirect_chain(service, id, episode)?;
        let destination = match service {
            Service::Mal => odb.by_mal_id(destination_id),
            Service::AniList => odb.by_anilist_id(destination_id),
        }?;
        let (mal_id, anilist_id, anidb_id) = hybrid_ids(destination);
        Some(ResolvedEpisode {
            entry: destination,
            episode: destination_episode,
            similarity: best.similarity,
            redirected: true,
            matched_anidb,
            mal_id,
            anilist_id,
            anidb_id,
        })
    };

    // MAL first (the most common identifier in the rules), then AniList as fallback: some rules
    // only provide one of the two services.
    let redirected = entry
        .mal_id
        .and_then(|id| redirect(Service::Mal, id))
        .or_else(|| {
            entry
                .anilist_id
                .and_then(|id| redirect(Service::AniList, id))
        });

    // Without relations redirection: MAL and AniList are each resolved within the family (the
    // anchor kept in case of a tie, since one service may have split the franchise into parts where
    // the other did not). AniDB remains that of the chosen work or, failing that, of the anchor.
    let mal_id = choose_service_id(
        IdService::Mal,
        base_entry,
        &relatives,
        &normalized,
        context,
        episode,
        Evidence {
            relations,
            continuation,
        },
    );
    let anilist_id = choose_service_id(
        IdService::AniList,
        base_entry,
        &relatives,
        &normalized,
        context,
        episode,
        Evidence {
            relations,
            continuation,
        },
    );
    // AniDB: that of the anchor when it was identified by AniDB (the chosen work is then a parent
    // without its own AniDB, e.g. a special); that of the final work when it is reached by
    // relations redirection (a real part, with its own AniDB) or when the anchor does not come from
    // an AniDB.
    let final_reachable = redirected_local_episode(relations, base_entry, entry, episode).is_some();
    let anidb_id = if final_reachable || !matched_anidb {
        entry.anidb_id.or(base_entry.anidb_id)
    } else {
        base_entry.anidb_id.or(entry.anidb_id)
    }
    .or(context.anidb_id);
    // Direct sequel of the anchor reached by continuity: the episode is numbered locally within
    // this entry.
    let local_episode = continuation
        .filter(|target| std::ptr::eq(target.entry, entry))
        .map_or(episode, |target| target.local_episode);
    Some(redirected.unwrap_or(ResolvedEpisode {
        entry,
        episode: local_episode,
        similarity: chosen_similarity,
        redirected: false,
        matched_anidb,
        mal_id,
        anilist_id,
        anidb_id,
    }))
}

/// If `candidate` is reachable from `anchor` by an `anime-relations` rule covering this episode
/// (MAL or AniList), local episode number in the candidate. Parts of the same season number
/// continuously on the source side (Jellyfin) but locally on the service side: this bridge is what
/// allows recognizing them, instead of penalizing them for an exceeded local episode total.
fn redirected_local_episode(
    relations: &RelationsDb,
    anchor: &OdbEntry,
    candidate: &OdbEntry,
    episode: u32,
) -> Option<u32> {
    if std::ptr::eq(anchor, candidate) {
        return None;
    }
    for (service, anchor_id, candidate_id) in [
        (Service::Mal, anchor.mal_id, candidate.mal_id),
        (Service::AniList, anchor.anilist_id, candidate.anilist_id),
    ] {
        if let (Some(anchor_id), Some(candidate_id)) = (anchor_id, candidate_id)
            && let Some((destination_id, local_episode)) =
                relations.redirect_chain(service, anchor_id, episode)
            && destination_id == candidate_id
        {
            return Some(local_episode);
        }
    }
    None
}

/// Work where an episode numbered continuously beyond the anchor falls.
#[derive(Debug, Clone, Copy)]
struct Continuation<'a> {
    entry: &'a OdbEntry,
    /// Number of the episode in this work.
    local_episode: u32,
}

/// External evidence, beyond the title, that attaches an episode to a work: `anime-relations` rules
/// and continuity sequel.
#[derive(Clone, Copy)]
struct Evidence<'r, 'a> {
    relations: &'r RelationsDb,
    continuation: Option<Continuation<'a>>,
}

/// Bonus of a sequel reached by continuity: weaker evidence than the `anime-relations` rules (1,2),
/// which explicitly state the split.
const CONTINUATION_BONUS: f64 = 0.9;

/// Maximum number of sequels chained behind the anchor.
const CONTINUATION_DEPTH: usize = 8;

/// The sources (Jellyfin, browser) often number a franchise continuously that the services split
/// into parts: when the episode exceeds the known total of the anchor and no `anime-relations` rule
/// explains the gap, we follow the **directly linked** sequels (ODB relations, broadcast later,
/// series or ONA; the idea of `Allocate` in Jellyfin's AniDB plugin) by consuming their totals, and
/// the episode falls into the first sequel that contains it. An unknown total absorbs all the rest
/// (series in progress or announced).
fn continuation_target<'a>(
    odb: &'a OfflineDb,
    relations: &RelationsDb,
    base: &'a OdbEntry,
    relatives: &[&'a OdbEntry],
    episode: u32,
) -> Option<Continuation<'a>> {
    let base_total = base.episodes?;
    if episode <= base_total {
        return None;
    }
    // An `anime-relations` rule already explains the overflow.
    if relatives
        .iter()
        .any(|relative| redirected_local_episode(relations, base, relative, episode).is_some())
    {
        return None;
    }

    let mut remaining = episode - base_total;
    let mut current = base;
    let mut visited: Vec<&OdbEntry> = vec![base];
    for _ in 0..CONTINUATION_DEPTH {
        let current_order = current.air_order()?;
        let mut pool = odb.linked_entries(current);
        pool.extend(
            relatives
                .iter()
                .copied()
                .filter(|relative| relative.is_linked_to(current)),
        );
        let next = pool
            .into_iter()
            .filter(|candidate| {
                matches!(candidate.kind.as_str(), "TV" | "ONA")
                    && candidate
                        .air_order()
                        .is_some_and(|order| order > current_order)
                    && !visited.iter().any(|seen| std::ptr::eq(*seen, *candidate))
            })
            .min_by_key(|candidate| {
                (
                    candidate.air_order(),
                    candidate.anilist_id,
                    candidate.mal_id,
                )
            })?;
        match next.episodes {
            Some(total) if remaining > total => remaining -= total,
            _ => {
                return Some(Continuation {
                    entry: next,
                    local_episode: remaining,
                });
            }
        }
        visited.push(next);
        current = next;
    }
    None
}

/// Chooses the precise work within the family of the anchor entry: candidates = the anchor and its
/// parents (see [`OfflineDb::family_candidates`]), ranked by [`family_score`]. The anchor stays
/// chosen in a strict tie (its identifier and title have already proven themselves in the first
/// step).
fn choose_family_entry<'a>(
    base: &'a OdbEntry,
    base_similarity: f64,
    relatives: &[&'a OdbEntry],
    normalized_query: &str,
    context: PlaybackContext<'_>,
    episode: u32,
    evidence: Evidence<'_, '_>,
) -> TitleMatch<'a> {
    let Evidence {
        relations,
        continuation,
    } = evidence;
    let mut best = TitleMatch {
        entry: base,
        similarity: base_similarity,
    };
    let mut best_score = family_score(base, base_similarity, context, episode);
    for relative in relatives.iter().copied() {
        let similarity = best_title_similarity(normalized_query, relative);
        let local_episode = redirected_local_episode(relations, base, relative, episode);
        let continued = continuation.filter(|target| std::ptr::eq(target.entry, relative));
        let mut score = family_score(
            relative,
            similarity,
            context,
            local_episode
                .or_else(|| continued.map(|target| target.local_episode))
                .unwrap_or(episode),
        );
        if local_episode.is_some() {
            // Reachable by redirection from the anchor for this episode: the relations rules are
            // strong evidence.
            score += 1.2;
        } else if continued.is_some() {
            score += CONTINUATION_BONUS;
        }
        if score > best_score {
            best_score = score;
            best = TitleMatch {
                entry: relative,
                similarity,
            };
        }
    }
    best
}

/// Service whose identifier is resolved within the family.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum IdService {
    Mal,
    AniList,
}

fn service_id_of(entry: &OdbEntry, service: IdService) -> Option<u32> {
    match service {
        IdService::Mal => entry.mal_id,
        IdService::AniList => entry.anilist_id,
    }
}

/// Resolves a service's identifier within the family: among the entries that provide it, the best
/// [`family_score`], the anchor entry benefiting from a bonus (its identifiers are authoritative in
/// a tie, since the services do not all split the franchise the same way, and one service's split
/// must not contaminate the others).
fn choose_service_id(
    service: IdService,
    base: &OdbEntry,
    relatives: &[&OdbEntry],
    normalized_query: &str,
    context: PlaybackContext<'_>,
    episode: u32,
    evidence: Evidence<'_, '_>,
) -> Option<u32> {
    let Evidence {
        relations,
        continuation,
    } = evidence;
    let base_similarity = best_title_similarity(normalized_query, base);
    let mut best: Option<(u32, f64)> = None;
    for entry in std::iter::once(base).chain(relatives.iter().copied()) {
        let Some(id) = service_id_of(entry, service) else {
            continue;
        };
        let similarity = if std::ptr::eq(entry, base) {
            base_similarity
        } else {
            best_title_similarity(normalized_query, entry)
        };
        let local_episode = redirected_local_episode(relations, base, entry, episode);
        let continued = continuation.filter(|target| std::ptr::eq(target.entry, entry));
        let mut score = family_score(
            entry,
            similarity,
            context,
            local_episode
                .or_else(|| continued.map(|target| target.local_episode))
                .unwrap_or(episode),
        );
        if std::ptr::eq(entry, base) {
            score += 0.5;
        } else if local_episode.is_some() {
            score += 1.2;
        } else if continued.is_some() {
            score += CONTINUATION_BONUS;
        }
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((id, score));
        }
    }
    best.map(|(id, _)| id)
}

/// Best similarity of a normalized title against all the titles (main + synonyms) of an entry.
fn best_title_similarity(normalized_query: &str, entry: &OdbEntry) -> f64 {
    if normalized_query.is_empty() {
        return 0.0;
    }
    std::iter::once(&entry.title)
        .chain(entry.synonyms.iter())
        .map(|title| {
            crate::domain::title::normalized_similarity(normalized_query, &normalize_title(title))
        })
        .fold(0.0, f64::max)
}

/// Components of the "correlation score" common to all choices, inspired by proven tools of the
/// domain: old Teto (`matcher.cpp`: similarity + episode validity + explicit season),
/// player-tracker (dominant episode validity, title similarity, format), Trackma (best resemblance
/// ratio on titles). Components: name similarity, explicit season agreement, year proximity,
/// episode coverage and episode title. Only two settings vary by stage: at the first choice,
/// similarity to the series title and provider identifiers dominate; within the family, year and
/// episode title break ties between works that share the same franchise title.
fn year_score(
    context: PlaybackContext<'_>,
    entry: &OdbEntry,
    exact: f64,
    near: f64,
    mid: f64,
    far: f64,
) -> f64 {
    match (context.year, entry.year) {
        (Some(query_year), Some(entry_year)) => match (query_year - entry_year).abs() {
            0 => exact,
            1 => near,
            2 => mid,
            _ => far,
        },
        _ => 0.0,
    }
}

fn season_marker_score(context: PlaybackContext<'_>, entry: &OdbEntry) -> f64 {
    let Some(season) = context.season else {
        return 0.0;
    };
    let markers = explicit_seasons(entry);
    if markers.contains(&season) {
        0.45
    } else if markers.is_empty() {
        // Many entries carry no season number: slight penalty, so that year and episode count
        // decide.
        -0.20
    } else {
        // The page explicitly announces another season: this is not the work read, even if a
        // generic synonym matches.
        -0.60
    }
}

fn episode_coverage_score(entry: &OdbEntry, episode: u32, covered: f64, overflow: f64) -> f64 {
    match entry.episodes {
        Some(total) if episode <= total => covered,
        Some(_) => overflow,
        None => 0.0,
    }
}

/// Episode-title bonus against the entry's titles: full presence of the episode's tokens in a
/// candidate title (case of named specials), otherwise weighted similarity.
fn episode_title_score(
    entry: &OdbEntry,
    context: PlaybackContext<'_>,
    contained_bonus: f64,
    similarity_weight: f64,
) -> f64 {
    let Some(episode_title) = context.episode_title else {
        return 0.0;
    };
    let normalized_episode = normalize_title(episode_title);
    if normalized_episode.is_empty() {
        return 0.0;
    }
    let episode_tokens: Vec<&str> = normalized_episode
        .split(' ')
        .filter(|token| !token.is_empty())
        .collect();
    let mut best = 0.0_f64;
    for title in std::iter::once(&entry.title).chain(entry.synonyms.iter()) {
        let candidate = normalize_title(title);
        let candidate_tokens: Vec<&str> = candidate
            .split(' ')
            .filter(|token| !token.is_empty())
            .collect();
        let contained = !episode_tokens.is_empty()
            && episode_tokens
                .iter()
                .all(|token| candidate_tokens.contains(token));
        // Below the threshold, the residual similarity (shared generic words) is noise, not
        // evidence: we do not count it.
        let similarity =
            crate::domain::title::normalized_similarity(&normalized_episode, &candidate);
        best = best.max(if contained {
            contained_bonus
        } else if similarity >= 0.3 {
            similarity_weight * similarity
        } else {
            0.0
        });
    }
    best
}

/// Intra-family score: year, episode coverage, season marker and episode title. Unlike
/// [`candidate_score`], neither the similarity to the series title (all the works of the family
/// share it) nor the provider identifier bonus (the identifier anchored the family, not the work)
/// appear here, except a slight suspicion of similarity as a final tie-breaker.
fn family_score(
    entry: &OdbEntry,
    similarity: f64,
    context: PlaybackContext<'_>,
    coverage_episode: u32,
) -> f64 {
    // Moderate overflow penalty: ODB totals are unreliable for works in progress or split
    // mid-airing (stages), which must not be discarded outright. `coverage_episode` is already
    // converted to local numbering when a relations redirection links the candidate to the anchor
    // (see `redirected_local_episode`).
    similarity * 0.1
        + year_score(context, entry, 1.0, 0.3, -0.2, -0.6)
        + episode_coverage_score(entry, coverage_episode, 0.2, -0.3)
        + season_marker_score(context, entry)
        + episode_title_score(entry, context, 1.5, 1.0)
}

/// Ranks an ODB entry with the raw similarity and the reading context.
///
/// The score is not displayed: only the original similarity is. The adjustments serve only to
/// choose between franchise synonyms that, without context, look identical.
fn candidate_score(candidate: &TitleMatch<'_>, context: PlaybackContext<'_>, episode: u32) -> f64 {
    let entry = candidate.entry;
    let mut score = candidate.similarity;

    // Provider identifier agreements: AniDB (the most reliable when the source provides it at
    // season level) ahead of AniList.
    if context
        .anidb_id
        .is_some_and(|id| entry.anidb_id == Some(id))
    {
        score += 0.50;
    }
    if context
        .anilist_id
        .is_some_and(|id| entry.anilist_id == Some(id))
    {
        score += 0.35;
    }

    score += season_marker_score(context, entry);
    score += year_score(context, entry, 0.35, 0.15, -0.10, -0.35);
    score += episode_coverage_score(entry, episode, 0.30, -0.45);
    score += episode_title_score(entry, context, 1.2, 0.8);

    score
}

/// Season numbers explicitly present in the title or the synonyms.
///
/// Recognizes `Season 4`, `4th Season`, `Saison IV` (normalized to `saison 4`) and the short form
/// `S3`. Values outside `1..=30` are ignored, so as not to confuse a year with a season.
pub fn explicit_seasons(entry: &OdbEntry) -> Vec<u32> {
    let mut seasons = Vec::new();
    collect_seasons(&entry.title, &mut seasons);
    for synonym in &entry.synonyms {
        collect_seasons(synonym, &mut seasons);
    }
    seasons.sort_unstable();
    seasons.dedup();
    seasons
}

/// The season a title names, if it names one.
pub fn season_in(title: &str) -> Option<u32> {
    let mut seasons = Vec::new();
    collect_seasons(title, &mut seasons);
    seasons.first().copied()
}

fn collect_seasons(title: &str, seasons: &mut Vec<u32>) {
    let normalized = normalize_title(title);
    let tokens: Vec<&str> = normalized
        .split(' ')
        .filter(|token| !token.is_empty())
        .collect();

    for (index, token) in tokens.iter().enumerate() {
        let marker = if matches!(*token, "season" | "seasons" | "saison" | "saisons") {
            tokens
                .get(index + 1)
                .and_then(|next| marker_number(next))
                .or_else(|| {
                    index
                        .checked_sub(1)
                        .and_then(|previous| marker_number(tokens[previous]))
                })
        } else {
            short_season_token(token)
        };

        if let Some(value) = marker.filter(|value| (1..=30).contains(value)) {
            seasons.push(value);
        }
    }
}

/// Extracts `4` from `4`, `4th`, `4ème`... (the suffix must remain an ordinal).
fn marker_number(token: &str) -> Option<u32> {
    let digits: String = token.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() || digits.len() > 2 {
        return None;
    }
    let suffix = &token[digits.len()..];
    if !suffix.is_empty() && !matches!(suffix, "st" | "nd" | "rd" | "th") {
        return None;
    }
    digits.parse().ok()
}

/// Short form `S3` (but not `sds4`, too ambiguous).
fn short_season_token(token: &str) -> Option<u32> {
    let digits = token.strip_prefix('s')?;
    if digits.is_empty() || digits.len() > 2 || !digits.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok().filter(|value| (1..=30).contains(value))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::odb::RelatedRef;

    const ODB: &str = r#"{
        "data": [
            {
                "sources": [
                    "https://myanimelist.net/anime/100/Show",
                    "https://anilist.co/anime/1000"
                ],
                "title": "Show",
                "type": "TV",
                "episodes": 12
            },
            {
                "sources": [
                    "https://myanimelist.net/anime/200/Show_Part_2",
                    "https://anilist.co/anime/2000"
                ],
                "title": "Show Part 2",
                "type": "TV",
                "episodes": 12
            }
        ]
    }"#;

    const RELATIONS: &str = "::rules\n- 100|?|1000:13-24 -> 200|?|2000:1-12!\n";

    /// Real ODB extracts: a very generic localized title ("The Seven Deadly Sins") is the synonym
    /// of several seasons and several specials of the same franchise.
    const FRANCHISE_ODB: &str = r#"{
        "data": [
            {
                "sources": [
                    "https://myanimelist.net/anime/42490/Hawk_no_Onayami_Soudanshitsu",
                    "https://anilist.co/anime/154174"
                ],
                "title": "Hawk no Onayami Soudanshitsu",
                "type": "ONA",
                "episodes": 39,
                "animeSeason": { "season": "FALL", "year": 2019 },
                "synonyms": [
                    "Hawk's Trouble Consultation Room",
                    "Nanatsu no Taizai",
                    "The Seven Deadly Sins"
                ]
            },
            {
                "sources": [
                    "https://myanimelist.net/anime/20789/Nanatsu_no_Taizai",
                    "https://anilist.co/anime/20789",
                    "https://anidb.net/anime/10596"
                ],
                "title": "Nanatsu no Taizai",
                "type": "TV",
                "episodes": 24,
                "animeSeason": { "season": "FALL", "year": 2014 },
                "synonyms": ["Seven Deadly Sins", "The Seven Deadly Sins"]
            },
            {
                "sources": [
                    "https://myanimelist.net/anime/34599/Nanatsu_no_Taizai_Imashime_no_Fukkatsu",
                    "https://anilist.co/anime/99539",
                    "https://anidb.net/anime/11646"
                ],
                "title": "Nanatsu no Taizai: Imashime no Fukkatsu",
                "type": "TV",
                "episodes": 24,
                "animeSeason": { "season": "WINTER", "year": 2018 },
                "synonyms": [
                    "Nanatsu no Taizai 2nd Season",
                    "Seven Deadly Sins Season 2",
                    "The Seven Deadly Sins"
                ]
            },
            {
                "sources": [
                    "https://myanimelist.net/anime/41491/Nanatsu_no_Taizai_Funnu_no_Shinpan",
                    "https://anilist.co/anime/116752",
                    "https://anidb.net/anime/15459"
                ],
                "title": "Nanatsu no Taizai: Funnu no Shinpan",
                "type": "TV",
                "episodes": 24,
                "animeSeason": { "season": "WINTER", "year": 2021 },
                "synonyms": [
                    "Nanatsu no Taizai 4th season",
                    "Nanatsu no Taizai Season 4",
                    "The Seven Deadly Sins Season 4",
                    "The Seven Deadly Sins: Dragon's Judgement"
                ]
            }
        ]
    }"#;

    fn fixtures() -> (OfflineDb, RelationsDb) {
        (
            OfflineDb::from_json_slice(ODB.as_bytes()).expect("test ODB"),
            RelationsDb::parse(RELATIONS),
        )
    }

    #[test]
    fn episode_without_redirection_stays_in_first_part() {
        let (odb, relations) = fixtures();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Show",
            5,
            PlaybackContext::default(),
            0.42,
        )
        .expect("a match");
        assert_eq!(resolved.entry.mal_id, Some(100));
        assert_eq!(resolved.episode, 5);
        assert!(!resolved.redirected);
    }

    #[test]
    fn continuous_numbering_redirects_to_next_part() {
        let (odb, relations) = fixtures();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Show",
            13,
            PlaybackContext::default(),
            0.42,
        )
        .expect("a match");
        assert_eq!(resolved.entry.mal_id, Some(200));
        assert_eq!(resolved.episode, 1);
        assert!(resolved.redirected);
        assert_eq!(resolved.similarity, 1.0);
    }

    #[test]
    fn self_redirect_corrects_sequel_detected_directly() {
        let (odb, relations) = fixtures();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Show Part 2",
            13,
            PlaybackContext::default(),
            0.42,
        )
        .expect("a match");
        assert_eq!(resolved.entry.mal_id, Some(200));
        assert_eq!(resolved.episode, 1);
        assert!(resolved.redirected);
    }

    #[test]
    fn unknown_title_or_episode_is_rejected() {
        let (odb, relations) = fixtures();
        assert!(
            resolve_episode(
                &odb,
                &relations,
                "Inconnu",
                1,
                PlaybackContext::default(),
                0.90
            )
            .is_none()
        );
        assert!(
            resolve_episode(
                &odb,
                &relations,
                "Show",
                0,
                PlaybackContext::default(),
                0.42
            )
            .is_none()
        );
        assert!(
            resolve_episode(&odb, &relations, "   ", 1, PlaybackContext::default(), 0.42).is_none()
        );
    }

    #[test]
    fn anilist_rule_is_used_when_mal_has_none() {
        let (odb, _) = fixtures();
        // AniList rule only: MAL has no match to follow.
        let relations = RelationsDb::parse("::rules\n- ?|?|1000:13-24 -> ?|?|2000:1-12!\n");
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Show",
            13,
            PlaybackContext::default(),
            0.42,
        )
        .expect("a match");
        assert_eq!(resolved.entry.anilist_id, Some(2000));
        assert_eq!(resolved.episode, 1);
        assert!(resolved.redirected);
    }

    fn franchise() -> (OfflineDb, RelationsDb) {
        (
            OfflineDb::from_json_slice(FRANCHISE_ODB.as_bytes()).expect("franchise ODB"),
            RelationsDb::parse("::rules\n"),
        )
    }

    #[test]
    fn season_and_year_disambiguate_a_generic_franchise_synonym() {
        let (odb, relations) = franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "The Seven Deadly Sins",
            1,
            PlaybackContext {
                season: Some(4),
                year: Some(2021),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.anilist_id, Some(116752));
        assert_eq!(resolved.entry.title, "Nanatsu no Taizai: Funnu no Shinpan");
        assert_eq!(resolved.episode, 1);
        assert!(!resolved.redirected);
    }

    #[test]
    fn explicit_season_marker_disambiguates_without_year() {
        let (odb, relations) = franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "The Seven Deadly Sins",
            1,
            PlaybackContext {
                season: Some(4),
                year: None,
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.anilist_id, Some(116752));
    }

    #[test]
    fn first_season_context_prefers_the_original_series() {
        let (odb, relations) = franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "The Seven Deadly Sins",
            5,
            PlaybackContext {
                season: Some(1),
                year: Some(2014),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.anilist_id, Some(20789));
        assert_eq!(resolved.entry.title, "Nanatsu no Taizai");
    }

    #[test]
    fn season_markers_support_common_spellings() {
        let mut seasons = Vec::new();
        collect_seasons("The Seven Deadly Sins Season 4", &mut seasons);
        collect_seasons("Nanatsu no Taizai 4th season", &mut seasons);
        collect_seasons("Saison IV", &mut seasons);
        collect_seasons("Nanatsu no Taizai S3", &mut seasons);
        assert_eq!(seasons, vec![4, 4, 4, 3]);
    }

    #[test]
    fn exact_anilist_id_resolves_an_unknown_localized_title() {
        let (odb, relations) = franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Titre localisé absent de l'ODB",
            1,
            PlaybackContext {
                anilist_id: Some(116752),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match by id");

        assert_eq!(resolved.entry.anilist_id, Some(116752));
        assert_eq!(resolved.entry.title, "Nanatsu no Taizai: Funnu no Shinpan");
        assert!(!resolved.matched_anidb);
    }

    #[test]
    fn exact_anidb_id_resolves_an_unknown_title() {
        let (odb, relations) = franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Titre inconnu",
            1,
            PlaybackContext {
                anidb_id: Some(15459),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match by id");

        assert_eq!(resolved.entry.anidb_id, Some(15459));
        assert_eq!(resolved.entry.anilist_id, Some(116752));
        assert!(resolved.matched_anidb);
    }

    #[test]
    fn provider_id_resolves_a_non_latin_title() {
        let (odb, relations) = franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "進撃の巨人",
            1,
            PlaybackContext {
                anilist_id: Some(116752),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match by id");

        assert_eq!(resolved.entry.anilist_id, Some(116752));
    }

    #[test]
    fn provider_id_resolves_even_without_a_usable_title() {
        let (odb, relations) = franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "",
            1,
            PlaybackContext {
                anidb_id: Some(15459),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match by id");

        assert_eq!(resolved.entry.anilist_id, Some(116752));
    }

    #[test]
    fn season_context_can_override_a_stale_series_level_id() {
        let (odb, relations) = franchise();
        // The AniList identifier of the Jellyfin *series* often points to the first season. The
        // season read must remain the priority.
        let resolved = resolve_episode(
            &odb,
            &relations,
            "The Seven Deadly Sins",
            1,
            PlaybackContext {
                season: Some(4),
                year: Some(2021),
                anilist_id: Some(20789),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.anilist_id, Some(116752));
    }

    #[test]
    fn anidb_anchors_the_franchise_but_context_picks_the_part() {
        let (odb, relations) = franchise();
        // Jellyfin plugins are not consistent across levels: here the AniDB provided is that of the
        // series (season 1), but the context read (season 4, year 2021, AniList of season 4)
        // designates the fourth part. The AniDB anchors the franchise; the context chooses the work
        // within the family.
        let resolved = resolve_episode(
            &odb,
            &relations,
            "The Seven Deadly Sins",
            1,
            PlaybackContext {
                season: Some(4),
                year: Some(2021),
                anilist_id: Some(116752),
                anidb_id: Some(10596),
                episode_title: None,
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Nanatsu no Taizai: Funnu no Shinpan");
        assert_eq!(resolved.entry.anilist_id, Some(116752));
        // Without a relations rule linking the two parts, the AniDB retained remains that of the
        // anchor provided by the source; with a rule (see
        // relations_reachable_part_two_wins_with_its_own_anidb), it becomes that of the part
        // reached.
        assert_eq!(resolved.anidb_id, Some(10596));
        assert!(resolved.matched_anidb);
    }

    fn gate_entry(
        mal_id: Option<u32>,
        anilist_id: Option<u32>,
        anidb_id: Option<u32>,
        kind: &str,
        episodes: Option<u32>,
        year: i32,
        title: &str,
    ) -> OdbEntry {
        OdbEntry {
            mal_id,
            anilist_id,
            anidb_id,
            title: title.to_owned(),
            synonyms: Vec::new(),
            kind: kind.to_owned(),
            episodes,
            year: Some(year),
            season: None,
            related: Vec::new(),
        }
    }

    /// Synthetic franchise in the style of Steins;Gate: main series and a special from another
    /// year, without its own AniDB in the ODB.
    fn gate_franchise() -> (OfflineDb, RelationsDb) {
        (
            OfflineDb::from_entries(vec![
                gate_entry(
                    Some(100),
                    Some(100),
                    Some(200),
                    "TV",
                    Some(24),
                    2011,
                    "Test Gate",
                ),
                gate_entry(
                    Some(101),
                    Some(101),
                    None,
                    "SPECIAL",
                    Some(1),
                    2012,
                    "Test Gate: Special Chapter",
                ),
            ]),
            RelationsDb::parse("::rules\n"),
        )
    }

    #[test]
    fn special_episode_wins_by_year_within_the_anidb_franchise() {
        let (odb, relations) = gate_franchise();
        // Same series, same AniDB, same season: only the year (that of the special) distinguishes
        // the episode read from the main series.
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Test Gate",
            1,
            PlaybackContext {
                season: Some(1),
                year: Some(2012),
                anidb_id: Some(200),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Test Gate: Special Chapter");
        assert_eq!(resolved.mal_id, Some(101));
        assert_eq!(resolved.anilist_id, Some(101));
        // The special has no AniDB of its own in the ODB: inherited from the anchor.
        assert_eq!(resolved.anidb_id, Some(200));
    }

    #[test]
    fn main_episode_stays_on_the_main_entry() {
        let (odb, relations) = gate_franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Test Gate",
            2,
            PlaybackContext {
                season: Some(1),
                year: Some(2011),
                anidb_id: Some(200),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Test Gate");
        assert_eq!(resolved.mal_id, Some(100));
        assert_eq!(resolved.anidb_id, Some(200));
    }

    #[test]
    fn episode_title_picks_the_special_within_the_franchise() {
        let (odb, relations) = gate_franchise();
        // The episode title ("Special Chapter") is contained in the title of the special: it wins
        // even in a tie on year.
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Test Gate",
            1,
            PlaybackContext {
                season: Some(1),
                year: Some(2011),
                anilist_id: None,
                anidb_id: Some(200),
                episode_title: Some("Special Chapter"),
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Test Gate: Special Chapter");
        assert_eq!(resolved.mal_id, Some(101));
    }

    #[test]
    fn title_only_context_picks_the_special_by_episode_title() {
        // "Browser" mode: no provider identifier, no season or year. Only the series title and
        // episode title (extracted from the window title) designate the work.
        let (odb, relations) = gate_franchise();
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Test Gate",
            1,
            PlaybackContext {
                episode_title: Some("Special Chapter"),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Test Gate: Special Chapter");
        assert_eq!(resolved.mal_id, Some(101));
    }

    #[test]
    fn hybrid_ids_can_come_from_two_entries_of_the_family() {
        // AniDB anchors a first part (1 episode, its own MAL); the second part exists only on the
        // AniList side in the ODB. Episode 8 cannot be in the first part: the retained AniList
        // comes from the second, and the MAL is inherited from the anchor.
        let odb = OfflineDb::from_entries(vec![
            gate_entry(
                Some(300),
                Some(301),
                Some(400),
                "ONA",
                Some(1),
                2026,
                "Blade Journey: The Animation",
            ),
            gate_entry(
                None,
                Some(302),
                None,
                "ONA",
                None,
                2026,
                "Blade Journey: The Animation - Second Part",
            ),
        ]);
        let relations = RelationsDb::parse("::rules\n");
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Blade Journey",
            8,
            PlaybackContext {
                season: Some(6),
                year: Some(2026),
                anidb_id: Some(400),
                episode_title: Some("Second Part"),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.anilist_id, Some(302));
        assert_eq!(resolved.mal_id, Some(300));
        assert_eq!(resolved.anilist_id, Some(302));
        assert_eq!(resolved.anidb_id, Some(400));
    }

    #[test]
    fn episode_title_noise_below_threshold_scores_zero() {
        // A residual similarity of generic words between the episode title and an unrelated title
        // must not count.
        let entry = gate_entry(
            Some(300),
            Some(300),
            None,
            "TV",
            Some(12),
            2021,
            "Gintama The Final",
        );
        let context = PlaybackContext {
            episode_title: Some("De l'autre côté de la mer"),
            ..PlaybackContext::default()
        };
        assert_eq!(episode_title_score(&entry, context, 1.5, 1.0), 0.0);
        // But a real resemblance always counts.
        let entry = gate_entry(
            Some(101),
            Some(101),
            None,
            "SPECIAL",
            Some(1),
            2012,
            "Test Gate: Special Chapter",
        );
        let context = PlaybackContext {
            episode_title: Some("Special Chapter"),
            ..PlaybackContext::default()
        };
        assert_eq!(episode_title_score(&entry, context, 1.5, 1.0), 1.5);
    }

    #[test]
    fn year_only_synonyms_do_not_link_unrelated_franchises() {
        // A Japanese synonym normalized to the single token "2023" (year in parentheses) must not
        // link two unrelated franchises: a real regression of the corpus (Dr. STONE → Chickip).
        let mut anchor = gate_entry(
            Some(100),
            Some(100),
            Some(200),
            "TV",
            Some(12),
            2020,
            "Test Stone",
        );
        anchor.synonyms = vec!["ドクターストーン (2020)".into()];
        let mut unrelated = gate_entry(
            Some(300),
            Some(300),
            Some(201),
            "TV",
            Some(26),
            2020,
            "Other Dance 3rd Season",
        );
        unrelated.synonyms = vec!["チキップダンサーズ (2020)".into()];
        let odb = OfflineDb::from_entries(vec![anchor, unrelated]);
        let relations = RelationsDb::parse("::rules\n");
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Test Stone",
            14,
            PlaybackContext {
                season: Some(1),
                year: Some(2020),
                anidb_id: Some(200),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Test Stone");
        assert_eq!(resolved.anidb_id, Some(200));
    }

    #[test]
    fn relations_reachable_part_two_wins_with_its_own_anidb() {
        // Continuous source numbering (episode 3) on two parts of 2 episodes: the relations rule
        // designates part 2 and its own AniDB, with no coverage penalty on the raw number.
        let odb = OfflineDb::from_entries(vec![
            gate_entry(
                Some(100),
                Some(100),
                Some(200),
                "TV",
                Some(2),
                2020,
                "Test Show",
            ),
            gate_entry(
                Some(101),
                Some(101),
                Some(201),
                "TV",
                Some(2),
                2020,
                "Test Show Part 2",
            ),
        ]);
        let relations = RelationsDb::parse("::rules\n- 100|?|100:3-4 -> 101|?|101:1-2\n");
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Test Show",
            3,
            PlaybackContext {
                season: Some(1),
                year: Some(2020),
                anidb_id: Some(200),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Test Show Part 2");
        assert_eq!(resolved.mal_id, Some(101));
        assert_eq!(resolved.anilist_id, Some(101));
        assert_eq!(resolved.anidb_id, Some(201));
    }

    #[test]
    fn episode_title_pool_requires_series_resemblance() {
        // A candidate coming only from the episode-title pool, with no resemblance to the series,
        // must not supplant the obvious series: generic episode titles exist everywhere.
        let mut unrelated = gate_entry(
            Some(300),
            Some(300),
            None,
            "TV",
            Some(12),
            2011,
            "Zzz Unrelated",
        );
        unrelated.synonyms = vec!["Special Chapter".into()];
        let odb = OfflineDb::from_entries(vec![
            gate_entry(
                Some(100),
                Some(100),
                Some(200),
                "TV",
                Some(24),
                2011,
                "Test Gate",
            ),
            gate_entry(
                Some(101),
                Some(101),
                None,
                "SPECIAL",
                Some(1),
                2012,
                "Test Gate: Special Chapter",
            ),
            unrelated,
        ]);
        let relations = RelationsDb::parse("::rules\n");
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Test Gate",
            1,
            PlaybackContext {
                episode_title: Some("Special Chapter"),
                ..PlaybackContext::default()
            },
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.entry.title, "Test Gate: Special Chapter");
    }

    /// Synthetic franchise: a series, its direct (linked) sequel, and a later homonym **with no
    /// link** to them.
    fn continuation_franchise(sequel_total: Option<u32>) -> (OfflineDb, RelationsDb) {
        let mut base = gate_entry(
            Some(1),
            Some(11),
            None,
            "TV",
            Some(12),
            2020,
            "Quartz Harbor",
        );
        base.season = Some("FALL".to_owned());
        let mut sequel = gate_entry(
            None,
            Some(12),
            None,
            "TV",
            sequel_total,
            2021,
            "Quartz Harbor: Second Tide",
        );
        sequel.season = Some("SPRING".to_owned());
        sequel.related = vec![RelatedRef::AniList(11)];
        let mut stranger = gate_entry(
            Some(3),
            Some(13),
            None,
            "TV",
            Some(12),
            2022,
            "Quartz Harbor: Lost Coast",
        );
        stranger.season = Some("SPRING".to_owned());
        (
            OfflineDb::from_entries(vec![base, sequel, stranger]),
            RelationsDb::parse("::rules\n"),
        )
    }

    #[test]
    fn episode_past_the_anchor_total_continues_in_the_linked_sequel() {
        let (odb, relations) = continuation_franchise(Some(12));
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Quartz Harbor",
            15,
            PlaybackContext::default(),
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.anilist_id, Some(12));
        // The service that did not split the franchise keeps the anchor.
        assert_eq!(resolved.mal_id, Some(1));
        // Local numbering within the sequel: 15 − 12.
        assert_eq!(resolved.episode, 3);
    }

    #[test]
    fn unknown_total_of_the_sequel_absorbs_the_rest() {
        let (odb, relations) = continuation_franchise(None);
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Quartz Harbor",
            30,
            PlaybackContext::default(),
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.anilist_id, Some(12));
        assert_eq!(resolved.episode, 18);
    }

    #[test]
    fn episode_within_the_anchor_total_never_continues() {
        let (odb, relations) = continuation_franchise(Some(12));
        let resolved = resolve_episode(
            &odb,
            &relations,
            "Quartz Harbor",
            12,
            PlaybackContext::default(),
            0.42,
        )
        .expect("a match");

        assert_eq!(resolved.anilist_id, Some(11));
        assert_eq!(resolved.episode, 12);
    }
}
