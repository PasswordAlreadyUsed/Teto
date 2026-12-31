# Settings screens, service cards and connection prompts

Implementation: `crates/views/src/screens/settings/` (`mod.rs` owns
`SettingsView`, routing, search; one file per page area). Page/tab taxonomy is
`router::SettingsPage` / `router::SettingsTab` (`crates/router/src/lib.rs`).

## Tabs and pages

| Tab (`SettingsTab`) | Pages (`SettingsPage`) | Notes |
|---|---|---|
| General | Providers, Detection, General, About | Sections of one scrolling tab. General holds the first screen, the language, what closing the window does (`Closing`: ask, stay in the tray or quit; the first close asks and keeps the answer, `views::shared::confirm`), the tray icon and the Session button |
| Appearance | Appearance, PlayerBar | Themes, sizes and motion, then the player bar |
| Integrations | Discord | The status drawn as it is sent, the choices about it and an application of the user's own; see [discord.md](discord.md) |
| Keybinds | Keybinds | The shortcuts of `crates/input/src/shortcuts.rs` |

A `settings.toml` with fields the app does not know loads, and a save leaves them as the user
wrote them
(`crates/state/src/settings/file.rs`).

Drill-in (opened from a row on the Providers page): **Accounts**, the anime tracking services,
this doc's focus.

The Providers page (`accounts_groups()` in `accounts.rs`) is one row, the anime tracking one
(below). Settings
search matches slot titles/details (`slot_meta` in `mod.rs`); the Teto cards
slot is searchable as `settings-accounts` /
`settings-accounts-detail` ("Anime tracking services").

The General tab's **Detection** section (`detection_groups()` in `scan.rs`)
holds the global scan values; see [scan-settings.md](scan-settings.md).

## The anime tracking services (Accounts drill-in)

Route: `Destination::Settings(SettingsPage::Accounts)`. The page itself is
just the cards (`accounts_page_groups()` → one untitled group,
`Slot::TetoCards`), headed by the `profile()` card (the account's name, else "On this computer"). Everything
interactive lives on the cards and their prompts, in
`crates/views/src/screens/settings/accounts.rs`:

- `accounts_link_row()` — the row on the Providers page that opens this page.
  It ends with the four service marks (configured = full foreground, unconfigured = faint), and
  those of the other services once signed in to, and carries an `aria_description` of what is watched
  now (`settings-teto-now`) or that nothing is detected yet
  (`settings-teto-nothing`).
- `teto_service_cards()` — one `ProviderCard` per service (defined lower
  in `accounts.rs`), in a 1-column
  (tight) or 2-column grid, order: Jellyfin, the media players,
  MyAnimeList, AniList, Nautiljon, Offline, the five other services, then the user's sites. Clicking a card opens its prompt. Card state:
  - *Signed out* (nothing stored): no status text, "Sign in" offer.
  - *Signed in*: status text ("In use" for Jellyfin while
    `jellyfin_ready()`; "Signed in" for the other three), and the offer
    becomes a hover disconnect (log-out) button — `teto_disconnect_button`
    → `disconnect_teto_service`.
  - "Configured" predicates are `state::Teto::{jellyfin_ready,
    mal_configured, anilist_configured, nautiljon_configured}` — MAL and
    AniList count as configured once an access token is stored, Nautiljon
    with username + password.
  - *Uploads* (MAL, AniList, signed in): the card ends with the switch "Send
    what I watch" (`upload_tools`), and the status text says where they stand
    (`upload_status`): anime to send, not sent, or a sign-in to redo. When
    something waits, is paused or was not sent, a button opens the report. See
    [upload.md](upload.md). Disconnecting forgets that it was allowed.
  - *Nautiljon* has the same switch, which asks first (`Kind::Unofficial`)
    because the site has no official way in, and a button to its pace
    (`settings/pace.rs`, the steppers of the scan settings). See
    [nautiljon.md](nautiljon.md).
  - *Signing in* (MAL, AniList): while the browser is open the offer is
    **Cancel** (`teto_cancel_button`) and the card does not open its prompt.
  - Icons: Jellyfin via `shared::marks::ProviderMark::Jellyfin`; MAL /
    AniList / Nautiljon from `assets/icons/common/{mal,anilist,nautiljon}.svg`.
    The marks draw in their brand
    colour while connected — Jellyfin `#00a4dc` while it is the service in
    use, MAL `#2e51a2` and AniList `#02a9ff` while their card is `lit`
    (credentials stored), warming to the colour under the pointer otherwise.
    Nautiljon's card is `lit` once connected too, in the theme's primary colour; the row that opens this page draws all four
    marks in the foreground when configured and faint when not
    (`accounts_link_row`).
- `tracker_cards()` (`settings/trackers.rs`) — the cards of the other services, after Offline and
  before the user's sites: five accounts with a prompt of their own (`account_modal`). The row that opens this page shows
  their marks once they are signed in to. See [other-services.md](other-services.md).
- `sync_mode_row()` — under the cards, "Keep my lists in sync": Automatic or
  Manual, see [sync.md](sync.md#automatic-or-manual).
- `teto_prompt_modal(service)` — a `ui::Modal` (420px) per service, rendered
  from `SettingsView` when `teto_prompt: Option<TetoPrompt>` is set
  (`mod.rs`, alongside the other dialogs). One `TetoPrompt` enum value
  (`Jellyfin | Mal | Anilist | Nautiljon | Account(service)`) selects fields from
  `TetoPromptSpec` (modal id, title, detail, field+label pairs, save fn).
  Fields are dedicated `Entity<ui::Input>`s on `SettingsView`
  (`teto_prompt_*`), prefilled on open by `open_teto_prompt`:
  addresses/usernames/Client IDs from settings or vault are filled;
  **secrets start blank, and a blank secret on save keeps the stored one**.

### Prompt contents per service

| Service | Fields (Fluent labels abbreviated) | Primary action | Secondary actions |
|---|---|---|---|
| Jellyfin (`teto-prompt-jellyfin`) | Server address, user filter, API key (masked) | Save → `save_teto_prompt_jellyfin` (always sets `enabled = true`; empty key keeps the stored key) | — |
| MyAnimeList (`teto-prompt-mal`) | Client ID, client secret (optional, masked), access token (masked) | Sign in → `sign_in_from_prompt` (browser) | Save → `save_teto_prompt_credentials` (pasted token); Validate MyAnimeList → `validate_teto_mal` (stored token) |
| AniList (`teto-prompt-anilist`) | Client ID, client secret (masked), access token (masked) | Sign in → `sign_in_from_prompt` (browser) | Save → `save_teto_prompt_credentials` (pasted token); Validate AniList → `validate_teto_anilist` |
| Nautiljon (`teto-prompt-nautiljon`) | Username, password (masked) | Save → `save_teto_prompt_credentials` | Restore Nautiljon → `validate_teto_nautiljon` (`restore_or_login`; stores the new cookie jar) |

Save paths, vault keys and toasts are tabulated in
[data-flow.md](data-flow.md#3-settings-actions--state--teto). Vault key names
are listed in [storage.md](storage.md#teto-secrets-dpapi-vault).

Both applications must register `http://localhost:42429/callback` as their
redirect URL. A refused MyAnimeList token is renewed once by *Validate*, a sync
and an upload. What the prompts do **not** do (host-side): no Jellyfin "test
connection" button,
and no detection-settings fields: the sliders button of the card opens them
([scan-settings.md](scan-settings.md)).
