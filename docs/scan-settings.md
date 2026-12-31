# Scan settings: how often, and what counts as watched

Three values decide how a source is scanned:

| Setting | Range | Default | Meaning |
|---|---|---|---|
| Check every | 2–60 s | 5 s | rest between two readings of the source |
| Watched at | 0–100 % | 80 % | share of the episode to watch; 0 turns it off |
| Watched for at least | 0–240 min | 10 min | time to watch; 0 turns it off |

**A tracking site counts by the percentage alone** when its page says how far its video
is. When it does not, 5 minutes with the page playing are enough. The percentage and the
interval are the global ones. A site's own values, set on its card, still come first: with a
time of its own, both the percentage and that time are asked for.

## Where they are

- **Settings → General → Detection** holds the global values.
- **The sliders button on a source's card** (Settings → Anime tracking services) opens that
  source's own panel. Each row says "Global value" or "Own value"; stepping a
  value makes it the source's own, and the arrow beside it gives the global
  one back. For the time of a site it says "Default for sites" instead. The button is tinted while the source has values of its own.

Only sources that *detect* have the button: Jellyfin, the media players and each tracking site.
MyAnimeList, AniList and Nautiljon hold lists and detect nothing, so there is
nothing to scan there.

Both places use the same rows (`− value +`, `rows::Stepper`), and a change
applies at once, like every other setting.

## The rule

An episode counts when **every** criterion that is on, and that can be
measured, is met (`ScanValues::counts`, `crates/teto/src/domain/scan.rs`):

- the percentage needs a progress, which Jellyfin gives and a web page gives
  only when it publishes its video to the system;
- the time is always measurable: the position in the episode, or the time it
  was seen playing this session, whichever is longer. It never asks for more
  than 90 % of the episode, so a three-minute episode can count;
- a tracking site without a time of its own only looks at the time when there is no
  progress (`ScanValues::percent_first`);
- if a criterion is on but nothing can be measured, the episode does not
  count; with both off, it counts at once.

The time spent paused does not add up, nor does a gap longer than three
readings (the computer was asleep). Once an episode counts, it keeps counting
for the session. On a tracking site, time adds up while the browser makes sound
(or the page says it plays); a silent page adds nothing.

**Why "every" and not "either".** Counting an episode when *either*
criterion is met would, with 10 minutes, mark a two-hour film as watched after ten minutes. Since what counts is meant to feed the
lists, the safer reading was chosen.

Home shows the result as "Counts as watched". It moves the local list forward
([watchlist.md](watchlist.md)), and is sent to the accounts you connected,
unless you turned that off ([upload.md](upload.md)). Nautiljon is off until you turn it on.

## What a poll costs

Recognizing an episode compares its title with every title of the offline
database, 0.1 to 0.2 s of one core. It is done once per episode: the result is
kept (`state::sources::Known`) until the title, the season, the episode, the
database or a correction changes. Before that it was done at each poll, and
without optimization: 3 to 5 s of a full core every 5 s. `teto` and `state` are
now optimized in development builds too (`Cargo.toml`).

## Files

`<config>/teto/teto/config/scan.json`: `defaults`, `jellyfin`, `players`, `sites` (by site
id) and `list_by_hand`, when episodes do not move the list by themselves; only what a source sets for itself is written. Values
out of range are brought back into it when read. `jellyfin.json` keeps its
three old fields, which are no longer read once `scan.json` exists; before
that, any of them someone had changed becomes Jellyfin's own value.

`require_anime_tag`, the last threshold of `jellyfin.json`, still has no
setting: it is a filter the app always forces on, so that nothing but anime is
detected.
