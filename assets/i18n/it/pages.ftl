members-title = Membri

# home page
home-detection = Rilevamento
home-detection-empty = Ancora nulla di rilevato. Avvia un anime in Jellyfin, in un lettore multimediale o su uno dei tuoi siti di tracciamento, e comparirà qui.
home-history = Visti da quando è stata aperta l'app
home-watched-episode = Episodio { $episode } · { $source }
home-watched-season = Stagione { $season }, episodio { $episode } · { $source }
home-detection-heading = { $series } — stagione { $season }, episodio { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Fonte
home-detection-state = Stato
home-detection-state-unknown = pagina aperta, riproduzione sconosciuta
home-detection-state-silent = pagina aperta, nessun audio
home-detection-state-playing = in riproduzione
home-detection-state-paused = in pausa
home-detection-state-stopped = fermo
home-detection-kind = Tipo
home-detection-kind-episode = episodio
home-detection-kind-movie = film
home-detection-progress = Avanzamento
home-detection-percent = { $percent } %
home-detection-counted = Conta come visto
home-detection-counted-yes = sì
home-detection-counted-no = non ancora
home-detection-year = Anno
home-detection-jellyfin-ids = ID Jellyfin
home-detection-resolved = Risolto
home-detection-retained-ids = ID conservati
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Locandina di { $site } per { $title }
home-detection-open = Apri la pagina di { $title } su { $site }
home-detection-correct = Correzione manuale
home-detection-fix-title = Correggi il rilevamento
home-detection-fix-detail = Scegli l'anime giusto oppure scrivi i suoi ID. La correzione viene salvata e applicata ai prossimi rilevamenti di questo anime.
home-detection-fix-search = Cerca un anime
home-detection-fix-search-hint = Titolo dell'anime giusto
home-detection-fix-no-results = Nessun anime trovato con questo titolo
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 episodio
       *[other] { $count } episodi
    }
home-detection-fix-mal = ID di MyAnimeList
home-detection-fix-mal-hint = es. 41491
home-detection-fix-anilist = ID di AniList
home-detection-fix-anilist-hint = es. 116752
home-detection-fix-anidb = ID di AniDB
home-detection-fix-anidb-hint = es. 15459
home-detection-fix-nautiljon = Pagina di Nautiljon
home-detection-fix-nautiljon-hint = Indirizzo della pagina o slug
home-detection-fix-nautiljon-note = Se lasci vuoto, la pagina viene cercata dai titoli dell'anime.
home-detection-fix-invalid = Gli ID contengono solo numeri.
home-detection-fix-empty = Scegli un anime o inserisci almeno un ID o una pagina di Nautiljon.
home-detection-fix-save = Salva correzione
home-recently-added = Aggiunti di recente

# quick search
powerbar-title = Ricerca rapida
powerbar-open = Apri

# search page
search-placeholder = Quale anime stai cercando?
search-submit = Cerca
search-hint = Scrivi un titolo per trovare un anime nella tua lista o per aggiungerne uno nuovo.
search-running = Ricerca in corso…
search-list-only = Niente nella tua lista. Il database degli anime non è ancora pronto.
search-listed = Nella tua lista
search-known = Non nella tua lista
search-add = Aggiungi
search-no-matches = Nessun anime trovato
search-results = Risultati

# player bar
player-position = Posizione

