# Gaps and unfinished work

The tables compare Teto with an earlier prototype of the tracker, called *upstream* here: its
list of features (statuses `done`/`planned`/`partial`/`not taken over`), and its code where that goes
beyond the list. This was read, not run (**runtime behaviour unverified** throughout).

Legend: ✅ in Teto · 🟡 partial/different · ❌ missing in Teto ·
— not applicable / not taken up anywhere.

## Detection (FEATURES §1–2)

| ID | Feature | Upstream | Teto |
|---|---|---|---|
| D1–D4 | Browser-window detection (EnumWindows, foreground+inactivity, title cleaning) | to specify | ✅ Done differently here: the user's own sites and rules, read from browser windows on Windows ([tracking-sites.md](tracking-sites.md)). Linux works too, not checked browser by browser; macOS is not supported |
| D5 | Jellyfin sessions | done | ✅ Same client, driven by `state::Teto::spawn_poll_loop` |
| D6 | Jellyfin episodes/movies + ProviderIds | done | ✅ Same parsing (season ids for episodes, own ids for movies; movie = S1E1) |
| D7 | Real progress + viewed threshold | partial (progress shown; threshold planned per FEATURES — upstream code now has `meets_threshold` + settings fields) | ✅ `state::sources` measures each viewing and applies the percentage and time thresholds, global or per source ([scan-settings.md](scan-settings.md)); the result moves the local list forward |
| D8 | Anime-tag filter (always on) | done | ✅ `REQUIRE_ANIME_TAG = true`, forced at save; tag/genre/ProviderId proof incl. `/Items` fallback cache |
| D9 | Learned episode duration | to specify | ❌ Duration comes from Jellyfin ticks only |
| T1 | Watched-duration threshold (1–10 min) | planned (upstream code: percent-or-minutes `meets_threshold`, editable in its Detection page) | ✅ See D7, with a stricter rule than upstream |
| T2 | Session de-duplication | planned | ✅ An episode is recorded once per session, and the upload queue holds one row per anime and service ([upload.md](upload.md)) |
| T3 | Session expiry (~30 s) | planned (upstream code: 30 min `LAST_INFO_TTL` display expiry) | ❌ `now` clears on the first empty/failed poll; no grace period |
| T4 | Manual "Sync now" | planned | ✅ The title bar's sync button pulls AniList and MyAnimeList into the local list ([sync.md](sync.md)), then offers to send what the local list is ahead on ([upload.md](upload.md)) |
| T5 | Activity history (200) | planned | ✅ The Recents page keeps the episodes watched in the list's database ([anime-pages.md](anime-pages.md)); the detections of the session stay in memory, 50 at most |

## Recognition (FEATURES §3)

| ID | Feature | Upstream | Teto |
|---|---|---|---|
| R1 | ODB download + local index, mandatory first step | done | ✅ embedded in the program, `services::odb::{load, update}`; no ODB+relations → unresolved (ids retained) |
| R2 | Manual title mappings | planned | 🟡 The host now wires the labelled-case corpus (`data::detection_cases`): Home can correct a guess (ODB search or typed MAL/AniList/AniDB ids + Nautiljon page), saved to `detection_cases.json` and reused for the same series/kind/season (exact episode wins). There is no general mappings editor beyond those per-detection cases |
| R3 | Title normalisation | done | ✅ Same `domain::title` |
| R4 | Similarity (Jaccard/Levenshtein thresholds) | done | ✅ Same `domain::title`; poll uses `DEFAULT_MIN_SIMILARITY = 0.42` |
| R5 | Season selection via AniList SEQUEL chain | planned | ❌ Same gap: recognition uses ODB family/context scoring, no AniList search/relations calls |
| R6 | Split-cour redirects (`anime-relations`) | done | ✅ `domain::relations` + `resolve_episode` redirects, local episode numbers |
| R7 | Absolute vs relative numbering (MAL/AniList vs Nautiljon) | partial | 🟡 MAL/AniList offsets handled by R6 (anime-relations remapping, local episode kept); Nautiljon lookup is wired for poster/slug linking, but its continuous numbering is never applied to any tracking write (none goes to Nautiljon) |
| R8 | Japanese alt title via AniList | planned | ❌ Neither in host (`anilist::cover_url` only) |
| R9 | Matching guardrails | planned (document order first) | 🟡 Copied recognition scoring (candidate/family scores, episode coverage, season markers) is in effect; no separate documented guardrail pass |

