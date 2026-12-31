# Nautiljon: reading and changing the list without an API

> **Status: tried on the real site with one anime.** The pages were
> first read and changed by hand (see
> [The write test](#the-write-test)), and the code was written against pages of the
> same structure with invented content. This code then found an anime by its title,
> added it, moved it on, dated it and finished it on a real list
> ([the app's own trial](#the-apps-own-trial)). The app then sent an anime
> there by itself, from its queue.

Nautiljon has no public API. The app reads its pages and makes the requests they
make when someone clicks, which the site can change or refuse without notice.
Everything known about these pages is in one module,
[`services/nautiljon/list.rs`](../crates/teto/src/services/nautiljon/list.rs).
The [official way in](#the-official-way-in) is better for a first, large copy.

## What it does

The switch on Nautiljon's card (Settings → Anime tracking services) is **off by default** and
asks before it turns on. It covers both reading and sending: while it is off,
the site's list is not asked for anything.

- **Sending.** The first episode adds the anime as "En cours" with its start
  date, each episode moves it forward, and the last one makes it "Terminé" with
  its end date. "En pause" and "Abandonné" are only given to an anime being
  added.
- **Reading.** A sync reads the whole list and merges it into the local one.

The rules are in `domain::upload::undated`:

- Nautiljon does not say when an entry was changed. A status or a date that is
  different there is therefore **left alone** and reported as kept. Dates are only
  filled in where there is none, and a partial date ("2026", "01/2026") counts as
  one the user wrote.
- Progress never goes down, and a finished anime never moves.
- "Terminé" waits until the site says the anime has finished airing.
- An episode is refused when both sides know how many there are and do not agree:
  a sequel may be numbered after the season before it.
- Scores, comments, tags and priority are never changed, and
  a planned anime or one with no episode seen is not sent.
- **Rewatches** are the "Visionnages" of the form, which counts the first viewing too: 2 there is one
  rewatch here. The site has no status for a rewatch that goes on: the anime stays "Terminé"
  meanwhile, and gains a viewing once it is seen to the end again. The count never goes down. The
  list does not show it, only the form does: a sync does not compare it, and it is told when the
  anime changes here.
- Reading brings a date only where the local entry has none, and never adds what
  was removed here.

## Finding the anime

Never by a title that looks alike. In order:

1. the page saved in the entry;
2. the page the user gave or confirmed on a detection of the same MyAnimeList or
   AniList id (`detection_cases.json`), the latest first;
3. the site's quick search, only when one title is **equal** to a title of the
   offline database once normalised, the year and the format are the same, the
   number of episodes does not say otherwise, and exactly one page fits.

Anything else stops that anime with a message asking for the address of its page,
which the entry's editor in My list takes. A page that was found is saved in the
entry, without making the entry newer. No title or id is written in the code.

In the other direction, a line of the site's list is matched to a local entry by
its page, then by rules 2 and 3 against the offline database. The lines that
match nothing for sure are listed as "Not recognized" and left alone.

## Showing the page of a detection

Home links a detection to its page and shows its poster. Nothing is written with that
page, so a close title can do when none is equal. The rules are in
[`domain::page`](../crates/teto/src/domain/page.rs):

1. Type the name of the family: the main title without its subtitle, its brackets and
   its season, part or movie number. The site finds the exact text typed inside any
   title of a page, so a word too many finds nothing. Then, only if no page fits, do the
   same with the name the source gave and the other titles. Three searches at most.
   When the site only shows its first 20 results, the subtitle is typed next.
2. Take the page with one of the anime's titles and the same year. For the main title
   the year may be one apart, or missing when the format is the same. "2nd Season",
   "Season 2", "Part 2" and "II" are the same title.
3. Else, among the pages of the same format and year, take the closest title. It is
   refused when it is not close enough, when it ends with a number the other does not
   have, on a tie, or when some results were not shown. ONA counts as a series or a
   special, and an OVA and a special as each other.

The session is checked first and the page found is read for its poster: about three
requests for one anime, once per launch.

The rules were measured once on the site's answers (170 searches) for 248 anime. None gets the page of another, and 4 pages the site has are
missed.

| Anime | Right page | No page, rightly | Missed | Wrong |
|---|---|---|---|---|
| 27 checked by hand | 27 | 0 | 0 | 0 |
| 121 others of the same families | 117 | 0 | 4 | 0 |
| 100 drawn at random | 89 | 11 | 0 | 0 |

The 100 were searched before the last rules were written. The rules then gave 84 right
pages, 2 wrong ones and none for 14, 4 of which the site had. The fixes that came from
them are general, but their final score was not measured on new anime. JoJo's Bizarre
Adventure, except Steel Ball Run, and Gintama, except its last season, were never
searched.

## One anime, step by step

1. Read the list page, and the gear's form when the anime is there.
2. Decide what to change from what was just read. Nothing to change: stop here.
3. Add it if it is absent, and read the list and the form again.
4. Fill in the missing dates (before "Terminé", so an action cut in between
   still shows as unfinished).
5. Send the episodes and the status in one request.
6. Read the list and the form again and compare, the user's comment, tags and
   priority included.

The action is retried **as a whole**: a new try reads first and does only what is
left. A test cuts it after every single request and checks that the next try ends
in the same place.

A page, a field, a value or an answer that is not exactly what is expected stops
the action before anything is written. The form replaces every field, so each one
is sent back as it was read, and an unknown one refuses the form.

## Removing an anime

Only when the user ticks Nautiljon while removing an anime from My list, with its switch on.
The anime is the one of its page, saved in the entry or given by the user: the site is never
searched for something to delete. The list and the gear's form are read, the link that removes
that very line is followed (`del=`, in [Writing](#writing-as-the-pages-scripts-do-it)), and the
list is read again: the line has to be gone.

**The key is only taken from what removes the line**: the bin of that line,
`colSupprime(<line>,'<h>',1)`, as the list page writes it, or the address the bin asks for.
One key is never used for another action. The first version only knew that address, which the page does not write,
so every removal stopped there and paused the service. If the page has
neither, nothing is asked, the service pauses, and the report says to remove the anime on the site.

## Pace

The site publishes no limit. Its own scripts say "too many actions in a short
time: try again in a minute" for a `429`, so the pace stays well below what a
person clicking would do.

| | Default | Range | Why |
|---|---|---|---|
| Between two requests of one anime | 5 s, drawn from 3 to 9 s | 3–30 s | How long a person takes between two clicks. The write test left 35 s and more, so this is not proven |
| Between two anime | 2 min, drawn from 1 min 40 to 2 min 20 | 1–60 min | An episode lasts longer than that, so one watched is sent long before the next |
| Anime per hour | 12 | 1–30 | A backlog never becomes a burst |
| After reading the list | as between two requests | | No anime was touched: what the list lacks follows it at once |
| After the app opens | nothing more than what was left of the wait | | The end of a wait is kept in the database, so opening the app over and over asks nothing more |
| Reading the whole list again | 12 h on its own, 15 min when asked | fixed | Two requests, and little changes there that did not happen here |
| Every request, posters included | 1 s apart, 20 a minute | fixed | The last guard |

The first three are changed from the sliders on Nautiljon's card
(`upload.json`, `pace`), and values written by hand in the file are brought back
within the ranges. The wait between two anime was 3 minutes at first: a file that
still says so, and that nobody changed since (`pace_chosen`), is read as 2. The
visits of the last hour are kept in `watchlist.db`, so a restart does not reset the
cap, and time spent closed gives no right to more.

The app used to wait as long as between two anime each time it opened, and again
after it read the list. Opened for a few minutes at a time, it never sent anything.

A change to an anime that already waits is merged into its one row of the queue.

## When it stops

| Sign | What happens |
|---|---|
| Cloudflare challenge, `403`, `429`, another refusal, `5xx`, sent to sign in, unexpected page or answer, a result that differs from what was sent | **Paused** at once, kept in the database, one message, nothing asked until **Resume** |
| Expired session | One new sign-in per launch, then paused |
| No network, no answer | Tried again after 30 s, doubling to 15 minutes without a network and to an hour without an answer, 8 times at most (being offline does not count). The pace above still applies |
| `204`, a newer change was made there | Read again later, never taken for a success |
| Its page is not known, two lengths, planned in another list there | That anime waits for the user, the others go on |

After a `403`, a `429` or a challenge the poster lookups stop too, until Resume or
the next launch. An unexpected answer about one anime also sets that anime aside,
so Resume goes on with the others.

The card says in how many minutes the next anime leaves. The report (the button on the
card) shows what is being sent, what waits and why (the wait between two anime, the cap
of the hour, a try to come, the offline database), about how long is left, what is left
as it is there (a different status or date, a planned anime, one with no id), and
**Pause**, **Resume**, **Try again**, **Skip** and **Clear**. They work
the same for MyAnimeList and AniList ([upload.md](upload.md#the-queue)).

## Privacy

The user name, password and cookies stay in the vault. No token, cookie, address
with the user name or page content is logged, and no type of the module shows them
in its `Debug`. Titles are logged at debug level only.

# How the pages work

What follows was read on the site. Placeholders: `<user>` is the signed-in name,
`<id>` the anime's Nautiljon number, `<line>` the number of its line in the list,
`<h>` a token.

## Reading

| Request | Gives |
|---|---|
| `GET /membre/vu,<user>,anime.html` | The list, with everything needed to change it |
| `GET /membre/vu,<user>,anime.html?export=1` | The site's own export: CSV, UTF-8 with a BOM, `;` between fields. Titles, status, episodes, both dates, score, tags and the entry's page, **but no id** |
| `GET /inc/ajax/collection_statut.php?show&id=<line>&h=<h>` | The gear's form: dates, viewings, priority, comment, tags |
| `GET /inc/ajax/collection_ajout_rapide.php?s=anime&ligne=<id>` | One anime **by its id**: its page, and either the links that add it or "Dans votre animethèque" and its status |
| `GET /inc/ajax/collection_ajout_rapide.php?s=anime&kw=<text>` | The same rows for a search. Empty without the dot of "Dr. Stone": titles are only a way to find an id |

One line of the list page:

- `div#elt_col_<line>.elt[data-st="1..4"]`: the line and its status, **1**
  En cours, **2** Terminé, **3** En pause, **4** Abandonné;
- `a[data-carte="anime:<id>"]`: the id and the page's address;
- `span#ep_<id>`: episodes watched;
- `animeEp('more','ep_<id>','vu',<id>,'<h>',<airing>,<total>,<unknown>)`: the
  token for episodes and status; `airing` 2 is finished and 1 is on air, `total`
  the number of episodes, `unknown` 1 when the total is not known;
- `collection_statut.php?show&id=<line>&h=<h>`: another token, for the gear;
- `colSupprime(<line>,'<h>',1)`: the bin, with a token of its own.

Tokens are 64 hexadecimal digits, one per anime and purpose. They were the same
on two loads ten minutes apart. How long they last is unknown, so they are read
again before each change and never stored.

## Writing, as the page's scripts do it

All with the session's cookies, `X-Requested-With: XMLHttpRequest` and the list
page as `Referer`.

| Action | Request |
|---|---|
| Add, being watched | `GET /inc/ajax/collection_add.php?s=anime&e=<id>&h=<h>&t=vu&a=1&statut=1`, taken as is from the row of `ligne=<id>` |
| Episodes **and** status | `GET /inc/ajax/collection_statut.php?a=nb_ep&s=anime&e=<id>&c=vu&h=<h>&nb=<n>&t=<status>&q=<time>` |
| Status alone | the same address with `a=statut` and no `nb` |
| Dates | `POST /inc/ajax/collection_statut.php`, the gear's whole form: `colParams=1`, `s`, `t=vu`, `e=<id>`, `h`, `d` and `d2` (`dd/mm/yyyy`, or only `mm/yyyy` or `yyyy`), `nb_vu`, `prio`, `commentaire`, `commentaire_prive`, `tags` |
| Remove, what `colSupprime` asks | `GET /inc/ajax/collection_add.php?del=<line>&h=<h>`; the site can put it back with `?remet=` |

- Episodes and status go in **one** request, so they cannot be half done.
- `q` is a time in milliseconds. A write older than the last one is ignored with
  `204`, so a late repeat cannot undo a newer change.
- The form of the dates replaces every field: each one has to be sent back as it
  was read, or the user's comment and tags would be lost.
- Limits of the page: from 1 to the total; "Terminé" only once the anime has
  finished airing.

**Answers.** Episodes: `2xx` and the new count. Dates: `2xx` and a text holding
`&#xe063;` (or that character). A refusal is another status, and the reason is
readable only with the header `X-Ajax-Message`. `429` is "too many actions in a
short time: try again in a minute". Cloudflare says `403` with
`cf-mitigated: challenge`.

## What changed on the site since an earlier program

- Adding went through `collection_gestion_add.php` then a `POST`; the page now
  has `collection_add.php`.
- The status is now sent with the episodes, and `q` is new.
- The form of the dates asks for `e` and has `commentaire_prive`; dates were
  `date_achat<id>` and `date2<id>`.

## The write test

Five writes, 35 seconds or more apart, the list and the form read after each one.
The other entries were compared each time and never changed; the list ended as it
began.

| Write | Answer | What the list then said |
|---|---|---|
| Add, being watched | `200`, a panel of HTML | En cours, **1 episode**, no date |
| `nb=2&t=1` | `200`, `2` | En cours, 2 episodes, no date |
| The form with `d` and `d2` | `200`, `&#xe063;` and "Mise à jour effectuée" | both dates, the other fields as they were |
| `nb=24&t=2`, the last one | `200`, `24` | Terminé, 24 episodes, **the dates left alone** |
| Remove | `200`, nothing | the line is gone |

So the site fills in no date by itself with these requests, adding counts the
first episode, and dates already there survive the end of the anime. The form's
token still worked after four minutes and three writes.

## The app's own trial

Once, with its owner's agreement, `Writer` and `services::upload::send` ran on
a real list with one anime that was not in it, 36 s or more between two requests.
Every step was read back by the code itself, and answered as expected.

| Step | Requests | What the list then said |
|---|---|---|
| Found by its title in the quick search, added, dated | 9 | En cours, 1 episode, the start |
| One more episode | 5 | 2 episodes |
| Finished, with its end | 6 | Terminé, 24 episodes, both dates |

The anime was then removed by hand, and the other entries were as before. The session was still open: no sign-in was needed.

## Unverified

- Removing an anime and adding a viewing with the app's own code: tried on a stand-in of the site only.
- Whether the site adds a viewing by itself when an anime is ended.
- A long queue on the real site, with the wait of 2 minutes and the cap of the hour.
- Where the limit behind `429` stands, and what a refusal looks like: none came.
  The pace is a careful guess.
- A list long enough to be shown in several parts (`.collection_suite`). The app
  then changes only what the first part shows, and does not merge the list.
- An anime planned in the site's other list, which the app leaves alone.
- An anime on air or whose length is unknown, and a film.
- A comment, tags or a priority sent back by the form: the test had none.
- How long a token lasts.
- Whether adding, finishing or removing shows on the user's public profile.
- What the terms of use say about it: their page answers `403` to the app's
  reader.

## The official way in

`/watashi/import.php` takes a **MyAnimeList XML file** or an **AniList user
name**, and shows what it will add before saving anything. My list exports in
MyAnimeList's format. For a first, large copy this is safer than hundreds of
simulated clicks, and it is what the site offers for it. The app says so before
the switch turns on.