# the anime list kept on this computer
watchlist-empty = La tua lista è vuota. Aggiungi un anime o guardane uno: viene aggiunto quando un episodio risulta visto.
watchlist-not-loaded = Non è stato possibile caricare la tua lista.
watchlist-add = Aggiungi un anime
watchlist-add-title = Aggiungi un anime
watchlist-edit = Modifica
watchlist-edit-title = Modifica anime
watchlist-remove = Rimuovi dalla mia lista
watchlist-remove-title = Rimuovi dalla mia lista
watchlist-remove-detail = Rimuovere «{ $name }» dalla tua lista? Qui si perdono i suoi episodi, il voto e le date. La voce sui tuoi servizi resta.
watchlist-remove-detail-services = Rimuovere «{ $name }» dalla tua lista? Qui si perdono i suoi episodi, il voto e le date. La voce sui tuoi servizi resta, a meno che tu non le spunti.
watchlist-remove-from = Rimuovilo anche da { $service }
watchlist-remove-from-note = Su un servizio è definitivo: episodi, voto, date e note lì vengono eliminati, e l'app non può ripristinarli.
watchlist-remove-confirm = Rimuovi
watchlist-next = Segna un altro episodio come visto
watchlist-voices = Mostra i doppiatori
home-anime = I miei anime
home-anime-empty = La tua lista non ha ancora anime
anime-last-viewed = Ultima visione il { $date }
anime-not-viewed = Non ancora visto
resume-episode = Riproduci episodio { $episode } ({ $source })
resume-film = Riprendi il film ({ $source })
anime-studio = Studio
anime-tag = Genere
anime-sort-viewed = Ultima visione
anime-sort-title = Titolo
anime-sort-progress = Avanzamento
anime-sort-score = Voto
anime-sort-count = Numero di anime
anime-open-on = Apri su { $site }
anime-reading = Lettura della tua lista…
anime-none-watched = Qui compariranno gli anime che guardi
anime-no-details = Il database degli anime non dice nulla qui sugli anime della tua lista
voices-title = Doppiatori
voices-row = { $name }, { $characters }
voices-idle = Guarda un anime per vederne i doppiatori
voices-language = Lingua delle voci
voices-original = { $language } (originale)
voices-missing = Non si conosce nessun doppiatore nella lingua che guardi ({ $language }). Sono quelle originali.
voices-none = Per questo anime non si conosce nessun doppiatore in questa lingua
voices-failed = AniList non ha risposto
voices-source = Vedi la sua scheda su { $site }
voices-more = Altro
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Stato
watchlist-status-all = Tutti
watchlist-status-watching = In visione
watchlist-status-rewatching = Rivisione
watchlist-status-completed = Completato
watchlist-status-on-hold = In pausa
watchlist-status-dropped = Abbandonato
watchlist-status-planned = Previsto
watchlist-title-hint = Titolo dell'anime
watchlist-title-wrong = Dai un titolo all'anime
watchlist-nameless = Inserisci un titolo, un ID di MyAnimeList o AniList, o una pagina di Nautiljon
watchlist-untitled = Questo anime non è stato riconosciuto. Inserisci il titolo per aggiungerlo comunque
watchlist-two-anime = Questi due ID sono di anime diversi
watchlist-id-wrong = Scrivi il suo numero o incolla l'indirizzo della sua pagina su questo servizio
watchlist-mal-hint = Numero o indirizzo della pagina
watchlist-anilist-hint = Numero o indirizzo della pagina
watchlist-progress = Episodi visti
watchlist-progress-hint = 0
watchlist-progress-wrong = Più di quelli che ha l'anime
watchlist-total = Episodi
watchlist-total-hint = Sconosciuti
watchlist-score = Voto
watchlist-score-hint = Su 10
watchlist-score-wrong = Il voto va da 0,1 a 10
watchlist-started = Iniziato
watchlist-added-on = Aggiunto il
watchlist-begun = Inizio
watchlist-finished = Finito
watchlist-date-hint = AAAA-MM-GG
watchlist-date-wrong = Scrivi la data come AAAA-MM-GG
watchlist-dates-wrong = La fine viene prima dell'inizio
watchlist-number-wrong = Scrivi un numero intero
watchlist-notes = Note
watchlist-notes-hint = Tutto quello che vuoi ricordare
watchlist-page-hint = Indirizzo della pagina o slug
watchlist-page-wrong = Incolla l'indirizzo della pagina dell'anime su Nautiljon, o il suo slug (some+anime).
watchlist-notes-wrong = Le note sono troppo lunghe
watchlist-duplicate = { $title } è già nella tua lista con uno di questi ID
watchlist-export = Esporta la mia lista
watchlist-format-csv = CSV (foglio di calcolo)
watchlist-format-json = JSON
watchlist-format-sqlite = Database SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Lista AniList
watchlist-import = Importa
watchlist-formats-open = Formati di file, con esempi
watchlist-formats-title = Formati di file
watchlist-formats-detail = Un esempio di ogni file che Teto sa leggere. Stato: watching, rewatching, completed, on_hold, dropped o planned. Date: AAAA-MM-GG. Voto: da 1 a 100.
watchlist-formats-csv = L'esportazione di Teto per i fogli di calcolo. La prima riga indica le colonne, in qualsiasi ordine. Sono obbligatori solo “title” e “status”.
watchlist-formats-json = L'esportazione propria di Teto. Per ogni anime sono obbligatori solo “title” e “status”.
watchlist-formats-mal = Il file che MyAnimeList esporta e importa, .xml o .xml.gz. I suoi stati sono Watching, Completed, On-Hold, Dropped e Plan to Watch, e i suoi voti vanno da 1 a 10. Esportato da Teto, non include gli ID degli altri servizi, e MyAnimeList riconosce solo gli anime che hanno un ID MyAnimeList.
watchlist-formats-anilist = La risposta dell'API di AniList a una query MediaListCollection. Teto la legge e non la scrive.
watchlist-formats-sqlite = L'esportazione di Teto come database (.db). Non è un file di testo: questo SQL ne crea uno.
watchlist-formats-copy = Copia l'esempio
watchlist-import-title = Importa una lista
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime nel file
   *[other] { $count } anime nel file
}
watchlist-import-reading = Lettura del file…
watchlist-import-writing = Importazione…
watchlist-import-counts = Nuovi: { $new } · Diversi: { $differ } · Già presenti: { $same } · Illeggibili: { $refused }
watchlist-import-differ = Diversi dalla tua lista ({ $count })
watchlist-import-differ-note = Le tue voci vengono mantenute, a meno che tu non le selezioni.
watchlist-import-replace = Sostituisci { $title }
watchlist-import-replace-all = Sostituisci tutto
watchlist-import-keep-all = Mantieni tutte le mie
watchlist-import-mine = La tua lista: { $values }
watchlist-import-theirs = Il file: { $values }
watchlist-import-new = Nuovi ({ $count })
watchlist-import-refused = Illeggibili ({ $count })
watchlist-import-failures = Non importati ({ $count })
watchlist-import-apply = { $count ->
    [0] Nulla da importare
    [one] Importa { $count } anime
   *[other] Importa { $count } anime
}
watchlist-import-done = Aggiunti: { $added } · Sostituiti: { $replaced } · Lasciati com'erano: { $skipped } · Falliti: { $failed }
watchlist-import-failed = Non è stato importato nulla: { $reason }
watchlist-import-file = Impossibile leggere il file: { $reason }
watchlist-import-large = Il file è troppo grande
watchlist-import-unknown = Questa non è una lista che Teto sa leggere. Legge le proprie esportazioni, l'XML di MyAnimeList e una risposta dell'API di AniList.
watchlist-import-broken = Questo file { $format } è danneggiato: { $reason }
watchlist-import-new-version = Questo file proviene da una versione più recente di Teto
watchlist-import-manga = Questa è una lista di manga
watchlist-import-status = Stato sconosciuto: { $status }
watchlist-import-value = Valore illeggibile: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] e altro { $count }
   *[other] e altri { $count }
}

