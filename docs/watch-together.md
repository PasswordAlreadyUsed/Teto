# Watch together: sessions between Teto clients

> **Status.** Built and tested on one computer, against fake
> Jellyfin servers, stand-in media players and real browsers. Not yet tried between two computers or with a real Jellyfin: see
> [What was checked](#what-was-checked).


A person (the **host**) opens a session and gives its link to friends (the
**guests**). The host lets each one in by hand, and their playback follows the
host's. When a guest pauses or moves, the host decides: they are asked each
time, or anyone may do it for everyone.

**Jellyfin or a media player.** Each person watches on **their own** Jellyfin or
in a player of their own computer, and each Teto controls only its own
user's playback, through Jellyfin's API or the player's. One can use mpv while
another uses Jellyfin: the session carries the anime and the episode, never
what plays them. The video never goes through the session. A page of the user's
tracking sites takes part too
([tracking-sites.md](tracking-sites.md#controlling-a-page)). [players.md](players.md)
says which players can be controlled and what each needs.

This page is the design and the threat model. It was written before the code,
and says what the code does.

It lives behind the **Session** button of the player bar ("Start a Session…",
"Join a Session…"). The Members panel then
shows who is there. The rest of the player bar belongs to the session too: what
the user watches, where they are in it, and three buttons. See
[The player bar](#the-player-bar).

## What the user must know

- Hosting **opens a network port** on one address of the computer, which the
  host picks, only while the session is open. Only private addresses are
  offered, and none is chosen for you. When the firewall of Windows would keep friends out,
  the app asks for [a rule](#the-firewall-of-windows), which Windows has you confirm.
- The app opens nothing to the internet by itself: no relay, no discovery, and the router is
  asked for nothing unless you turn that on for a session. Friends elsewhere either use **a private network you share** (a VPN such as
  Tailscale or WireGuard), which is the safest, or come [through your own router](#through-the-internet),
  when you turn that on for a session: the app has the router let them in (UPnP), or you set it
  yourself.
- The link is a key. Anyone who has it can *ask* to join until it expires.
  Nobody gets in before the host accepts. Until then they learn that a session
  exists, and nothing of what is watched or by whom.
- **One Jellyfin account is one person here.** If several people share an
  account, the app cannot tell whose playback it reads and controls.

## Architecture

```
views (dialogs, Members panel)
  └─ state::Together            entity: owns the session, reads and controls the own player
       ├─ teto_core::together   no gpui: link, crypto, protocol, limits, host, guest, follow rules
       └─ teto_core::media::jellyfin   GET /Sessions, POST /Sessions/{id}/Playing/{command},
                                   GET /Shows/{id}/Episodes, POST /Sessions/{id}/Playing
       └─ teto_core::platform::players  the media players of this computer, on it alone
```

| Module of `crates/teto/src/together/` | Job |
|---|---|
| `address` | Which addresses may be listened on or dialled; the ones of this computer |
| `link` | The link's text and the secrets in it |
| `secure` | The Noise handshake and the encrypted frames |
| `protocol` | The messages, as types that check themselves |
| `router` | Asking the home's router for the session's port, and giving it back |
| `limits` | Every cap, timeout and rate |
| `host` | The listener, who asks, who is in, kick, renew |
| `guest` | The connection of a guest, and its retries |
| `follow` | Same episode or not, drift, and when to leave the user alone |

One host, up to 19 guests, one TCP connection each. The host chooses how many
people the session takes before opening it, themselves included: 5 unless they
say otherwise, 20 at most. Guests never talk to each other and do not learn each
other's names or addresses.

## Transport

TCP, on **one** address chosen by the host in the dialog, on port **26386**
(`host::PORT`) unless they type another, from 1024 to 65535, which is kept for the next
sessions: the same one each time, so that one firewall rule is enough. IANA has 26386
unassigned, and it is below the ports Windows and Linux pick for their own
connections. When another session or program of the computer holds it, no session
opens and the app says why. The listener is closed when the session ends.

Addresses that may be listened on, dialled, or accepted as a peer. Everything
else is refused, in both directions:

| Range | What |
|---|---|
| `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16` | private networks |
| `100.64.0.0/10` | shared address space, used by Tailscale |
| `fc00::/7` | private IPv6 (ULA), used by VPNs |
| `127.0.0.0/8`, `::1` | this computer only |

An IPv4 address written as IPv6 (`::ffff:a.b.c.d`) is judged as the IPv4 one.
`0.0.0.0`, `::`, multicast, public and link-local addresses (`169.254/16`,
`fe80::/10`, which mean nothing without a network card's number) are refused.
One switch, off each time the dialog opens, adds a public address: see below.

### Through the internet

The user may choose, for one session, to let friends come across the internet. Then:

- the app still listens on the **one private address** chosen, never on a public one or on
  all of them. The router is [asked for the way there](#asking-the-router), and for the
  public address: no service of the internet is. When it cannot be asked, the user sends
  the port on in the router's page, which the dialog spells out, and types the address;
- only an IPv4 address that anyone could have is taken (`PublicAddr`): private, shared
  (`100.64/10`, which means a VPN is needed), reserved, documentation and multicast
  ones are refused, in the dialog and in a link;
- the link says that it leads to the internet, by a family of its own. A link that leads
  to a public address without saying so is still refused, and the guest is told, before
  joining, that the host will see their address;
- connections from outside are taken **only while the link takes new people** (5 minutes
  from the last one made), or from the address where someone the host let in was. The rest
  of the time they are closed before a byte is read. In a session that is not opened to
  the internet, they always are;
- everything else is unchanged: no answer without the link's secret, the host's yes for
  each person, the limits by address and over all.

#### Asking the router

`router` speaks UPnP IGD, with the router of the network the user chose and only while they want
friends from the internet. Turning the switch on finds it and reads its public address, and
changes nothing. Opening the session then adds one rule: the session's TCP port, to this computer,
the same number on both sides, named `Teto`.

- **Only the router is listened to**: the default gateway of that network, as the system knows it
  (Windows, Linux). Answers from any other address, and pages or services at any other address
  or behind a name, are dropped. No redirection is followed, no proxy used, an answer is read up
  to 512 KiB and waited for 5 seconds.
- **The session listens before the router is asked, and the rule goes when it ends**, on its own or
  with the app, which waits up to 5 seconds for it before it is gone. It is given for an hour and asked for again every half hour, so that it goes by
  itself after a crash. Older routers only know rules without an end: there, a crash leaves it,
  with nothing listening behind.
- **A rule that is not the app's is not changed or removed.** One that already sends the port to
  this computer is used as it is. One that sends it elsewhere, is turned off or cannot be read stops
  the opening, and the dialog says so. The app knows its own by the name read back after adding
  it.
- **What is beyond the router is checked** before anything is opened (`Beyond`):

| Its address outside | What it means | What the dialog says |
|---|---|---|
| a public one | friends can come | nothing to set |
| `100.64.0.0/10` | the provider shares one address between homes (CGNAT) | nobody can come: let a friend host, or share a VPN |
| another private one | a second router, or a provider that uses such addresses | both routers have to be set, or as above |
| none | not connected | so |

Someone behind a CGNAT can always **join** a session: only the host has to be reachable. Some
providers share a public address by giving each home a part of its ports; the router then refuses
the usual one, and another can be typed. A provider that shares an address the router takes for its
own cannot be told from here: friends then find nobody.

### The firewall of Windows

A port that another program has on every address of the computer is not taken: Windows would give
it on one of them, and the session's end would leave that program to the visitors.

Before the port is listened on, the app reads the rules of Windows' firewall
(`platform::firewall`): what matters is whether one lets others reach this program, on that port,
from every kind of network the computer is on, with none that keeps it out. If not, it starts
itself once with `--allow-in-firewall <port>` and the rights of an administrator, which **Windows
asks the user about**. That copy takes nothing but a port, adds one rule and ends:

- for this very program, TCP, that port alone, from anyone, on every kind of network: a home is often marked as
  public, and nothing listens out of a session;
- in place of the app's earlier rule, known by what it says of itself and not by its name alone, of one for a copy that is gone, and of the ones that keep this
  program out of every TCP port for everyone, which Windows makes when its own question is
  answered with no. No other rule is touched.

With a no, the session opens all the same, the link's dialog says that friends may be kept out, and
the question is not asked again for that port until the app starts again or the user presses the
button there. The rule stays after the session, so that Windows asks once. Another copy of the
program, or another port, needs its own. Other firewalls, and Linux's, are left to their owner.

## The link

```
teto-watch:<base64url>
```

| Bytes | Content |
|---|---|
| 1 | link version, `2` |
| 32 | the session's public key (X25519) |
| 32 | the secret (random) |
| 1 + 4 or 16 | address family (4, 6, or 104 for an IPv4 address of the internet) and address of the host |
| 2 | port |

Any other length, version, or an address outside the table above is refused
before anything is sent. The public key and the secret are drawn from the
system's random generator for each session: 256 bits each, so there is no
session number to guess and nothing to look up.

**Why both a key and a secret.** With a shared secret alone, any guest could
pose as the host to another guest. The key proves the host, since only the host
has its private half. The secret proves that a guest was given the link.

**Lifetime and revocation**

- The link takes new people for **5 minutes**. Someone already accepted may
  come back with it within 3 minutes of a cut, without being asked about again,
  and under the name they were accepted with. Later, the host is asked again.
- **Make a new link** replaces the secret: the old link takes nobody new from then on, and those who
  still ask to join with it are sent away. People already in stay in, and may come back with
  the link they have, within the same 3 minutes: the host still knows its secret for as long as
  someone let in with it is remembered, and lets in only the keys it accepted. Opening the link's
  dialog once the link has expired makes a new one by itself.
- **Removing** someone closes their connection, bans their key, replaces the
  link and forgets the former ones: whoever is cut later then needs the new one. It also works on someone whose connection was just cut. **Refusing**
  someone bans their key.
- Ending the session (or closing the app, or 12 hours) closes the port and
  forgets every key. Nothing is written to disk.

The expiry is kept by the host's own clock and is not in the link: a guest
whose clock is wrong is not refused by mistake, and nobody can edit it. It counts
the time the computer sleeps.

The app never shows the link on its own: it is copied with a button, or shown
on request.

## Key exchange and encryption

`Noise_XKpsk0_25519_ChaChaPoly_BLAKE2s`, from the
[Noise framework](https://noiseprotocol.org/noise.html), run by the `snow`
crate (pure Rust, over the RustCrypto and dalek crates). Nothing is composed by
hand.

```
prologue "teto watch-together 2"
<- s                      (in the link)
-> psk, e, es             48 bytes
<- e, ee                  48 bytes
-> s, se                  64 bytes
```

- **psk0**: the secret is mixed in before the first byte. Someone without the
  link gets no answer at all, and is hung up on after the same 5 seconds whatever
  they sent, so that the port does not say what it is.
- **es**: only the owner of the link's public key can go on (no
  man-in-the-middle, no fake host).
- **s, se**: the guest proves a key of its own, drawn for this session and kept
  in memory. It is what "accepted" and "banned" are attached to. The third
  message also proves the guest is live. Someone who recorded a first message can
  replay it and get the second one back while the link is the same: they can go
  no further, but learn from it that the link was not replaced.
- **e, ee**: forward secrecy. A link found later does not open traffic recorded
  earlier.

Then each direction has its own key and a counter. A frame that is changed,
replayed, reordered, dropped or cut fails, and the connection is closed. The
guest then comes back as after any cut.

*`ring` was the alternative.* It has the primitives but no handshake, which
would have had to be written here. `snow` was preferred for that reason. It
states that it has had no formal audit; see the remaining risks.

## Frames

`u16` length (big endian), then that many bytes. The length is checked before
anything is read: 48, 48 and 64 during the handshake, then **always 1,024**.
Any other value closes the connection. Messages are padded with spaces to that
one size, so an eavesdropper cannot tell them apart by length.

## Messages (version 2)

JSON inside the encrypted frame. Unknown messages, unknown or repeated fields,
missing fields and out-of-range values are errors, and an error closes the
connection. There are no floating-point numbers.

| From | Message | Fields |
|---|---|---|
| guest | `hello` | `version` (must be 2), `name` (1–32 characters) |
| guest | `report` | `standing`: `in_step`, `adjusting`, `on_their_own`, `other_episode`, `nothing_playing`, `no_control` |
| guest | `ask` | `number`; `playing`: the fields below. "Bring everyone to where I am" |
| host | `waiting` | none |
| host | `welcome` | `name` (1–32 characters) |
| host | `now` | `playing`: nothing, or the fields below; `control`: `ask` or `anyone` |
| host | `answer` | `number` of the `ask`; `accepted`: yes or no |
| host | `bye` | `reason`: `refused`, `removed`, `ended`, `expired`, `full` |

`playing`:

| Field | Bounds |
|---|---|
| `episode.mal`, `.anilist`, `.anidb` | each optional, from 1; at least one |
| `episode.title` | optional, 1–100 characters: the offline database's title |
| `episode.season`, `.episode`, `.part` | up to 100,000; `part` is the number inside the anime the ids name |
| `episode.movie` | yes or no |
| `position_ms` | up to 24 h |
| `age_ms` | up to 60 s: how old the reading was when sent |
| `at_ms` | nothing, or when it was read by [the shared time](#the-shared-time), in milliseconds since 1970 |
| `paused` | yes or no |

Names and titles are text from someone else. Control characters, line breaks,
the known invisible or direction-changing characters and piles of accents are
removed on the way out *and* on the way in, and the length is limited. Two people
who go by one name are numbered by the host, the host's own name and small or
capital letters included. Letters that merely look alike are not told apart.

**A guest never commands anyone.** `ask` is a wish, said to the host only and
judged there: see [Pausing for everyone](#pausing-for-everyone). Nothing a guest
says is ever passed on to another guest. What reaches the others is the host's
own playback, once it has moved.

**What cannot be sent.** The types above are all there is: no field exists for
a Jellyfin address, user, key, item or device, for a player or for a file. The title is the offline
database's, never the name in the library. The ids are public ones, from that
database or from the library's own AniList and AniDB ids; an episode without any
is not shared, and neither is a special.

## States

Host, per connection:

```
connected ─handshake ≤5 s─> hello ─> waiting ─accepted─> in ─> gone
     │                        │         └─refused, 2 min─> gone
     └─wrong secret: closed, no answer
                              └─banned, expired, full: bye
```

Guest: `connecting → waiting → in → over(reason)`. A cut connection while *in*
retries with the same key for two minutes, with growing pauses. The two minutes
start over only after 30 seconds spent in.

## Limits

| Limit | Value |
|---|---|
| People, the host included | 5, or what the host chose from 2 to 20 |
| Waiting for an answer | 4, up to 8 in a larger session |
| Connections at once, handshakes included | the guests, the ones waiting, and 4 |
| Handshake and `hello` | 5 s in all |
| Waiting for the host's answer | 2 min |
| Silence before a connection is closed | 30 s (each side speaks every 10 s) |
| A write that does not go through | 5 s |
| New connections per address | 5 at once, then 1 every 5 s |
| New connections overall | 20 at once, then 2 a second |
| Messages per connection | 20 at once, then 4 a second; more closes it |
| Wishes per guest | 5 at once, then 1 every 2 s; the last one of more waits its turn. Coming back does not reset it |
| Wishes granted without asking, over all | 10 at once, then 1 a second; more wait their turn |
| A wish the host has not answered | 60 s, then it is answered no |
| Session | 12 h |

Only the latest `now` is kept for a slow guest, so nothing piles up.

## The shared time

Two computers' clocks are often seconds apart, so a position used to be sent with its age
alone, and what a message took to come was not counted. While a session is open, each app
now asks the time to four servers of `pool.ntp.org` (SNTP, UDP port 123; `clock.rs`), then
every 20 minutes. The host sends the moment at which it read its player, and the guest
counts what has gone by since, the way included.

- The time has to be the one **most of the servers agree on**. It never sets the
  computer's own clock, and does not look at it either. One that answers alone is believed,
  within the bounds below.
- NTP is not encrypted or proven: someone on the way, or a bad server, can lie. So the
  result is used only when it is between the message's own age and 10 seconds more;
  otherwise the age is, as before. A lie moves nobody further than a slow network would.
- A server sees the address of whoever asks and that they want the time. The question
  holds random bytes, and nothing of the session, the anime or the app.
- When no server answers, everything works as it did without them.

## Following

Every 2 seconds, each side reads its own Jellyfin (`GET /Sessions`), and at once
when the host does something or a button is pressed. A pause pressed in the app
takes one or two seconds to reach the others, and one made in the player up to about
five. One or two readings that fail change
nothing. **The
Jellyfin user must be set in Settings → Anime tracking services** for Jellyfin to be used:
without it, the app could not tell the user's own playback from someone else's on
the same server. A session starts without Jellyfin while the media players are on.

The media players of the computer are read at the same pace. One takes part only
when it says where it is and whether it is paused, and can be paused, resumed and
moved. A player that does not say its position is left out: its episode would
bring everyone back to the start. A file counts only once its name was recognized
as an anime, by a stricter rule than for Jellyfin, since a player plays anything.

The host shares **one** player: the one they started with, while it is there.
Another player of the account takes its place only when it goes on with the same
episode. What it reads is sent as is. A guest:

1. compares the episode by its ids and its number. Different: **no command**,
   and the panel says so. One exception: when the host moves on to the episode
   right before or right after, in the same anime, a guest who was watching with
   them on the one they left is taken there too, once
   (see [Changing episode](#changing-episode));
2. does nothing for 6 seconds after a command, the time for Jellyfin to show it, or
   for 2 seconds when it already showed and the host paused or resumed since;
3. pauses or resumes to match, and moves if more than 3 seconds apart. When it
   pauses anyway it always goes to the host's exact time, so that everyone stands
   on the same image; when it resumes, only if more than 1 second apart. When both players
   say exactly where they are (a media player or a page, not Jellyfin) and stay more than half a second
   apart for three readings, it is brought closer, twice at most until the host does something. For a player that loads after
   each jump, it learns how far ahead to aim, and stops trying for a minute after
   3 jumps that missed;
4. **leaves the user alone.** What the user does is told from two things only:
   their own player's last reading, and what the app told it in the last 20
   seconds. A pause, a resume or a jump that neither explains means they took over:
   following stops until the host grants what they did to everyone, they press
   "Catch up", they play or pause as the host does again, or they go back beside the
   host themselves. The host has no say in it but by a yes to what they asked;
5. gives up after 3 commands in a row that changed nothing, until the host pauses
   or resumes, and says so.

Two limits of that:

- On Jellyfin and in a browser, a playback that falls back **15 seconds or less**
  while it goes on is taken for one that loads, since the seconds are counted while
  it stands still. So a guest who jumps back 10 seconds *there* is brought forward
  again. A jump made in the app's own player bar, or in a media player, is always
  theirs.
- When the user's player goes away and another of the account is on the episode,
  paused, it is left as it is until they press "Catch up".

Commands are `POST /Sessions/{id}/Playing/{Pause|Unpause|Seek}` with
`seekPositionTicks`, checked in Jellyfin's source (`SessionController`,
`PlaystateCommand`). The API key stays in the header, and a redirection is
followed only on the same server, never from HTTPS to HTTP. Only `Pause`, `Unpause`,
`Seek` and the change to a neighbouring episode exist in the code. A session that says it cannot be controlled
(`SupportsRemoteControl`) gets no command.

A target past the end of the episode is brought back to 5 seconds before it, for
a guest as for the host, and nothing is moved in an episode whose length Jellyfin
does not give. A host can still bring a guest near the end, and it then ends by
itself.

### Changing episode

Jellyfin's own "next track" does nothing when the player's queue holds only the
episode it plays. So the app asks the user's server for the neighbours of the
episode in its series (`GET /Shows/{series}/Episodes?adjacentTo=…`), then has the
player play one (`POST /Sessions/{id}/Playing?playCommand=PlayNow&itemIds=…`).
The item played always comes from the user's own server and never from the
session: the protocol has no field for one, and it did not change.

Only the host changes episode. A guest's app sees the host on the next or the
previous episode of the same anime, by its ids and number, and goes there by
itself, whether the host pressed the button or their player went on alone. It does so
only for a guest who follows, and once per move: a guest whose library lacks the
episode is left where they are, and one who goes back is not taken again. The
first episode of another season usually has other ids, so nobody is taken there.

In a media player there is no series to look in: the app asks the player for the
file after or before in its playlist, and nothing happens when there is none. It
then reads what is open. A playlist in another order opens another episode, and
nothing more is commanded there.

### The player bar

| Button | Host | Guest |
|---|---|---|
| Pause or resume | their own player, which everyone follows | their own player, so a wish for everyone ([below](#pausing-for-everyone)) |
| Previous or next episode | their own player, which everyone follows | off: only the host changes episode |

A button does what doing it in the player would. A press or a drag on the time
line jumps there, by the same rules: a host takes everyone along, and a guest
wishes it for everyone. Out of a session the bar shows and controls what the user
watches alone, by the same readings. All of it is off when the player takes no
commands.

### Pausing for everyone

A guest who pauses, resumes or jumps **in their own player** says so to the host,
with the time they are at (`ask`). The host's app then does one of two things:

| The host chose | What happens |
|---|---|
| **Ask me** (default) | The host reads "Ann wants everyone to pause at 12:34" and accepts or refuses |
| **Do it for everyone** | It is done at once, and the host is told who did it |

It can be changed at any time during the session, and what waits goes with it:
turned to **Do it for everyone**, the wishes on the host's screen are done at once, the last one
last; turned to **Ask me**, what was about to be done is asked.

Once granted, the host's own playback is paused or resumed **and moved to that
time**, and the guests follow the host as they always do. So everyone, the host
included, lands on the guest's timestamp, and there is still one playback to follow.
For someone who plays on, that time goes on too while the host makes up their mind.

The yes is said **once the host is there**, right after where they are. Whoever
wished follows again from then on, wherever the host went: when two people act at
the same moment, the last one counts and both end there.

A yes is only ever to the wish that was read: each has a number, one that was
replaced meanwhile is refused, and so is a yes within half a second of the
question. A wish more than 30 seconds away from the host is called a jump, even
when it also pauses.

- It has to be the episode the host is on, checked when the wish arrives and
  again on a fresh reading when it is carried out.
- Until it is granted, the guest who asked is on their own, as before. If it is
  refused they stay so until they press "Catch up", or simply play again: they are
  then brought back to the others. What they do meanwhile is asked again.
- One wish per guest: a newer one replaces it. One that comes too soon after the
  others is held for a moment and never refused, so pressing pause again and again
  ends where the last press said. Being together again, on the way back, or on another
  episode, withdraws it.
- What a guest does while the host cannot be heard is wished once they are back,
  unless it is over a minute old.
- A granted wish that the host's player did not carry out is answered no.
- What a guest's player does before they were together once is nobody's wish: an
  episode that opens paused does not pause everyone.

## Threat model

**What is protected**

1. Control of a person's playback.
2. What the group is watching, and when.
3. Each person's Jellyfin: address, user, key, library.
4. The session's link, and who is in.
5. The host's computer, which accepts connections.

**Who might attack, and what stops them**

| Attacker | Tries to | Stopped by |
|---|---|---|
| **Eavesdropper** on the network | read | Encryption, one frame size, forward secrecy |
| **Man in the middle** | read, change, pose as the host | The host's key is in the link; every frame is authenticated and counted |
| **Scanner or guesser** with no link | get in, learn what runs here | 256-bit secret, no answer without it, the same silence whatever is sent, open only during a session, to private addresses only unless the user opened it to the internet, and then to strangers only while the link is new. The port is always the same, so whoever scans for it learns that this app may be hosting, and nothing more |
| **Someone who finds the link** | get in | The host accepts by hand, the link expires, can be replaced, and dies with the session. While waiting they learn only that a session exists |
| **Malicious guest** | move everyone, crash, flood, pose as someone, stay | By default each wish waits for the host, and a yes cannot be turned to another wish. With "Do it for everyone", a wish can only pause, resume or move, on the episode the host plays, at the pace of the limits, and the host sees whose it is and can take the right back or remove them; checked types; limits; the host's key cannot be faked with the link; a name is fixed once accepted, and numbered when taken; removal bans and replaces the link. A guest learns nothing about the others |
| **Malicious host** | take over a guest's Jellyfin, read their library | A guest only obeys "this episode, this position, paused or not", on their own playback, when the episode is the same, and follows to the episode right beside it when they were watching with the host. No other command exists, and what is played is always looked up on the guest's own server. The host learns the guest's name (typed by them), address and standing, nothing of their Jellyfin |
| **Malicious link** | make the app connect anywhere | Only private addresses, or a public one that the link announces and the dialog tells of; never one of the user's own network disguised as public; only after the user presses Join; 50 random-looking bytes are sent at most before the host has proven its key |
| **Compromised relay or VPN node** | read, change, pose as the host | There is no relay in the app. Between the two ends, a VPN node or router is the eavesdropper and man in the middle above. It can cut, delay, and see who talks when |
| **A time server, or someone between it and the user** | shift what everyone sees | The time is believed only within 10 seconds of what the message says of itself, and only when most servers agree |
| **Another program on this computer** | read the link or the keys | Not stopped: it can read the clipboard, the app's memory and the Jellyfin settings anyway |

**Logs** hold only what happened ("a guest was refused"): no link, key, name or
address. The types that hold secrets print as a placeholder.

## Remaining risks

- **The link is only as private as the way it is sent.** Whoever reads it can
  ask to join; the host must recognize the name, and **a name proves nothing**.
  When in doubt, ask on another channel, or refuse and make a new link.
- **Clipboard.** Windows can keep clipboard history and sync it to a Microsoft
  account. The link can then stay there; it is dead once the session ends.
- **The link holds the host's private address.** If Jellyfin runs on that same
  computer, the address is the same one (without Jellyfin's port or anything
  else). Whoever a person talks to over a network always sees their address.
- **A private address is not always a private network.** A public VPN service
  (Mullvad and others) gives a `10.x` address on a network shared with its other
  customers, and some internet providers do the same with `100.64.0.0/10`. The
  app cannot tell these from a home network: the dialog names each network card
  and says so. On such a card, strangers may reach the port, and would still
  need the link.
- **Public Wi-Fi.** Others on it can reach the port and see that something
  answers there. They cannot get in or read. They can try to block joining by
  filling the places, each for 5 seconds at most.
- **The next file of a media player is whatever its playlist holds.** A host who
  goes on makes a guest's player open it, once, and only while they follow.
- **mpv's line in its configuration** lets any program of the same user control mpv,
  which can start programs. It is added only after the user says yes.
- **A shared Jellyfin account.** What another person does on it can be taken for
  the user's, shared, or paused. The app keeps to one player as long as it can.
- **Someone who took over tells the host where they are**, by the wish. A host who
  says yes and comes to that very place follows them, and is then followed again.
- **Three friends of bad faith can use up "Do it for everyone" for the others**, whose wishes
  then wait their turn until the host acts.
- **A host who says yes and lies about it gets the guest back.** Whoever wished for
  everyone follows from the yes on, wherever the host went.
- **A host can lead a guest from episode to episode**, one at a time and only while
  they follow. Each episode opened that way can end up marked as started or
  watched in their Jellyfin.
- **"Do it for everyone" trusts everyone who is in.** A guest who was let in can then pause
  or move everyone's episode, back and forth, until the host changes the setting
  or removes them. That is what it is for, and why it is not the default.
- **Being moved near the end can count as watched**, for Jellyfin or for the
  app's own list, whether by a host or by a granted wish.
- **Someone with a valid link can be a nuisance**: refused, they can ask again
  under a new key, at the pace of the limits above. A new link ends it.
- **On Linux**, a computer may answer on one of its addresses to a neighbour on
  another of its networks. That neighbour has a private address too, and still
  needs the link.
- **A session opened to the internet can be seen and bothered.** Whoever scans the port
  while the link is new sees that something listens and hangs up without a word. From many
  addresses at once, they can take the places kept for handshakes and keep new friends
  from joining for a while. They get no further. A flaw nobody knows of in the code that
  reads the first bytes (`snow`, tokio, the system) would be within their reach, which a
  VPN avoids.
- **A rule made by hand stays in the router** until its owner removes it, and so does the
  app's on a router that knows no end to rules, after a crash. Without a session nothing
  listens behind it.
- **UPnP lets any program of the home open ports.** The app only uses it when it is on; turning it
  on in a router for the app's sake lets the others use it too. Setting the port by hand avoids
  that.
- **Whoever controls the router, or passes for it at home, can lie to the app**: about the public
  address, so that the link leads nowhere or to someone who cannot answer for the session's
  key, or about the rule.
- **A router that cannot say which rules it has** may let the app write over one the user made for
  this same computer and port, and lose it when the session ends.
- **When Windows shuts down or signs out**, the app is not given the time to have the router close
  the port, which then stays up to an hour, with nothing listening behind.
- **The copy that gets an administrator's rights is the app's own file.** Whoever can replace it is
  given them with the user's yes, as with any program kept in the user's own folders. It takes
  the libraries of Windows from Windows' folder alone.
- **The firewall's rule lets the whole network reach the port** while a session is open, public
  Wi-Fi included if the host opens one there.
- **The link then holds the home's public address**, and each side sees the other's.
- **A router set to forward ports** by its owner, that also hides where a
  connection comes from, could make an internet visitor look local. They would
  still need the link.
- **Traffic shape.** The size is hidden, the rhythm is not: an observer sees
  that a session runs, between which addresses, and for how long.
- **The host sees each guest's address and can lie** about what is playing. The
  worst outcome is a playback that pauses or jumps within the same episode.
- **No audit.** `snow` has had no formal audit. This code was attacked by AI
  reviewers (see below), which is not an audit by a security professional.
- **Memory.** Secrets are wiped when dropped where the code holds them; copies
  made by libraries, the clipboard or the screen are not covered.

## What is not done

- No relay, no public IPv6 address and no other way than UPnP to ask a router (NAT-PMP, PCP):
  friends across the internet need the host's own port, or a VPN.
- No chat, and no message from one guest to another.
- No list of guests for the guests.
- No media player or page that does not say where it is or cannot be moved.
- No opening of the link by the system: it is pasted.
- No saved sessions, no return after the app was closed.

## What was checked

**By tests** (`cargo test -p teto together`, `cargo test -p state together`),
over loopback sockets:

- the handshake with a wrong secret (no byte comes back), a wrong host key, a
  replaced link, an expired link, and garbage sent to the port;
- frames that were changed, replayed, reordered, reflected, taken from another
  connection, cut short, or announced with any other length;
- unknown, repeated, missing and out-of-range fields, another version, messages
  out of turn, from a guest and from a host;
- nothing but "waiting" before the host accepts; refusal; removal, with the old
  link, a new key, and the old key on the new link; coming back after a cut;
- every limit: connections, waiting, guests, rates by address and over all, a
  flood, silence, no answer from the host;
- the addresses that are allowed and refused, IPv4 written as IPv6 included;
- the list of every field a message can hold, and that no link, key, name or
  address is in the logs or in printed values;
- a stand-in router: the rule added, renewed as one without an end by an old one, removed; the
  rules of others left alone; a no; what is beyond it; answers from anyone else dropped;
- which rules of a firewall let the session be reached, and that the copy of the program that
  adds one takes a port and nothing else;
- the follow rules, then a host and a guest with a fake Jellyfin each, from one
  server to the other;
- a guest in a stand-in media player who follows a host on Jellyfin, on to the next
  file included, and a host in one, whose file, folder and player are never told.

**By simulation** (`simulation.rs`): a host and three guests over hours, with
players that obey up to 5 seconds late, load up to 8 seconds after a jump, or
stand still for up to 14. Nobody is dropped, and nothing is wished that no user
did. The host there is the real one, wishes, limits and answers
included, and a host with two guests goes through both rules and every change from
one to the other: each of the three pausing, resuming and jumping, at once or one
after the other, pressing up to 30 times in a row, told yes, no or nothing.

**By running the app** (Windows 11): two copies with throwaway
profiles on one computer, on the loopback address, each with its own fake
Jellyfin. Seen to work: opening for a chosen number of people, asking, accepting,
the host asked about a pause and saying yes, then no, catching up; with "Do it
for everyone", a guest's pause, resume and jump; a pause ten minutes away; the
host's own pause and resume; removal. Nothing moved on its own while everyone
only watched, and the port was open on the loopback address only. A first run
had found that some answers never reached the guest, which no test had seen.

**By running three copies** (Windows 11, the loopback address), each on its
own page in Firefox, Firefox and Edge, with real clicks. Seen to end on the same second:
a pause said yes to; one refused, then played again; a change to "Do it for everyone"
while someone waited; seven presses in a row; two people pressing at once; a jump on the
time line in both rules; the next and the previous episode; a pause made in the browser
itself. The port was the fixed one, closed with the session and opened again at once. The
runs found what the tests had not: time spent paused was taken for loading, the buttons
could show what was no longer true, and an address shown without `http://` was guessed.

**By a red team**: three AI reviewers, each told to break one side
of it (outsiders and cryptography, malicious or unlucky insiders, leaks and the
app around it), with proofs run against the code. None got in without the link,
read or changed a message, moved anyone while the host is asked without a yes, or
got anything of a Jellyfin through a session. What they did break was fixed, with
a test for most of it:

| Found | Now |
|---|---|
| The Jellyfin key followed a redirection to any server | Only on the same server |
| A yes could be given to a wish swapped at the last moment | Each wish has its number |
| A host who moved all the time, or came beside someone, got them back | The host has no say in who took over |
| A player that loads, or obeys late, was taken for its user, and moved everyone | Commands and loading are told apart from the user |
| A guest whose player loads 3 seconds was dropped | It aims ahead |
| A second player of the account took the place of the first | One player is kept |
| Someone let in could come back under a friend's name | The accepted name stays |
| "Removed" could be shown for someone just cut, who came back | Removal goes by their key |
| An old link kept those already asking | They go with it |
| One spoiled frame ended the session for a guest | They come back as after a cut |
| The port told itself apart by when it hung up | Always the same delay |
| A wish could be lost while the panel said it was asked | It waits for the next reading |
| An unreadable answer of Jellyfin was quoted in the log | Only where and why |

**By a second review**: an AI reviewer read the router, the firewall and the port with
nobody's conclusions. It found no way into a session that was not opened to it, and twelve
defects, fixed since: rules of the Store's apps taken for the app's, a rule left in the router when
the app quits, when the router is slow or writes the name its own way, a port shared with another
program, a user's rules written over or removed, and waits without an end among them.

**Not checked**

- A session with a real media player. mpv alone was read and commanded for real, out of a
  session; what was tried of the others is in [players.md](players.md).
- Two computers, a home network, a VPN, IPv6, a session across the internet, or a real router
  asked to open the port. A router was only told apart with
  UPnP off and on, and the rule was added to the Windows firewall and found again.
- A real Jellyfin and its players: whether each obeys the commands, how exact
  the position it reports is, and whether an API key without a user is enough to
  send them. The requests follow Jellyfin's source, as read in December 2026.
- A session on Linux or macOS. The app was used on a Linux desktop, but a session was not checked
  there. The firewall rule (Windows) and the search for the router have code of their own for each
  system.
- A review by a security professional.
