# Storage: where settings, secrets, caches and logs live

Two independent stores, deliberately disjoint:

- **The interface** (`state::AppSettings`, `crates/state/src/settings.rs`):
  preferences + runtime state.
- **The tracker** (`teto_core::data::paths::AppPaths`, rooted for this host by
  `app_paths()` in `crates/state/src/teto.rs`): Jellyfin settings,
  the vault of secrets, ODB/relations caches, and the labelled detection cases.

Paths below use the `dirs` roots: `<config>` = `dirs::config_dir()`,
`<data>` = `dirs::data_local_dir()`, `<cache>` = `dirs::cache_dir()`. On
Windows these are the roaming/local AppData roots provided by the `dirs`
crate; the exact resolved roots are **unverified** (symbolic
joins are what the code and its tests pin down). If any of the three roots is
unavailable, `app_paths` falls back to putting all three under
`<system-temp>/teto/`.

## The interface

| What | Where | Notes |
|---|---|---|
| Preferences | `<config>/teto/settings.toml` (`settings_path()`) | Only non-default values; commented tables; a save edits the existing document in place. Header line reads "# teto keeps only the settings that differ from their defaults here." Layout code: `crates/state/src/settings/file.rs` |
| Runtime state | `<config>/teto/state.json` (beside the settings file) | Window frame, sidebar, table layouts, sorting and filters. Written by the staged `StateStore` (debounced) |
| User themes | `<config>/teto/themes/` (`THEMES_DIRECTORY`) | Bundled themes come from `assets/themes/` at build time |
| Log file | `<data>/teto/teto.log` (+ `.log.1` after rotation) | `state::log_file()`; rotation/cap in `crates/app/src/logging.rs`, below |

## The tracker

