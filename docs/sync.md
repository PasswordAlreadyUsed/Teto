# Sync: the services' lists and the local one

A sync reads the anime list of every connected service and merges it into the
local list ([watchlist.md](watchlist.md)), then finds what the local list has more
than each service.

## Automatic or manual

**Settings → Anime tracking services → Keep my lists in sync** has two modes.

| | Automatic (default) | Manual |
|---|---|---|
| When the lists are read | 20 s after the app opens, every 30 min, soon after an account is signed in or a service is allowed, and when you press the button | only when you press the button |
| What your list is ahead on | sent to the services that are on | listed in the report, sent only with "Send N anime" |
| A service you never decided about | on, for a connected account of a service with an API | off |
| An episode watched or an entry changed here | sent to the services that are on | the same |

- **Your choice wins.** A switch turned off stays off, whatever the mode and
  through a restart or an update. `upload.json` keeps the yes (`send_to`) and the no
  (`never`) apart; a service in neither was never decided. Files from before only
  kept the yes, so a service turned off then counts as never decided. If the file
  cannot be read, nothing is sent.
- **It is quiet.** The arrows turn, and there is a message only for what you have to
  act on: an account to sign in to again, a service that paused, anime that could
  not be sent, or many anime to send to Nautiljon. An anime that could not be sent
  is not tried again by the next syncs: "Try again" is yours.
- **Removed there stays there.** An anime that was on a service's list and no longer
  is was removed by someone. It is only offered in the report, with "Send N anime",
  until you watch or change it here.
- **When nothing could be read**, the next try comes after 2 minutes, then twice as
  long each time, up to 30. That is how the network coming back is noticed.
- **A first copy is agreed to once.** If a sync would *add* more than 20 anime to
  a service with an API, it sends that service nothing: a message opens the report,
  and "Send N anime" there sends them. After that yes, what is missing there is added
  without asking. Nothing puts such a copy back at once, so it is never a surprise.
- **Nautiljon** ([nautiljon.md](nautiljon.md)) stays off until you turn it on. Its
  list is then read on its own at most every 12 hours, and if more than 20 anime
  would be sent at once the app asks first.
- **No sync starts on its own** while another runs, while you review an import, when
  the offline database is not loaded, when the local list cannot be opened, or when it
  was found missing and made again empty. In that last case a message says so, and pressing the button fills it from
  your services.

The button at the top left of the window (two turning arrows) always works. It
turns while a sync runs, and a message names the service being read. The message at
the end says how many anime changed; its "Details" button opens the report, which
the buttons on the services' cards open too. The page itself still reloads from its
keyboard shortcut and, on macOS, from the menu.

Only services whose switch is on are sent anything ([upload.md](upload.md)).

| Service | Read |
|---|---|
| AniList | the whole list, by chunks of 500 |
| MyAnimeList | the whole list, by pages of 1,000, with an expired token renewed once |
| aniSearch, Shikimori, Annict, Hikka, Bangumi | the whole list, at most every two minutes ([other-services.md](other-services.md)) |
| Nautiljon | its list page and its own export, only once its switch is on, at most every 15 minutes when you ask and every 12 hours otherwise: the site has no API ([nautiljon.md](nautiljon.md)) |

A list is merged only once it was read whole, so a cut connection changes
nothing. A service that fails does not stop the others.

## The rules

Two entries are the same anime when they share an id and none disagrees (the
offline database completes missing ids first), or, when one has no id, when
their titles are equal. Then, field by field
(`crates/teto/src/domain/sync.rs`):

1. **Nothing is deleted**, and **progress never goes down**: the higher of the
   two is kept. The episode of a rewatch is only compared to another rewatch's.
2. **A completed entry stays completed**, and a rewatch going on here is not
   ended from elsewhere. A completion seen on a service is always taken.
3. **A started anime never goes back to "planned"**; a plan with nothing seen
   gives way to a list where it is started.
4. **A missing value is filled in** from the other side.
5. **Status**: when both sides have a different one, the newest change wins, only
   if both dates are known and rules 1–3 hold. Otherwise the local one is kept,
   and the report lists it under "Different there, kept as here".
6. **Dates and score** follow the table below.
7. **Notes** typed here are never replaced, only filled in.
8. The number of rewatches is the higher of the two.

### Dates and score, for the sync and the uploads

An upload to MyAnimeList or AniList and a sync decide the same way
(`domain::sync::merged_dates`, `domain::score::latest`), so both sides end with
the same values. A and B are the two sides:

| Episodes seen | Episodes kept | Start | End | Score |
|---|---|---|---|---|
| A > B | A's | the oldest | A's | the most recent |
| A = B | the same | the oldest | the oldest | the most recent |
| A < B | B's | the oldest | B's | the most recent |

- A side with no date or no score never wins: the other's is kept, and nothing is
  ever cleared.
- An anime completed or being rewatched was seen to the end, whatever the episode
  of the rewatch. Its dates stay those of the first viewing.
- **The start of a planned anime is the day it was added**, not the day it was begun. Between two plans the
  oldest stays; as soon as one side has begun, only its own start counts, and it replaces the other's.
- An end that would come before the start is not taken: each side keeps its dates.
- **The most recent score** is the one that changed since the two were last
  compared. The local list keeps when a score was last changed here, and the score
  each service had. When that does not tell (both changed, or never compared), the
  side whose score, or else whose entry, was changed last wins. With no date at all
  on one side, both are left and the report says so.

Two things are not taken for a newer change of the service: the entry as our own
last upload left it, and a MyAnimeList score that is the local one, rounded to
whole points.

Nautiljon does not date its entries and shares no id: only a page known for sure is
merged, a date is only taken where there is none here, and an anime that both sides
count in a different number of episodes is reported instead.

An anime **removed here** stays out until it changes on the service after the
removal. One that is still to be removed from the service as well stays out whatever its
date ([upload.md](upload.md#removing-an-anime-from-a-service)).

Two anime of one service that match the same local entry (an entry typed by
hand, without ids) do not fight over it: the first is merged, the other is
left alone.

An inconsistent detail of a service (an end before the start, more episodes
seen than there are) is dropped, not the anime.

## What was checked

The rules, the paging, and the database are covered by tests without network.
The AniList query was run against the real service on a public profile (453
anime read, none refused). The MyAnimeList request and any sync with a real
MyAnimeList or AniList account have **not** been run: the answer format comes from its public
documentation. The automatic mode was tested with fake services and a fake clock:
when it reads, what it sends, that it sends it once, and every case above where it
must not start.

AniList announced a limit of 30 requests a minute when this was written; a
sync uses two, plus one per 500 anime. The limit is shared with the uploads and
the posters, so a sync can wait a little.
