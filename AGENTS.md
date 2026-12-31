# Teto

An anime tracker for the desktop.

Built with Rust and [GPUI](https://github.com/zed-industries/zed), Zed's UI framework.
Cargo workspace, edition 2024, resolver 3.

## Crate layout

The tracker is the `teto` crate (lib `teto_core`), driven by `state::Teto`: Jellyfin sessions, the
media players of the computer, and browser pages on the user's own tracking sites, resolved against
the Anime Offline Database and `anime-relations`, linked to MAL / AniList / Nautiljon
posters on Home's Detection section. Its data stays in Teto's own folders
(config under `%APPDATA%\teto`, cache under `%LOCALAPPDATA%\teto`,
the tracker's nested under a further `teto` folder). Never write secret values into docs, logs or `jellyfin.json`.

```
crates/
  app/        binary: main, window, actions/keybinds, asset registry, HTTP client (poster GETs only)
  views/      screens, the shell (Workspace) and app chrome
  state/      GPUI entities the views read: the tracker, the list, the sync, sessions,
              settings and the Discord status
  ui/         design system: theme, metrics, layout ladder and reusable elements
  router/     Destination enum, navigation history, Link trait
  input/      text input element, global actions and keybindings
  i18n/       Fluent localization: the `t!` macro, locale selection, embedded .ftl
  icons/      the icon packs: registry, active pack, path resolution, AssetSource
  embed/      build-script helper that walks a folder and writes include_bytes! literals
  teto/       the tracker (lib `teto_core`): Jellyfin detection, ODB and
              anime-relations recognition, MAL/AniList/Nautiljon clients, detection cases
```

Dependency direction is strict. Do not create a back edge:

```
app -> views -> state -> teto (teto_core)
          views -> teto   (narrow: settings validation, correction parsing — see below)
          all ui-side crates -> ui, router, input -> ui -> gpui
          every ui-side crate -> i18n, icons -> gpui
          teto -> ui only for the data::appearance module; teto never uses gpui
```

- `state` entities are what the views read. `state::Teto` (`crates/state/src/teto.rs`) owns the
  poll, the link lookups and the corrections made by hand, with plain data and rules in
  `crates/state/src/detection.rs` and, for what the sources read and how their viewings live
  together, `crates/state/src/sources.rs`.
  New Teto behaviour goes through `state::Teto` methods; the direct `views -> teto`
  calls that already exist (AniList/Nautiljon validation, the Nautiljon/id parsing of
  the correction prompt) are the exception to shrink, not to extend.
- **No hardcoded titles, IDs or special cases in anime recognition.** What a detection
  resolves to comes only from what its source read (Jellyfin's metadata: cleaned title,
  season/episode, year, AniList/AniDB provider ids; a tracking site: the groups of the user's
  own rules), the offline database, `anime-relations`, the user's saved
  corrections (`detection_cases.json`) or a verified service lookup. Never add a title,
  an MAL/AniList/AniDB/Nautiljon id, a year or a franchise relation for one specific anime
  to the recognizer, the poll or the link lookups.
- **Never modify, remove or weaken the anime tests to make them pass.** The Teto and
  state detection tests pin behaviour that was checked by hand. Fix the code until they pass; if a test itself is wrong, say so
  explicitly instead of quietly relaxing it.
- **The local watchlist is the user's data.** Every automatic change goes through
  `Entry::watched` (progress never moves back, a completed entry never moves), and everything
  goes through `state::Watchlist`, which runs one database task at a time off the UI thread.
- **A sync never loses anything.** `teto_core::domain::sync::merge` holds the rules
  (`docs/sync.md`); a list is merged only once it was read whole.
- **Nothing is written to a service without the user's switch, a fresh read and
  `teto_core::domain::upload::plan`.** Every upload goes through `services::upload::send` and
  the queue of `state::Watchlist`. In manual mode a sync only proposes; in automatic mode it
  queues what it found (`watchlist/automatic.rs`), for the services that are on. A switch the user
  turned off is never turned on again by the app. **An anime is only removed from a service when the
  user ticks that service for that anime** (`services::upload::remove`, table `removals`): by the
  service's own id, after a fresh read, whatever the switch, but for Nautiljon's. No other code writes to MyAnimeList,
  AniList or Nautiljon, and every request to them waits for their `services::limit::Limiter`. Test with a
  fake service, never with an account. A change to the rules changes `docs/upload.md` in the
  same commit.
- **Nautiljon has no API: one careful module speaks to its list.** Everything known about its
  pages is in `teto_core::services::nautiljon::list` (`docs/nautiljon.md`). It is off until the
  user turns it on, keeps to `domain::pace`, never identifies an anime by a title that looks alike,
  and stops at the first page or answer it does not know. Never test it against the real site.
- **OS-specific code sits behind one module per system.** The shared code asks a type
  (`platform::browsers::BrowserScanner`) and a `cfg` picks its implementation (`windows.rs`,
  `linux.rs` for Linux and FreeBSD, `unsupported.rs`). A system that cannot do
  something returns an error the UI puts in words; it never crashes or stays silent. TLS goes
  through `services::tls` and secrets through `platform::secret_store`, never a client's own choice.
- **Try the app on a separate profile.** Start a debug build with
  `TETO_PROFILE=<folder>` when a script or an agent drives it: the user's own profile
  holds real accounts, and a click can sign out of them.
- **Watching together stays private** (`teto_core::together`, `state::Together`). It listens
  on a `PrivateAddr` only, while a session is open: never a wildcard or public address, nor a
  relay. The router is asked for the session's port alone (`router.rs`, UPnP), only when the user opened that session to
  the internet, and gives it back with it; a rule of someone else is never touched. The firewall of Windows gets one rule
  for this program and port, by a copy of it that Windows has the user confirm (`platform::firewall`). A `PublicAddr` is dialled only when the link says that it leads to the internet, which the
  user chose for that one session. The only outside service is `pool.ntp.org`, asked for the time and
  told nothing (`clock.rs`), and what it says is believed within bounds. Nothing is shared before the host accepts someone. What a
  message may hold is listed by a test in `protocol.rs`: never a Jellyfin address, user, key,
  item or device, nor a media player or its file. No link, key, name or address goes into a log or a `Debug` output. The
  cryptography is `snow`'s; none is written here. A change to the protocol, the limits or the
  link changes `docs/watch-together.md` and its threat model in the same commit.
- **Only the user's own player is controlled**, by pausing, resuming and moving it, on the same
  episode as the host or on to the one right beside it, and never against a user who took over (`together::Follower`). What a guest
  does for everyone is a wish: it goes to the host alone, who is asked unless they chose
  otherwise, and it is the host's own player that moves.
- **Media players are read and controlled on this computer alone** (`platform::players`,
  `state::players`): a pipe, a socket, 127.0.0.1, window messages or D-Bus, and only the player
  the scan found. A player plays any video, so a file is taken for an anime only when its title
  is surely one (`Reading::any_video`). No path or title goes into a log. `mpv.conf` is changed
  only by `Teto::accept_mpv`, once the user said yes to the line they were shown. See
  `docs/players.md`.
- **One copy runs at a time, and closing the window leaves it in the tray** (`single.rs`,
  `tray.rs`). Nothing may count on a window being open.
- **AniDB is never asked anything.** It bans applications that ask too much. Posters, studios and
  tags come from the offline database's copy (`teto_core::data::details`), and voice actors from
  Anime News Network and AniList, only while their panel is open. Anime News Network's terms are kept: one
  request a second, answers kept a week, its name and a link wherever its data shows. See `docs/anime-pages.md`.
- **The language of the voices comes from what is watched** (`teto_core::domain::spoken`), else from
  the country AniList gives for the anime: never from the language of the app or of the user, nor
  from a list of titles.
- **Browsers are read and controlled from outside.** No extension, script, proxy, certificate or debug
  mode, and no built-in list of sites or browsers. A page is controlled only on a site the user added, when
  nothing else could be its video: its video by the media controls of the system, and its episode by its
  address. **Nothing is ever pressed or chosen inside a page** (`state::pages`, `platform::browsers`). See `docs/tracking-sites.md`.
- **Where an anime was left stays in the vault** (`teto_core::data::resume`, `state::Resumes`): it names pages,
  files and addresses that may hold a key. It is never logged, shared or put in a `Debug`. See
  `docs/anime-pages.md`.
- **Tests that play something are silent**: files without sound, browsers and players muted.
- `ui` never knows about `state` or the tracker. Widgets that need app state live in `views/src/chrome/`.
- **Every row of Settings does something.** A setting whose backend is gone leaves the page, the
  search, `settings.toml` and the Fluent files; an old file that still holds it loads as before.
- **The Discord status says only what `state::discord` lists.** It is off until the user turns it on,
  goes under Teto's application or one of their own (its Application ID is public; its secret and tokens
  never come here), and holds the recognized anime alone: no user, device, server, site, player or file name, and nothing
  is uploaded. Test with the fake socket, never with a real Discord. A change to what is sent changes
  `docs/discord.md` in the same commit.

## Rules

- **Reuse before you build, and follow Teto's existing code.** Check
  `crates/ui/src/lib.rs`, `crates/views/src/shared/` and `crates/views/src/chrome/` first,
  and extend an element with a builder method rather than writing a sibling. They are
  the pattern library for anything new; do not invent a parallel widget style.
- **No network in the frontend.** `views` never calls a service, and `state` only through
  `teto_core`, off the UI thread: `state::Together` runs `teto_core::together` on tokio, and `state::Discord`
  writes to the socket of the Discord open on this computer.
  No new `views -> teto` service call is added (the validation and parsing exceptions
  above are the existing ones). GPUI's only HTTP client is the `app` shim
  (`crates/app/src/http.rs`): it answers plain HTTPS GETs (anime posters, through
  `teto`'s capped image download; Nautiljon through `teto`'s curl-based download because
  of Cloudflare) and fails everything else, so any other picture draws a placeholder.
  The `teto` crate's own clients (Jellyfin, ODB/relations downloads, MAL, AniList,
  Nautiljon) are the real network path, called off the UI thread from `state::Teto`.
