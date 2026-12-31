members-title = Membres

# home page
home-detection = Detecció
home-detection-empty = Encara no s'ha detectat res. Posa en marxa un anime a Jellyfin, en un reproductor multimèdia o en un dels teus llocs de seguiment, i apareixerà aquí.
home-history = Vist des que s'ha obert l'aplicació
home-watched-episode = Episodi { $episode } · { $source }
home-watched-season = Temporada { $season }, episodi { $episode } · { $source }
home-detection-heading = { $series } — temporada { $season }, episodi { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Font
home-detection-state = Estat
home-detection-state-unknown = pàgina oberta, reproducció desconeguda
home-detection-state-silent = pàgina oberta, sense so
home-detection-state-playing = reproduint-se
home-detection-state-paused = en pausa
home-detection-state-stopped = aturat
home-detection-kind = Tipus
home-detection-kind-episode = episodi
home-detection-kind-movie = pel·lícula
home-detection-progress = Progrés
home-detection-percent = { $percent } %
home-detection-counted = Compta com a vist
home-detection-counted-yes = sí
home-detection-counted-no = encara no
home-detection-year = Any
home-detection-jellyfin-ids = Identificadors de Jellyfin
home-detection-resolved = Resolt
home-detection-retained-ids = Identificadors retinguts
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Cartell de { $site } de { $title }
home-detection-open = Obre la pàgina de { $site } de { $title }
home-detection-correct = Correcció manual
home-detection-fix-title = Corregeix la detecció
home-detection-fix-detail = Tria l'anime correcte o escriu-ne els identificadors. La correcció es desa i s'aplica a les properes deteccions d'aquest anime.
home-detection-fix-search = Cerca un anime
home-detection-fix-search-hint = Títol de l'anime correcte
home-detection-fix-no-results = No s'ha trobat cap anime amb aquest títol
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 episodi
       *[other] { $count } episodis
    }
home-detection-fix-mal = Identificador de MyAnimeList
home-detection-fix-mal-hint = p. ex. 41491
home-detection-fix-anilist = Identificador d'AniList
home-detection-fix-anilist-hint = p. ex. 116752
home-detection-fix-anidb = Identificador d'AniDB
home-detection-fix-anidb-hint = p. ex. 15459
home-detection-fix-nautiljon = Pàgina de Nautiljon
home-detection-fix-nautiljon-hint = Adreça de la pàgina o slug
home-detection-fix-nautiljon-note = Si ho deixes buit, la pàgina es cerca amb els títols de l'anime.
home-detection-fix-invalid = Els identificadors només són números.
home-detection-fix-empty = Tria un anime, o escriu com a mínim un identificador o una pàgina de Nautiljon.
home-detection-fix-save = Desa la correcció
home-recently-added = Afegits recentment

# quick search
powerbar-title = Cerca ràpida
powerbar-open = Obre

# search page
search-placeholder = Quin anime busques?
search-submit = Cerca
search-hint = Escriu un títol per trobar un anime de la teva llista, o per afegir-ne un de nou.
search-running = Cercant…
search-list-only = Res a la teva llista. La base de dades d'anime encara no està preparada.
search-listed = A la teva llista
search-known = No és a la teva llista
search-add = Afegeix
search-no-matches = No s'ha trobat cap anime
search-results = Resultats

# player bar
player-position = Posició

