# Overview: what Teto is and where it stands

## What it is

Teto is an anime tracker written in Rust with GPUI
([zed](https://github.com/zed-industries/zed)'s UI framework). It has two parts:

1. **The interface**, `crates/{app,views,state,ui,…}`: every screen and control, with
   `crates/state` holding the entities the views read. The binary package is
   `teto-app` (`crates/app/Cargo.toml`), and its program is `teto`.
2. **The tracker**, `crates/teto` (package `teto`, library `teto_core`). It detects what is
   watched, resolves it against the Anime Offline Database (ODB) and the
   `anime-relations` split-cour rules, and links it to MyAnimeList / AniList /
   Nautiljon. It has no interface of its own.
   It is driven by one entity, `state::Teto`
   (`crates/state/src/teto.rs`, with plain data/rules in
   `crates/state/src/detection.rs`), and surfaces on the Home page as the
   Detection section: the detection card above your list
   (see [data-flow.md](data-flow.md)).

## Current status

- **HTTP.** The GPUI client (`crates/app/src/http.rs`) serves plain HTTPS GETs for anime
  posters only (Nautiljon through Teto's curl-based download) and refuses the rest. The
  Discord status speaks to the local socket ([discord.md](discord.md)).
- **Detection and linking are wired end to end; uploads to
  MyAnimeList and AniList are written but hardly tried on a real account.**
  The Jellyfin poll → ODB/anime-relations resolution → Home
  Detection path runs in `state::Teto`. Two other sources feed the same path: the user's
  tracking sites, read from browser windows ([tracking-sites.md](tracking-sites.md)), and the media
  players of the computer ([players.md](players.md)). The shown detection (the current
  viewing, or the latest of the session) is looked up on
  MyAnimeList, AniList and Nautiljon (`fetch_links` in `state::teto`): an
  AniList cover URL (public GraphQL, no sign-in needed) when an AniList id is
  retained, a MAL poster, from the local copy of the offline database, when a MAL id is
  retained, and a Nautiljon
  sheet (verified slug/id and poster) only when Nautiljon credentials are
  stored. Unlinked sites draw their own mark. A card can be
  corrected by hand — by searching the offline database or by typing
  MAL/AniList/AniDB ids and a Nautiljon page address, slug or numeric id —
  and the correction is saved as a labelled case in `detection_cases.json`
  (`crates/teto/src/data/detection_cases.rs`) and reused for later detections
  of the same anime (same series, kind and season; an exact-episode correction
  wins over a season-level one). The four tracking-service cards (Jellyfin,
  MyAnimeList, AniList, Nautiljon) in Settings → Anime tracking services open connection
  prompts that save credentials to the vault; MAL/AniList sign-in runs in the
  browser. What moves the local list can be sent to MyAnimeList and AniList,
  through one switch per service, kept in sync on their own or by hand ([upload.md](upload.md)).
  Nautiljon's list can be followed too, unofficially and off by default
  ([nautiljon.md](nautiljon.md)). Five more services have a card, with a list to read and send ([other-services.md](other-services.md)). See [gaps.md](gaps.md).
- **Folders.** Everything is kept in `teto` folders under the usual
  config/data/cache roots, the tracker's nested under a further `teto`
  folder (`AppPaths::from_roots_named(roots, "teto")`). Details in
  [storage.md](storage.md).

## Vocabulary used in the code

| Term | Meaning |
|---|---|
| `state::Hub` | The GPUI global holding every `Entity<…>` the views read (`crates/state/src/lib.rs`). |
| `state::Teto` / `TetoNow` | The Teto entity and one detected viewing (`crates/state/src/teto.rs`). |
| `state::Seen` / `DetectionSource` | A viewing with where it was detected (Jellyfin, a tracking site or a media player) and whether it plays (`crates/state/src/sources.rs`). |
| `state::Detection` / `Pages` / `Poster` / `Verdict` | One card of the Detection section: the viewing, its per-site poster slots (URL once settled, mark until then), and what the user said about the guess (`crates/state/src/detection.rs`). |
| `LinkTarget` | What a detection is looked up by on the three sites (MAL/AniList ids + the anime, slug or id for Nautiljon); detections sharing a target share their link results. |
| `detection_cases.json` | Labelled confirmations/corrections (`crates/teto/src/data/detection_cases.rs`), loaded at startup and applied to every later detection of the same anime. |
| `teto_core` | Library name of package `teto` (`crates/teto/Cargo.toml`). Paths in code read `teto_core::…`. |
| ODB | Anime Offline Database (manami-project): the local recognition base, cached under the Teto cache root. |
| anime-relations | Community split-cour/episode redirection rules (`erengy/anime-relations`), also cached locally. |
| Provider card / prompt | The service cards of Settings → Anime tracking services, and the modal connections they open (`crates/views/src/screens/settings/accounts.rs`). |

## The other documents

`AGENTS.md` holds the rules to follow; [README.md](README.md#existing-documents-linked-not-repeated)
says what each document is. The dependency diagram is in
[architecture.md](architecture.md#dependency-direction-as-built).