- **Never hardcode a color, radius or size.** Read them from `cx.theme()` and `theme.metrics`. A
  literal `px(…)` is allowed only for a local, non-scaling detail declared as a module `const`. A
  new color token goes into `Theme`, every `Theme::*()` constructor, `ThemeOverrides` and
  `apply_color!`.
- **Never write a bare breakpoint.** Use the `ui::Room` ladder, and classify width with
  `Chrome::room` or `Chrome::content`, never the raw viewport. A view whose layout depends on
  width observes `Chrome::entity(cx)`.
- **Every user-facing string comes from Fluent.** Add the key to the matching `.ftl` file under `assets/i18n/en-US/`, then to the 20 other locales, and delete a key nothing reads any more. Never call `t!` in a constructor: store the key and resolve it in `render`. Counts use Fluent selectors. Log messages and `.context(…)` stay in English, and so do comments, docs, internal errors and the messages of tests.
- **Every interactive element is announced by screen readers.** A node reaches the
  accessibility tree only with both `.id()` and `.role()`; pair every role with an
  `aria_label` resolved from Fluent in `render` (icon-only buttons take their name from the
  tooltip). Keep ids stable across frames and unique within a list: wrap rows in
  `div().id(("kind", stable_id))` with `aria_position_in_set`/`aria_size_of_set`, never a bare
  row index. Extend `crates/ui/tests/a11y_tree.rs` with every new primitive.
