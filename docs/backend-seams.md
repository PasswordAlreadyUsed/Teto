# Seams: where extensions of the tracker plug in

This page names the exact seams (types and files read in the code).

## The seams

| Seam | Where | Notes |
|---|---|---|
| Host driver entity | `state::Teto` (`crates/state/src/teto.rs`) | Owns `AppPaths`, settings, API key, client, bases, poll task, link-lookup tasks and the loaded detection cases. Public surface views use: `save_jellyfin`, `secret`/`store_secret`, `jellyfin_settings`, `jellyfin_ready`, `mal_configured`, `sign_in`/`cancel_sign_in`/`signing_in`, `mal_validation`, `anilist_configured`, `nautiljon_configured`, `now_watching`, `history`, `detections`, `confirm`, `correct`, `anime_search`, `refresh_bases` (currently no view caller), `odb_summary`/`relations_summary`/`odb_ready` (no view caller) |
| Path isolation | `AppPaths::from_roots_named(roots, "teto")` + hand-built `PlatformDirs` in `app_paths()` | The intended way to embed the crate: roots + app-folder name, never `AppPaths::discover()` (the tracker's folder when it runs alone). Tests in the crate itself still use `discover()` for live tests — see [build-windows.md](build-windows.md) |
| Synchronous testable core | `poll_and_resolve(client, settings, api_key, odb, relations, cases, fetch_poster)` (private fn in `state::teto`) | Drives a full poll+resolve (+ saved-correction application) against a mock server in unit tests without a GPUI executor; the pattern to copy for new cycle stages (thresholds, sync writes) |
| Recognition | `teto_core::domain::recognition::resolve_episode` + `PlaybackContext` | Already context-rich (season/year/AniList/AniDB/episode title). New detection sources feed it the same way Jellyfin does |
| Anti-regression rule | `teto_core::domain::progress::{WatchProgress, SyncPlan, EpisodeNumber}` | Tested rule ("never move a list backwards"), applied in front of the local list (`Entry::watched`) and of every upload (`domain::upload::plan`) |
| Service clients | `services::anilist::{cover_url, download_image}`, `services::mal::{main_picture, download_image}`, `services::nautiljon::{restore_or_login, find_page, fiche_by_slug, download_image}`, `media::jellyfin::download_primary_image` (unused by the host) | Poster/link fetching is wired host-side in `fetch_links` (`state::teto`): AniList cover by id, MAL picture only with a stored client id, Nautiljon lookup/fiche only with stored credentials (system-curl transport preserved in the crate), and the GPUI shim downloads the resulting URLs (`anilist::download_image` generally, `nautiljon::download_image` for `*.nautiljon.com`). Sign-in is wired (`state::Teto::sign_in` over `services::oauth`). The progress writers are `mal::Writer`, `anilist::Writer` and `nautiljon::list::Writer` ([upload.md](upload.md), [nautiljon.md](nautiljon.md)) |
| Anime-tag switch | `teto_core::media::jellyfin::REQUIRE_ANIME_TAG` (`true`) | Single constant a fork changes (and `save_jellyfin` re-forces it); the persisted `require_anime_tag` field remains for file compatibility |
| Vault | `teto_core::platform::secret_store(&paths.secrets_dir())` via `state::Teto::{secret, store_secret}` | Key constants live with each service (`services::{mal,anilist,nautiljon}::*_SECRET`, `data::jellyfin::API_KEY_SECRET`). Windows DPAPI only; other platforms error `Unavailable` today |
| Unused modules | `data::appearance` (pulls in the `teto -> ui` edge and `include_bytes!` theme paths into `assets/themes/`), `data::logging` (would write `teto.log`) | Deleting/trimming `appearance` in the copy would remove the `ui` edge; as-is they are dead weight from the host's perspective (their paths still exist under the Teto roots). `data::detection_cases` is **wired** (Home confirm/correct; see [data-flow.md](data-flow.md#2b-confirming-and-correcting-a-detection)) — it only looks unused from `crates/teto` alone |

## Guardrails when plugging work in

- New Teto behaviour should enter through `state::Teto` methods so views stay
  entity-shaped (the current direct `views -> teto` validation/parsing calls
  are the exception to shrink, not extend).
- Recognition stays universal: no hardcoded titles, ids or per-anime special
  cases in `resolve_episode`, the poll or `fetch_links` — context (season,
  year, episode title, provider ids), the bases, the saved cases and verified
  lookups only (AGENTS.md).
- Views never call a service (AGENTS.md): fetching belongs behind a `state` entity.
