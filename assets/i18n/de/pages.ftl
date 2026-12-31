members-title = Mitglieder

# home page
home-detection = Erkennung
home-detection-empty = Noch nichts erkannt. Starte einen Anime in Jellyfin, in einem Mediaplayer oder auf einer deiner Tracking-Seiten, dann erscheint er hier.
home-history = Seit dem Öffnen der App gesehen
home-watched-episode = Folge { $episode } · { $source }
home-watched-season = Staffel { $season }, Folge { $episode } · { $source }
home-detection-heading = { $series } — Staffel { $season }, Folge { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Quelle
home-detection-state = Status
home-detection-state-unknown = Seite offen, Wiedergabe unbekannt
home-detection-state-silent = Seite offen, kein Ton
home-detection-state-playing = Läuft
home-detection-state-paused = Pausiert
home-detection-state-stopped = Gestoppt
home-detection-kind = Art
home-detection-kind-episode = Folge
home-detection-kind-movie = Film
home-detection-progress = Fortschritt
home-detection-percent = { $percent } %
home-detection-counted = Zählt als gesehen
home-detection-counted-yes = ja
home-detection-counted-no = noch nicht
home-detection-year = Jahr
home-detection-jellyfin-ids = Jellyfin-IDs
home-detection-resolved = Zugeordnet
home-detection-retained-ids = Behaltene IDs
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Poster von { $site } für { $title }
home-detection-open = Seite von { $title } auf { $site } öffnen
home-detection-correct = Manuelle Korrektur
home-detection-fix-title = Erkennung korrigieren
home-detection-fix-detail = Wähle den richtigen Anime oder trage seine IDs ein. Die Korrektur wird gespeichert und bei den nächsten Erkennungen dieses Animes angewendet.
home-detection-fix-search = Anime suchen
home-detection-fix-search-hint = Titel des richtigen Animes
home-detection-fix-no-results = Für diesen Titel wurde kein Anime gefunden
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 Folge
       *[other] { $count } Folgen
    }
home-detection-fix-mal = MyAnimeList-ID
home-detection-fix-mal-hint = z. B. 41491
home-detection-fix-anilist = AniList-ID
home-detection-fix-anilist-hint = z. B. 116752
home-detection-fix-anidb = AniDB-ID
home-detection-fix-anidb-hint = z. B. 15459
home-detection-fix-nautiljon = Nautiljon-Seite
home-detection-fix-nautiljon-hint = Seitenadresse oder Kürzel
home-detection-fix-nautiljon-note = Bleibt es leer, wird die Seite anhand der Titel des Animes gesucht.
home-detection-fix-invalid = IDs bestehen nur aus Zahlen.
home-detection-fix-empty = Wähle einen Anime oder gib mindestens eine ID oder eine Nautiljon-Seite ein.
home-detection-fix-save = Korrektur speichern
home-recently-added = Kürzlich hinzugefügt

# quick search
powerbar-title = Schnellsuche
powerbar-open = Öffnen

# search page
search-placeholder = Nach welchem Anime suchst du?
search-submit = Suchen
search-hint = Gib einen Titel ein, um einen Anime aus deiner Liste zu finden oder einen neuen hinzuzufügen.
search-running = Suche läuft…
search-list-only = Nichts in deiner Liste. Die Anime-Datenbank ist noch nicht bereit.
search-listed = In deiner Liste
search-known = Nicht in deiner Liste
search-add = Hinzufügen
search-no-matches = Kein Anime gefunden
search-results = Ergebnisse

# player bar
player-position = Position