## Tracking services (FEATURES §4)

| ID | Feature | Upstream | Teto |
|---|---|---|---|
| S1 | MAL OAuth2 PKCE auth | done (incl. local callback `http://localhost:42429/callback`, DPAPI tokens, real-server validation per FEATURES) | 🟡 Same flow from the MAL prompt's Sign in (`state::Teto::sign_in`); refresh-on-401 runs from Validate, a sync and an upload. **Not exercised against the real service** |
| S2 | MAL progress update | planned | 🟡 `mal::Writer`, opt-in: episode, status, score, dates, rewatches ([upload.md](upload.md)). **Tested against a fake service only** |
| S3 | AniList OAuth auth | done (code flow + local callback, `Viewer` validation) | ✅ Same flow from the AniList prompt's Sign in. **Not exercised against the real service** |
| S4 | AniList search/relations | partial (cover by id) | 🟡 Same client: `cover_url` by id, wired in the poll and in the per-site link lookups; no AniList search or relations query (needed for R5) |
| S5 | AniList progress update | planned | 🟡 `anilist::Writer`, opt-in, same fields as S2. **Tested against a fake service only** |
| S6 | Anti-regression | partial (rule in `domain::progress`, to wire) | ✅ In front of the local list (`Entry::watched`) and of every upload (`domain::upload::plan`) |
| S7 | Nautiljon session (login, cookies, auto re-login, curl transport) | done | 🟡 Wired in two places: the prompt's Validate/Restore button, and inside every poster lookup (`find_page`/`fiche_by_slug` restore or re-login and store the refreshed jar back). Still no startup restore; the system-curl transport (Cloudflare) is preserved in the crate. Lookups run only when username + password are stored. The list (S8–S11) opens an expired session once per launch |
| S8 | Nautiljon episode update | planned | 🟡 `nautiljon::list::Writer`, off by default, slow and paused at the first doubt ([nautiljon.md](nautiljon.md)). **Tested against a fake site only** |
| S9 | Nautiljon auto-add | planned | 🟡 Same writer. The anime is found by its page, a detection case or an exact match, never by a title that looks alike |
| S10 | Nautiljon dates/statuses | planned | 🟡 Same writer: missing dates only; another status there is left alone, since the site dates nothing |
| S11 | Nautiljon automatisms (completed/dropped) | planned | 🟡 "Terminé" with the last episode; "Abandonné" and "En pause" only for an anime being added |
| S12 | Nautiljon resolution by episode | planned | 🟡 Host-wired for posters/linking (`find_page`: the quick search, then `domain::page`; `fiche_by_slug` for a user's correction). Writes use the season's own page and refuse an anime whose two sides count different lengths |
| S13 | Kitsu | not taken over | — Kept out, per upstream decision |

## Interface & system (FEATURES §5)

| ID | Feature | Upstream | Teto |
|---|---|---|---|
| U1 | Main window | partial (another shell, empty Home, session history right) | 🟡 Different shell. Home leads with the Detection section (per-site posters, facts, manual correction), then your list; no dashboard, no Log tab |
| U2/U3 | Tray icon / close-to-tray | planned (GPUI has no tray) | ✅ Both (`crates/app/src/tray.rs`), each with its setting |
| U4 | Settings (accounts, detection, mappings) | partial (Jellyfin via "Manage accounts"; MAL/AniList/Nautiljon "planned" per FEATURES; detection params functional) | 🟡 Provider cards + prompts for all four services (Jellyfin fully savable; MAL/AniList browser sign-in or pasted token; Nautiljon user/pass + restore). Per-detection corrections live on Home, not in Settings. A Detection section and a panel per source hold the poll rate and thresholds. Still no general mappings UI, no bases/refresh page — `refresh_bases()` and the ODB/relations summaries have no view caller |
| U5 | Autostart | to study | ❌ Not offered |
| U6 | Single-instance lock | to study | ✅ `crates/app/src/single.rs` |
| U7 | Chrome/CDP detection | not taken over | — Kept out |

## Data & operations (FEATURES §6)

| ID | Feature | Upstream | Teto |
|---|---|---|---|
| F1 | JSON config | partial (`config\jellyfin.json`) | ✅ `jellyfin.json` (non-secret only) under the isolated Teto root; accounts live in the vault, not JSON |
| F2 | DPAPI secrets | done (Windows); Keychain/Secret Service planned | ✅ Same Windows DPAPI store (isolated folder); non-Windows still `Unavailable` |
| F3 | File log | done (`%APPDATA%\Teto\teto.log` per FEATURES; code uses `teto.log`) | 🟡 Teto log *path* exists (`…/teto/logs/teto.log`) but the host never inits that logger; Teto `log` lines go to Teto's own rotated log. No rotation on the unused Teto logger either way |
| F4 | ODB/relations caches | done | ✅ Same caches, isolated root, checked for a newer version once a day |
| F5 | Nautiljon debug page dumps | planned | ❌ Only an env-gated `eprintln` diagnostic inside `lookup_anime`, which the host no longer calls |
| F6 | CPU optimisation | postponed | — Deferred in both |

## Gaps specific to Teto (not in the upstream table)

1. **Uploads were hardly tried on a real account.** MyAnimeList and AniList are
   written to when the user allows it, with the rules, the limits and the
   unknowns of [upload.md](upload.md), checked against fake services only, but
   for one episode on MyAnimeList. Nautiljon has no API: see
   [nautiljon.md](nautiljon.md) for what was not verified.
2. **Posters are conditional, and a missing one is silent.** The Detection
   cards draw each site's poster only when that site could name the work:
   AniList needs a retained AniList id (public cover lookup), MAL needs a
   stored MAL client id, Nautiljon needs stored username + password. Otherwise
   the site's mark draws in the poster's place, with no explanation on the
   card. The bytes themselves load through the GPUI HTTP shim
   (`crates/app/src/http.rs`: plain HTTPS GETs via Teto's capped downloads,
   Nautiljon via curl), one worker thread per request. **Runtime behaviour
   unverified** — it needs a real Jellyfin session and real service
   credentials to exercise.
3. **Page links need a known id.** A card's posters and retained ids open the
   MAL/AniList/AniDB/Nautiljon page (`Detection::page`), but only when the id
   — or, for Nautiljon, the slug of a page that was found — is known; links are
   never invented, so a Nautiljon id typed without a page stays plain text.
4. **No error surface for the bases or the poll.** Poll failures are logged
   and shown as "nothing detected"; ODB/relations summaries and
   `Teto::refresh_bases()` exist on `state::Teto` but no view renders or calls
   them, so bases refresh only at startup and a missing base is invisible
   beyond unresolved cards. Upstream's Bases page shows cache paths, statuses
   and refresh buttons.
5. **Sign-in is untested against the real services.** The callback listener
   has unit tests; the code exchange with MAL and AniList needs real
   application credentials. `mal.expires_at` is stored but not watched: an
   expired MAL token is renewed when MyAnimeList refuses it, by Validate, a sync
   or an upload.
6. **Hardcoded English** remains in the ODB/relations summaries of `state::Teto`, which no
   view renders.
7. **The detections of a session are ephemeral**: in memory only and capped (50, shelf 12),
   and `now` has no expiry grace: a single failed or empty poll clears it. The episodes
   watched are kept on disk, on the Recents page.
8. **Unused copied modules** ride along: `data::appearance` (sole reason
   `teto` depends on `ui`), `data::logging`, plus the standalone-path live tests
   noted in [build-windows.md](build-windows.md).
9. **Watch together is unproven outside one computer**
    ([watch-together.md](watch-together.md)): tests and two copies of the app
    with fake Jellyfins only. It works on a private network or VPN, with
    Jellyfin only. A shared Jellyfin account counts as one person.
10. **Dependency hygiene**: the direct `views -> teto` edge (validation calls,
    vault-key constants, correction parsing) bypasses the `state` seam
    AGENTS.md prescribes.

## Explicitly unverified

- All runtime behaviour above
  (polling against a real Jellyfin, poster rendering,
  OAuth round-trips).
- Upstream-only behaviours described from reading `src/ui/root.rs`
  (callback port flow, poster slots, threshold page, bad-relation form):
  statically verified, not executed.
- Exact `dirs` roots (config/data/cache) — only the joins
  below them are code-pinned.
