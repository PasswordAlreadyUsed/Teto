toast-file-dialog-failed = Could not open the file dialog
toast-background-image-failed = Could not show that image as the background

# trouble
trouble-retry = Try again
toast-settings-broken = Fix line { $name } of settings.toml to save changes
toast-tray-unavailable = There is no system tray to put the icon in
toast-link-copied = Link copied
toast-keybind-taken = { $name } no longer has that shortcut
toast-teto-jellyfin-saved = Jellyfin settings saved. Detection updated.
toast-teto-validate-ok = Connected as { $name }.
toast-teto-validate-failed = Validation failed.
toast-detection-save-failed = Couldn't save the correction.
toast-teto-secret-saved = Saved to the vault.
toast-teto-disconnected = Disconnected.
toast-teto-secret-kept = Nothing typed — the stored value is kept.
toast-teto-signin-opened = Finish signing in in your browser.
toast-teto-signin-failed = Sign-in failed.
toast-site-saved = { $name } saved
toast-site-removed = { $name } removed
toast-site-save-failed = Couldn't save your tracking sites.
toast-theme-delete-failed = Cannot delete { $name }
toast-example-copied = Example copied
toast-settings-save-failed = Settings could not be saved
toast-settings-overwritten = settings.toml changed on disk, so your last change was not saved

toast-sample-plain = Event has been created
toast-sample-done = Saved to your library
toast-sample-info = Arrive 10 minutes before the event.
toast-sample-warning = Your session ends in five minutes
toast-sample-failed = The server could not be reached
toast-sample-loading = Uploading your list
toast-sample-event = Event created
toast-sample-event-detail = Sunday, December 3 at 9:00 AM
toast-sample-delete = Deleted { $name }
toast-sample-undo = Undo
toast-sample-cancel = Cancel
toast-sample-undone = Undone
toast-sample-queued = { $name } added to your list
toast-sample-long = This toast says a good deal more than the others, so the text has to wrap onto a second and maybe a third line without pushing the close button out of the card
toast-sample-saving = Saving { $name }
toast-sample-saved = Saved { $name }
toast-sample-save-failed = { $name } could not be saved
toast-sample-save-failed-detail = The server answered 503 Service Unavailable
toast-sample-lasting = This one stays until you close it
toast-sample-burst = Toast number { $name }
toast-watchlist-failed = Your list could not be changed
toast-watchlist-added = { $name } was added to your list
toast-watchlist-added-unknown = { $name } was added as you typed it: the anime was not recognized. Give it an ID to send it to your services
toast-watchlist-completed = { $name } was already in your list: what you typed was added to it
toast-watchlist-known = { $name } was already in your list. Nothing changed
toast-removal-done = { $name } was removed
toast-removal-stopped = { $name } was not removed
toast-watchlist-exported = { $count ->
    [one] Exported { $count } anime
   *[other] Exported { $count } anime
}
toast-sync-running = Reading your { $name } list
toast-sync-done = { $count ->
    [one] Lists synced, { $count } anime changed
   *[other] Lists synced, { $count } anime changed
}
toast-sync-ahead = { $count ->
    [one] { $count } anime can be sent to your services
   *[other] { $count } anime can be sent to your services
}
toast-upload-done = { $count ->
    [0] Your services already had everything
    [one] { $count } anime sent
   *[other] { $count } anime sent
}
toast-upload-troubled = { $count ->
    [one] { $count } anime was not sent
   *[other] { $count } anime were not sent
}
toast-upload-stopped = { $name } was not sent
toast-secrets-locked = Your desktop's keychain did not open, so the saved accounts can't be read. Unlock it, then start Teto again.
toast-token-ends = Your { $name } access token ends soon. Create a new one, then paste it in Settings, under Services.
toast-upload-sign-in = Sign in to { $name } again to keep sending what you watch
toast-upload-paused = Sending to { $name } is paused
toast-upload-accounts = Open accounts
toast-sync-same = Your list is up to date
toast-sync-troubled = The sync did not go all the way
toast-sync-nothing = Connect a tracking service to sync your list
toast-resume-failed = The episode could not be opened where you left it
toast-watchlist-lost = Your list was not found, so an empty one was made. Sync to fill it again from your services.
toast-sync-details = Details
toast-mpv-added = The line was added. Restart mpv to use it
toast-mpv-on = mpv is already set up. Restart it if it was open
toast-mpv-set = mpv's configuration already has this option, turned off or for one profile only. It was left as it is
toast-mpv-failed = mpv's configuration could not be read or changed
toast-players-saved = Media players saved

# discord
toast-discord-application-saved = Application ID saved
toast-discord-application-removed = Application ID removed. The status goes under Teto's application