# the anime list kept on this computer
watchlist-empty = Deine Liste ist leer. Füge einen Anime hinzu oder schau einen: Er wird aufgenommen, sobald eine Folge als gesehen zählt.
watchlist-not-loaded = Deine Liste konnte nicht geladen werden.
watchlist-add = Anime hinzufügen
watchlist-add-title = Anime hinzufügen
watchlist-edit = Bearbeiten
watchlist-edit-title = Anime bearbeiten
watchlist-remove = Von meiner Liste entfernen
watchlist-remove-title = Von meiner Liste entfernen
watchlist-remove-detail = „{ $name }“ von deiner Liste entfernen? Folgen, Wertung und Daten gehen hier verloren. Der Eintrag bei deinen Diensten bleibt erhalten.
watchlist-remove-detail-services = „{ $name }“ von deiner Liste entfernen? Folgen, Wertung und Daten gehen hier verloren. Der Eintrag bei deinen Diensten bleibt erhalten, außer du hakst sie an.
watchlist-remove-from = Auch bei { $service } entfernen
watchlist-remove-from-note = Bei einem Dienst ist das endgültig: Folgen, Wertung, Daten und Notizen dort werden gelöscht, und die App kann sie nicht wiederherstellen.
watchlist-remove-confirm = Entfernen
watchlist-next = Eine weitere Folge als gesehen markieren
watchlist-voices = Synchronsprecher anzeigen
home-anime = Meine Animes
home-anime-empty = Deine Liste enthält noch keinen Anime
anime-last-viewed = Zuletzt gesehen am { $date }
anime-not-viewed = Noch nicht gesehen
resume-episode = Folge { $episode } abspielen ({ $source })
resume-film = Film fortsetzen ({ $source })
anime-studio = Studio
anime-tag = Genre
anime-sort-viewed = Zuletzt gesehen
anime-sort-title = Titel
anime-sort-progress = Fortschritt
anime-sort-score = Wertung
anime-sort-count = Anzahl der Animes
anime-open-on = Auf { $site } öffnen
anime-reading = Deine Liste wird gelesen…
anime-none-watched = Die Animes, die du schaust, erscheinen hier
anime-no-details = Die Anime-Datenbank hat hier nichts zu den Animes deiner Liste
voices-title = Synchronsprecher
voices-row = { $name }, { $characters }
voices-idle = Schau einen Anime, um seine Synchronsprecher zu sehen
voices-language = Sprache der Stimmen
voices-original = { $language } (Original)
voices-missing = Für die Sprache, die du schaust ({ $language }), ist kein Synchronsprecher bekannt. Hier sind die Originale.
voices-none = Für diesen Anime ist in dieser Sprache kein Synchronsprecher bekannt
voices-failed = AniList hat nicht geantwortet
voices-source = Seine Seite auf { $site } ansehen
voices-more = Mehr
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Status
watchlist-status-all = Alle
watchlist-status-watching = Wird geschaut
watchlist-status-rewatching = Wird erneut geschaut
watchlist-status-completed = Abgeschlossen
watchlist-status-on-hold = Pausiert
watchlist-status-dropped = Abgebrochen
watchlist-status-planned = Geplant
watchlist-title-hint = Titel des Animes
watchlist-title-wrong = Gib dem Anime einen Titel
watchlist-nameless = Gib einen Titel, eine MyAnimeList- oder AniList-ID oder eine Nautiljon-Seite an
watchlist-untitled = Dieser Anime wurde nicht erkannt. Gib seinen Titel an, um ihn trotzdem hinzuzufügen
watchlist-two-anime = Diese beiden IDs gehören zu verschiedenen Animes
watchlist-id-wrong = Schreibe seine Nummer oder füge die Adresse seiner Seite bei diesem Dienst ein
watchlist-mal-hint = Nummer oder Seitenadresse
watchlist-anilist-hint = Nummer oder Seitenadresse
watchlist-progress = Gesehene Folgen
watchlist-progress-hint = 0
watchlist-progress-wrong = Mehr, als der Anime hat
watchlist-total = Folgen
watchlist-total-hint = Unbekannt
watchlist-score = Wertung
watchlist-score-hint = Von 10
watchlist-score-wrong = Eine Wertung reicht von 0,1 bis 10
watchlist-started = Begonnen
watchlist-added-on = Hinzugefügt am
watchlist-begun = Beginn
watchlist-finished = Beendet
watchlist-date-hint = JJJJ-MM-TT
watchlist-date-wrong = Schreibe das Datum als JJJJ-MM-TT
watchlist-dates-wrong = Das Ende liegt vor dem Beginn
watchlist-number-wrong = Schreibe eine ganze Zahl
watchlist-notes = Notizen
watchlist-notes-hint = Alles, was du dir merken willst
watchlist-page-hint = Seitenadresse oder Slug
watchlist-page-wrong = Füge die Adresse der Anime-Seite auf Nautiljon ein oder ihren Slug (some+anime).
watchlist-notes-wrong = Die Notizen sind zu lang
watchlist-duplicate = { $title } ist mit einer dieser IDs schon in deiner Liste
watchlist-export = Meine Liste exportieren
watchlist-format-csv = CSV (Tabelle)
watchlist-format-json = JSON
watchlist-format-sqlite = SQLite-Datenbank
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = AniList-Liste
watchlist-import = Importieren
watchlist-formats-open = Dateiformate mit Beispielen
watchlist-formats-title = Dateiformate
watchlist-formats-detail = Ein Beispiel für jede Datei, die Teto lesen kann. Status: watching, rewatching, completed, on_hold, dropped oder planned. Daten: JJJJ-MM-TT. Bewertung: von 1 bis 100.
watchlist-formats-csv = Tetos Export für Tabellenkalkulationen. Die erste Zeile benennt die Spalten, in beliebiger Reihenfolge. Nur „title“ und „status“ sind Pflicht.
watchlist-formats-json = Tetos eigener Export. Für jeden Anime sind nur „title“ und „status“ Pflicht.
watchlist-formats-mal = Die Datei, die MyAnimeList exportiert und importiert, .xml oder .xml.gz. Ihre Status sind Watching, Completed, On-Hold, Dropped und Plan to Watch, ihre Bewertungen gehen von 1 bis 10. Von Teto exportiert, enthält sie nicht die IDs der anderen Dienste, und MyAnimeList erkennt nur Anime mit einer MyAnimeList-ID.
watchlist-formats-anilist = Was die API von AniList auf eine MediaListCollection-Abfrage antwortet. Teto liest sie und schreibt sie nicht.
watchlist-formats-sqlite = Tetos Export als Datenbank (.db). Es ist keine Textdatei: Dieses SQL erstellt eine.
watchlist-formats-copy = Beispiel kopieren
watchlist-import-title = Eine Liste importieren
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } Anime in der Datei
   *[other] { $count } Animes in der Datei
}
watchlist-import-reading = Datei wird gelesen…
watchlist-import-writing = Wird importiert…
watchlist-import-counts = Neu: { $new } · Anders: { $differ } · Schon vorhanden: { $same } · Nicht lesbar: { $refused }
watchlist-import-differ = Anders als deine Liste ({ $count })
watchlist-import-differ-note = Deine Einträge bleiben erhalten, außer du markierst sie.
watchlist-import-replace = { $title } ersetzen
watchlist-import-replace-all = Alle ersetzen
watchlist-import-keep-all = Alle meine behalten
watchlist-import-mine = Deine Liste: { $values }
watchlist-import-theirs = Die Datei: { $values }
watchlist-import-new = Neu ({ $count })
watchlist-import-refused = Nicht lesbar ({ $count })
watchlist-import-failures = Nicht importiert ({ $count })
watchlist-import-apply = { $count ->
    [0] Nichts zu importieren
    [one] { $count } Anime importieren
   *[other] { $count } Animes importieren
}
watchlist-import-done = Hinzugefügt: { $added } · Ersetzt: { $replaced } · Unverändert gelassen: { $skipped } · Fehlgeschlagen: { $failed }
watchlist-import-failed = Nichts wurde importiert: { $reason }
watchlist-import-file = Die Datei konnte nicht gelesen werden: { $reason }
watchlist-import-large = Die Datei ist zu groß
watchlist-import-unknown = Das ist keine Liste, die Teto lesen kann. Teto liest die eigenen Exporte, das XML von MyAnimeList und eine Antwort der AniList-API.
watchlist-import-broken = Diese { $format }-Datei ist beschädigt: { $reason }
watchlist-import-new-version = Diese Datei stammt von einer neueren Version von Teto
watchlist-import-manga = Das ist eine Manga-Liste
watchlist-import-status = Unbekannter Status: { $status }
watchlist-import-value = Nicht lesbarer Wert: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] und { $count } weiterer
   *[other] und { $count } weitere
}

