# Teto — developer documentation

Teto is an anime tracker: an interface in GPUI, and the tracker
(`crates/teto`, lib `teto_core`) driven from its state layer. It detects what is watched (Jellyfin,
media players and the user's tracking sites), keeps the lists in sync and lets friends watch together.
This folder documents the tree **as it is now**.

## Read in this order

| Doc | What it covers |
|---|---|
| [overview.md](overview.md) | What the project is, current status, data isolation, vocabulary |
| [architecture.md](architecture.md) | Crate layout, actual dependency direction, boot sequence |
| [data-flow.md](data-flow.md) | How a Jellyfin poll, the per-site poster lookups, a correction, and a settings save flow views → state → Teto → back |
| [tracking-sites.md](tracking-sites.md) | The user's own sites: extraction rules, how browsers are read on each system, limits |
| [players.md](players.md) | The media players of the computer: which are found, how each is controlled, what it needs, what was tried |
| [scan-settings.md](scan-settings.md) | Poll rate and watched thresholds, global or per source, and the rule they apply |
| [watchlist.md](watchlist.md) | The Offline service: the local anime list, its rules, import and export formats |
| [sync.md](sync.md) | The sync button: what is read, and the conflict rules |
| [anime-pages.md](anime-pages.md) | Home's list, All, Studios, Genres and the voice actors: where each piece of information comes from |
| [upload.md](upload.md) | Sending to MyAnimeList and AniList: when, what may be written, queue, limits, what was not verified |
| [other-services.md](other-services.md) | aniSearch, Shikimori, Annict, Hikka and Bangumi: APIs, sign-in, limits |
| [watch-together.md](watch-together.md) | Watching with friends: architecture, protocol, threat model, limits and remaining risks |
| [nautiljon.md](nautiljon.md) | Nautiljon's list and pages, read and changed without an official API |
| [settings.md](settings.md) | Settings tabs/pages, the Accounts drill-in, provider cards and connection prompts |
| [discord.md](discord.md) | The Discord status: the application, what is sent and what never is, when |
| [storage.md](storage.md) | Where settings, secrets, caches and logs live on disk |
| [build-windows.md](build-windows.md) | Building, running and testing on Windows (GNU toolchain) |
| [build-linux.md](build-linux.md) | Building for Linux, from Windows or on Linux, what each session type allows, and what was not checked |
| [try-on-linux.md](try-on-linux.md) | Installing, trying the app and watching together on Linux, and sending a report |
| [translations.md](translations.md) | The languages, how complete each is, and how to correct one |
| [backend-seams.md](backend-seams.md) | Where extensions of the tracker plug in |
| [gaps.md](gaps.md) | What is missing, and what was not checked |

## Existing documents (linked, not repeated)

- [../AGENTS.md](../AGENTS.md) — coding rules, design rules, commit/PR/changelog
  conventions, gpui patching. Still the authority for *how to write code here*;
  its intro, crate layout and dependency diagram describe the tracker
  (the corrected as-built diagram is also in
  [architecture.md](architecture.md#dependency-direction-as-built)).
- [../README.md](../README.md) — the short presentation of the app, with a
  screenshot and credits.

## Conventions in these docs

- Paths are repo-relative from the repository root unless quoted absolute.
- "Verified" means read in the current code during writing. Anything that
  could not be checked (live Jellyfin/service behaviour, GUI rendering) is
  marked **unverified** where it matters.
- No secret values or personal data appear here by design. Vault *key names*
  (not values) are listed in [storage.md](storage.md) because code needs them.
