# Building for Linux, and what works there

> **Status.** The Linux version is compiled on Windows, into one file, tray,
> media players and Discord included. The app was started and used on a Linux
> desktop, and works. What was not looked at one by one is under [Not checked](#not-checked).

> **Only when asked.** Nobody, agents included, compiles for Linux unless the
> owner says "compile for Linux" or "send the Linux version", in any language: neither
> `build-linux.ps1` nor any `cargo … --target` of Linux, `cargo check` included. `build-linux.ps1` stays ready to run as
> it is, unchanged.

## From Windows, into one file

```powershell
powershell -ExecutionPolicy Bypass -File .\build-linux.ps1 -Install   # the first time
powershell -ExecutionPolicy Bypass -File .\build-linux.ps1            # the next ones, offline
powershell -ExecutionPolicy Bypass -File .\build-linux.ps1 -Remove    # delete the tools
```

It leaves `teto-linux` in the `essai` folder beside the project, or in the one of
`-Out`: that file is all there is to send, and [try-on-linux.md](try-on-linux.md) says what
to do with it. It needs what the [Windows build](build-windows.md) needs, and Python 3.11
or later.

- **`-Install`** downloads about 140 MB: Zig, which is the C compiler and the linker and
  brings the headers of Linux; bison; the sources of the libraries; Rust's own library for
  Linux, from rustup; and the crates that only Linux uses. The version and the checksum of
  each are pinned, or checked by rustup and cargo.
- **The tools** take about 500 MB in `target\linux-tools`, and what is compiled goes in
  the same `target` as the Windows version. The two do not make each other compile again:
  what Linux needs is in a settings file of its own, never in `RUSTFLAGS`.
- **The checks** (`scripts/linux-check.py`): nothing is left when the program needs a library
  besides glibc's, a glibc after 2.28, or names a folder or the user of the computer.

| File | What it does |
|---|---|
| `build-linux.ps1` | all of it, in order |
| `scripts/linux-libraries.py` | gets the tools, and compiles the C libraries with the settings their own build systems choose |
| `scripts/linux-compiler.rs` | stands for the C compiler and the linker, and calls Zig |
| `scripts/linux-xcb.c` | opens the libxcb of the computer |
| `scripts/linux-check.py` | reads the program that was built |

### What is inside the file, and what is not

The libraries look for fonts, keyboards and settings in `/etc` and `/usr/share`, as those
of a distribution do.

| | Where it is |
|---|---|
| expat, FreeType, fontconfig, libxkbcommon and its X11 part, `libxcb-xkb`, SQLite, ring, the part of LLVM that unwinds a panic | inside |
| libc, libm, libdl, libpthread and the loader (glibc) | the computer's, needed to start |
| `libvulkan.so.1` and the driver, `libEGL` | the computer's, opened when the app draws |
| `libxcb.so.1` | the computer's, opened when the app connects to X11 (`scripts/linux-xcb.c`) |
| `libwayland-client.so.0` | the computer's, opened on Wayland (the `dlopen` feature of `wayland-sys`) |

- **glibc stays outside** because the graphics driver is a shared library made for it. A
  program without a loader of its own, such as one made with musl, cannot open a driver.
- **libxcb and libwayland-client stay outside** because the app hands its connection to
  the driver, which uses it through the computer's own copies. Two copies of libxcb do not
  number the X11 extensions alike. A computer with a Vulkan driver has both.

## On Linux

Rust comes from `rust-toolchain.toml`. Besides it, a C compiler and `pkg-config` (SQLite and ring
are compiled), and the development files of fontconfig, FreeType, libxkbcommon and its X11 part,
libxcb and libwayland. The [README](../README.md#build) has the command that installs them on
Debian, Fedora, Arch and openSUSE.

These package names come from the distributions and from the projects made with GPUI: **no build was
made with them yet**. OpenSSL is not needed.

```sh
cargo build --release --locked --package teto-app
cargo test --workspace
```

This program links to the libraries of your system, and may not start on an older one.
`assets/linux/` has the icons and `teto.desktop`, which finds the program
under that name in `PATH`. On X11 the window carries the icon itself; on Wayland the desktop takes it from that file.

## What it needs to run

| | For |
|---|---|
| A Vulkan driver (`vulkan-loader` and the one of your graphics card) | drawing |
| `dbus` | browsers, keychain, desktop settings |
| A keychain: GNOME Keyring, KWallet or another Secret Service | the key of the saved accounts |
| `xdg-utils` | opening a page in the browser |
| `curl` | Nautiljon, which refuses other clients |

## How it differs from Windows

| | Windows | Linux |
|---|---|---|
| Browser windows | titles, addresses, sound | see below |
| Accounts (`platform/secret.rs`) | DPAPI | sealed files, their key in the keychain |
| TLS (`services/tls.rs`) | Schannel | rustls with ring, and the system's certificates |
| Folders | `%APPDATA%`, `%LOCALAPPDATA%` | `~/.config`, `~/.local/share`, `~/.cache` (XDG) |

Jellyfin, the lists, the uploads, Nautiljon and watching together have no code of
their own for a system.

### Tracking sites, by session

| Session | Is meant to see | Cannot see |
|---|---|---|
| **X11** and **Wayland**, a browser started after accessibility was turned on | the page in front of each window and its address (AT-SPI); the title, state and position of a video it publishes (MPRIS) | whether a page makes sound |
| **X11**, any other browser | the titles of its windows, and a video it publishes | the address, unless it comes with the video |
| **Wayland**, any other browser | only a video it publishes | windows, so a page whose video is not published |
| Neither D-Bus nor X11 | nothing: the site's card says so | |

- **Sound does not count as watching** there: neither X11 nor MPRIS tells which
  window makes it. A video has to be published as a media player.
- A Wayland session does not let an application read the others' windows. They only say
  what they show through the interface of screen readers, which the app turns on.
- A browser is one whose `.desktop` file has the category `WebBrowser`. A Flatpak or
  Snap browser may publish less; this was not looked at.

### The saved accounts

Each secret is sealed with ChaCha20-Poly1305 in `config/secrets/<name>.sealed`. The
key is in the desktop's keychain. Three things can happen:

- **The keychain opens:** nothing to do.
- **There is none** (a bare window manager): the key goes in `config/secrets.key`,
  which only its owner can read. Whoever reads that file as you can open the
  accounts; the log says that a file is used.
- **It stays locked, or refuses:** the accounts stay closed and a message says so.
  No new key is made, since the old one still opens what is saved.

A debug build run with `TETO_PROFILE` never asks the keychain.

## Not checked

- Which of X11 and Wayland the app was used on, and so the other one.
- The tests, for the version compiled on Windows: they need a Linux to run.
- Each browser on either, and what each publishes on MPRIS.
- GNOME Keyring, KWallet, and a desktop with neither.
- TLS to the real services with rustls.
- ARM, and FreeBSD, whose code is the same but was not compiled.

## macOS

The secrets and TLS code is shared with Linux, and tracking sites are not
supported there (the card says so). It was never compiled.
