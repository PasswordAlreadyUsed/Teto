# Uploads: the local list to MyAnimeList and AniList

What is watched here can be sent to MyAnimeList and AniList: the episode, the
status, the score, the start and finish dates and the number of rewatches. Notes
stay on this computer.

**Each service has its switch**, "Send what I watch", on its card (Settings →
Anime tracking services). In [automatic mode](sync.md#automatic-or-manual), the default, it is on
for a connected account until you turn it off, and off stays
off. In manual mode it is off until you turn it on. Nautiljon's is off until you
turn it on, in both modes.

aniSearch, Shikimori, Annict, Hikka and Bangumi follow the same rules, less what each
has no place for: see [other-services.md](other-services.md).

Nautiljon goes through the same queue, but it has no API: what is read, what may be
written and how slowly it goes are in [nautiljon.md](nautiljon.md). Where the two
differ, this page speaks of MyAnimeList and AniList.

## When something is sent

| What happens here | What is sent |
|---|---|
| An episode counts as watched and moves the local list | that anime |
| You add or change an entry, or count one more episode | that anime, if something a service keeps has changed |
| A sync, in automatic mode | what the local list is ahead on; a first copy of more than 20 new anime asks once |
| A sync, in manual mode | nothing by itself: the report lists what the local list is ahead on, service by service, and **"Send N anime" sends it** |
| You import a file, or a sync brings anime from the other service | nothing; the next sync finds it |

Whatever you watched or changed is already on its way without a sync, so what one
finds was brought by a file or by the other service, or dates from before the
switch was on.

Turning a switch off, or disconnecting the service, stops the uploads at once
and forgets what was waiting. The next account may be someone else's, so
disconnecting also forgets that you had allowed the service, but not that you had
refused it.

## What may be written

Every upload first reads the service's own entry, then writes only the fields
that differ, in one request (`teto_core::domain::upload::plan`):

1. **Progress never goes down** (`domain::progress`). The one exception is a
   rewatch you started here, on a completed entry.
2. **A completed entry stays completed.** On it an upload only starts a rewatch,
   counts a finished one, or changes the score or the dates as rule 5 says.
3. **Nothing is removed or cleared.** An entry or a score removed here stays
   there. An anime only leaves a service when the user asks for it by name
   ([below](#removing-an-anime-from-a-service)).
4. **A different status** is replaced only by a newer change made by hand here, both
   dates being known. An episode also changes the date of an entry, so the date
   alone decides nothing.
5. **Dates and score** follow the table of
   [sync.md](sync.md#dates-and-score-for-the-sync-and-the-uploads): the oldest
   start, the end of whoever saw the most episodes, the most recent score. On a
   completed entry too.
6. **The last episode completes the anime**, with its finish date, when the
   number of episodes is known here, or by the service if not here.
7. **Doubts stop the upload** and are reported: the two lists do not count the
   same number of episodes, or the ids of the entry belong to two different
   anime.

Scores: MyAnimeList keeps whole points out of ten, so 85 is sent as 9. A score
there that is ours give or take the rounding is not another score: it is neither
"corrected" by an upload nor brought back by a sync.

### Rewatches

Set the entry to "Rewatching" and its episodes seen to 0. The episodes then count
again, and the last one completes it and adds one rewatch.

| | AniList | MyAnimeList |
|---|---|---|
| Going on | `REPEATING` | `completed` with `is_rewatching=true` |
| Ended | `COMPLETED`, `repeat` + 1 | `is_rewatching=false`, `num_times_rewatched` + 1 |

Status, progress and count go in one request. Sent apart, the progress of a
rewatch would make a completed entry go back. A rewatch is not started there if
the service's entry changed since, or already counts more rewatches, and a
rewatch going on there is not ended by an old completion here. The first
viewing's dates stay.

### Removing an anime from a service

"Remove from my list" has a box per service the anime can be removed from: a connected
account (but Bangumi's, whose API removes nothing), whether or not its switch is on, and Nautiljon only while its switch is on. The boxes
are empty each time, and the dialog says that the deletion there is permanent. Nothing else
removes anything: neither a sync nor an upload.

- **The anime is named by the service's own id**, or by its page on Nautiljon: the entry's, the
  one the offline database gives for its other ids, or the page the user gave or confirmed. A
  title is never searched. No box is offered without such an id, or when the ids belong to two
  anime (rule 7), and both are looked at again before the deletion.
- **It is read first, then deleted**: `DELETE /anime/{id}/my_list_status` on MyAnimeList,
  `DeleteMediaListEntry` with the number of the list entry on AniList, and the link of the line
  on Nautiljon ([nautiljon.md](nautiljon.md#removing-an-anime)). An anime that is no longer
  there, or a 404, is a success.
- **The local entry goes at once, and the rest waits in the queue** (table `removals`), with the
  same loop, limits, pace, retries and pauses as the uploads. The report lists what waits and
  what failed, with why, and a message says when it is done or was refused.
- **Adding the anime back cancels it**, by hand, by an episode, a file or another service.
  Until it is done, the service's own list does not bring the anime back.
- Turning a switch off does not cancel it, but for Nautiljon's. **Clear** does, and so does
  disconnecting.

### Whose change is the newest

After each upload the date the service gives its entry is kept (table `sent`).
As long as it has not changed, the last change there was ours, even if the
service's clock is ahead of this computer's. The sync uses it too: our own upload
does not make what it left alone there "newer" than the local list.

## The queue

Uploads wait in the list's database (table `uploads`), so they
survive a restart and a time without network. There is one row per anime and
service. A row holds no value: the entry is read when it leaves, so nothing old
is sent. Each service has its own loop and sends one anime at a time.

| Answer | What happens |
|---|---|
| No connection | tried again after 30 s, then twice as long each time, 15 min at most, for as long as it takes |
| 429, 5xx, timeout, unreadable answer | the same, up to 1 h, 8 times; `Retry-After` is a minimum |
| 401 | MyAnimeList: the token is renewed once. Then the service is paused, a message asks to sign in again, and the queue is kept |
| 400, 403, 404, a doubt (rule 7) | not tried again. After a 403 the service is left alone for 10 minutes |
| An answer that is not what was written | reported as not sent |

A long queue does not try each anime in turn against a service that is down: the
wait belongs to the service.

The card says how many wait and in how many minutes the next leaves, with a button to
the report of that service alone (the one a message opens after a sync has them all): the anime being sent, what waits and why, about how long is left, what was
not sent and why, what is to be removed, and what was left as it is on the service since the app opened. For each service
it has **Pause** and **Resume** (kept through a restart, table `services`), **Try
again**, **Skip**, and **Clear**, which forgets what waits without turning the switch off. **Skip**
shows once an anime could not be sent or removed: it leaves out that one alone, and ends the pause that anime
caused. A skipped upload is not tried again, by a sync either, before its entry next changes
(`Problem::Skipped`); a skipped removal is given up. An
anime being written when you pause is finished first. A message appears for a single failure and at the end of what you agreed
to send.

## Rate limits

One limiter per service (`services::limit`) is shared by posters, list reads,
token checks and uploads:

- **AniList**: 24 requests a minute at most. It announced 30 when this was
  written (90 in normal times). `Retry-After`, `X-RateLimit-Reset` and
  `X-RateLimit-Remaining: 0` are respected.
- **MyAnimeList** documents no limit: one request a second at most.

An upload is two requests, so 300 anime take about 25 minutes on AniList and 10
on MyAnimeList. The app can be closed meanwhile.

## What was checked, and what was not

Checked by tests, without network or against a fake service on this computer:
every pair of statuses with progress, lengths, counts, scores and dates (nothing
is ever lost, and a second upload has nothing to do), the exact requests, every
answer of the table above, the renewal of a token, the queue, its migration and a
restart, and that nothing leaves while the switch is off.

Checked against public documentation: MyAnimeList's `PUT
/anime/{id}/my_list_status`, and AniList's schema, read without an account.

On the real site, one thing was tried, once: "Mark one more episode as seen" with the MyAnimeList switch on. The episode arrived.

**Nothing else was checked on the real MyAnimeList and AniList.** In particular:

- No anime was removed from an account by the app. The requests come from MyAnimeList's and
  AniList's public documentation, and were only made to a fake service.
- MyAnimeList's documentation does not name `start_date` and `finish_date` among
  the fields that can be written. Other applications send them. If the answer does not speak of them, no error is shown.
- Whether AniList changes a date by itself when an entry is completed again. The
  answer is compared to what was expected, so it would be reported.
- What AniList keeps of a score out of a hundred on an account that shows stars or
  smileys.

### Trying it on one anime

1. Export your lists from MyAnimeList and AniList first. That is the way back.
2. Choose **Manual** under the cards before you connect, then turn the switch on for
   **one** service. Nothing is sent.
3. In My list, choose an anime you are watching whose entry there is behind or
   equal, and choose "Mark one more episode as seen".
4. The card says "1 anime to send", then "Sends what you watch". Look at the
   entry on the service's site: the episode moved, and nothing else did.
5. Try a last episode, then a score, then a rewatch, the same way. Only then use
   the sync button and "Send N anime", and then the automatic mode.

If anything looks wrong, turn the switch off: it stops at once.

## Limits

- An anime recognized wrongly is sent wrongly. Correct the detection on Home and
  remove the entry here, with the box of each service it was sent to.
- A start corrected here to a later day does not stay: the older one of the service
  wins, and the next sync brings it back. The same for an end when both sides saw
  as many episodes. Correct it on the service's site too.
- Lowering the progress here does not lower it there.
- An entry only leaves once the offline database is loaded: it tells whether a
  MyAnimeList id and an AniList id belong together. Two records that share a title, the year, the
  season and the kind, one known to MyAnimeList alone and the other to AniList alone, are the two halves of
  one anime (`domain::typed::are_halves`). The recognizer may give one
  part of a show the MyAnimeList id of the whole show, whose episodes are
  numbered otherwise.

## Adding a service

A service is a value of `domain::upload::Service` (its id, its score scale) and a
`services::upload::ListWriter`: read one entry, write some fields of it, remove it. The
planner, the queue, the retries and the dialogs take it from there. A service that
does not date its entries has its own planner (`domain::upload::undated`), and one
without an API its own pace (`domain::pace`); Nautiljon is both.

## Code

`crates/teto/src/domain/upload.rs` (what may be written),
`crates/teto/src/services/{upload,limit}.rs` (sending, retries, limits),
`crates/teto/src/services/{mal,anilist}.rs` and `services/nautiljon/list.rs`
(`Writer`),
`crates/teto/src/data/{watchlist,upload}.rs` (queue, switches),
`crates/state/src/upload.rs` (queueing, settling, what a sync proposes),
`crates/state/src/watchlist/uploads.rs` (the loops),
`crates/views/src/shared/sync_report.rs` (the dialog).
