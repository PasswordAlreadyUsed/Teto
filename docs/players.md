# Media players

Teto can tell which video is open in a media player on this computer, and
pause, resume and move the player when it allows it, so that an episode counts as
watched and people can watch together with their own players.

- `teto_core::platform::players` finds the players and passes them orders
  (`PlayerScanner::scan`, `PlayerScanner::order`).
- `teto_core::domain::file_name` reads a series, a season and an episode from a
  file name.

Nothing is installed in a player, and nothing leaves the computer: every way of
speaking to a player is a named pipe, a Unix socket, 127.0.0.1, a window message
or the session's D-Bus. A path or a title is never written to a log.

## Which players are found

The list is anisthesia's, the library Taiga uses
(<https://github.com/erengy/anisthesia>, MIT, Eren Okka), copied unchanged in
`crates/teto/src/platform/players/data/`. Its web browsers are skipped:
[tracking-sites.md](tracking-sites.md) covers them. To follow a new version of
the list, replace the file; `list.rs` has a test that counts the players.

| | Windows | Linux, FreeBSD |
| --- | --- | --- |
| Which players | a window whose class **and** program are in the list | MPRIS players; processes whose program is in the list |
| What plays | the video the process holds open, then the window's title | the address the player publishes, then the video held open (`/proc`), then the title (X11) |
| State, position, length | the player itself, else the media sessions | the player itself, else MPRIS |
| Sound | the audio mixer, by process | not known |

An MPRIS player outside the list is kept only when it plays a video *file*, since
music players are there too. Browsers are left out.

Only files with a video extension count. A player that holds two videos open (a
playlist that loads ahead) plays the one its title names; when the title does not
tell, only the title is given and no file is guessed.

## How each player is controlled

`OpenVideo::control` says what works now. `OpenVideo::offers` says that the player
has a better way of its own which is off.

| Player | Way | What the user has to do |
| --- | --- | --- |
| mpv, mpv.net | JSON IPC | one line in `mpv.conf` (below), then restart mpv |
| VLC on Windows | web interface, port 8080 | turn on *Web* under *Main interfaces* and give it a password |
| VLC on Linux | MPRIS | nothing: Settings asks for no password there |
| MPC-HC, MPC-BE | web interface, port 13579 | *Options → Web Interface → Listen on port* |
| Kodi | JSON-RPC, TCP port 9090 | *Settings → Services → Control → Allow remote control from applications on this system* |
| PotPlayer | window messages | nothing |
| any other on Windows | media sessions | nothing, if the player publishes one |
| any other on Linux | MPRIS | nothing, if the player publishes itself |

A player with none of these is still detected: it is only read.

Before anything is sent:

- the process found by the scan must still run the same program;
- the pipe, the socket or the port must belong to **that process**. Another
  program that waits on the same name or port gets nothing, VLC's password
  included;
- the pipe is opened so that its server cannot act in the user's name
  (`SECURITY_IDENTIFICATION`);
- the player must be able to do it now. "Next" and "previous" go through the playlist.
  Where it ends, mpv and VLC are given the file of the episode beside this one in **its
  folder** (`file_name::beside`: the same title and season, one episode more or less), and
  the order is refused when there is none. A video streamed from an address has no
  folder to look in, and a jump stops one second before the end, since going
  past it opens the next file.

Nothing else can be asked: the orders are pause, resume, go to a position, next
and previous. Every exchange has a time limit, on threads of their own, so a
frozen player holds neither the interface nor the other detections.

### mpv.conf

`OpenVideo::mpv_conf()` gives the `MpvConf` of a running mpv, and
`MpvConf::locate` the one of an mpv that does not run.

- `status` reads only. `Missing` holds the file and the exact line to show the
  user:

  ```
  input-ipc-server=\\.\pipe\teto-mpv      (Windows)
  input-ipc-server=~~/teto.sock          (elsewhere, in mpv's own folder)
  ```

- `add_line` writes that line and one comment **at the top** of the file, because
  what follows a `[profile]` belongs to it. Every other byte stays, line endings
  and byte order mark included. It writes beside the file then replaces it, makes
  the file when there is none, and refuses when the option is there already, even
  empty or in a profile, or when the file is not UTF-8. **Call it only after the
  user said yes.**

The folder is the one mpv reads: `MPV_HOME`, else `portable_config` beside the
program, else `%APPDATA%\mpv` or `~/.config/mpv` (`$XDG_CONFIG_HOME`, or the old
`~/.mpv`). mpv.net has its own (`MPVNET_HOME`, `portable_config`,
`%APPDATA%\mpv.net`).

What the line allows: any program **of the same user** can then control mpv, and
mpv's IPC can start programs. mpv keeps other users out of the pipe and the
socket. A program of the same user can already do all of this without mpv, but the
user should be told.

### The audio track

mpv, Kodi, MPC-HC and VLC are asked for the language of their audio track in the same reading,
with no more to set up. It only chooses the voice actors to show:
see [anime-pages.md](anime-pages.md#the-language-of-the-voices).

## File names

`file_name::read_path` takes a path, `read_title` the title of a window. Both
refuse rather than guess: openings, endings, trailers, menus, recaps ("12.5") and
files of several episodes are not episodes. A season leaves the title
("Title S2 - 05" is season 2 of "Title"), as Jellyfin gives it. When a file only
has a number, the title is the name of its folder, past "Season 2" or "Saison 2".
No anime is known there: the recognizer does the rest.

A video streamed from the web is read by the folders and the name in its address; the rest of
the address is not kept. The word for "episode" is known in the languages of the app, and
a title in another alphabet is looked up exactly as it is written, among the synonyms of the
offline database. When a whole title is nobody's, what a release added to it is
left out ("Title Remastered", "Title Somewhere Dub"), if what remains is exactly an
anime's title. A number before the title of the episode ("Title 0005 - The Way") is the
episode's when the folder is called "Title", or when it is written "05" or "005": "Area 88 -
The Way" stays a film.

Without an episode a file is a movie. A window title without one is refused,
unless it has a year or the marks of a release: every window has a title.

### Your own rules for mpv

Settings → Anime tracking services → Media players takes as many rules as you like for mpv, none at first. They are
those of a [tracking site](tracking-sites.md#the-rules): a regular expression with a `title` group, and `season` and
`episode` when the text gives them. Each reads either the title of the window or the whole path of the
file, written with `/` on every system. They are tried in order, before the reading above, which
still serves when none finds a title. What a rule reads has to be surely an anime's title too, so
a rule that is too wide does not turn every video into an anime. A field tries the rules on a
sample before they are saved, in `players.json`.

## What was tested

| | How |
| --- | --- |
| mpv, JSON IPC | a real mpv, and a fake pipe |
| Media sessions | a real mpv; no other player |
| Open files | a real mpv, and the test's own process with a pipe that never answers |
| Windows, titles | a window of the test's own; the title formats against anisthesia's list |
| PotPlayer | a fake window only |
| VLC, MPC-HC / MPC-BE, Kodi | fake servers only, written from their sources |
| mpv.net | its folders only |
| Linux: MPRIS, `/proc`, X11, mpv's socket | compiled; the app runs there, **each of these was not checked** |

The tests to run by hand are `#[ignore]`d. Those that need an mpv start their own,
without a window, a sound or the user's configuration:

```sh
TETO_TEST_MPV=<path of mpv.exe> cargo test -p teto --lib -- real_mpv real_session --ignored
```

## Sources

- mpv: [`DOCS/man/ipc.rst`](https://github.com/mpv-player/mpv/blob/master/DOCS/man/ipc.rst),
  `input/ipc-win.c`, `input/ipc-unix.c`, `options/parse_configfile.c`,
  `options/path.c`, `osdep/path-win.c`, `osdep/path-unix.c`,
  `osdep/win32/smtc.cpp`.
- VLC 3: [`share/lua/http/requests/README.txt`](https://github.com/videolan/vlc-3.0/blob/master/share/lua/http/requests/README.txt)
  and `share/lua/intf/modules/httprequests.lua`.
- MPC-HC: [`WebClientSocket.cpp`](https://github.com/clsid2/mpc-hc/blob/develop/src/mpc-hc/WebClientSocket.cpp);
  MPC-BE: [`WebClient.cpp`](https://github.com/Aleksoid1978/MPC-BE/blob/master/src/apps/mplayerc/WebClient.cpp);
  the command numbers are in `resource.h` of each.
- Kodi: [`methods.json`](https://github.com/xbmc/xbmc/blob/master/xbmc/interfaces/json-rpc/schema/methods.json).
- PotPlayer has **no official page**. The numbers are those
  [its users collected](https://www.autohotkey.com/boards/viewtopic.php?p=560362),
  where one reports jumps that land elsewhere.
- MPRIS: <https://specifications.freedesktop.org/mpris-spec/latest/>.

## Limits

- A player run as administrator keeps its files and its window messages to itself:
  only its title is read.
- SMPlayer and UMPlayer play through another program: on Windows only their title
  is read, on Linux the file of the program they started is.
- mpv's media session goes to the next *chapter* first, so without the IPC its
  "next" and "previous" are not offered.
- Two windows of one player with the same title cannot be told apart in the media
  sessions: neither is controlled that way.
- MPC and PotPlayer do not say whether a next file exists: the order is sent, and
  may do nothing.
- VLC counts whole seconds. Its jumps and positions are exact to about one second.
- `input-ipc-server` given on mpv's command line, or in a file that `mpv.conf`
  includes, is not seen. A Flatpak mpv has its configuration elsewhere: it is
  controlled through MPRIS, with a plugin that publishes it.
