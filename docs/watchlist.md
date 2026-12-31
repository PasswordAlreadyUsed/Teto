# The Offline service: the local watchlist

"My list" (sidebar, or the Offline card in Settings → Anime tracking services) is an anime
list kept on this computer. It needs no account and no network.

## What it holds

One entry per anime (`teto_core::domain::watchlist::Entry`): title, status
(watching, rewatching, completed, on hold, dropped, planned), episodes seen,
number of episodes, score, start and finish dates, number of rewatches, notes,
and the anime's MAL, AniList, AniDB and Nautiljon ids when known. Scores are
kept from 1 to 100 and shown out of 10, with one decimal.

The file is `<data>/teto/teto/watchlist.db` (SQLite, WAL). It is not a
cache: nothing rebuilds it. A file from a newer version of the app is refused
rather than changed. Two entries can't share a MAL id, an AniList id or a
Nautiljon page. The same file holds the uploads waiting for MyAnimeList and
AniList, for the services that are on ([upload.md](upload.md)), when each
anime was last watched, and the episodes the Recents page shows
([anime-pages.md](anime-pages.md)). An export never contains them.

## How it moves

- **By hand**: add ([below](#adding-an-anime)), edit, remove
  ([below](#removing-an-anime)), or "Mark one more episode as seen" in a row's menu.
- **By watching**: while the card's switch is on (it is by default), an episode
  that *counts as watched* ([scan-settings.md](scan-settings.md)) moves its
  anime forward, or adds it. Only an anime the recognizer named (a MAL or
  AniList id) is filed.

The rule (`Entry::watched`, which goes through `domain::progress`):

- progress only moves forward;
- a completed entry never moves. To watch an anime again, set it to
  "Rewatching" and its episodes seen to 0: its episodes then count again, and
  the last one completes it and adds one rewatch;
- **a planned anime that is added is dated of that day**, sent to MyAnimeList and AniList as its start.
  Its first episode replaces that date by its own, and so does a change of its status or
  progress by hand, unless the user wrote another date (`Entry::dated`);
- the first episode dates the start, the last one (when the number of episodes
  is known) completes the entry and dates the end;
- an episode number the anime does not have is ignored.

A wrong recognition can add the wrong anime. Correcting the detection on Home
fixes the next episodes; the entry already added has to be removed by hand.

## Adding an anime

Any one of these is enough: a title, a MyAnimeList id, an AniList id (the number or the
address of the page), or the address or the slug of the Nautiljon page. The anime is then
recognized from what is on this computer; no site is asked anything.

1. **An id** is looked up in the offline database, and wins over the title. Two ids of
   different anime are refused.
2. **Without an id, the title**: what the user said of a detection with that title, else the
   title or a synonym of the offline database (`domain::typed`), whatever its case, its
   punctuation or, from 8 letters on, one or two typing mistakes. A word or a number more, less or
   different is no mistake: it names a sequel. When several anime share the title, the one a
   detection would read is taken, but nothing is when two of them have it as their main title.
   The two halves of an anime that the database has not joined yet, one with its MyAnimeList id and
   the other with its AniList id, count as one.
3. **Else the Nautiljon page**: the anime the user gave or confirmed that page for, else its
   slug read as a title.

What was recognized fills the title, the other ids and the number of episodes that were left
empty. What was typed is never replaced, but for the spelling of the title. An anime that is not recognized is kept as typed, and
a message says so; without a title it is not added, and the form asks for one.

The status is "Planned" unless another is chosen. **An anime already in the list is never added
twice**: its entry takes what was typed or chosen in the form and keeps everything else, its title
and its status included, and a message says it was there.

## Removing an anime

The dialog removes the entry here. Under it, a box per connected service offers to remove the
anime there too ([upload.md](upload.md#removing-an-anime-from-a-service)). No box is ever ticked
in advance.

A sync does not bring a removed anime back until it changes on the service after that day.

## Posters

A row shows the anime's poster before its title once it is loaded. Its address comes from the
offline database's copy ([anime-pages.md](anime-pages.md)). With no address, no network, or
while it loads, the row is only its text: nothing stands in for the poster. Only the rows on
screen and the next ones load theirs.

## Export formats

The export button writes the whole list. An existing file is only replaced
once the new one is complete. CSV, JSON and SQLite hold the same fields and read
back without loss. XML is for other sites and holds less.

**CSV** — UTF-8 with BOM, comma separated, RFC 4180 quoting, a header row:
`title, status, progress, total, score, started_on, finished_on, rewatches,
mal_id, anilist_id, anidb_id, nautiljon_slug, notes, updated_at,
scored_at, format_version`. Status is one of `watching`, `rewatching`, `completed`,
`on_hold`, `dropped`, `planned`; score is 1–100; dates are `YYYY-MM-DD`;
`updated_at` and `scored_at` (when the score last changed) are in milliseconds
since 1970 (UTC); an unknown value is empty, or 0 for a time.

**JSON** — `{"format": "teto-watchlist", "version": 1, "entries": […]}`,
each entry with the fields above, the ids grouped under
`"ids": {"mal", "anilist", "anidb", "nautiljon"}`, and `null` for unknown.

**SQLite** — a database whose table `entries` has the same columns as the CSV
(without `format_version`, which is `PRAGMA user_version`). Its other tables,
`removed`, `uploads`, `removals`, `sent`, `scores`, `services`, `turns`, `viewings` and `recents`, are empty in an
export.

**XML** — the format of MyAnimeList's own export, which MyAnimeList and most other sites
import. It has no room for everything: a score is a whole number out of 10, an anime being
watched again is written "Completed" with `my_rewatching` set and its episodes in
`my_rewatching_ep`, and the AniList, AniDB and Nautiljon ids and the times are left out. An
anime without a MyAnimeList id is written with the id 0, which MyAnimeList skips.

## Import

The mark beside "Import" opens a dialog with a short example of every format that is read, which
can be copied (`data::examples`; a test reads each one back).
"Import" on the page reads a file, compares it to the list and shows what it
would do. Nothing is written before "Import" is pressed in that preview.

| File | Notes |
|---|---|
| The app's own CSV, JSON and SQLite exports | Read back without loss. A CSV needs at least the `title` and `status` columns, in any order; `;` works too |
| MyAnimeList's XML export (`.xml` or `.xml.gz`), and the app's own | From MyAnimeList → Export. Anime lists only; a manga list is refused |
| An AniList API answer (JSON) | The response of a GraphQL `MediaListCollection` query, saved as is. Scores follow the account's scale when the answer gives it, else out of 100 if any is above 10, else out of 10 |

The format is recognised from the content, not the extension. AniList's
account-data download is **not** supported: its format is not documented and
was not available to check against. Files are limited to 64 MB once
decompressed and 50,000 entries.

Each line of the file is one of:

- **new**: added;
- **already there**: same values, or a line that says nothing the list does
  not know. Left alone;
- **different**: an entry of yours has other values. It is **kept unless you
  tick it** (or "Replace all"). A replaced entry takes the file's values and
  keeps the ids and number of episodes the file does not give. If it changed
  while the preview was open, it is left alone;
- **repeated** in the file: the first one counts;
- **unreadable**: shown with why.

Two entries are the same anime when they share an id and no id disagrees; when
one has no id at all, when their normalized titles are equal. The offline
database completes missing ids first, so an AniList file finds entries filed
under a MAL id. The result counts what was added, replaced, left and failed;
one refused line does not stop the others. An imported entry keeps the file's
modification date; without one it is unknown.

## Code

`crates/teto/src/domain/watchlist.rs` (entry and rules),
`crates/teto/src/data/watchlist.rs` (database),
`crates/teto/src/data/{export,import,examples}.rs` (formats, preview, examples), `crates/state/src/watchlist.rs`
(the entity: one task at a time, off the UI thread),
`crates/teto/src/domain/typed.rs` and `crates/state/src/watchlist/draft.rs` (what a typed anime
is, and what is written for it),
`crates/views/src/screens/watchlist.rs` and
`crates/views/src/shared/watchlist_{editor,import,formats}.rs` (page and dialogs).
