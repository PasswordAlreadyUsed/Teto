members-title = Membres

# home page
home-detection = Détection
home-detection-empty = Rien de détecté pour le moment. Lancez un anime dans Jellyfin, dans un lecteur vidéo ou sur l'un de vos sites de suivi, et il apparaîtra ici.
home-history = Vus depuis l'ouverture
home-watched-episode = Épisode { $episode } · { $source }
home-watched-season = Saison { $season }, épisode { $episode } · { $source }
home-detection-heading = { $series } — saison { $season }, épisode { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Source
home-detection-state = État
home-detection-state-unknown = page ouverte, lecture inconnue
home-detection-state-silent = page ouverte, sans son
home-detection-state-playing = en lecture
home-detection-state-paused = en pause
home-detection-state-stopped = arrêté
home-detection-kind = Type
home-detection-kind-episode = épisode
home-detection-kind-movie = film
home-detection-progress = Progression
home-detection-percent = { $percent } %
home-detection-counted = Compte comme vu
home-detection-counted-yes = oui
home-detection-counted-no = pas encore
home-detection-year = Année
home-detection-jellyfin-ids = Identifiants Jellyfin
home-detection-resolved = Résolu
home-detection-retained-ids = Identifiants retenus
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Affiche { $site } de { $title }
home-detection-open = Ouvrir la page { $site } de { $title }
home-detection-correct = Correction manuelle
home-detection-fix-title = Corriger la détection
home-detection-fix-detail = Choisissez le bon anime ou saisissez ses identifiants. La correction est enregistrée et appliquée aux prochaines détections de cet anime.
home-detection-fix-search = Rechercher un anime
home-detection-fix-search-hint = Titre du bon anime
home-detection-fix-no-results = Aucun anime trouvé pour ce titre
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 épisode
       *[other] { $count } épisodes
    }
home-detection-fix-mal = Identifiant MyAnimeList
home-detection-fix-mal-hint = ex. 41491
home-detection-fix-anilist = Identifiant AniList
home-detection-fix-anilist-hint = ex. 116752
home-detection-fix-anidb = Identifiant AniDB
home-detection-fix-anidb-hint = ex. 15459
home-detection-fix-nautiljon = Page Nautiljon
home-detection-fix-nautiljon-hint = Adresse de la page ou slug
home-detection-fix-nautiljon-note = Laissée vide, la page est cherchée à partir des titres de l'anime.
home-detection-fix-invalid = Les identifiants sont des nombres.
home-detection-fix-empty = Choisissez un anime, ou saisissez au moins un identifiant ou une page Nautiljon.
home-detection-fix-save = Enregistrer la correction
home-recently-added = Ajoutés récemment

# quick search
powerbar-title = Recherche rapide
powerbar-open = Ouvrir

# search page
search-placeholder = Quel anime cherchez-vous ?
search-submit = Rechercher
search-hint = Tapez un titre pour trouver un anime de votre liste, ou pour en ajouter un nouveau.
search-running = Recherche…
search-list-only = Rien dans votre liste. La base d'anime n'est pas encore prête.
search-listed = Dans votre liste
search-known = Pas dans votre liste
search-add = Ajouter
search-no-matches = Aucun anime trouvé
search-results = Résultats

# player bar
player-position = Position

