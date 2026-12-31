# Discord status

Shows the anime being watched on the user's own Discord profile. Off until they turn it on in
**Settings > Integrations > Discord**. Code: `crates/state/src/discord/` (`mod.rs` follows what is
watched, `presence.rs` holds what may be said, `worker.rs` speaks to Discord) and
`crates/views/src/screens/settings/discord.rs`.

## The application

The status goes under Teto's own application on Discord, whose ID is in `presence.rs`
(`ApplicationId::teto`): its name is what Discord shows after "Watching", and its icon stands in for
a poster that is missing. Nothing has to be made or pasted, only the switch turned on. The ID is
public by nature: every status carries it, and it gives no access to the application. **Its client
secret, public key and tokens are not needed and never come into the project.**

Someone who wants another name can make an application on Discord's
[developer page](https://discord.com/developers/applications) and save its Application ID in the page.
An ID is 17 to 20 digits; anything else is refused. Emptied, the field leaves Teto's.

## What is sent

To the Discord open on this computer, through its local socket, and nowhere else:

| Field | From |
|---|---|
| Activity type | Watching |
| Title | The anime's title, once recognized |
| Second line | "Season x · Episode y", nothing for a film, and "Paused" during a pause |
| Large image | The poster, only when its address is already known, `https` and public |
| Start and end | The progress and the length, when the source tells both and it plays |
| Buttons | The anime's MyAnimeList and AniList pages, each with its own choice, then Teto's page in the room they leave: Discord draws two at most |
| Small image | Teto's icon on the corner of the poster, which opens Teto's page on GitHub |

"Teto link" turns the icon and its button off. Discord itself fetches the poster and the icon from
their addresses; the icon is `assets/app/teto.png` of the public repository, so it shows only while
that file is there and the repository is public. Nothing is uploaded.

**Never sent**: user and device names, the Jellyfin address, names of sites, players or files, the
title a source read, tokens. A viewing that was not recognized gives no status at all, whatever its
source, since a player can play anything. `Presence` has no field for any of this, and a test lists
every key of the payload: a new one has to be added there on purpose.

## When

- One status every 15 seconds at most, the newest one. Taking it away waits for nothing: when nothing
  is watched, when it is turned off, when the ID changes and when the app quits.
- A paused episode stays for 3 minutes, said to be paused and without times, then leaves. With "Show
  when paused" on it stays as long as the pause. A site's page that makes no sound counts as paused.
- It belongs to the app, not to a window, so it goes on from the tray.
- Discord closed: tried again after 5 seconds, then less and less often, up to every minute, with one
  line in the log. A status that stays is sent again every minute, since a Discord opened again has
  forgotten it.
- A refusal, as for an ID Discord does not know, is said in the page and not tried again until
  something changes.

## Testing

The tests give the worker a socket of their own (`FakeSocket` in `worker.rs`). Never test against the
Discord of a computer, and never make an application for it.
