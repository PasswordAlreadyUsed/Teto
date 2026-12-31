# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [1.0.0] - 2026-12-31

### Added

- Recognize anime from the first start, even offline, with the databases built in.
- Home shows each detected anime with its posters, and lets you correct it.
- Click a detection's poster or ID to open its MyAnimeList, AniList or Nautiljon page.
- Add your own streaming sites and detect anime watched in any browser.
- Choose how often anime is detected and when an episode counts as watched.
- Keep your own anime list offline, filled as you watch, and export it.
- Import a list from a file, MyAnimeList's export included, after a preview.
- Sync your MyAnimeList and AniList lists into your own with one button.
- Watch together with friends on Jellyfin, over your own network or VPN.
- Let friends pause or jump for everyone, or be asked first.
- Send what you watch to MyAnimeList and AniList, with a switch for each.
- Follow your Nautiljon list too, slowly and unofficially, once you allow it.
- Pause, resume, retry or clear what is sent to each service.
- Keep your lists in sync automatically, or only when you ask.
- See why a change waits, and in how many minutes it leaves.
- See your whole anime list on Home, with posters and progress bars.
- Browse the anime you watched as posters, by studio or by genre.
- See the voice actors of what you watch in the side panel.
- See the voices of the language you watch, or the original ones.
- Pause or change episode for everyone from the player bar.
- Detect the anime you play in mpv, VLC, MPC and some thirty players.
- Watch together from a media player, with friends on Jellyfin or theirs.
- Keep the app in the system tray after closing its window.
- Right-click an episode you just watched to open or correct its anime.
- Show the anime you watch on Discord with one switch.
- Keep a paused anime on Discord for three minutes.
- Scale the whole interface, icons included, in Settings → Appearance.
- Let friends join over the internet without setting your router (UPnP).
- Let friends through the Windows firewall by answering yes once.
- Know when your provider keeps friends from reaching you, and what to do.
- Choose the port of your sessions.
- Invite someone hours into a session: its link is made anew by itself.
- Use the app in 21 languages, translated by a machine.
- Add an anime to My list by its title, ID or page alone.
- Remove an anime from your tracking services as well as My list.
- See each anime's poster in My list.
- See the voice actors of dubs, French ones included, from Anime News Network.
- Write your own rules to recognize anime in mpv.
- Skip the one anime that blocks a tracking service.
- Send rewatches to Nautiljon.
- See when each anime was added or begun in My list.
- Go on with an anime from Home, on the site, server or player you left it on.
- Open the whole cast of an anime under its voice actors.
- Export My list as XML, which MyAnimeList and other sites import.
- See and copy an example of every file an import takes.
- Search the anime of your list, and add the others from the same page.
- Find every episode you watched in Recents, from one launch to the next.
- Sync aniSearch, Shikimori, Annict, Hikka and Bangumi, and send them what you watch.
- Choose whether closing the window quits Teto or leaves it running in the background.
- Open the page where MyAnimeList and AniList give their client ID from their sign-in window.
- Hear of a Bangumi token two weeks before it ends.
- Open Teto's page or report a problem from Settings, and let others find Teto from your Discord status.

### Changed

- Give the app a new, sharper logo.
- Strip the app down to its frontend, with demo data behind every screen.
- Count an episode as watched after 5 minutes on a tracking site.
- Remove the queue, lyrics, playlists, pins, shuffle, repeat and volume.
- Remove the music settings and shortcuts that did nothing any more.
- Remove the last music words and icons, and translate every text in 21 languages.
- Control web players through the system's media controls alone, and episodes by the page's address.
- Offer only the original voices and those of the episode.
- Date a planned anime when it is added, then again at its first episode.
- Show only the service you click when an anime could not be sent.
- Show voice actors only for the anime you watch or chose.
- Ask the tracking services for less at a time, and read a list again after two minutes at the soonest.

### Fixed

- Filtering My list by status now keeps only that status.
- Watching an anime no longer keeps a processor core busy.
- Find the right Nautiljon page for seasons, parts and films.
- Change episode in Opera and Opera GX.
- Removing an anime from Nautiljon no longer pauses it.
- An anime the database keeps in two halves is sent to MyAnimeList.
- Annict receives the anime of the list, which it never did.
- Complete on Bangumi an anime whose special it counts as an episode.
- Keep a setting changed just before Teto quits.
