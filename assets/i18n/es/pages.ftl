members-title = Participantes

# home page
home-detection = Detección
home-detection-empty = Todavía no se ha detectado nada. Empieza un anime en Jellyfin, en un reproductor multimedia o en uno de tus sitios de seguimiento, y aparecerá aquí.
home-history = Visto desde que se abrió la app
home-watched-episode = Episodio { $episode } · { $source }
home-watched-season = Temporada { $season }, episodio { $episode } · { $source }
home-detection-heading = { $series } — temporada { $season }, episodio { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Fuente
home-detection-state = Estado
home-detection-state-unknown = página abierta, reproducción desconocida
home-detection-state-silent = página abierta, sin sonido
home-detection-state-playing = reproduciendo
home-detection-state-paused = en pausa
home-detection-state-stopped = detenido
home-detection-kind = Tipo
home-detection-kind-episode = episodio
home-detection-kind-movie = película
home-detection-progress = Progreso
home-detection-percent = { $percent } %
home-detection-counted = Cuenta como visto
home-detection-counted-yes = sí
home-detection-counted-no = todavía no
home-detection-year = Año
home-detection-jellyfin-ids = IDs de Jellyfin
home-detection-resolved = Resuelto
home-detection-retained-ids = IDs conservados
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Póster de { $site } para { $title }
home-detection-open = Abrir la página de { $site } de { $title }
home-detection-correct = Corrección manual
home-detection-fix-title = Corregir la detección
home-detection-fix-detail = Elige el anime correcto o escribe sus IDs. La corrección se guarda y se aplica a las próximas detecciones de este anime.
home-detection-fix-search = Buscar un anime
home-detection-fix-search-hint = Título del anime correcto
home-detection-fix-no-results = No se encontró ningún anime con este título
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 episodio
       *[other] { $count } episodios
    }
home-detection-fix-mal = ID de MyAnimeList
home-detection-fix-mal-hint = p. ej. 41491
home-detection-fix-anilist = ID de AniList
home-detection-fix-anilist-hint = p. ej. 116752
home-detection-fix-anidb = ID de AniDB
home-detection-fix-anidb-hint = p. ej. 15459
home-detection-fix-nautiljon = Página de Nautiljon
home-detection-fix-nautiljon-hint = Dirección de la página o slug
home-detection-fix-nautiljon-note = Si se deja vacío, la página se busca a partir de los títulos del anime.
home-detection-fix-invalid = Los IDs solo llevan números.
home-detection-fix-empty = Elige un anime o escribe al menos un ID o una página de Nautiljon.
home-detection-fix-save = Guardar corrección
home-recently-added = Añadidos recientemente

# quick search
powerbar-title = Búsqueda rápida
powerbar-open = Abrir

# search page
search-placeholder = ¿Qué anime buscas?
search-submit = Buscar
search-hint = Escribe un título para encontrar un anime de tu lista o para añadir uno nuevo.
search-running = Buscando…
search-list-only = Nada en tu lista. La base de datos de anime aún no está lista.
search-listed = En tu lista
search-known = No está en tu lista
search-add = Añadir
search-no-matches = No se ha encontrado ningún anime
search-results = Resultados

# player bar
player-position = Posición