- **Background work runs on tokio.** `Io::global(cx).spawn` is for local work the frontend
  still does itself (file checks, timing); await it from `cx.spawn` and apply in `this.update`
  ending with `cx.notify()`. Store the returned `Task` in a field and never detach a load.
  Anything that fetches belongs behind a `state` entity, not in a view.
  The Teto exception: its poll loop, base loads and poster/link lookups run on GPUI's
  `background_executor` via `cx.spawn` inside `state::Teto` (which merely holds an
  `Io` it does not spawn on), because the clients of the `teto` crate are blocking.
- **Never drive a player from a view.** Go through `state::Teto` and `state::Together`.
- **Animations glide on their own.** gpui keeps whatever an animation moves through layout off
  the pixel grid until it settles, text included, and lands it on the grid once it stops. Move
  things through layout (`left`, `top`, sizes), since a prepaint offset stays on whole pixels.
  Never smooth a motion with `pixel_snap(false)`, a whole-pixel layout plus a `layer_translate`
  remainder or a minimum width.
- **Assets are picked up from their folder.** Drop an icon into `assets/icons/<pack>/` or a face
  into `assets/fonts/`. Call sites spell `"icons/<name>.svg"` and resolve it with `icons::path` at
  render.
- **Generated files are regenerated, never edited.** The icon packs, fonts, locales and
  themes under `assets/` are the source material; build scripts embed them from those folders.
