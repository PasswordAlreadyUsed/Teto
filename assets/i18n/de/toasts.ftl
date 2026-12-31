toast-file-dialog-failed = Der Dateidialog ließ sich nicht öffnen
toast-background-image-failed = Dieses Bild konnte nicht als Hintergrund angezeigt werden

# trouble
trouble-retry = Erneut versuchen
toast-settings-broken = Korrigiere Zeile { $name } in settings.toml, um Änderungen zu speichern
toast-tray-unavailable = Es gibt keinen System-Tray für das Symbol
toast-link-copied = Link kopiert
toast-keybind-taken = { $name } hat dieses Tastenkürzel nicht mehr
toast-teto-jellyfin-saved = Jellyfin-Einstellungen gespeichert. Erkennung aktualisiert.
toast-teto-validate-ok = Verbunden als { $name }.
toast-teto-validate-failed = Prüfung fehlgeschlagen.
toast-detection-save-failed = Die Korrektur konnte nicht gespeichert werden.
toast-teto-secret-saved = Im Tresor gespeichert.
toast-teto-disconnected = Getrennt.
toast-teto-secret-kept = Nichts eingegeben – der gespeicherte Wert bleibt erhalten.
toast-teto-signin-opened = Schließe die Anmeldung in deinem Browser ab.
toast-teto-signin-failed = Anmeldung fehlgeschlagen.
toast-site-saved = { $name } gespeichert
toast-site-removed = { $name } entfernt
toast-site-save-failed = Deine Tracking-Seiten konnten nicht gespeichert werden.
toast-theme-delete-failed = { $name } kann nicht gelöscht werden
toast-example-copied = Beispiel kopiert
toast-settings-save-failed = Die Einstellungen konnten nicht gespeichert werden
toast-settings-overwritten = settings.toml wurde auf der Festplatte geändert, daher wurde deine letzte Änderung nicht gespeichert

toast-sample-plain = Termin wurde erstellt
toast-sample-done = In deiner Bibliothek gespeichert
toast-sample-info = Komm 10 Minuten vor dem Termin.
toast-sample-warning = Deine Sitzung endet in fünf Minuten
toast-sample-failed = Der Server war nicht erreichbar
toast-sample-loading = Deine Liste wird hochgeladen
toast-sample-event = Termin erstellt
toast-sample-event-detail = Sonntag, 3. Dezember, 9:00 Uhr
toast-sample-delete = { $name } gelöscht
toast-sample-undo = Rückgängig
toast-sample-cancel = Abbrechen
toast-sample-undone = Rückgängig gemacht
toast-sample-queued = { $name } zu deiner Liste hinzugefügt
toast-sample-long = Diese Meldung sagt deutlich mehr als die anderen, daher muss der Text auf eine zweite und vielleicht dritte Zeile umbrechen, ohne den Schließen-Button aus der Karte zu schieben
toast-sample-saving = { $name } wird gespeichert
toast-sample-saved = { $name } gespeichert
toast-sample-save-failed = { $name } konnte nicht gespeichert werden
toast-sample-save-failed-detail = Der Server antwortete mit 503 Service Unavailable
toast-sample-lasting = Diese Meldung bleibt, bis du sie schließt
toast-sample-burst = Meldung Nummer { $name }
toast-watchlist-failed = Deine Liste konnte nicht geändert werden
toast-watchlist-added = { $name } wurde zu deiner Liste hinzugefügt
toast-watchlist-added-unknown = { $name } wurde so hinzugefügt, wie du es eingegeben hast: Der Anime wurde nicht erkannt. Gib eine ID an, damit er an deine Dienste gesendet wird
toast-watchlist-completed = { $name } war schon in deiner Liste: Was du eingegeben hast, wurde hinzugefügt
toast-watchlist-known = { $name } war schon in deiner Liste. Nichts wurde geändert
toast-removal-done = { $name } wurde entfernt
toast-removal-stopped = { $name } wurde nicht entfernt
toast-watchlist-exported = { $count ->
    [one] { $count } Anime exportiert
   *[other] { $count } Animes exportiert
}
toast-sync-running = Deine Liste { $name } wird gelesen
toast-sync-done = { $count ->
    [one] Listen synchronisiert, { $count } Anime geändert
   *[other] Listen synchronisiert, { $count } Animes geändert
}
toast-sync-ahead = { $count ->
    [one] { $count } Anime kann an deine Dienste gesendet werden
   *[other] { $count } Animes können an deine Dienste gesendet werden
}
toast-upload-done = { $count ->
    [0] Deine Dienste hatten schon alles
    [one] { $count } Anime gesendet
   *[other] { $count } Animes gesendet
}
toast-upload-troubled = { $count ->
    [one] { $count } Anime wurde nicht gesendet
   *[other] { $count } Animes wurden nicht gesendet
}
toast-upload-stopped = An { $name } wurde nicht gesendet
toast-secrets-locked = Der Schlüsselbund deines Desktops konnte nicht geöffnet werden, daher können die gespeicherten Konten nicht gelesen werden. Entsperre ihn und starte Teto dann neu.
toast-token-ends = Dein Zugriffstoken für { $name } läuft bald ab. Erstelle ein neues und füge es dann in den Einstellungen unter Dienste ein.
toast-upload-sign-in = Melde dich erneut bei { $name } an, damit weiter gesendet wird, was du schaust
toast-upload-paused = Das Senden an { $name } ist pausiert
toast-upload-accounts = Konten öffnen
toast-sync-same = Deine Liste ist auf dem neuesten Stand
toast-sync-troubled = Die Synchronisierung ist nicht ganz durchgelaufen
toast-sync-nothing = Verbinde einen Tracking-Dienst, um deine Liste zu synchronisieren
toast-resume-failed = Die Folge konnte nicht an der Stelle geöffnet werden, an der du aufgehört hast
toast-watchlist-lost = Deine Liste wurde nicht gefunden, daher wurde eine leere angelegt. Synchronisiere, um sie aus deinen Diensten wieder zu füllen.
toast-sync-details = Details
toast-mpv-added = Die Zeile wurde hinzugefügt. Starte mpv neu, um sie zu nutzen
toast-mpv-on = mpv ist schon eingerichtet. Starte es neu, falls es offen war
toast-mpv-set = Die Konfiguration von mpv enthält diese Option schon, ausgeschaltet oder nur für ein Profil. Sie wurde unverändert gelassen
toast-mpv-failed = Die Konfiguration von mpv konnte nicht gelesen oder geändert werden
toast-players-saved = Mediaplayer gespeichert

# discord
toast-discord-application-saved = Application ID gespeichert
toast-discord-application-removed = Application ID entfernt. Der Status läuft über Tetos Anwendung
