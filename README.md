<div align="center">

<img src="assets/app/logo.png" alt="Teto's logo, a chess king" width="420">

# Teto

**An anime tracker for your desktop. Press play, it does the rest.**

[Features](#features) · [Build](#build) · [Documentation](docs/README.md) · [Credits](#credits)

</div>

> [!IMPORTANT]
> ### 👋 A word from the human behind this
>
> As you can see, this project is completely vibecoded, so this paragraph will be the only one written by a human (me).
>
> This app works pretty well, you can use it 100% offline, but there are more features if you have a connection, like WatchTogether or the voice actors, etc.
>
> I credited all the repos I gave Claude to work with.
>
> If you are wondering why there are JF plugins embedded, I did it because I wanted the app to work with as little external installation or configuration as possible, to be user-friendly.
>
> btw I used AI to rephrase my text

<div align="center">

<img src="docs/screenshots/home.png" alt="Home: the episode playing, its pages and its voice actors" width="860">

</div>

Teto sees the anime you watch in Jellyfin, a media player or your browser, finds which one it is,
and keeps your list up to date, here and on the services you use. It is a native app in Rust and
[GPUI](https://github.com/zed-industries/zed), with no web view, account or telemetry of its own.

## Features

- **Detection**: Jellyfin, mpv, VLC and other players, and any streaming site you add, in any browser.
- **Offline first**: the anime databases are inside the app, and update by themselves.
- **Your list**: status, episodes, scores and dates, with import and export.
- **Sync**: MyAnimeList, AniList, aniSearch, Shikimori, Annict, Hikka, Bangumi, and Nautiljon unofficially.
- **Watch together**: an encrypted session where play, pause and jumps are shared with friends.
- **More**: voice actors, studios, genres, Discord status, themes, 21 languages.

## Build

On **Windows**, the [tools it needs](docs/build-windows.md) are Rust, the
Windows SDK and MinGW. Then:

```powershell
powershell -ExecutionPolicy Bypass -File .\build.ps1 -Release
```

It runs on **Linux** too: see [how to build it](docs/build-linux.md).

To start, open **Settings → Accounts** and connect what you use, or just play an episode in a
media player. What is known to be missing is in [`docs/gaps.md`](docs/gaps.md).

## Credits

Teto stands on the work of others:

| Source | For |
|---|---|
| [Claude](https://claude.com/claude-code), by Anthropic | writing the code |
| [Sonora](https://github.com/sonorahq/sonora) | the interface Teto was built from |
| [anime-offline-database](https://github.com/manami-project/anime-offline-database) | titles, ids, studios and genres |
| [anime-relations](https://github.com/erengy/anime-relations) | episodes numbered across seasons |
| [anisthesia](https://github.com/erengy/anisthesia) | the list of media players |
| [player-tracker](https://github.com/po5/player-tracker) | how a title is matched to an anime |
| [jellyfin-plugin-anidb](https://github.com/jellyfin/jellyfin-plugin-anidb), [jellyfin-plugin-anilist](https://github.com/jellyfin/jellyfin-plugin-anilist) | the ids Jellyfin gives |
| [Anime News Network](https://www.animenewsnetwork.com/encyclopedia/) | voice actors |

The [Inter](https://github.com/rsms/inter) typeface and the [Lucide](https://lucide.dev),
[Iconoir](https://iconoir.com), [Remix Icon](https://remixicon.com) and Solar (480 Design) icons are included.
Posters belong to their owners. Teto is not affiliated with any of these projects or services.

## License

[GPL-3.0-or-later](COPYING). The interface comes from Sonora, Copyright (C) 2026 Sonora Contributors,
and has been changed since December 2026. The databases keep [their own licences](assets/data/README.md)
(ODbL 1.0 and public domain), and so do the fonts and icons, beside their files.