- **Add only useful tests.** A test earns its place when it pins down a rule, a parser, a tricky
  edge case or a bug that could come back. Leave out tests that restate the code or only raise
  coverage. Existing tests are `#[cfg(test)] mod tests`
  at the bottom of the file they cover. Accessibility regression tests in
  `crates/ui/tests/a11y_tree.rs` are the exception: extend them with every new primitive.
  The anime detection tests are never edited to make a run pass.

## Design

- **Meaning lives in types.** Whatever an id, key or token says about the thing it names is a
  type or a field, never a pattern in its text: an enum or a struct of its own
  (`state::DetectionSource`, `router::Destination`). Code asks the type with a method or a `match`. Text exists
  only at a boundary (storage, sessions, router destinations, the command line, JSON) and is read
  back once there by the type's own reader. In `state` and `views`, `starts_with`, `strip_prefix`
  or `split_once` on an id is a bug.
- **One reason to change.** `state` changes when the data behind a screen does, `views` when
  drawing does, `ui` when a reusable element does. A type answers questions about itself
  (`DetectionSource`, `ProviderMark::name`) instead of every caller deriving
  the answer.
- **UI is composed from elements.** Whatever a screen places is an element: a
  `#[derive(IntoElement)]` struct with builder methods and `impl RenderOnce`, shaped like
  `ui/src/button.rs` down to the `mem::take` and `refine` of caller styles. Its constructor takes only what it cannot exist without, and every option
  is a builder method. State that outlives a frame lives in an `Entity` with `impl Render`, or
  per element in `window.use_keyed_state`. When screens repeat the same calls in `render` to keep
  something in step, that sequence becomes one element that owns it, the way `shared::page::Page` owns
  the scroller, the frame and the table viewport of every page. Behaviour that draws nothing is a
  method on the type it acts on, through an extension trait when that type lives in another
  crate. A module holds one job and is named after it.
  Free functions are for pure maths and formatting, and for private helpers below the element
  that uses them.

## Building and checks

```sh
cargo run --locked --package teto-app
RUSTC_WRAPPER= dx serve --hot-patch --package teto-app --features hot-reload   # hot reload
cargo fmt
cargo check --workspace
cargo test --workspace
cargo clippy --workspace --all-targets
```

On Windows, keep to one `target` folder and one set of flags, `CARGO_INCREMENTAL=0` included
(`scripts/cargo-env.ps1`, the same as `build.ps1`): any difference rebuilds every dependency. While
working, check only the crate that changed; run the full check once, after everything is merged.
Delete a temporary worktree and any extra target folder as soon as it is merged.

**Do not compile for Linux unless the owner asks for it in so many words**, "compile for Linux" or
"send the Linux version", in any language. That covers `build-linux.ps1` and every `cargo … --target`
of Linux, `cargo check` included. Everything else is built, checked and tested for Windows only.
`build-linux.ps1` stays as it is, ready to run: do not edit it. A report says when code of Linux
changed without being compiled.

**Nothing here names a person or their computer**: no name, e-mail, Windows user, folder of a disk,
address of a home network or key, in code, docs, tests and commits. Sample paths and names are
invented (`Alice`, `192.168.1.10`). The program names no folder either, thanks to the flags of
`build.ps1`: share only one built with it.