# the anime list kept on this computer
watchlist-empty = Votre liste est vide. Ajoutez un anime, ou regardez-en un : il est ajouté dès qu'un épisode compte comme vu.
watchlist-not-loaded = Impossible de charger votre liste.
watchlist-add = Ajouter un anime
watchlist-add-title = Ajouter un anime
watchlist-edit = Modifier
watchlist-edit-title = Modifier l'anime
watchlist-remove = Retirer de ma liste
watchlist-remove-title = Retirer de ma liste
watchlist-remove-detail = Retirer « { $name } » de votre liste ? Ses épisodes, sa note et ses dates sont perdus ici. L'entrée sur vos services reste.
watchlist-remove-detail-services = Retirer « { $name } » de votre liste ? Ses épisodes, sa note et ses dates sont perdus ici. Vos services le gardent, sauf ceux que vous cochez.
watchlist-remove-from = Le retirer aussi de { $service }
watchlist-remove-from-note = Sur un service, c'est définitif : ses épisodes, sa note, ses dates et son commentaire y sont supprimés, et l'application ne peut pas les rétablir.
watchlist-remove-confirm = Retirer
watchlist-next = Marquer un épisode de plus comme vu
watchlist-voices = Voir les doubleurs
home-anime = Mes animes
home-anime-empty = Votre liste n'a encore aucun anime
anime-last-viewed = Vu le { $date }
anime-not-viewed = Pas encore vu
resume-episode = Lire l'épisode { $episode } ({ $source })
resume-film = Reprendre le film ({ $source })
anime-studio = Studio
anime-tag = Genre
anime-sort-viewed = Dernier vu
anime-sort-title = Titre
anime-sort-progress = Progression
anime-sort-score = Note
anime-sort-count = Nombre d'animes
anime-open-on = Ouvrir sur { $site }
anime-reading = Lecture de votre liste…
anime-none-watched = Les animes que vous regardez s'afficheront ici
anime-no-details = La base de données d'animes n'indique rien ici pour les animes de votre liste
voices-title = Doubleurs
voices-row = { $name }, { $characters }
voices-idle = Regardez un anime pour voir ses doubleurs
voices-language = Langue des voix
voices-original = { $language } (VO)
voices-missing = Aucun doubleur connu dans la langue que vous regardez ({ $language }). Voici les voix originales.
voices-none = Aucun doubleur connu dans cette langue pour cet anime
voices-failed = AniList n'a pas répondu
voices-source = Voir la fiche sur { $site }
voices-more = Plus
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Statut
watchlist-status-all = Tous
watchlist-status-watching = En cours
watchlist-status-rewatching = En revisionnage
watchlist-status-completed = Terminé
watchlist-status-on-hold = En pause
watchlist-status-dropped = Abandonné
watchlist-status-planned = À voir
watchlist-title-hint = Titre de l'anime
watchlist-title-wrong = Donnez un titre à l'anime
watchlist-nameless = Donnez un titre, un identifiant MyAnimeList ou AniList, ou une page Nautiljon
watchlist-untitled = Cet anime n'a pas été reconnu. Donnez son titre pour l'ajouter quand même
watchlist-two-anime = Ces deux identifiants désignent des animes différents
watchlist-id-wrong = Écrivez son numéro, ou collez l'adresse de sa page sur ce service
watchlist-mal-hint = Numéro ou adresse de la page
watchlist-anilist-hint = Numéro ou adresse de la page
watchlist-progress = Épisodes vus
watchlist-progress-hint = 0
watchlist-progress-wrong = Plus que l'anime n'en a
watchlist-total = Épisodes
watchlist-total-hint = Inconnu
watchlist-score = Note
watchlist-score-hint = Sur 10
watchlist-score-wrong = Une note va de 0,1 à 10
watchlist-started = Commencé le
watchlist-added-on = Ajouté le
watchlist-begun = Début
watchlist-finished = Terminé le
watchlist-date-hint = AAAA-MM-JJ
watchlist-date-wrong = Écrivez la date sous la forme AAAA-MM-JJ
watchlist-dates-wrong = La fin précède le début
watchlist-number-wrong = Écrivez un nombre entier
watchlist-notes = Commentaire
watchlist-notes-hint = Ce que vous voulez retenir
watchlist-page-hint = Adresse de la page ou slug
watchlist-page-wrong = Collez l'adresse de la page de l'anime sur Nautiljon, ou son slug (un+anime).
watchlist-notes-wrong = Le commentaire est trop long
watchlist-duplicate = { $title } est déjà dans votre liste avec un de ces identifiants
watchlist-export = Exporter ma liste
watchlist-format-csv = CSV (tableur)
watchlist-format-json = JSON
watchlist-format-sqlite = Base SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Liste AniList
watchlist-import = Importer
watchlist-formats-open = Formats de fichier, avec des exemples
watchlist-formats-title = Formats de fichier
watchlist-formats-detail = Un exemple de chaque fichier que Teto sait lire. Statut : watching, rewatching, completed, on_hold, dropped ou planned. Dates : AAAA-MM-JJ. Note : de 1 à 100.
watchlist-formats-csv = L'export de Teto pour les tableurs. La première ligne nomme les colonnes, dans n'importe quel ordre. Seuls « title » et « status » sont obligatoires.
watchlist-formats-json = L'export propre à Teto. Seuls « title » et « status » sont obligatoires pour chaque anime.
watchlist-formats-mal = Le fichier que MyAnimeList exporte et importe, .xml ou .xml.gz. Ses statuts sont Watching, Completed, On-Hold, Dropped et Plan to Watch, et ses notes vont de 1 à 10. Exporté par Teto, il ne contient pas les identifiants des autres services, et MyAnimeList ne reconnaît que les anime qui ont un identifiant MyAnimeList.
watchlist-formats-anilist = Ce que l'API d'AniList répond à une requête MediaListCollection. Teto le lit et ne l'écrit pas.
watchlist-formats-sqlite = L'export de Teto sous forme de base de données (.db). Ce n'est pas un fichier texte : ce SQL en crée une.
watchlist-formats-copy = Copier l'exemple
watchlist-import-title = Importer une liste
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime dans le fichier
   *[other] { $count } animes dans le fichier
}
watchlist-import-reading = Lecture du fichier…
watchlist-import-writing = Import en cours…
watchlist-import-counts = Nouveaux : { $new } · Différents : { $differ } · Déjà présents : { $same } · Illisibles : { $refused }
watchlist-import-differ = Différents de votre liste ({ $count })
watchlist-import-differ-note = Vos entrées sont gardées, sauf celles que vous cochez.
watchlist-import-replace = Remplacer { $title }
watchlist-import-replace-all = Tout remplacer
watchlist-import-keep-all = Garder toutes les miennes
watchlist-import-mine = Votre liste : { $values }
watchlist-import-theirs = Le fichier : { $values }
watchlist-import-new = Nouveaux ({ $count })
watchlist-import-refused = Illisibles ({ $count })
watchlist-import-failures = Non importés ({ $count })
watchlist-import-apply = { $count ->
    [0] Rien à importer
    [one] Importer { $count } anime
   *[other] Importer { $count } animes
}
watchlist-import-done = Ajoutés : { $added } · Remplacés : { $replaced } · Laissés tels quels : { $skipped } · En échec : { $failed }
watchlist-import-failed = Rien n'a été importé : { $reason }
watchlist-import-file = Le fichier ne peut pas être lu : { $reason }
watchlist-import-large = Le fichier est trop volumineux
watchlist-import-unknown = Ce n'est pas une liste que Teto sait lire. Il lit ses propres exports, le XML de MyAnimeList et une réponse de l'API d'AniList.
watchlist-import-broken = Ce fichier est abîmé ({ $format }) : { $reason }
watchlist-import-new-version = Ce fichier vient d'une version plus récente de Teto
watchlist-import-manga = C'est une liste de mangas
watchlist-import-status = Statut inconnu : { $status }
watchlist-import-value = Valeur illisible : { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] et { $count } autre
   *[other] et { $count } autres
}

