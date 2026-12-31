# Gaps and unfinished work

What Teto does not do, and what was written but not checked. Each document has a
section of its own on what was tried; this page gathers the rest.

## Not there

- **Autostart** with the computer.
- **macOS**: tracking sites are not supported, and the app was never compiled there.
- **AniList search and relations.** Seasons are told apart with the offline database and
  `anime-relations` alone ([data-flow.md](data-flow.md)), and nothing asks AniList for a Japanese
  title.
- **A general editor of title corrections.** Home corrects one detection at a time, by a search or
  by typed ids; the correction is kept and used again for the same series, kind and season.
- **A learned episode length.** It comes from the source only: Jellyfin, a player, or a page that
  gives it.
- **A page about the databases.** They are looked for once a day
  ([storage.md](storage.md)), but `odb_summary` and `relations_summary` of
  `state::Teto` are shown nowhere, so a missing database is only seen by the
  anime that stay unknown. Those summaries are in English only.
- **A "test connection" button for Jellyfin.** A failed poll is logged and shown as "nothing
  detected".
- **Kitsu**, and reading a browser through its debug mode: left out on purpose.

## Limits to know

1. **A missing poster says nothing.** AniList's needs an AniList id, MyAnimeList's a MyAnimeList id
   (the poster is in the offline database), Nautiljon's a stored user name and password. Otherwise
   the site's mark takes the place of the poster, with no explanation on the card.
2. **Page links need a known id.** Links are never invented: a Nautiljon id typed without
   a page stays plain text.
3. **The current detection has no grace period.** One failed or empty poll clears it. The
   detections of the session are in memory only, 50 at most; the episodes watched are kept on disk,
   on the Recents page.
4. **An expired MyAnimeList token** is renewed when MyAnimeList refuses it, by Validate, a sync or
   an upload, and not before.
5. **A shared Jellyfin account counts as one person** when watching together.

## Hardly checked

- **Uploads.** Checked against fake services, and little on real accounts: see
  [upload.md](upload.md#what-was-checked-and-what-was-not),
  [other-services.md](other-services.md#what-was-checked) and [nautiljon.md](nautiljon.md).
- **Watching together** between several computers: see
  [watch-together.md](watch-together.md).
- **Linux**: the app was used on a desktop, but its parts were not looked at one by one
  ([build-linux.md](build-linux.md#not-checked)).

## In the code

- **Unused modules**: `data::appearance`, the only reason `teto` depends on `ui`, and
  `data::logging`.
- **The direct `views -> teto` edge** (validation calls, vault keys, parsing of a correction) goes
  around the `state` layer that `AGENTS.md` asks for.
