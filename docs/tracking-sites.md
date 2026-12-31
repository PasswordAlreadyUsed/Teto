# Tracking sites: detecting anime watched in a browser

A tracking site is a site the user adds in Settings → Anime tracking services with the `+`
card: a name, an address, and a list of extraction rules. Nothing about any
site is built in. Any number of sites can be added, edited, paused (the
card's switch) and removed.

## The rules

A rule is a regular expression with **named groups**:

| Group | Required | Meaning |
|---|---|---|
| `title` | yes | the anime's title |
| `season` | no | a number; left to the recognizer when absent |
| `episode` | no | a number; without it the viewing is taken for a movie |

Each rule reads either the **window title** (without the browser's name) or
the **page address**. Rules are tried in order and the first that finds a
title wins; the others are not consulted. Matching ignores case. In a rule on
the address, `%XX` sequences are decoded and `-`, `_`, `+` in the title become
spaces.

A rule is checked when the site is saved and as soon as a sample is typed: an
invalid expression, a missing `title` group or an oversized rule is reported
under that rule. "Try the rules" runs the unsaved rules on a pasted window
title or address (a text shaped like an address goes to the address rules).
The engine is the `regex` crate: linear time, bounded size, no look-around or
back-references.

Code: `crates/teto/src/domain/site.rs` (rules, addresses, tests),
`crates/teto/src/data/sites.rs` (the file), `crates/state/src/sources.rs`
(`read_site`, `try_rules`, `Viewings`),
`crates/views/src/screens/settings/sites.rs` (cards and prompt).

## How a page is found

No extension, script, proxy, certificate or debug mode: the browser is read
from outside, through public interfaces of the desktop. Nothing looks at the
desktop until one site is enabled. A scan runs on a thread of its own every
5 seconds, unless you change it ([scan-settings.md](scan-settings.md)).

A window belongs to a site when its address is on the site's domain (or a
subdomain, and under the site's path if one was given). When no address can be
read, its title has to contain the site's name or domain as a whole word. A
readable address always outranks the title.

What is found goes through the same recognizer, saved corrections and page
lookups as a Jellyfin viewing, and shows in Detection and in the session
history with its source. When several viewings are live, a playing one is
shown before one whose state is unknown, before a paused one.

The page's title and address may also say which voices are heard ("VF", "VOSTFR"): see
[anime-pages.md](anime-pages.md#the-language-of-the-voices). It needs no rule.

### Windows (`platform/browsers/windows.rs`)

| What | How |
|---|---|
| Window titles | `EnumWindows` |
| Which windows are browsers | the browsers registered in Windows (`Clients\StartMenuInternet`); an unregistered one only if it uses a Chromium or Firefox window class **and** an address was read |
| Address | UI Automation, the interface of screen readers; the search stops at the page's own content and never enters it |
| Playing | the browser makes sound (the audio mixer, on every output); a quiet scene of up to 30 s still counts as playing |
| Paused, position, duration | the system's media sessions, the ones behind the media keys, when the page publishes its video there |

**In short: a page on your site, in a browser that makes sound, is being
watched.** The page's own media session outranks the sound when there is one: a
video it says is paused is paused, whatever else is heard.

Measured with Edge and Firefox on Windows 11, one local test
page playing audio: title, address, playing state, position and duration were
all read. In Edge, a page making sound with no media session was seen as
playing, and a silent page as silent. About 200–300 ms for the first scan, 30–80 ms for the next ones.

### Linux and FreeBSD (`platform/browsers/linux.rs`, `atspi.rs`, `tree.rs`)

| What | How |
|---|---|
| The page in front of each browser window, its title and its address | AT-SPI, the interface of screen readers, on X11 and Wayland alike |
| Playing, paused, position, duration | the media players browsers publish on D-Bus (MPRIS) |
| Window titles, for a browser that AT-SPI says nothing of | X11 |

Sound alone does not count there, since nothing tells which window makes it.

**A browser has to be started after accessibility is on.** The app asks the desktop for it
(`org.a11y.Status.IsEnabled`) once a site is turned on. Chrome, Brave and the others of
their family look only when they start: **close the browser completely and open it again
once**. Settings says so while no page can be read.

The rules were tested against a stand-in browser. The app was used on a Linux desktop and
works, but **not every browser was tried there**.

### macOS

Not supported: the site's card says that browser windows can't be read.

## Controlling a page

The player bar, and a session watched together, act on the page of a site the user added,
and on no other. Still no extension.

| What | Windows | Linux and FreeBSD |
|---|---|---|
| Pause, resume, jump | the media sessions of the system | MPRIS on D-Bus; Firefox takes jumps since version 131 |
| Next or previous episode | the address bar, through UI Automation, in the same tab; when the bar refuses it, a new tab of the same browser, and the old one is closed | the address bar, through AT-SPI, in the same tab; when the browser does not let it, a new tab, and the one left behind is paused |

**Nothing is ever pressed in a page.** Its video goes through the media controls of the system
alone, which every browser has, so what works on one player works on all. The app used to
press the play and full screen buttons of the new episode's player and to choose the same player
again. The presses opened advertisements that left some players stuck, and a player that checks for a
human did not like them, so all of it was removed. **So a new episode starts by itself only
if its page does.** Otherwise press play in the page once: the bar takes over from there.

**The right page.** A page is told something only when its window's title matches the
video's (word for word, a file's extension left out), nothing else the browsers publish does, the video does not name another
browser, and the browser still plays that very title when the order arrives. Otherwise
the buttons are off.

**The episode beside** is the same address with another number: the one an address rule
reads as `episode`, else the last number of the address that is the episode read in the
title (`…-02-vf/` gives `…-03-vf/`). `CompiledSite::beside` does it. The app writes it in
the address bar and picks the suggestion that leads to that very address
(`Controls::go`). Chrome suggests nothing until its bar has the focus: the bar then takes
it, and the window that was in front gets it back. When nothing is suggested even so, Enter is sent
to that window, once the bar has the keyboard and holds that very address and nothing else. It gives up when
another tab is in front or when something is being typed in the bar. A bar that refuses to be
written, as Opera's does more often than not, leaves one way: the browser is asked to open the
address, as a link pressed in another program does, and the tab left behind is closed
(`Controls::open`). In full screen there is no bar: that
window alone is sent Escape first, and is put in front for it when it does not listen
behind the others, as Chrome. The page is not checked: a site that lacks the episode
shows its own error.

When the address does not say where the episode beside is, its button is off, and says so.

**A page whose video is not started.** The system knows nothing of a video before it plays, and Chrome
publishes one video at a time: in a tab in front whose own is paused, it may be another's. The bar then shows the
page where its video was last seen, paused. The episode can be changed, but not played: that is done
in the page. Nobody follows it in a session until it plays. What the browser said of a video
before a new page was opened is ignored: Firefox can go on saying that the last one plays.

**When an episode counts.** At the percentage of Settings → Detection (80 % by default) when
the page's video says where it is, however long the page was open. Without that, after 5
minutes. A jump past the percentage counts, as it does in a media player.

**An advertisement.** A video under a minute, or less than half as
long as the longest one seen on that page, is taken for an advertisement and ignored.

Measured on Windows 11, on a local page: Firefox 162, Edge and Chrome 159
paused, resumed and jumped in about 40 ms, and changed episode in the same tab.
On a real site, in Chrome, Firefox and Opera GX: the length and the place read, then pause,
resume, a jump to the middle and the next episode, all from the player bar; in Chrome the previous episode from full
screen too. The new episode had to be started in its page each time, since that site's do not start alone. Opera GX's bar
refused to be written: the episode came in a new tab and the old one was closed.
The app was used on a Linux desktop, but **these trials were not made there**.

## Limits

- **One tab per window.** A window's title and address are those of the tab in
  front. A video playing in a *background tab* has no address: it is found
  only through its media session, and only if its title names the site.
- **Minimized windows.** Titles are still read. Edge still gave its address
  while minimized; Firefox did not. The last address read is kept as long as
  the window's title has not changed.
- **The sound is the whole browser's.** Windows does not split it by window or
  tab: music in another tab of the same browser makes an open page of your site
  count as playing, unless the page says its video is paused.
- **A muted video** (or a muted tab) makes no sound, so it does not count,
  unless its media session says it plays.
- **No media session, no progress.** Only the watched time can then make the
  episode count, never the percentage.
- **Media titles.** A video is matched to its window by title. A site that
  publishes a media title unrelated to the page's title loses the state and
  the progress.
- **Private windows** are windows like any other to these interfaces, so a
  page on one of your sites is detected there too. Browsers may hide its
  media title. Pause the site to avoid it. Not tested.
- **Accessibility.** Reading the address uses the browser's accessibility
  interface, which some browsers only start on demand and which can cost them
  some memory.
- **While typing** in the address bar, its text is not the page's address: the
  page may be missed for a scan.

## Privacy

Titles and addresses of the other windows are compared in memory and dropped.
They are never logged or stored. `tracking_sites.json` holds only what the
user typed.
