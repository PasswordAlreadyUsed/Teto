# The other tracking services

Beyond Jellyfin, MyAnimeList, AniList and Nautiljon, five more sites have a card in Settings →
Anime tracking services. All have a public API, through which Teto reads and writes their lists.

| Site | Public API | What Teto does |
|---|---|---|
| aniSearch | [yes](https://api.anisearch.com/docs/api_user_oauth.html) | reads, sends, removes |
| Shikimori | [yes](https://shikimori.io/api/doc) | reads, sends, removes |
| Annict | [yes](https://docs.annict.com) | reads, sends, removes |
| Hikka | [yes](https://api.hikka.io/docs) | reads, sends, removes |
| Bangumi | [yes](https://bangumi.github.io/api/) | reads and sends; its API removes nothing |

## Signing in

| Service | Where its user goes | What is copied into Teto |
|---|---|---|
| aniSearch | <https://www.anisearch.com/usercp/apps/create>, redirect URL `http://localhost:42429/callback` | client ID, client secret, then the browser |
| Shikimori | <https://shikimori.io/oauth/applications>, redirect URL `http://127.0.0.1:42429/callback` | the same. The application has to be named `Teto`, the name the requests carry. The account has to be 24 hours old to create one |
| Hikka | <https://hikka.io/settings/applications/clients>, redirect URL `http://localhost:42429/callback` | the reference as client ID, the secret, then the browser |
| Annict | <https://annict.com/settings/apps>, a personal token that can write | the token |
| Bangumi | <https://next.bgm.tv/demo/access-token>, for 365 days at most | the token |

`state::accounts` holds what they share: the vault keys (`<service>.client_id`, `.client_secret`,
`.access_token`, `.refresh_token`), the sign-in and the renewal. `services::oauth` is the browser
part, and each service has its client in `crates/teto/src/services/`. The card and the prompt are
in `views/screens/settings/trackers.rs`. A token of aniSearch or Shikimori is renewed by itself; for the
others the user signs in again.

Bangumi's token does not say when it ends, so `upload.json` keeps the day it was saved
(`token_since`). From two weeks before its 365 days are over, its card says how many are left and a
notice is shown once a day (`Teto::check_tokens`). One made for less time ends unannounced: the
card then asks to sign in again.

## Lists

The rules are those of [sync.md](sync.md) and [upload.md](upload.md), queue, first-copy question and
switch included. In automatic mode a connected account is sent what is watched until its switch is
turned off. What a service has no place for is never sent, and never compared:

| | Score | Dates | Rewatches | "Rewatching" | Dates its entries |
|---|---|---|---|---|---|
| aniSearch | yes, the personal one | yes | yes | yes | no |
| Shikimori | whole points | no | yes | yes | yes |
| Annict | no | no | no | no | no |
| Hikka | whole points | yes | yes | no | yes |
| Bangumi | whole points | no | no | no | no |

- **Without the date of an entry**, nothing says which side changed last: progress still goes up. Another
  status there is replaced only when you changed it here by hand or watched more episodes here. Two
  different scores are left as they are, unless only one of them changed since the last comparison.
- **Without "Rewatching"**, an anime being watched again stays completed there. A sync does not take
  that for the end of the rewatch.
- **aniSearch** takes ten readings a minute, and a writing is followed by one: a long list goes slowly.
- **Bangumi** may count specials in the length of an anime, but tells them apart in its list of
  episodes. When it gives more episodes than the list here, its main episodes are counted, once per
  launch: as many as here, that is the length. Any other difference is left to the user, as on every
  service. The specials themselves are never marked.
- **Annict** keeps one record per episode, and each shows in the activity of the account. An anime
  completed at once only gets its status, and a gap of more than 25 episodes only its last one.
- **Hikka** replaces the whole entry at each writing, so what does not change is written back as read.

## How often they are asked

Every request of a service goes through one limiter, readings, writings and checks together:

| | Between two requests | In a minute | What the service allows |
|---|---|---|---|
| aniSearch | 3 s | 8 | 10 readings a minute |
| Annict | 1.5 s | 30 | not said |
| Hikka | 1 s | 40 | not said |
| Bangumi | 1 s | 40 | not said |
| Shikimori | 0.7 s | 60 | 5 a second, 90 a minute |

A refusal for too many requests stops them all for as long as the service says, two
minutes at most, or for one minute when it does not say. What waits to be sent waits the whole time. The
list of an account read less than two minutes ago is not read again, by hand or not
(`Watchlist::skipped`): the report says so. Signing out ends that wait.

## Which anime is which

An anime is only ever named by its MyAnimeList id, never by its title.

- **aniSearch, Shikimori and Hikka** answer to that id themselves.
- **Annict and Bangumi** number their anime their own way. Public tables say which is which
  (`services::crosswalk`): [arm](https://github.com/kawaiioverflow/arm) for Annict,
  [BangumiExtLinker](https://github.com/Rhilip/BangumiExtLinker) (CC BY 4.0) and Wikidata (CC0) for
  Bangumi. An id that two anime share, or that the tables disagree about, is left out: the anime is
  reported as not matched, and nothing is sent about it.
- aniSearch's number, for the link on Home, comes from BangumiExtLinker.

A table is downloaded whole, once something needs it and then weekly, into `cache/ids/`. The request
says nothing about the user or their list.

## On Home

The retained IDs of a detection end with the accounts that are signed in to. A site that numbers its
anime shows the number, the others their name. `state::elsewhere` looks them up once per anime; one that did not answer is
asked again after 30 minutes. None of them has a poster there.

## What was checked

On real accounts: the sign-in to aniSearch, Annict, Hikka and Bangumi, reading
their lists, and adding eight anime to aniSearch and Hikka and seven to Bangumi, which their APIs
then gave back as they were sent.

These follow the public documentation of each service, and were only tested against fake servers on
this computer:

- everything on Shikimori;
- writing to Annict;
- completing on Bangumi an anime it counts one more episode of;
- every removal.