Roots: config `<config>/teto`, data `<data>/teto`, cache
`<cache>/teto`, then `AppPaths::from_roots_named(roots, "teto")`
appends `teto`. `Teto::new` calls `ensure_layout()`, creating config, logs,
cache, sessions and temp folders. (A unit test in `crates/state/src/teto.rs`
pins these joins and asserts they stay apart from the interface's own files and
from the crate's default folder.)

| What | Where |
|---|---|
| Jellyfin settings (non-secret) | `<config>/teto/teto/config/jellyfin.json` — `enabled`, `server_url`, `user_filter`, `require_anime_tag` (forced `true` on save), `poll_interval_secs`, `min_progress_percent`, `min_progress_minutes`. Atomic write (`.tmp` + rename, `data::atomic`). Missing/unreadable → defaults (disabled, 5 s poll, 0% thresholds). The poll and threshold fields are superseded by `scan.json` (see [scan-settings.md](scan-settings.md)) |
| Tracking sites | `<config>/teto/teto/config/tracking_sites.json` (`AppPaths::sites_config()`) — each site's id, name, address, enabled flag and rules. Atomic write. Missing → no site; unreadable → renamed `tracking_sites.json.unreadable` and logged, never overwritten |
| Local watchlist | `<data>/teto/teto/watchlist.db` (`AppPaths::watchlist_db()`) — SQLite, WAL, schema version 5; the user's list, never rebuilt, the queue of uploads (`uploads`, `sent`: entry and service, no value and no account) the score each service last had (`scores`), and whether each service is paused, when it may be asked again and when its list was last read (`services`, `turns`). `viewings` holds when each anime was last watched; it is added without a new schema version, so an older build still opens the file. See [watchlist.md](watchlist.md) and [upload.md](upload.md) |
| Upload switches | `<config>/teto/teto/config/upload.json` (`AppPaths::upload_config()`) — `send_to` and `never`, the services the user allowed and refused, `copied`, the services where a first copy was agreed to, `token_since`, when a token that only lasts a while was saved, `manual`, the sync mode, `pace`, how fast Nautiljon is asked for things, `pace_chosen`, that the user set it, and `had_list`, that the watchlist was not always empty. Atomic write; missing → automatic with nothing decided, unreadable → nothing is sent |
| Media players | `<config>/teto/teto/config/players.json` (`AppPaths::players_config()`) — whether they are looked at, VLC's port, the user's rules for mpv ([players.md](players.md)) |
| Scan settings | `<config>/teto/teto/config/scan.json` (`AppPaths::scan_config()`) — global values and what each source overrides. Atomic write; missing or unreadable → defaults |
| Detection cases (user-labelled verdicts) | `<config>/teto/teto/config/detection_cases.json` (`AppPaths::detection_cases_file()`) — retained ids, expected ids, verdict (`correcte`/`mauvaise`), series/season/episode/kind, year, episode title, Jellyfin ids, labelling timestamp. Loaded once at startup (`load_cases`; missing/unreadable → empty corpus); every correction rewrites it atomically (`save_cases`, `data::atomic`) |
| Teto secrets (DPAPI vault) | `<config>/teto/teto/config/secrets/<key>.bin` — one encrypted file per key (Windows DPAPI, user scope, `crates/teto/src/platform/secret.rs`; key chars outside `[A-Za-z0-9._-]` become `_`). Elsewhere, `<key>.sealed`, sealed with a key kept in the desktop's keychain, or in `<config>/teto/teto/config/secrets.key` when there is none (`platform/sealed.rs`, `state::teto_key`; see [build-linux.md](build-linux.md)) |
| ODB cache | `<cache>/teto/teto/cache/odb/` — `odb.json` (the dataset, embedded or downloaded), `index.tsv` (distilled index reloaded at start), `meta.json` (published version, publish date, last check), `details.tsv` (posters, studios and tags, made from `odb.json`; [anime-pages.md](anime-pages.md)) |
| Casts cache | `<cache>/teto/teto/cache/casts/` — one file per anime whose voice actors were shown, kept a week |
| Ids of the other sites | `<cache>/teto/teto/cache/ids/` — one file per table, kept a week ([other-services.md](other-services.md#which-anime-is-which)) |
| Relations cache | `<cache>/teto/teto/cache/relations/anime-relations.txt` |
| Log path (defined, not used by host) | `<data>/teto/teto/logs/teto.log` — `AppPaths::log_file()`. This host never calls `teto_core::data::logging::init` (that logger would append here with no rotation); the tracker's `log` output goes to the app log below |
| Sessions / temp folders | `<data>/teto/teto/sessions/`, `…/temp/` — created by `ensure_layout()`; no host code writes session files there today (Nautiljon's jar lives in the vault). The Nautiljon curl transport writes a transient header-dump file under the *system* temp dir (`teto-nautiljon-<pid>-<seq>.headers`) and deletes it after each request |
| Defined but host-unused paths | `config/appearance.json` and `config/themes/` exist in `AppPaths`/`data` (unused modules) but have no caller in `state`/`views`; appearance in this app is the interface's `settings.toml`. (`detection_cases.json` above is used: Home's correction writes it and the poll reads it back through `state::Teto`.) |

### Teto secrets (DPAPI vault)

Key names only — values never appear in docs, logs or `jellyfin.json` (there
is a unit test asserting the JSON contains neither the key nor the secret):

| Service | Vault keys |
|---|---|
| Jellyfin | `jellyfin.api_key` (`data::jellyfin::API_KEY_SECRET`) |
| MyAnimeList | `mal.client_id`, `mal.client_secret`, `mal.access_token`, `mal.refresh_token`, `mal.expires_at` |
| AniList | `anilist.client_id`, `anilist.client_secret`, `anilist.token` |
| aniSearch, Shikimori, Annict, Hikka, Bangumi | `<service>.client_id`, `<service>.client_secret`, `<service>.access_token`, `<service>.refresh_token`, as far as the service has them |
| Nautiljon | `nautiljon.username`, `nautiljon.password`, `nautiljon.cookies` (serialized cookie jar, one `name=value` per line) |
| VLC | `vlc.password` |
| Where each anime was left | `resume` ([anime-pages.md](anime-pages.md#going-on-with-an-anime)) |

Who writes what: correcting a detection on Home rewrites
`detection_cases.json` (no secrets in it — ids and titles only); the Jellyfin prompt writes `jellyfin.api_key` and enables the
source; the credential prompts write the typed MAL/AniList/Nautiljon fields
(blank = keep); Nautiljon *Restore* rewrites `nautiljon.cookies`; card
disconnect removes all of a service's keys (for MAL including refresh/expiry;
for Jellyfin it also flips `enabled` off). "Configured" checks read presence
only (see [settings.md](settings.md#the-anime-tracking-services-accounts-drill-in)).

## Logs

- **App log (the one this host writes):**
  `<data>/teto/teto.log`, from `crates/app/src/logging.rs`
  (`logging::init` in `main`). 16 MiB cap with one rotated `.log.1` sibling;
  on start it trims to the last 5 runs. Console level defaults to `warn`
  (env `RUST_LOG`); disk level defaults to
  `warn,teto=debug,ui=debug,views=debug,state=debug,gpui::window=info,gpui::window::a11y=warn`,
  overridable with `TETO_LOG`. Every record passes through
  `state::redact` before hitting either sink, and panics are hooked into the
  log (`RUST_BACKTRACE` still decides on backtraces). Note the disk filter
  names crates (`state=debug`…) — teto-service log lines therefore land in
  this file under their `teto_core::…` targets at whatever level the filter
  passes (unverified exact inclusion; the filter string itself is verified).
- **The tracker's own logger** is never started by the app (see table above), so
  `<data>/teto/teto/logs/teto.log` should not appear.
- The About settings page's log row opens `state::log_file()` (above).

## A separate profile for tests

A **debug** build started with `TETO_PROFILE=<folder>` keeps everything
(settings, vault, caches, logs) under that folder instead of the user's own
(`crates/state/src/roots.rs`). Always use it to try the app from a script: the
real profile holds real accounts. Release builds ignore the variable.

Started with `TETO_BROWSER=<process id>` as well, it only sees the browser windows of
that process (Windows), so a test on a real site never touches the browser of the person
whose computer it is.
`TETO_BROWSER_OPTION=<option>` is given to that browser when the app asks it to open a page, so
that a throwaway profile (`--user-data-dir=…`) opens it and not the person's own.