# the anime list kept on this computer
watchlist-empty = Tu lista está vacía. Añade un anime o mira uno: se añade cuando un episodio cuenta como visto.
watchlist-not-loaded = No se pudo cargar tu lista.
watchlist-add = Añadir un anime
watchlist-add-title = Añadir un anime
watchlist-edit = Editar
watchlist-edit-title = Editar anime
watchlist-remove = Quitar de mi lista
watchlist-remove-title = Quitar de mi lista
watchlist-remove-detail = ¿Quitar «{ $name }» de tu lista? Sus episodios, nota y fechas se pierden aquí. La entrada en tus servicios se mantiene.
watchlist-remove-detail-services = ¿Quitar «{ $name }» de tu lista? Sus episodios, nota y fechas se pierden aquí. La entrada en tus servicios se mantiene, salvo que marques esos servicios.
watchlist-remove-from = Quitarla también de { $service }
watchlist-remove-from-note = En un servicio esto es definitivo: sus episodios, nota, fechas y notas allí se borran, y la aplicación no puede recuperarlos.
watchlist-remove-confirm = Quitar
watchlist-next = Marcar un episodio más como visto
watchlist-voices = Mostrar los actores de voz
home-anime = Mis animes
home-anime-empty = Tu lista todavía no tiene ningún anime
anime-last-viewed = Visto por última vez el { $date }
anime-not-viewed = Todavía no visto
resume-episode = Reproducir episodio { $episode } ({ $source })
resume-film = Reanudar la película ({ $source })
anime-studio = Estudio
anime-tag = Género
anime-sort-viewed = Visto por última vez
anime-sort-title = Título
anime-sort-progress = Progreso
anime-sort-score = Nota
anime-sort-count = Número de animes
anime-open-on = Abrir en { $site }
anime-reading = Leyendo tu lista…
anime-none-watched = Los animes que veas aparecerán aquí
anime-no-details = La base de datos de anime no dice nada aquí sobre los animes de tu lista
voices-title = Actores de voz
voices-row = { $name }, { $characters }
voices-idle = Mira un anime para ver sus actores de voz
voices-language = Idioma de las voces
voices-original = { $language } (original)
voices-missing = No se conoce ningún actor de voz en el idioma que ves ({ $language }). Estas son las originales.
voices-none = No se conoce ningún actor de voz en este idioma para este anime
voices-failed = AniList no respondió
voices-source = Ver su ficha en { $site }
voices-more = Más
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Estado
watchlist-status-all = Todos
watchlist-status-watching = Viendo
watchlist-status-rewatching = Repitiendo
watchlist-status-completed = Completado
watchlist-status-on-hold = En pausa
watchlist-status-dropped = Abandonado
watchlist-status-planned = Planeado
watchlist-title-hint = Título del anime
watchlist-title-wrong = Pon un título al anime
watchlist-nameless = Escribe un título, un ID de MyAnimeList o de AniList, o una página de Nautiljon
watchlist-untitled = Este anime no se ha reconocido. Escribe su título para añadirlo igualmente
watchlist-two-anime = Estos dos IDs son de animes distintos
watchlist-id-wrong = Escribe su número o pega la dirección de su página en este servicio
watchlist-mal-hint = Número o dirección de la página
watchlist-anilist-hint = Número o dirección de la página
watchlist-progress = Episodios vistos
watchlist-progress-hint = 0
watchlist-progress-wrong = Más de los que tiene el anime
watchlist-total = Episodios
watchlist-total-hint = Desconocido
watchlist-score = Nota
watchlist-score-hint = Sobre 10
watchlist-score-wrong = La nota va de 0,1 a 10
watchlist-started = Empezado
watchlist-added-on = Añadido el
watchlist-begun = Inicio
watchlist-finished = Terminado
watchlist-date-hint = AAAA-MM-DD
watchlist-date-wrong = Escribe la fecha como AAAA-MM-DD
watchlist-dates-wrong = El final es anterior al inicio
watchlist-number-wrong = Escribe un número entero
watchlist-notes = Notas
watchlist-notes-hint = Lo que quieras recordar
watchlist-page-hint = Dirección de la página o slug
watchlist-page-wrong = Pega la dirección de la página del anime en Nautiljon, o su slug (some+anime).
watchlist-notes-wrong = Las notas son demasiado largas
watchlist-duplicate = { $title } ya está en tu lista con alguno de estos IDs
watchlist-export = Exportar mi lista
watchlist-format-csv = CSV (hoja de cálculo)
watchlist-format-json = JSON
watchlist-format-sqlite = Base de datos SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Lista de AniList
watchlist-import = Importar
watchlist-formats-open = Formatos de archivo, con ejemplos
watchlist-formats-title = Formatos de archivo
watchlist-formats-detail = Un ejemplo de cada archivo que Teto sabe leer. Estado: watching, rewatching, completed, on_hold, dropped o planned. Fechas: AAAA-MM-DD. Puntuación: de 1 a 100.
watchlist-formats-csv = La exportación de Teto para hojas de cálculo. La primera línea indica las columnas, en cualquier orden. Solo “title” y “status” son obligatorias.
watchlist-formats-json = La exportación propia de Teto. Solo “title” y “status” son obligatorios para cada anime.
watchlist-formats-mal = El archivo que MyAnimeList exporta e importa, .xml o .xml.gz. Sus estados son Watching, Completed, On-Hold, Dropped y Plan to Watch, y sus puntuaciones van de 1 a 10. Exportado por Teto, no incluye los ID de los otros servicios, y MyAnimeList solo reconoce los anime que tienen un ID de MyAnimeList.
watchlist-formats-anilist = Lo que responde la API de AniList a una consulta MediaListCollection. Teto lo lee y no lo escribe.
watchlist-formats-sqlite = La exportación de Teto como base de datos (.db). No es un archivo de texto: este SQL crea una.
watchlist-formats-copy = Copiar el ejemplo
watchlist-import-title = Importar una lista
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime en el archivo
   *[other] { $count } animes en el archivo
}
watchlist-import-reading = Leyendo el archivo…
watchlist-import-writing = Importando…
watchlist-import-counts = Nuevos: { $new } · Distintos: { $differ } · Ya estaban: { $same } · Ilegibles: { $refused }
watchlist-import-differ = Distintos de tu lista ({ $count })
watchlist-import-differ-note = Tus entradas se conservan, salvo que las marques.
watchlist-import-replace = Reemplazar { $title }
watchlist-import-replace-all = Reemplazar todo
watchlist-import-keep-all = Conservar todo lo mío
watchlist-import-mine = Tu lista: { $values }
watchlist-import-theirs = El archivo: { $values }
watchlist-import-new = Nuevos ({ $count })
watchlist-import-refused = Ilegibles ({ $count })
watchlist-import-failures = No importados ({ $count })
watchlist-import-apply = { $count ->
    [0] Nada que importar
    [one] Importar { $count } anime
   *[other] Importar { $count } animes
}
watchlist-import-done = Añadidos: { $added } · Reemplazados: { $replaced } · Dejados como estaban: { $skipped } · Fallidos: { $failed }
watchlist-import-failed = No se importó nada: { $reason }
watchlist-import-file = No se pudo leer el archivo: { $reason }
watchlist-import-large = El archivo es demasiado grande
watchlist-import-unknown = Esta no es una lista que Teto sepa leer. Lee sus propias exportaciones, el XML de MyAnimeList y una respuesta de la API de AniList.
watchlist-import-broken = Este archivo { $format } está dañado: { $reason }
watchlist-import-new-version = Este archivo viene de una versión más nueva de Teto
watchlist-import-manga = Esta es una lista de manga
watchlist-import-status = Estado desconocido: { $status }
watchlist-import-value = Valor ilegible: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] y { $count } más
   *[other] y { $count } más
}

