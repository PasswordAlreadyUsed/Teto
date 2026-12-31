# Architecture: crate layout, dependencies, boot

## Crate layout

Workspace members (`Cargo.toml`, resolver 3, edition 2024). The binary package
is `teto-app`, its program `teto`; every crate inherits `version.workspace = true`.

| Crate (path) | Package / lib | Job |
|---|---|---|
| `crates/app` | `teto-app` / binary `teto` | `main`, window opening, actions/keybinds, asset registry, the GPUI HTTP shim that serves poster GETs only (`src/http.rs`), logging setup (`src/logging.rs`) |
| `crates/views` | `views` | Screens, the shell (`Workspace`), app chrome, the Home Detection section (`src/screens/home/{mod,detection,correction}.rs`), and the Settings pages — including the Teto provider cards/prompts |
| `crates/state` | `state` | GPUI entities the views read; settings (`AppSettings`); `state::Teto`, the Teto driver entity; and `state::detection` (plain per-card data and the correction/verdict rules over it) |
| `crates/teto` | `teto` / lib `teto_core` | The tracker: `data/` (paths, Jellyfin settings, ODB/relations caches, logging, appearance), `domain/` (titles, ODB model, relations, recognition, page links, anti-regression progress), `media/` (Jellyfin client), `platform/` (OS dirs, secret store, browsers, media players, firewall), `services/` (ODB/relations downloads, the list services, voice actors), `together/` (watching with friends) |
| `crates/ui` | `ui` | Design system: theme, metrics, `Room` layout ladder, reusable elements (buttons, inputs, cards, modal…) |
| `crates/router` | `router` | `Destination`/`SettingsPage`/`SettingsTab` enums, navigation history, `Link` trait |
| `crates/input` | `input` | Text-input element behaviours, global actions and keybindings |
| `crates/i18n` | `i18n` | Fluent localization: `t!` macro, locale selection, embedded `.ftl` |
| `crates/icons` | `icons` | Icon packs: registry, active pack, `icons::path` resolution |
| `crates/embed` | `embed` | Build-script helper that walks a folder and emits `include_bytes!` literals |

Assets live under `assets/` (i18n `.ftl` per locale, icons per pack, fonts,
themes). `gpui`/`gpui_platform` come from the `sonorahq/gpui` fork pinned by
`rev` in the workspace dependencies.

## Dependency direction (as built)

Verified from each `crates/*/Cargo.toml`. Arrows mean "depends on":

```text
app (teto)  ──> views ──> state ──> teto (teto_core)
                      │           └─────────> ui, i18n, icons
                      ├──────────> teto        (direct: Settings validation calls teto_core::*; the Home correction prompt imports teto's id/Nautiljon parsing helpers)
                      └──────────> ui, router, input, i18n, icons
state ──> teto ──> ui (data::appearance only), jiff, log, serde/serde_json,
                    ureq (native-tls on Windows, rustls elsewhere), ruzstd,
                    rusqlite and others                       [no gpui]
input ──> ui ──> gpui;   router ──> gpui
i18n, icons ──> gpui
```

Notes:

- `views -> teto` is a **direct edge** (`crates/views/Cargo.toml` lists
  `teto.workspace = true`; `accounts.rs` calls `teto_core::services::*` for
  AniList/Nautiljon validation and vault-key constants, and
  `home/correction.rs` imports `parse_optional_id` / `parse_nautiljon_input`
  from `teto_core::data::detection_cases`). The poll, the link lookups, sign-in and credential storage go through
  `state::Teto`; those validation/parsing calls do not. AGENTS.md names this as
  the existing exception not to extend.
- `state -> teto` is the intended seam. `crates/state/src/teto.rs` holds the main entity, and the
  other modules of `state` use the crate too.
- `teto -> ui` exists solely because the `data::appearance` module is
  written against the `ui` theme types. Nothing calls that
  module (the appearance settings live in `state::AppSettings`); see
  [backend-seams.md](backend-seams.md#the-seams).
- `ui` knows nothing about `state` or the tracker.

## Boot sequence

`crates/app/src/main.rs`:

1. The firewall errand, when the program was started again for it, then the check that no other
   copy runs (`single.rs`), then `logging::init()` — console + rotated disk log (see
   [storage.md](storage.md#logs)).
2. `state::Io::new()` — the shared tokio runtime (4 workers), installed as a
   GPUI global inside `state::init`. Frontend-local work (file checks, timing)
   is spawned on it; Teto work is not (it uses GPUI's executor).
3. `gpui_platform::application()` with embedded `assets::Assets` and
   `http::Client` — the shim that serves plain HTTPS GETs (anime posters,
   through `teto`'s capped image download) and fails everything else,
   installed via `.with_http_client(...)`.
4. Inside `app.run`: fonts load, then `state::init(cx, io)`
   (`crates/state/src/lib.rs`) creates **every entity** — settings first
   (`AppSettings::load()`, quit-save), then `Teto::new(io, cx)`, the watchlist, the catalog,
   the sessions and the Discord status — and installs them as the
   `Hub` global (`Hub::global(cx).teto`, …). `Teto::new` immediately
   starts loading the bases, and the loops of Jellyfin, the sites and the media players (off
   Windows, Jellyfin's waits for the vault to open).
5. Theme/language/icon pack are read from `AppSettings` and applied
   (`ui::Theme::init`, `i18n::set`, `icons::set`); `actions::register(cx)`
   binds key actions; `open_window` builds `views::Root`.

Views never construct state: they read entities out of `Hub::global(cx)`.
`HomeView::new` clones `Hub::teto` from the global and observes it for the
Detection section.

## Where the rules live

Coding/design rules (reuse-before-build, no bare breakpoints, Fluent strings,
a11y ids+roles, background-work rules, "never drive a player from a view")
are in [../AGENTS.md](../AGENTS.md) and are not restated here. Two exceptions are worth knowing:

- The summaries of the ODB and relations bases (`state::Teto`), which no view renders, are
  hardcoded English.
- The `views -> teto` direct edge above.