# the report of a sync
sync-title = Letzte Synchronisierung
sync-title-uploads = An deine Dienste gesendet
sync-detail = Deine Listen wurden auf diesen Computer eingelesen. Nichts wurde an die Dienste gesendet.
sync-detail-ahead = Deine Listen wurden auf diesen Computer eingelesen, der mehr enthält als sie. Das wird nur gesendet, wenn du es wählst.
sync-detail-sent = Deine Listen wurden auf diesen Computer eingelesen. Was an die Dienste gesendet wurde, steht hier.
sync-detail-uploads = Was dieser Computer seit dem Öffnen an deine Listen gesendet hat und was nicht angekommen ist.
sync-detail-one = Was seit dem Öffnen von Teto von diesem Dienst gelesen und an ihn gesendet wurde.
sync-detail-one-ahead = Deine Liste enthält mehr als dieser Dienst. Das wird nur gesendet, wenn du es auswählst.
sync-nothing-sent = Nichts wurde gesendet.
sync-send = { $count ->
    [one] { $count } Anime senden
   *[other] { $count } Animes senden
}
sync-ahead = Zum Senden an { $service } ({ $count })
sync-ahead-new = Wird hinzugefügt: { $stand }
sync-ahead-gone = Dort entfernt. Würde erneut hinzugefügt: { $stand }
sync-sent = Gesendet ({ $count })
sync-queued = Wartet ({ $count })
sync-aside = Dort unverändert gelassen ({ $count })
sync-aside-kept = Dort anders und nicht ersetzt: { $fields }. Ändere es auf der Seite des Dienstes.
sync-aside-no-place = Dieser Dienst nimmt einen Anime nur ab seiner ersten Folge auf.
sync-aside-unnamed = Nichts sagt, welcher Anime es dort ist. Trage seine ID oder Adresse im Eintrag in „Meine Liste“ ein.
sync-unsent = Nicht gesendet ({ $count })
sync-removal-waiting = Dort noch zu entfernen.
sync-removal-stopped = Dort nicht entfernt. { $reason } Du kannst ihn auch auf der Seite des Dienstes entfernen.
sync-waiting = { $count ->
    [one] { $count } Anime wartet auf das Senden
   *[other] { $count } Animes warten auf das Senden
}
sync-paused-user = Du hast es pausiert. Nichts wird gesendet, bis du es fortsetzt.
sync-paused = Pausiert: { $reason } Nichts wird gesendet, bis du fortsetzt.
sync-sending = Wird gesendet: { $title }
sync-hold-pace = { $count ->
    [one] Der nächste geht in etwa einer Minute raus: Dieser Dienst bleibt zwischen zwei Animes in Ruhe.
   *[other] Der nächste geht in etwa { $count } Minuten raus: Dieser Dienst bleibt zwischen zwei Animes in Ruhe.
}
sync-hold-hourly = { $count ->
    [one] Der nächste geht in etwa einer Minute raus: An diesen Dienst wurden für eine Stunde schon genug Animes gesendet.
   *[other] Der nächste geht in etwa { $count } Minuten raus: An diesen Dienst wurden für eine Stunde schon genug Animes gesendet.
}
sync-hold-retry = { $count ->
    [one] Ein neuer Versuch erfolgt in etwa einer Minute.
   *[other] Ein neuer Versuch erfolgt in etwa { $count } Minuten.
}
sync-hold-base = Warten auf die Offline-Anime-Datenbank, die einen Anime von einem anderen unterscheidet.
sync-left-moment = Noch etwa eine Minute
sync-left-minutes = { $count ->
    [one] Noch etwa { $count } Minute
   *[other] Noch etwa { $count } Minuten
}
sync-left-hours = { $count ->
    [one] Noch etwa { $count } Stunde
   *[other] Noch etwa { $count } Stunden
}
sync-pause = Pausieren
sync-resume = Fortsetzen
sync-clear = Leeren
sync-skip = Überspringen
sync-skip-detail = Lässt { $title } aus und macht mit den anderen weiter
sync-control = { $action }: { $service }
sync-skipped-paused = Nicht gelesen, da dieser Dienst pausiert ist.
sync-skipped-recent = Vor wenigen Minuten gelesen. Diese Seite wird so bald nicht erneut gefragt.
sync-unrecognized = Nicht erkannt ({ $count })
sync-unrecognized-hint = Nichts sagt sicher, welche Animes diese Seiten sind, daher blieben sie unberührt. Um einen zu verknüpfen, gib die Adresse seiner Seite im Eintrag in „Meine Liste“ an.
sync-problem-length = Deine Liste zählt { $here } Folgen, dieser Dienst { $there }. Prüfe, ob es derselbe Anime ist.
sync-problem-refused = Der Dienst hat es abgelehnt (HTTP { $code }).
sync-problem-differs = Der Dienst hat etwas anderes geantwortet, als gesendet wurde: { $fields }. Prüfe es auf seiner Seite.
upload-problem-sign-in = Melde dich in den Einstellungen unter Anime-Tracking-Dienste erneut an.
upload-problem-refused = Der Dienst hat es abgelehnt.
upload-problem-unmatched = Bei diesem Dienst steht nicht sicher fest, um welchen Anime es sich handelt.
upload-problem-unknown = Der Dienst kennt diesen Anime nicht.
upload-problem-busy = Der Dienst hat um weniger Anfragen gebeten.
upload-problem-down = Der Dienst antwortet nicht wie erwartet. Versuche es später erneut.
upload-problem-offline = Es besteht keine Verbindung zum Dienst.
upload-problem-length = Deine Liste und der Dienst zählen nicht dieselbe Anzahl Folgen.
upload-problem-other-anime = Die IDs dieses Eintrags gehören zu zwei verschiedenen Animes. Korrigiere sie in „Meine Liste“.
upload-problem-differs = Der Dienst hat das Gesendete nicht übernommen. Prüfe es auf seiner Seite.
upload-problem-challenge = Die Seite verlangt den Nachweis, dass du kein Roboter bist. Öffne sie in deinem Browser, bevor du fortfährst.
upload-problem-unidentified = Seine Seite ist nicht sicher bekannt. Gib die Adresse der Seite im Eintrag in „Meine Liste“ an und versuche es dann erneut.
upload-problem-partial = Die Seite zeigt nur einen Teil dieser Liste, zu lang, um sie ganz zu lesen.
upload-problem-stale = Dort hat sich gleichzeitig etwas geändert.
upload-problem-elsewhere = Es steht dort in einer anderen deiner Listen, etwa in der mit dem, was du schauen willst. Verschiebe es auf der Seite.
upload-problem-skipped = Du hast es übersprungen. Es wird erneut gesendet, wenn es sich das nächste Mal ändert.
sync-read = { $count ->
    [one] { $count } Anime gelesen
   *[other] { $count } Animes gelesen
}
sync-read-same = { $count ->
    [one] { $count } Anime gelesen, nichts zu ändern
   *[other] { $count } Animes gelesen, nichts zu ändern
}
sync-failed = Diese Liste konnte nicht gelesen werden: { $reason }
sync-added = Hinzugefügt ({ $count })
sync-updated = Aktualisiert ({ $count })
sync-kept = Dort anders, hier wie gehabt behalten ({ $count })
sync-refused = Nicht übernommen ({ $count })
sync-left-out = { $count ->
    [one] { $count } Anime, den du hier entfernt hast, wurde ausgelassen
   *[other] { $count } Animes, die du hier entfernt hast, wurden ausgelassen
}
sync-dates = Daten
sync-rewatches = Erneutes Schauen