**Never compile in WSL.** The Linux version is cross-compiled on Windows by `build-linux.ps1`, into
one file, `teto-linux`: no folder, README or script goes with it. Its tools are in
`target\linux-tools` and stay there for the next build; only `-Install` downloads anything. No library
but glibc's may be needed to start it (`scripts/linux-check.py`). A new crate that links to a C library
needs that library in `scripts/linux-libraries.py`. See `docs/build-linux.md`.

The pinned `rust-toolchain.toml` brings cargo, clippy and rustfmt. On Windows
the build uses the GNU toolchain recipe in `docs/build-windows.md`
(`x86_64-pc-windows-gnu` target, `GPUI_FXC_PATH`, MinGW on PATH, a local combase stub);
the commands above are the ones that recipe wraps. On Windows the gpui
D3D11 renderer needs the Windows SDK (fxc); without it `cargo check -p teto-app` stops in
gpui's build script — every other crate checks without it. `dx serve --hot-patch` patches a
running debug build in about a second on every save. `RUSTC_WRAPPER=` keeps sccache out,
since a sccache server of another version fails the build. A changed struct layout, a
dependency, gpui or `Cargo.toml` needs a restart, `r` in the dx console.

Clippy is clean, `--all-targets` included, and stays that way. Boxed callback fields get a
module-local `type` alias rather than a `type_complexity` warning. Off Windows, `services/tls.rs`
expects one deprecation, explained there. The only `#[allow]` of a clippy lint are in tests:
`reversed_empty_ranges` on the `clamp_range("abc", &(2..1))` test in `crates/ui/src/input/mod.rs`, and
`too_many_arguments` on `poll_and_resolve` in `crates/state/src/teto.rs`.

## Patching gpui

`gpui` comes from the `sonorahq/gpui` fork, pinned by `rev`. To change it, clone the fork into
the ignored `vendor/gpui` (never a submodule), branch off `master`, and point Cargo at it while
you work:

```toml
[patch."https://github.com/sonorahq/gpui"]
gpui = { path = "vendor/gpui/crates/gpui" }
gpui_platform = { path = "vendor/gpui/crates/gpui_platform" }
```

Run `cargo fmt` and `cargo clippy` inside `vendor/gpui` too. Once the fork's change is merged,
drop the `[patch]`, move both `rev`s to the merge commit and let `Cargo.lock` follow. A `[patch]`
is never committed.

## Code style

- Every type and every function whose behaviour is not obvious from its name carries a `///`
  comment saying what it is for and what a caller has to know. One or two plain sentences.
- `use gpui::prelude::*;` then explicit imports. Traits are imported anonymously
  (`use ui::ActiveTheme as _;`).
- Module order: `use` block, `const`s, types, impls, private free helpers at the bottom.
- In render, prefer `.when()`, `.when_some()` and `.map()` over branching. Two-arm boolean choices
  use `match flag { true => …, false => … }`. Use let-else and return early.
- `anyhow::Result` at boundaries with lowercase `.context("cannot …")`. Logs are prefixed by
  subsystem (`"players: …"`).
- Dependencies go in the root `[workspace.dependencies]`. `gpui` and `gpui_platform` are pinned to
  one git rev and move together.

## Commits

Conventional Commits: `type(scope): description`, imperative, lowercase, no trailing period, no
body. Scopes in use: `views`, `ui`, `state`, `settings`, `router`,
`app`, `teto`, `home`.

## Pull requests

One heading, one list and, for a visual change, screenshots. Nothing else:

```markdown
## Summary

- add an anime to My list by its title, ID or page
- show only the service clicked when an anime could not be sent
```

Bullets are lowercase, imperative, one line each, and describe behaviour rather than files.

A pull request that noticeably changes what the user sees gets screenshots of the result. That
means a new screen or element, a reworked layout, a theme change, or anything else a reviewer
would only judge by looking at it. When the change alters something that already exists, show it
before and after. The images go below the list with no heading. A small spacing nudge or a change
nobody can see needs none.

## Changelog

`CHANGELOG.md` follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Add to
`## [Unreleased]` as features land, under `Added`, `Changed` or `Fixed`. Each entry is one line
of about ten words at most saying what someone using Teto can now do. Leave out implementation
details and any work no user can observe.