# the report of a sync
sync-title = Última sincronización
sync-title-uploads = Enviado a tus servicios
sync-detail = Tus listas se leyeron en este equipo. No se envió nada a los servicios.
sync-detail-ahead = Tus listas se leyeron en este equipo, que tiene más que ellas. Eso solo se envía si lo eliges.
sync-detail-sent = Tus listas se leyeron en este equipo. Aquí se muestra lo que se envió a los servicios.
sync-detail-uploads = Lo que este equipo envió a tus listas desde que se abrió, y lo que no pudo enviar.
sync-detail-one = Lo que se ha leído de este servicio y lo que se le ha enviado desde que se abrió Teto.
sync-detail-one-ahead = Tu lista tiene más que este servicio. Eso solo se envía si lo eliges.
sync-nothing-sent = No se envió nada.
sync-send = { $count ->
    [one] Enviar { $count } anime
   *[other] Enviar { $count } animes
}
sync-ahead = Para enviar a { $service } ({ $count })
sync-ahead-new = Se añadirá: { $stand }
sync-ahead-gone = Eliminado allí. Se volvería a añadir: { $stand }
sync-sent = Enviados ({ $count })
sync-queued = En espera ({ $count })
sync-aside = Dejados como están allí ({ $count })
sync-aside-kept = Distinto allí, y no se reemplaza: { $fields }. Cámbialo en su sitio.
sync-aside-no-place = Este sitio solo acepta un anime desde su primer episodio.
sync-aside-unnamed = Allí no se indica qué anime es. Añade su ID o su dirección en su entrada de Mi lista.
sync-unsent = No enviados ({ $count })
sync-removal-waiting = Por quitar allí.
sync-removal-stopped = No se quitó allí. { $reason } También puedes quitarlo en su sitio.
sync-waiting = { $count ->
    [one] { $count } anime espera para enviarse
   *[other] { $count } animes esperan para enviarse
}
sync-paused-user = Lo pausaste tú. No se envía nada hasta que lo reanudes.
sync-paused = En pausa: { $reason } No se envía nada hasta que lo reanudes.
sync-sending = Enviando { $title }
sync-hold-pace = { $count ->
    [one] El siguiente sale en aproximadamente un minuto: este sitio se deja en paz entre dos animes.
   *[other] El siguiente sale en unos { $count } minutos: este sitio se deja en paz entre dos animes.
}
sync-hold-hourly = { $count ->
    [one] El siguiente sale en aproximadamente un minuto: ya se enviaron a este sitio suficientes animes por una hora.
   *[other] El siguiente sale en unos { $count } minutos: ya se enviaron a este sitio suficientes animes por una hora.
}
sync-hold-retry = { $count ->
    [one] Se vuelve a intentar en aproximadamente un minuto.
   *[other] Se vuelve a intentar en unos { $count } minutos.
}
sync-hold-base = Esperando la base de datos de anime sin conexión, que distingue un anime de otro.
sync-left-moment = Queda aproximadamente un minuto
sync-left-minutes = { $count ->
    [one] Queda aproximadamente { $count } minuto
   *[other] Quedan aproximadamente { $count } minutos
}
sync-left-hours = { $count ->
    [one] Queda aproximadamente { $count } hora
   *[other] Quedan aproximadamente { $count } horas
}
sync-pause = Pausar
sync-resume = Reanudar
sync-clear = Borrar
sync-skip = Omitir
sync-skip-detail = Deja fuera { $title } y sigue con los demás
sync-control = { $action }: { $service }
sync-skipped-paused = No se leyó, ya que este servicio está en pausa.
sync-skipped-recent = Leído hace unos minutos. A este sitio no se le vuelve a pedir tan pronto.
sync-unrecognized = No reconocidos ({ $count })
sync-unrecognized-hint = No se sabe con certeza qué anime son estas páginas, así que se dejaron como estaban. Para vincular una, indica la dirección de su página en su entrada de Mi lista.
sync-problem-length = Tu lista cuenta { $here } episodios y este servicio { $there }. Comprueba que es el mismo anime.
sync-problem-refused = El servicio lo rechazó (HTTP { $code }).
sync-problem-differs = El servicio respondió algo distinto de lo enviado: { $fields }. Compruébalo en su sitio.
upload-problem-sign-in = Vuelve a iniciar sesión en Ajustes, Servicios de seguimiento de anime.
upload-problem-refused = El servicio lo rechazó.
upload-problem-unmatched = Nada indica con certeza de qué anime se trata en este servicio.
upload-problem-unknown = El servicio no conoce este anime.
upload-problem-busy = El servicio pidió menos peticiones.
upload-problem-down = El servicio no responde como debería. Inténtalo más tarde.
upload-problem-offline = No hay conexión con el servicio.
upload-problem-length = Tu lista y el servicio no cuentan el mismo número de episodios.
upload-problem-other-anime = Los IDs de esta entrada corresponden a dos animes distintos. Corrígelos en Mi lista.
upload-problem-differs = El servicio no mantuvo lo que se envió. Compruébalo en su sitio.
upload-problem-challenge = El sitio pide demostrar que no eres un robot. Ábrelo en tu navegador antes de reanudar.
upload-problem-unidentified = Su página no se conoce con certeza. Indica la dirección de su página en tu entrada de Mi lista y vuelve a intentarlo.
upload-problem-partial = El sitio muestra solo una parte de esta lista, demasiado larga para leerla entera.
upload-problem-stale = Algo cambió allí al mismo tiempo.
upload-problem-elsewhere = Está en otra de tus listas allí, como la de qué ver. Muévelo en el sitio.
upload-problem-skipped = Lo omitiste. Se volverá a enviar cuando cambie de nuevo.
sync-read = { $count ->
    [one] { $count } anime leído
   *[other] { $count } animes leídos
}
sync-read-same = { $count ->
    [one] { $count } anime leído, nada que cambiar
   *[other] { $count } animes leídos, nada que cambiar
}
sync-failed = No se pudo leer esta lista: { $reason }
sync-added = Añadidos ({ $count })
sync-updated = Actualizados ({ $count })
sync-kept = Distintos allí, conservados como aquí ({ $count })
sync-refused = No aceptados ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime que quitaste aquí se dejó fuera
   *[other] { $count } animes que quitaste aquí se dejaron fuera
}
sync-dates = Fechas
sync-rewatches = Repeticiones
