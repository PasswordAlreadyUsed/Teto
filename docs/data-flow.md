# Data flow: views → state → Teto → back

All Teto traffic passes through one entity, `state::Teto`
(`crates/state/src/teto.rs`, exposed as `Hub::teto`; plain per-card data and
rules live in `crates/state/src/detection.rs`; what each source reads, and how
viewings of several sources live together, in `crates/state/src/sources.rs`). Views either call its methods
(`save_jellyfin`, `secret`, `store_secret`, the `*_configured()` predicates,
`now_watching()`, `history()`, `detection()`, `correct()`,
`anime_search()`) or observe it and re-render. The `views -> teto` direct
calls for *validation* and for the correction prompt's id parsing are the one
bypass; they are listed at the end.

## 0. Three sources, one path

Jellyfin (§1), the tracking sites and the media players each produce a `Reading`.
`resolve_reading` runs it through the recognizer and the saved corrections,
and `Viewings::replace` files the result under its source, so an empty answer
from one source never clears the other's. `spawn_poll_loop` serves Jellyfin;
`restart_site_loop` serves the sites (one browser scan for all of them, only
while at least one is enabled) and is started over whenever a site changes.
See [tracking-sites.md](tracking-sites.md). `restart_player_loop` serves the media players
([players.md](players.md)).

## 1. The Jellyfin poll (the recurring path)

`Teto::new` starts `watch_bases` (the offline databases), `spawn_poll_loop`, and the loops of the
sites and the players. Their blocking work runs on `cx.background_executor()`, and
each `Task` is stored in the entity, so a loop lives as long as it does.

Each poll cycle:

1. **Snapshot.** The loop reads a `Snapshot` off the entity thread:
   `JellyfinSettings` clone, API key, `revision`, `Arc<DetectionCases>`, and
   `Arc<OfflineDb>` / `Arc<RelationsDb>` (either may still be `None` while
   bases load).
2. **Poll off-thread.** `poll_once` moves the work to the background
   executor, locks the single shared `Arc<Mutex<JellyfinClient>>` (the client
   keeps its bounded item cache across cycles; a settings `revision` change
   clears it), and calls `poll_reading`, then `Known::recognize`.
3. **Jellyfin.** `teto_core::media::jellyfin::JellyfinClient::poll`
   (`crates/teto/src/media/jellyfin.rs`) does
   `GET /Sessions?activeWithinSeconds=90` with `ureq` (NativeTls; 10 s
   timeout; key in `Authorization: MediaBrowser …` plus `X-Emby-Token`,
   never in the URL). `select_sessions` keeps `Episode`/`Movie` items,
   applies the case-insensitive user filter, cleans the title
   (`domain::title::clean_detected_title`), and computes progress from
   `PositionTicks / RunTimeTicks`. Because `REQUIRE_ANIME_TAG` is the constant
   `true`, a playback is kept only if the `anime` tag/genre is found on the
   item, its season or its series (fallback `GET /Users/{id}/Items/{id}`,
   cached, ≤512 entries), **or** an AniList/AniDB `ProviderId` proves it —
   season-level ids win for episodes, series-level ids only count for
   season 1, and an episode-level AniDB id is proof only, never resolution.
   A failing poll is logged (`teto: cannot poll Jellyfin (…)` —
   `log::warn!`) and treated as "nothing playing".
4. **Preference.** `preferred()` picks the first non-paused playback, else
   the first one. Paused sessions are kept (displayed), not counted as
   active. Whatever `poll` returns is shown as it is, with **no expiry grace**
   (see [gaps.md](gaps.md)). The thresholds only decide whether the episode counts
   ([scan-settings.md](scan-settings.md)).
5. **Resolution (only if both bases are loaded).**
   `teto_core::domain::recognition::resolve_episode(odb, relations, series,
   episode, PlaybackContext { season (episodes only), year, anilist_id,
   anidb_id, episode_title }, DEFAULT_MIN_SIMILARITY = 0.42)` returns the
   ODB entry, the local episode after any `anime-relations` split-cour
   redirect, and hybrid MAL/AniList/AniDB ids. Without either base, the
   Jellyfin ids are retained as-is and the resolved fields stay `None`.
6. **No cover here.** The poll asks no service for a cover: `fill_posters` gives each
   viewing the poster of the offline database, else the one the lookups (§2a) got from AniList. Asking at every poll would spend the few
   requests AniList allows a minute.
7. **Apply.** Back on the entity thread, `apply_poll` checks the snapshot
   `revision` against the current one (stale-cycle results are dropped),
   then: `Some(now)` replaces `now` and is de-duplicated into `history`
   (key: source + series + season + episode + user; newest first, capped at 50);
   `None` clears `now` immediately. Every applied poll then calls
   `look_up_links` (§2a) before `cx.notify()`.