# the report of a sync
sync-title = Ultima sincronizzazione
sync-title-uploads = Inviato ai tuoi servizi
sync-detail = Le tue liste sono state lette in questo computer. Non è stato inviato nulla ai servizi.
sync-detail-ahead = Le tue liste sono state lette in questo computer, che ne ha di più. Questo viene inviato solo se lo scegli.
sync-detail-sent = Le tue liste sono state lette in questo computer. Qui è elencato ciò che è stato inviato ai servizi.
sync-detail-uploads = Ciò che questo computer ha inviato alle tue liste dall'apertura, e ciò che non è riuscito a inviare.
sync-detail-one = Ciò che è stato letto da questo servizio e inviato al servizio da quando Teto è stato aperto.
sync-detail-one-ahead = La tua lista contiene più di questo servizio. Viene inviato solo se lo scegli.
sync-nothing-sent = Non è stato inviato nulla.
sync-send = { $count ->
    [one] Invia { $count } anime
   *[other] Invia { $count } anime
}
sync-ahead = Da inviare a { $service } ({ $count })
sync-ahead-new = Verrà aggiunto: { $stand }
sync-ahead-gone = Rimosso lì. Verrebbe aggiunto di nuovo: { $stand }
sync-sent = Inviati ({ $count })
sync-queued = In attesa ({ $count })
sync-aside = Lasciati come sono lì ({ $count })
sync-aside-kept = Diverso lì, e non sostituito: { $fields }. Modificalo sul suo sito.
sync-aside-no-place = Questo sito accetta un anime solo dal primo episodio in poi.
sync-aside-unnamed = Lì non è indicato di quale anime si tratti. Aggiungi il suo ID o il suo indirizzo nella sua voce della Mia lista.
sync-unsent = Non inviati ({ $count })
sync-removal-waiting = Da rimuovere lì.
sync-removal-stopped = Non rimosso lì. { $reason } Puoi rimuoverlo anche dal suo sito.
sync-waiting = { $count ->
    [one] { $count } anime attende di essere inviato
   *[other] { $count } anime attendono di essere inviati
}
sync-paused-user = L'hai messo in pausa tu. Non viene inviato nulla finché non riprendi.
sync-paused = In pausa: { $reason } Non viene inviato nulla finché non riprendi.
sync-sending = Invio di { $title }
sync-hold-pace = { $count ->
    [one] Il prossimo parte tra circa un minuto: questo sito viene lasciato in pace tra due anime.
   *[other] Il prossimo parte tra circa { $count } minuti: questo sito viene lasciato in pace tra due anime.
}
sync-hold-hourly = { $count ->
    [one] Il prossimo parte tra circa un minuto: a questo sito sono già stati inviati abbastanza anime per un'ora.
   *[other] Il prossimo parte tra circa { $count } minuti: a questo sito sono già stati inviati abbastanza anime per un'ora.
}
sync-hold-retry = { $count ->
    [one] Si riprova tra circa un minuto.
   *[other] Si riprova tra circa { $count } minuti.
}
sync-hold-base = In attesa del database offline degli anime, che distingue un anime dall'altro.
sync-left-moment = Manca circa un minuto
sync-left-minutes = { $count ->
    [one] Manca circa { $count } minuto
   *[other] Mancano circa { $count } minuti
}
sync-left-hours = { $count ->
    [one] Manca circa { $count } ora
   *[other] Mancano circa { $count } ore
}
sync-pause = Pausa
sync-resume = Riprendi
sync-clear = Cancella
sync-skip = Salta
sync-skip-detail = Lascia da parte { $title } e continua con gli altri
sync-control = { $action }: { $service }
sync-skipped-paused = Non letto, perché questo servizio è in pausa.
sync-skipped-recent = Letto pochi minuti fa. Questo sito non viene interrogato di nuovo così presto.
sync-unrecognized = Non riconosciuti ({ $count })
sync-unrecognized-hint = Non si sa con certezza quali anime siano queste pagine, quindi sono state lasciate com'erano. Per collegarne una, indica l'indirizzo della sua pagina nella sua voce della Mia lista.
sync-problem-length = La tua lista conta { $here } episodi e questo servizio { $there }. Verifica che si tratti dello stesso anime.
sync-problem-refused = Il servizio lo ha rifiutato (HTTP { $code }).
sync-problem-differs = Il servizio ha risposto qualcosa di diverso da quanto inviato: { $fields }. Verificalo sul suo sito.
upload-problem-sign-in = Accedi di nuovo in Impostazioni, Servizi di tracciamento degli anime.
upload-problem-refused = Il servizio lo ha rifiutato.
upload-problem-unmatched = Nulla indica con certezza di quale anime si tratti su questo servizio.
upload-problem-unknown = Il servizio non conosce questo anime.
upload-problem-busy = Il servizio ha chiesto meno richieste.
upload-problem-down = Il servizio non risponde come dovrebbe. Riprova più tardi.
upload-problem-offline = Nessuna connessione al servizio.
upload-problem-length = La tua lista e il servizio non contano lo stesso numero di episodi.
upload-problem-other-anime = Gli ID di questa voce appartengono a due anime diversi. Correggili nella Mia lista.
upload-problem-differs = Il servizio non ha mantenuto quanto inviato. Verificalo sul suo sito.
upload-problem-challenge = Il sito chiede di dimostrare di non essere un robot. Aprilo nel browser prima di riprendere.
upload-problem-unidentified = La sua pagina non è nota con certezza. Indica l'indirizzo della sua pagina nella tua voce della Mia lista, poi riprova.
upload-problem-partial = Il sito mostra solo una parte di questa lista, troppo lunga per essere letta per intero.
upload-problem-stale = Lì è cambiato qualcosa nello stesso momento.
upload-problem-elsewhere = È in un'altra delle tue liste lì, come quella di cosa guardare. Spostalo sul sito.
upload-problem-skipped = L'hai saltato. Sarà inviato di nuovo alla prossima modifica.
sync-read = { $count ->
    [one] { $count } anime letto
   *[other] { $count } anime letti
}
sync-read-same = { $count ->
    [one] { $count } anime letto, nulla da modificare
   *[other] { $count } anime letti, nulla da modificare
}
sync-failed = Questa lista non è stata letta: { $reason }
sync-added = Aggiunti ({ $count })
sync-updated = Aggiornati ({ $count })
sync-kept = Diversi lì, mantenuti come qui ({ $count })
sync-refused = Non accettati ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime che hai rimosso qui è stato escluso
   *[other] { $count } anime che hai rimosso qui sono stati esclusi
}
sync-dates = Date
sync-rewatches = Rivisioni