# the report of a sync
sync-title = Dernière synchronisation
sync-title-uploads = Envois vers vos services
sync-detail = Vos listes ont été reportées dans celle de cet ordinateur. Rien n'a été envoyé aux services.
sync-detail-ahead = Vos listes ont été reportées dans celle de cet ordinateur, qui en sait plus qu'elles. Rien de cela n'est envoyé sans votre accord.
sync-detail-sent = Vos listes ont été reportées dans celle de cet ordinateur. Ce qui a été envoyé aux services est indiqué ici.
sync-detail-uploads = Ce que cet ordinateur a envoyé vers vos listes depuis son ouverture, et ce qu'il n'a pas pu envoyer.
sync-detail-one = Ce qui a été lu sur ce service et ce qui lui a été envoyé depuis l'ouverture de Teto.
sync-detail-one-ahead = Votre liste en contient plus que ce service. L'envoi ne se fait que si vous le choisissez.
sync-nothing-sent = Rien n'a été envoyé.
sync-send = { $count ->
    [one] Envoyer { $count } anime
   *[other] Envoyer { $count } animes
}
sync-ahead = À envoyer vers { $service } ({ $count })
sync-ahead-new = Sera ajouté : { $stand }
sync-ahead-gone = Retiré là-bas. Serait ajouté de nouveau : { $stand }
sync-sent = Envoyés ({ $count })
sync-queued = En attente ({ $count })
sync-aside = Laissés tels quels là-bas ({ $count })
sync-aside-kept = Différent là-bas, et pas remplacé : { $fields }. Changez-le sur son site.
sync-aside-no-place = Ce site ne prend un anime qu'à partir du premier épisode.
sync-aside-unnamed = Rien ne dit de quel anime il s'agit là-bas. Ajoutez son identifiant ou son adresse dans son entrée de Ma liste.
sync-unsent = Non envoyés ({ $count })
sync-removal-waiting = À retirer de ce service.
sync-removal-stopped = N'a pas été retiré de ce service. { $reason } Vous pouvez aussi le retirer sur son site.
sync-waiting = { $count ->
    [one] { $count } anime attend d'être envoyé
   *[other] { $count } animes attendent d'être envoyés
}
sync-paused-user = Vous l'avez mis en pause. Rien n'est envoyé jusqu'à la reprise.
sync-paused = En pause : { $reason } Rien n'est envoyé jusqu'à la reprise.
sync-sending = Envoi de { $title }
sync-hold-pace = { $count ->
    [one] Le suivant part dans une minute environ : ce site est laissé tranquille entre deux animes.
   *[other] Le suivant part dans { $count } minutes environ : ce site est laissé tranquille entre deux animes.
}
sync-hold-hourly = { $count ->
    [one] Le suivant part dans une minute environ : assez d'animes ont été envoyés à ce site pour une heure.
   *[other] Le suivant part dans { $count } minutes environ : assez d'animes ont été envoyés à ce site pour une heure.
}
sync-hold-retry = { $count ->
    [one] Nouvel essai dans une minute environ.
   *[other] Nouvel essai dans { $count } minutes environ.
}
sync-hold-base = En attente de la base d'animes hors ligne, qui distingue un anime d'un autre.
sync-left-moment = Encore une minute environ
sync-left-minutes = { $count ->
    [one] Encore { $count } minute environ
   *[other] Encore { $count } minutes environ
}
sync-left-hours = { $count ->
    [one] Encore { $count } heure environ
   *[other] Encore { $count } heures environ
}
sync-pause = Mettre en pause
sync-resume = Reprendre
sync-clear = Vider
sync-skip = Passer
sync-skip-detail = Laisse de côté { $title } et continue avec les autres
sync-control = { $action } : { $service }
sync-skipped-paused = Non lue, car ce service est en pause.
sync-skipped-recent = Lue il y a quelques minutes. Ce site n'est pas interrogé de nouveau aussi vite.
sync-unrecognized = Non reconnus ({ $count })
sync-unrecognized-hint = Rien ne dit avec certitude de quel anime sont ces pages : elles ont été laissées de côté. Pour en relier une, donnez l'adresse de sa page dans son entrée de Ma liste.
sync-problem-length = Votre liste compte { $here } épisodes et ce service { $there }. Vérifiez qu'il s'agit du même anime.
sync-problem-refused = Le service l'a refusé (HTTP { $code }).
sync-problem-differs = Le service a répondu autre chose que ce qui a été envoyé : { $fields }. Vérifiez sur son site.
upload-problem-sign-in = Reconnectez-vous dans Paramètres, Services de suivi d'anime.
upload-problem-refused = Le service l'a refusé.
upload-problem-unmatched = Rien n'indique avec certitude de quel anime il s'agit sur ce service.
upload-problem-unknown = Le service ne connaît pas cet anime.
upload-problem-busy = Le service demande moins de requêtes.
upload-problem-down = Le service ne répond pas comme il devrait. Réessayez plus tard.
upload-problem-offline = Le service est injoignable.
upload-problem-length = Votre liste et le service ne comptent pas le même nombre d'épisodes.
upload-problem-other-anime = Les identifiants de cette entrée désignent deux animes différents. Corrigez-les dans Ma liste.
upload-problem-differs = Le service n'a pas gardé ce qui a été envoyé. Vérifiez sur son site.
upload-problem-challenge = Le site demande de prouver que vous n'êtes pas un robot. Ouvrez-le dans votre navigateur avant de reprendre.
upload-problem-unidentified = Sa page n'est pas connue avec certitude. Donnez l'adresse de sa page dans son entrée de Ma liste, puis réessayez.
upload-problem-partial = Le site ne montre qu'une partie de cette liste, trop longue pour être lue en entier.
upload-problem-stale = Quelque chose y a changé au même moment.
upload-problem-elsewhere = Il est dans une autre de vos listes là-bas, comme celle des animes à voir. Déplacez-le sur le site.
upload-problem-skipped = Vous l'avez passé. Il repartira à son prochain changement.
sync-read = { $count ->
    [one] { $count } anime lu
   *[other] { $count } animes lus
}
sync-read-same = { $count ->
    [one] { $count } anime lu, rien à changer
   *[other] { $count } animes lus, rien à changer
}
sync-failed = Cette liste n'a pas pu être lue : { $reason }
sync-added = Ajoutés ({ $count })
sync-updated = Mis à jour ({ $count })
sync-kept = Différents là-bas, gardés comme ici ({ $count })
sync-refused = Non repris ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime que vous avez retiré ici a été laissé de côté
   *[other] { $count } animes que vous avez retirés ici ont été laissés de côté
}
sync-dates = Dates
sync-rewatches = Revisionnages