8. **Sleep.** The loop waits `snapshot.interval` (Jellyfin's "Check every" value from
   `scan.json`, 2–60 s, default 5) on the
   background executor and repeats until the entity update fails (app exit).

### ODB / relations loading

Both databases are embedded in the program (`assets/data`, `crates/teto/build.rs`), so a first
start recognizes anime without the network. `Teto::watch_bases` first calls
`teto_core::services::{odb, relations}::load(&paths)`: the cache, or the embedded copy when there
is no cache or when it is older (dates of publication compared). It then calls `update(&paths)`
every hour, which looks for a newer version at most once a day (ODB: the published version by
GitHub's API, then the zstd archive of the release; relations: the raw `anime-relations.txt`) and
returns `None` when there is none or when the network is missing, so what is in use stays.
Whatever is found replaces the entity's `Arc` bases without a restart and sets a summary
string (`odb_summary`/`relations_summary`), which no view reads.

## 2. Surfacing on Home

`HomeView` (`crates/views/src/screens/home/mod.rs`) leads the page with the
**Detection** section (`detection()`), above the anime of the list:
a single `DetectionCard` (`home/detection.rs`) for `Teto::detection()`: the
current viewing, or the latest detection of the session once nothing plays. One
anime shows at a time and a new detection replaces it; the episodes watched since
the app opened are listed under it. The card shows the three labelled
posters (§2a), the heading (series — season, episode; series alone for a
movie), and the facts: state (playing/paused for the current detection,
stopped for an earlier one), kind (episode/movie), progress percent, year,
Jellyfin's own AniList/AniDB ids, the resolved title, and the retained ids
(MAL/AniList/AniDB/Nautiljon). The "Manual correction" button closes the
card: it opens the prompt in `home/correction.rs` (§2b). While nothing is detected, the section
shows its heading and Fluent line `home-detection-empty` instead.

Under it comes every anime of the local list with its poster
([anime-pages.md](anime-pages.md)), from `state::Catalog`.

## 2a. The per-site link lookups (posters, ids, verdicts)

After every applied poll (and after every correction), `Teto` calls
`look_up_links`. For the shown detection it computes a `LinkTarget`
(`state::detection`): the retained MAL/AniList ids, plus a Nautiljon target —
a saved correction's slug or numeric id if there is one, else the resolved
anime (titles, year, format) and the name the source gave. An anime the offline
database does not know has no Nautiljon target. Detections
sharing a target share one `Pages` entry and one running task
(`link_tasks`, keyed by target); `Teto::detection()` joins the shown `TetoNow` to
its `Pages` and computes its `Verdict` from the saved cases.

Each task runs `fetch_links` on the background executor and reports one site
at a time through a channel, in this order (AniList first — public and
quickest):

1. **AniList** — `anilist::cover_url(id)` when an AniList id is retained,
   unauthenticated GraphQL; `None` otherwise.
2. **MAL** — the poster in the offline database's local copy (`mal_poster`), when a MAL id is
   retained. MyAnimeList itself is not asked.
3. **Nautiljon** — **only when a username and password are stored**:
   `nautiljon::find_page` for an anime (the site's quick search, then the page
   picked by `domain::page`, see
   [nautiljon.md](nautiljon.md#showing-the-page-of-a-detection)), or
   `nautiljon::fiche_by_slug` for a correction's slug. A correction by numeric
   id alone records the id with no poster and no fetch. A successful lookup's
   refreshed cookie jar is stored back to the vault. Without credentials the
   poster stays `None`, settled.

Each answer is applied to `Pages` as it lands (`cx.notify()` per step), so a
card's posters fill in site by site. A lookup that settled without a poster
for a site that has something to look up is retried after 60 s
(`Pages::wants_lookup` / `RETRY_AFTER`), except Nautiljon once it answered, even
that it has no such page; a lookup already running for a target
is never duplicated. Errors of Nautiljon and of the offline database are logged, AniList's are not; all settle to "no poster": the card then draws that site's mark
(`icons/{mal,anilist,nautiljon}.svg`) in the poster's place. Nothing is
derived beyond what an id or a verified fiche says. The page addresses come
from `Detection::page(Site)` (built with `teto_core::domain::links`): a poster,
and each id of the "Retained IDs" row, opens the anime's page in the browser on
a click; a ctrl+click (cmd+click on macOS) or a click of the wheel opens it in
the background (`state::open_page`, `teto_core::platform::open_url_in_background`:
on Windows the app takes the foreground back as soon as the browser grabs it, on
macOS `open -g`; elsewhere it opens normally). An id with no known page (a
Nautiljon id typed without its page) stays plain text. The row ends with the pages of the
other sites the user turned on, looked up by `state::elsewhere`
([other-services.md](other-services.md#on-home)).

## 2b. Correcting a detection

- **Correct** ("Manual correction" button, also in the menu of a watched episode): `home/correction.rs` opens a modal
  prefilled with the retained ids and a search already run on the resolved (or
  series) title. Typing in the title field searches the offline database
  (`Teto::anime_search` → `state::detection::search_anime`, similarity ≥ 0.5,
  at most 8 offers) after a 250 ms pause, off the UI thread; picking an offer
  fills the MAL/AniList/AniDB fields from that ODB entry (and clears any
  Nautiljon field, which belonged to the old guess). The numeric fields parse
  with `teto_core::data::detection_cases::parse_optional_id` (empty = none,
  anything else must be a number); the Nautiljon field parses with
  `parse_nautiljon_input` (a `/animes/<slug>.html` address, a slug/title, or a
  purely numeric id). Saving with every field empty is refused in the prompt.
- **Save**: `Teto::correct(now, expected)` → `label(VERDICT_WRONG, retained,
  expected)`. `label` records a `DetectionCase` (key
  `series|season|episode|Episode|Movie`, the retained ids at labelling time,
  the expected ids, verdict, timestamp) into the in-memory `DetectionCases`,
  persists it atomically to `detection_cases.json`
  (`save_cases`; a failure logs and toasts `toast-detection-save-failed`),
  re-applies `state::detection::corrected` to the current and history
  detections (the user's ids completed from the ODB entry they name, the
  resolved title replaced, local episode and AniList cover cleared), bumps
  `revision` so a poll already in flight is dropped as stale, and re-runs the
  link lookups for the new targets.
- **Reuse**: `resolve_reading` applies `corrected` to every fresh guess
  before any poster fetch. `DetectionCases::correction_for` picks, among cases judged wrong for
  the same normalized series, kind and season, the exact episode's correction
  if there is one, else the most recently labelled one; cases confirmed as
  right, which the app used to offer, never force ids.

## 3. Settings actions → state → Teto

All in `crates/views/src/screens/settings/accounts.rs` (methods on
`SettingsView`, which holds `teto: Entity<Teto>` cloned from the global):

| UI action | Path |
|---|---|
| Save Jellyfin prompt | `save_teto_prompt_jellyfin` → `Teto::save_jellyfin(settings, key)` → `teto_core::data::jellyfin::save_settings` (atomic JSON, no secret) + DPAPI vault store/remove of `jellyfin.api_key`, client-cache clear, `revision += 1`, `notify` → next poll cycle uses it |
| Save MAL/AniList/Nautiljon prompt | `save_teto_prompt_credentials` → for each **non-empty** field, `Teto::store_secret(key, value)` (empty field = keep stored value; `store_secret("")` removes). Toasts: saved / nothing-typed / failed |
| Validate MAL | `Teto::mal_validation()` run off the UI thread: `mal::validate_with_token` with the stored token; on HTTP 401 it refreshes once with `mal.refresh_token`, stores the new set and retries → toast with the account name |
| Validate AniList | reads `anilist.token` → background `anilist::validate(token)` (GraphQL `Viewer`) → toast |
| "Restore Nautiljon" | reads username/password/cookies → background `nautiljon::restore_or_login` → stores the refreshed cookie jar back to the vault → toast |
| Sign in (MAL, AniList prompts) | `sign_in_from_prompt` stores the typed fields, then `Teto::sign_in(Service)`: binds `127.0.0.1:42429` (`services::oauth`), opens the authorize URL, waits up to 10 min for `?code=…` with a matching `state`, calls `exchange_code`, stores the tokens and posts the outcome as a toast. The card shows **Cancel** meanwhile (`Teto::signing_in`/`cancel_sign_in`); Disconnect is only offered on a signed-in card |
| Disconnect (card hover button) | `disconnect_teto_service`: Jellyfin → `save_jellyfin(enabled=false, Some(""))` (disables + forgets key); MAL/AniList/Nautiljon → `store_secret(key, "")` for every key of that service (incl. MAL refresh/expiry keys and the Nautiljon cookie jar) |
| Correct a detection (Home prompt) | `Teto::correct(now, expected)` → case saved with verdict `mauvaise` and the typed/chosen ids; applied at once and to later detections (§2b) |

Success/failure is reported with `state::Toasts` (`toast-teto-*` Fluent keys;
the *details* of some failures are hardcoded English strings).

### The direct `views -> teto` bypass

Validation (`anilist::validate`, `nautiljon::restore_or_login`), the
vault-key constants, and the correction prompt's
`parse_optional_id` / `parse_nautiljon_input` imports are called straight from
`views`. Everything else Teto goes through `state::Teto`. If you
extend the prompts, prefer routing new behaviour through `state::Teto` methods
and keep the direct edge to validation/parsing-sized calls (see
[backend-seams.md](backend-seams.md#the-seams)).