# the anime list kept on this computer
watchlist-empty = La teva llista és buida. Afegeix un anime, o mira'n un: s'afegeix quan un episodi compta com a vist.
watchlist-not-loaded = No s'ha pogut carregar la teva llista.
watchlist-add = Afegeix un anime
watchlist-add-title = Afegeix un anime
watchlist-edit = Edita
watchlist-edit-title = Edita l'anime
watchlist-remove = Elimina de la meva llista
watchlist-remove-title = Elimina de la meva llista
watchlist-remove-detail = Vols eliminar «{ $name }» de la teva llista? Es perden aquí els seus episodis, la puntuació i les dates. L'entrada dels teus serveis es manté.
watchlist-remove-detail-services = Vols eliminar «{ $name }» de la teva llista? Es perden aquí els seus episodis, la puntuació i les dates. Els teus serveis la mantenen, tret que els marquis.
watchlist-remove-from = Elimina-la també de { $service }
watchlist-remove-from-note = En un servei això és definitiu: els episodis, la puntuació, les dates i les notes que hi ha es esborren, i l'aplicació no els pot recuperar.
watchlist-remove-confirm = Elimina
watchlist-next = Marca un episodi més com a vist
watchlist-voices = Mostra els actors de doblatge
home-anime = Els meus animes
home-anime-empty = La teva llista encara no té cap anime
anime-last-viewed = Vist per última vegada el { $date }
anime-not-viewed = Encara no vist
resume-episode = Reprodueix l'episodi { $episode } ({ $source })
resume-film = Reprèn la pel·lícula ({ $source })
anime-studio = Estudi
anime-tag = Gènere
anime-sort-viewed = Vist per última vegada
anime-sort-title = Títol
anime-sort-progress = Progrés
anime-sort-score = Puntuació
anime-sort-count = Nombre d'animes
anime-open-on = Obre a { $site }
anime-reading = S'està llegint la teva llista…
anime-none-watched = Els animes que mires apareixeran aquí
anime-no-details = La base de dades d'animes no diu res aquí sobre els animes de la teva llista
voices-title = Actors de doblatge
voices-row = { $name }, { $characters }
voices-idle = Mira un anime per veure'n els actors de doblatge
voices-language = Idioma de les veus
voices-original = { $language } (original)
voices-missing = No es coneix cap actor de doblatge en l'idioma que mires ({ $language }). Aquestes són les originals.
voices-none = No es coneix cap actor de doblatge en aquest idioma per a aquest anime
voices-failed = AniList no ha respost
voices-source = Mira la seva fitxa a { $site }
voices-more = Més
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Estat
watchlist-status-all = Tots
watchlist-status-watching = Mirant
watchlist-status-rewatching = Tornant a veure
watchlist-status-completed = Acabat
watchlist-status-on-hold = En espera
watchlist-status-dropped = Abandonat
watchlist-status-planned = Previst
watchlist-title-hint = Títol de l'anime
watchlist-title-wrong = Posa un títol a l'anime
watchlist-nameless = Posa un títol, un ID de MyAnimeList o AniList, o una pàgina de Nautiljon
watchlist-untitled = Aquest anime no s'ha reconegut. Posa-hi el títol per afegir-lo igualment
watchlist-two-anime = Aquests dos identificadors són de dos animes diferents
watchlist-id-wrong = Escriu-ne el número o enganxa l'adreça de la seva pàgina en aquest servei
watchlist-mal-hint = Número o adreça de pàgina
watchlist-anilist-hint = Número o adreça de pàgina
watchlist-progress = Episodis vists
watchlist-progress-hint = 0
watchlist-progress-wrong = Més que els que té l'anime
watchlist-total = Episodis
watchlist-total-hint = Desconegut
watchlist-score = Puntuació
watchlist-score-hint = Sobre 10
watchlist-score-wrong = Una puntuació va de 0,1 a 10
watchlist-started = Començat
watchlist-added-on = Afegit el
watchlist-begun = Inici
watchlist-finished = Acabat
watchlist-date-hint = AAAA-MM-DD
watchlist-date-wrong = Escriu la data com AAAA-MM-DD
watchlist-dates-wrong = El final és abans que l'inici
watchlist-number-wrong = Escriu un nombre enter
watchlist-notes = Notes
watchlist-notes-hint = Tot el que vulguis recordar
watchlist-page-hint = Adreça de la pàgina o slug
watchlist-page-wrong = Enganxa l'adreça de la pàgina de l'anime a Nautiljon, o el seu slug (some+anime).
watchlist-notes-wrong = Les notes són massa llargues
watchlist-duplicate = { $title } ja és a la teva llista amb un d'aquests identificadors
watchlist-export = Exporta la meva llista
watchlist-format-csv = CSV (full de càlcul)
watchlist-format-json = JSON
watchlist-format-sqlite = Base de dades SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Llista d'AniList
watchlist-import = Importa
watchlist-formats-open = Formats de fitxer, amb exemples
watchlist-formats-title = Formats de fitxer
watchlist-formats-detail = Un exemple de cada fitxer que Teto sap llegir. Estat: watching, rewatching, completed, on_hold, dropped o planned. Dates: AAAA-MM-DD. Puntuació: de l'1 al 100.
watchlist-formats-csv = L'exportació de Teto per a fulls de càlcul. La primera línia indica les columnes, en qualsevol ordre. Només “title” i “status” són obligatoris.
watchlist-formats-json = L'exportació pròpia de Teto. Només “title” i “status” són obligatoris per a cada anime.
watchlist-formats-mal = El fitxer que MyAnimeList exporta i importa, .xml o .xml.gz. Els seus estats són Watching, Completed, On-Hold, Dropped i Plan to Watch, i les puntuacions van de l'1 al 10. Exportat per Teto, no inclou els identificadors dels altres serveis, i MyAnimeList només reconeix els anime que tenen un identificador de MyAnimeList.
watchlist-formats-anilist = La resposta de l'API d'AniList a una consulta MediaListCollection. Teto la llegeix i no l'escriu.
watchlist-formats-sqlite = L'exportació de Teto com a base de dades (.db). No és un fitxer de text: aquest SQL en crea una.
watchlist-formats-copy = Copia l'exemple
watchlist-import-title = Importa una llista
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime al fitxer
   *[other] { $count } animes al fitxer
}
watchlist-import-reading = S'està llegint el fitxer…
watchlist-import-writing = S'està important…
watchlist-import-counts = Nous: { $new } · Diferents: { $differ } · Ja hi són: { $same } · Il·legibles: { $refused }
watchlist-import-differ = Diferents de la teva llista ({ $count })
watchlist-import-differ-note = Les teves entrades es mantenen tret que les marquis.
watchlist-import-replace = Substitueix { $title }
watchlist-import-replace-all = Substitueix-ho tot
watchlist-import-keep-all = Mantén totes les meves
watchlist-import-mine = La teva llista: { $values }
watchlist-import-theirs = El fitxer: { $values }
watchlist-import-new = Nous ({ $count })
watchlist-import-refused = Il·legibles ({ $count })
watchlist-import-failures = No importats ({ $count })
watchlist-import-apply = { $count ->
    [0] Res per importar
    [one] Importa { $count } anime
   *[other] Importa { $count } animes
}
watchlist-import-done = Afegits: { $added } · Substituïts: { $replaced } · Deixats com estaven: { $skipped } · Fallits: { $failed }
watchlist-import-failed = No s'ha importat res: { $reason }
watchlist-import-file = No s'ha pogut llegir el fitxer: { $reason }
watchlist-import-large = El fitxer és massa gran
watchlist-import-unknown = Això no és una llista que Teto sàpiga llegir. Llegeix les seves pròpies exportacions, el XML de MyAnimeList i una resposta de l'API d'AniList.
watchlist-import-broken = Aquest fitxer { $format } està malmès: { $reason }
watchlist-import-new-version = Aquest fitxer és d'una versió més nova de Teto
watchlist-import-manga = Això és una llista de manga
watchlist-import-status = Estat desconegut: { $status }
watchlist-import-value = Valor il·legible: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] i { $count } més
   *[other] i { $count } més
}

