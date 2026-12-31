# The pages that browse the anime list

Home, **All**, **Studios**, **Genres**, **Recents** and **Search** show the local list
([watchlist.md](watchlist.md)) in other ways than "My list" does. The **Voice
actors** panel goes with them.

## Where the information comes from

| What | From | Network |
|---|---|---|
| Titles, episodes, scores, dates | the local list | none |
| Posters | the address the Anime Offline Database gives; the picture itself from the site that holds it, mostly MyAnimeList's image server | one download per picture drawn |
| Studios and genres | the Anime Offline Database's copy on this computer | none |
| Voice actors | AniList and Anime News Network, both public (`services::voices::cast_of`), in every language at once | only while the panel is open: up to 4 requests to AniList per anime, and Anime News Network as described [below](#where-the-voices-come-from) |
| The language of the episode | what is watched: its audio track, else its name or its page (below) | none |

**AniDB is never asked anything**, so it cannot ban anyone. It bans applications
that ask too much, and its API wants a registered application. The offline
database already holds AniDB's tags. It mixes them with the ones of MyAnimeList,
AniList, Kitsu, Anime-Planet and others, and does not say which site each comes
from: a genre shown here may not be AniDB's, and none has AniDB's weight.

An anime newer than the database's copy, or that it does not know, has no poster,
studio or genre. About four anime in ten have no studio in the database,
mostly the lesser known ones.

`data::details` reads all of that. The recognition does not need it, so it has a
file of its own, `details.tsv` beside `odb.json`. The file is made again when
`odb.json` is newer, and read line by line for the anime of the list only.

`domain::details` groups them. A studio is one however it is written
("white fox", "white fox co., ltd.", "studio pierrot", "pierrot"), and so is a
genre ("sci-fi", "sci fi"). Two words for one idea ("sci-fi", "science fiction")
stay two genres. The database has lower case only, so capitals are put back at the
start of words: "MAPPA" reads "Mappa".

## What each page shows

- **Home**: every anime of the list, whether or not a service has it, planned ones
  included, the latest watched first. A row has the poster, the title over the day
  it was last watched, and the episodes seen with a bar: green for the part seen,
  red for what is left. The bar stays grey when the number of episodes is unknown.
  It is a copy of the list, taken when the app opens and when the Home row is
  pressed, at most every 30 seconds (`Catalog::open_home`).
- **My list**: the poster before the title of each row, and nothing in its place without one.
- **All**: the anime of which something was watched, as posters, sorted by last
  watched, title, progress or score. **Studios** and **Genres** list the groups of
  those same anime, by number of anime or by name; a press opens the group's anime.
  These three follow the list at once.
- **Recents**: the episodes watched, the latest first, kept from one launch to the next. A row
  is one episode, or the few marked at once. "Clear" empties the page and nothing else.
- **Search** and the quick search: the anime of the list whose title holds every word typed, or
  that the offline database knows under a title that does, then the anime of that database that
  are not in the list, which "Add" puts in the form of a new anime, already filled in. No site is
  asked anything.
- A press on an anime opens its editor. A right click opens the menu of "My list",
  which can also show the voice actors.
- **Voice actors**: of what is watched now. Once nothing is, the panel is empty. The one
  chosen from a menu stays until something else is detected or the panel closes.

## The language of the voices

The panel shows the voices that are heard. The languages of the app and of the user never
count: only what is watched does. `domain::spoken` holds the rules.

**The language of the episode** is the first of these that says one:

1. the audio track that plays:

   | Source | What says it |
   |---|---|
   | Jellyfin | `PlayState.AudioStreamIndex`, in `NowPlayingItem.MediaStreams`: the session's answer that is read anyway; the only audio track when there is one |
   | mpv | `current-tracks/audio/lang` |
   | Kodi | `currentaudiostream` |
   | MPC-HC | `audiotrack` of `/variables.html` (MPC-BE does not have it) |
   | VLC, through its web interface | the only audio track of the file, when VLC is in English: with several, it does not say which one plays |

2. the tags of a name: the file, then the two folders above it, then the player's title; on a
   tracking site the page's title, then its address (never its domain), then its video's title;
   on Jellyfin the title of the series, then the episode's.

| Tags | Voices |
|---|---|
| VF, VFF, VFQ, VFI, TRUEFRENCH, "English Dub", "DUB (Portuguese)", GerDub, Dublado, Doblado, 吹替, 더빙, 国语… | that dub |
| VE, VI, DF (Spanish, Italian, German) | that dub, after the number of the episode only: before it, "VI" is a season |
| FRENCH, GERMAN, ITA, Castellano, Latino, Hindi, JPN | that language, where it is surely a tag |
| VOSTFR, VOSTA, SUBFRENCH, Sub, Subbed, "Eng Sub", RAW, VO | the original ones |
| "Dub" alone | English, unless another word is of another language ("Folge 5 Dub") |
| MULTI, "Dual Audio", "Sub/Dub", or two tags that disagree | nothing |
| "English", "Spanish", "Chinese"… alone | nothing: they name the subtitles as often |

Only whole words count, and never those of the anime's title or of the site's name. A tag that is
an ordinary word too ("French", "Raw") counts only beside a mark of a release ("1080p") or when it
fills a whole part of the name: "Show - 05 - The French Teacher" says nothing. Nothing of
this changes what an episode is recognized as.

**The original language** is the one of the country AniList gives for the anime
(`countryOfOrigin`): Japanese for JP, Chinese for CN and TW, Korean for KR… Japanese when it
gives none. No title is known to the app.

**What is shown**: the language of the episode, else the original one, as for an anime that is not
the one detected. **Two languages are offered at most**: the original one, and the one watched when it is another.
When nothing says what is watched, the original one is alone. A choice holds until another anime or another language is
detected. When nobody is known in the language of the episode, the original voices are
shown and a line says so.

## Where the voices come from

Two public sources, asked together, once per anime, while the panel is open (`services::voices`):

| | Anime News Network | AniList |
|---|---|---|
| Gives | the casts of the dubs, French ones included | the original language, the portraits, which characters matter most |
| By | the number the offline database has for it, else its names (below) | the AniList id, else the MyAnimeList one |
| Kept | a week on the disk (`cache/casts`), a day when it does not have the anime | until the app closes |

`Cast::with_dubs` makes one cast of both. In a language both have, Anime News Network's actors come first, with
AniList's portraits, and those only AniList names are added. Names are compared without accents, long
vowels or the order of their words ("Yūko Ōtani", "Ootani Yuuko"). Without Anime News Network,
AniList's voices are shown; without AniList nothing says which language is the original one, so the panel offers to try again.

**Anime News Network** ([its API](https://www.animenewsnetwork.com/encyclopedia/api.php)) asks to be named with a
link to the page of the anime: the button above the names. It also asks for one request a second at
most, and for answers to be kept a week. Nothing of the user is sent: the number or the names of the anime alone.
About 60 % of the series since 2010 have their number in the offline database. For the others, up to twenty
of their names in Latin letters, with and without their subtitle, are searched in one request, and an answer is taken only when one
anime alone has one of these names, the same year, and is a film or not as it should
(`services::ann::only`).

AniList's filter `voiceActors(language: …)` has no Chinese, though the voices are there: the
query asks for all of them and sorts them by `languageV2`, checked on a Chinese
anime. That is the main language of the *person*, so someone who dubs in two is only in one.

The language stays on this computer: it is not a part of what a session watched together or the
Discord status can read (`Seen::spoken`, beside `Seen::now`).

The API gives the main roles only: it had 8 French voices for an anime whose page lists
about 25. The page is not read, since the API is the way in the site offers: **More**, under the names, opens it
(or the cast on MyAnimeList when the site does not have the anime). A character is
the same one under any of the names AniList gives it, so the lead comes first even when the dubs call them otherwise.

## Going on with an anime

Each row of "My anime" on Home says what the anime was watched on last (a site, Jellyfin or a player),
and begins with a play button when the episode can be opened there now. The room of the button stays
empty otherwise, and for an anime that was not watched since this exists.

**Which episode** (`domain::resume::Left::wanted`): the one left in the middle, from where it was left; else the
first one after what was seen, here or on a service. Nothing after the last one, nor after a film.

| Watched on | What the button does | It is there when |
|---|---|---|
| A tracking site | opens the page in the browser it was in on Windows, in the default one elsewhere: the address with the number of the episode. Once you press play in the page, the media controls take it to where it was left, for 5 minutes | the address says where the number is; whether the site has the next episode is not known |
| Jellyfin | plays on the device it was on, or opens the item on the server's own page when that device is off | the server answers and has the episode |
| A file in a player | starts that player on the file, or on the file of the next episode in the same folder; mpv, VLC, MPC and PotPlayer are told where to start | the file and the program are there |
| An address in a player | the same with the address, when the player says it (mpv, VLC and MPC, through their own interface) | the program is there, and the address says the number for another episode |

An episode is noted once it played for 15 seconds, and how far it is, every minute (`state::Resumes`).
What can be opened is looked for again every minute, off the UI thread. An application of the Windows Store and Kodi cannot
be started with a video. **Pages, files and addresses are private, and an address may hold a key**: they are kept in the vault
(`data::resume`, encrypted), never logged, and never shared in a session. Removing an anime from the
list forgets where it was left. The Jellyfin part was only tried on a stand-in server.

## When an anime was last watched

`viewings` in the list's database holds the time of the last episode of each entry.
It moves when the progress or the rewatches grow, whoever made them grow, and never
for a score, a status or a note. An entry from before that table has its end date,
or else its last change, which may be later than the last episode.

`recents`, beside it, holds the episodes themselves: a row each time the progress grows, whoever
made it grow, with the first and the last episode it covers. An anime added with an end date
writes none. Lowering the progress takes back the rows above it, unless the anime is being watched
again, and removing the anime removes its rows. The page shows the latest 1,000. A list from
before that table starts with the last episode `viewings` knows of each anime.

## Code

| File | Job |
|---|---|
| `teto::domain::details` | Studios and genres, and their grouping |
| `teto::data::details` | The `details.tsv` file |
| `state::Catalog` | The anime with their details, for every page above |
| `teto::domain::spoken` | The languages, and the one a name or a track says |
| `teto::services::{voices,ann}`, `teto::domain::cast`, `teto::data::casts` | The two sources, one cast of both, and what is kept of it |
| `state::Voices` | The voice actors, asked only while the panel is open, and the language to show |
| `state::Finder`, `views::shared::found` | What a typed title may be, and its card |
| `views::screens::{history,search}`, `views::shared::powerbar` | Recents, Search and the quick search |
| `views::screens::anime` | All, Studios, Genres and the page of one of them |
| `views::shared::anime` | The row, the poster and the bar |
| `teto::domain::resume`, `teto::data::resume`, `teto::platform::launch`, `state::Resumes` | Where an anime was left, and what opens it again |
| `views::chrome::voices` | The panel |
