# Trying Teto on Linux

> The app works on Linux, but it was tried on few computers. If it does not open on yours,
> that is worth a report.

The app is one file, `teto-linux`, on the
[releases page](https://github.com/PasswordAlreadyUsed/Teto/releases), already compiled for 64-bit Intel and AMD
computers with a system from 2019 or later (glibc 2.28: Debian 10, Ubuntu 20.04,
Fedora 29). To compile it yourself, see [the end](#7-build-it-yourself).

## 1. What it needs

Most desktops have all of it:

- a Vulkan driver: `mesa-vulkan-drivers` for AMD and Intel cards, NVIDIA's own
  driver for theirs, and `libvulkan1`;
- `dbus`, `xdg-utils` and `curl`.

Every other library is inside the file.

## 2. Start it

Copy the file where you like, then in a terminal opened there:

```sh
chmod +x teto-linux
./teto-linux
```

The first line gives it the right to run, which a file made on Windows does not have.

- Start it from a terminal the first time: if something is missing, it says what.
- Closing the window leaves it in the system tray when your desktop has one. Quit
  it from the icon's menu. GNOME shows no tray icons without an extension: the app
  then ends with its window.
- It keeps its settings in `~/.config/teto`, its data in
  `~/.local/share/teto` and its cache in `~/.cache/teto`. The key of
  your saved accounts is in your desktop's keychain. To remove the app, delete the
  file and these three.

## 3. Connect what you watch with

**A media player** (mpv, VLC, SMPlayer, Haruna, Kodi and others) needs nothing to be
detected: play a file named like `Some Show - 05.mkv`. To be paused and moved when
you watch together, mpv needs one line in its configuration, which the app offers to
add; VLC and most others are controlled through the desktop (MPRIS), with nothing to set up. **Settings → Anime
tracking services → Media players** says which can be.

**A web browser:** add your site in **Settings → Anime tracking services**, then **close
the browser completely and open it again once**. The app asks your desktop to let browsers
say what they show, and most look at that only when they start. To help if it does not work,
start the app with `TETO_LOG=warn,state=debug,teto_core=debug ./teto-linux`
and send `~/.local/share/teto/teto.log`. It can hold the titles of anime and the address of a
server: read [Send a report](#6-send-a-report) first.

**Jellyfin:**

1. In Jellyfin's dashboard, create an API key.
2. In the app: **Settings → Anime tracking services → Jellyfin**.
3. Fill in:
   - **Jellyfin server address**, such as `http://192.168.1.10:8096`;
   - **Jellyfin user filter**: your Jellyfin user name. Empty means everyone, but
     watching together needs it;
   - **Jellyfin API key**.
4. Save, then play an episode in Jellyfin. It should show under **Detection** on Home.

Only anime is detected: the series or film needs the tag `anime`, or an AniList or
AniDB id, in Jellyfin.

You need no MyAnimeList, AniList or Nautiljon account to try the app. If you connect
MyAnimeList or AniList, your lists are kept in sync on their own, so **the app can
write to them**.

## 4. Watch together

Each person uses their own Jellyfin or media player, with the same episode.

1. **Share a private network.** At home, the local network is enough. Otherwise both
   of you need the same VPN, such as Tailscale, or the host turns on **Let friends join over
   the internet** in the dialog, which has their router open the port or says how to do it.
2. The host presses **Session** in the player bar, then **Start a Session…**, picks
   the address of that network and sends the link in private. It takes new people for
   5 minutes; anyone who has it can ask to join. Opening the link again later makes a new one.
3. The guest chooses **Join a Session…** and pastes the link.
4. The host lets the guest in.
5. Both play the same episode. Try a pause, a resume and a jump from each side.

The host listens on port **26386** (TCP) unless they type another in the dialog. If the guest cannot connect,
look at the host's firewall first.

## 5. What is known

| | |
|---|---|
| **Seen on Linux** | the app, started and used on a desktop; the tests of an earlier version passed (x86_64) |
| **Seen on Windows only** | the setup of mpv; watching together between copies on **one** computer, with fake Jellyfin servers |
| **Not checked one by one** | X11 and Wayland apart; each browser and media player; the tray; GNOME Keyring and KWallet; watching together between two computers, over a VPN or with a real Jellyfin; ARM |

On Wayland, a browser started before the app asked for accessibility is seen only when it publishes
its video as a media player. The reasons are in [build-linux.md](build-linux.md).

## 6. Send a report

Use **Report a problem** in **Settings → About**, or open an issue on
[GitHub](https://github.com/PasswordAlreadyUsed/Teto/issues), with:

- your distribution and version, X11 or Wayland (`echo $XDG_SESSION_TYPE`), your
  desktop and your graphics card;
- what you did, what you expected, what happened, and a screenshot if it helps;
- if it did not start: what the terminal says, with `RUST_BACKTRACE=1 ./teto-linux`;
- if it started: the log, `~/.local/share/teto/teto.log`.

**Before you send the log or a screenshot, remove what is private:** API keys,
passwords, tokens, session links, server addresses, user names and e-mail addresses.
The app hides many of them on its own, but not all: a server's address can stay.
**Never send the whole `teto` folders:** they hold your accounts.

## 7. Build it yourself

From the sources, with [Rust](https://rustup.rs) and the libraries of
[build-linux.md](build-linux.md):

```sh
cargo build --release --locked --package teto-app
```

The app is free software under the GPL, version 3 or later: `COPYING`, with the sources.
The file holds expat, fontconfig, FreeType, libxkbcommon and a part of libxcb. Portions
of this software are copyright © The FreeType Project (https://freetype.org). All rights
reserved.