# the report of a sync
sync-title = Última sincronització
sync-title-uploads = Enviat als teus serveis
sync-detail = Les teves llistes s'han llegit en l'ordinador. No s'ha enviat res als serveis.
sync-detail-ahead = Les teves llistes s'han llegit en aquest ordinador, que en té més que elles. Només s'envia si ho decideixes.
sync-detail-sent = Les teves llistes s'han llegit en aquest ordinador. Aquí es mostra el que s'ha enviat als serveis.
sync-detail-uploads = El que aquest ordinador ha enviat a les teves llistes des que s'ha obert, i el que no ha pogut enviar.
sync-detail-one = El que s'ha llegit d'aquest servei i el que s'hi ha enviat des que s'ha obert Teto.
sync-detail-one-ahead = La teva llista en té més que aquest servei. Només s'envia si ho tries.
sync-nothing-sent = No s'ha enviat res.
sync-send = { $count ->
    [one] Envia { $count } anime
   *[other] Envia { $count } animes
}
sync-ahead = Per enviar a { $service } ({ $count })
sync-ahead-new = S'afegirà: { $stand }
sync-ahead-gone = Eliminat allà. Tornaria a afegir-se: { $stand }
sync-sent = Enviats ({ $count })
sync-queued = En espera ({ $count })
sync-aside = Deixats com estan allà ({ $count })
sync-aside-kept = Diferent allà, i no substituït: { $fields }. Canvia-ho al seu lloc.
sync-aside-no-place = Aquest lloc només accepta un anime a partir del primer episodi.
sync-aside-unnamed = Res no diu quin anime és allà. Afegeix-hi l'identificador o l'adreça a la seva entrada de La meva llista.
sync-unsent = No enviats ({ $count })
sync-removal-waiting = Per eliminar-lo allà.
sync-removal-stopped = No s'ha eliminat allà. { $reason } També el pots eliminar des del seu lloc web.
sync-waiting = { $count ->
    [one] { $count } anime espera per ser enviat
   *[other] { $count } animes esperen per ser enviats
}
sync-paused-user = L'has posat en pausa. No s'envia res fins que la reprenguis.
sync-paused = En pausa: { $reason } No s'envia res fins que la reprenguis.
sync-sending = S'està enviant { $title }
sync-hold-pace = { $count ->
    [one] El següent surt d'aquí a aproximadament un minut: aquest lloc es deixa tranquil entre dos animes.
   *[other] El següent surt d'aquí a unes { $count } minuts: aquest lloc es deixa tranquil entre dos animes.
}
sync-hold-hourly = { $count ->
    [one] El següent surt d'aquí a aproximadament un minut: s'han enviat prou animes a aquest lloc per a una hora.
   *[other] El següent surt d'aquí a unes { $count } minuts: s'han enviat prou animes a aquest lloc per a una hora.
}
sync-hold-retry = { $count ->
    [one] Es torna a provar d'aquí a aproximadament un minut.
   *[other] Es torna a provar d'aquí a unes { $count } minuts.
}
sync-hold-base = S'espera la base de dades d'animes sense connexió, que distingeix un anime d'un altre.
sync-left-moment = Queda aproximadament un minut
sync-left-minutes = { $count ->
    [one] Queda aproximadament { $count } minut
   *[other] Queden aproximadament { $count } minuts
}
sync-left-hours = { $count ->
    [one] Queda aproximadament { $count } hora
   *[other] Queden aproximadament { $count } hores
}
sync-pause = Pausa
sync-resume = Reprèn
sync-clear = Neteja
sync-skip = Omet
sync-skip-detail = Deixa { $title } de banda i continua amb la resta
sync-control = { $action }: { $service }
sync-skipped-paused = No s'ha llegit, perquè aquest servei és en pausa.
sync-skipped-recent = Llegit fa uns minuts. Aquest lloc no es torna a consultar tan aviat.
sync-unrecognized = No reconegut ({ $count })
sync-unrecognized-hint = Res no diu amb seguretat quin anime són aquestes pàgines, així que s'han deixat tal com estaven. Per enllaçar-ne una, dona l'adreça de la seva pàgina a la seva entrada de La meva llista.
sync-problem-length = La teva llista compta { $here } episodis i aquest servei { $there }. Comprova que es tracta del mateix anime.
sync-problem-refused = El servei l'ha refusat (HTTP { $code }).
sync-problem-differs = El servei ha respost una altra cosa del que s'ha enviat: { $fields }. Comprova-ho al seu lloc.
upload-problem-sign-in = Torna a iniciar la sessió a Configuració, Serveis de seguiment d'anime.
upload-problem-refused = El servei l'ha refusat.
upload-problem-unmatched = Cap font diu amb seguretat quin anime és en aquest servei.
upload-problem-unknown = El servei no coneix aquest anime.
upload-problem-busy = El servei demana menys peticions.
upload-problem-down = El servei no respon com hauria. Torna-ho a provar més tard.
upload-problem-offline = No hi ha connexió amb el servei.
upload-problem-length = La teva llista i el servei no compten el mateix nombre d'episodis.
upload-problem-other-anime = Els identificadors d'aquesta entrada pertanyen a dos animes diferents. Corregeix-los a La meva llista.
upload-problem-differs = El servei no ha conservat el que s'ha enviat. Comprova-ho al seu lloc.
upload-problem-challenge = El lloc demana demostrar que no ets un robot. Obre'l al navegador abans de reprendre.
upload-problem-unidentified = La seva pàgina no es coneix amb seguretat. Dona l'adreça de la pàgina a la seva entrada de La meva llista i torna-ho a provar.
upload-problem-partial = El lloc només mostra una part d'aquesta llista, massa llarga per llegir-la sencera.
upload-problem-stale = Allà ha canviat alguna cosa al mateix temps.
upload-problem-elsewhere = Allà és a una altra de les teves llistes, com la de què mirar. Mou-lo al lloc.
upload-problem-skipped = L'has omès. Es tornarà a enviar quan canviï.
sync-read = { $count ->
    [one] { $count } anime llegit
   *[other] { $count } animes llegits
}
sync-read-same = { $count ->
    [one] { $count } anime llegit, res per canviar
   *[other] { $count } animes llegits, res per canviar
}
sync-failed = No s'ha pogut llegir aquesta llista: { $reason }
sync-added = Afegits ({ $count })
sync-updated = Actualitzats ({ $count })
sync-kept = Diferents allà, mantinguts com aquí ({ $count })
sync-refused = No acceptats ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime que has eliminat aquí s'ha deixat fora
   *[other] { $count } animes que has eliminat aquí s'han deixat fora
}
sync-dates = Dates
sync-rewatches = Tornades a veure
