members-title = Membros

# home page
home-detection = Deteção
home-detection-empty = Nada detetado ainda. Comece um anime no Jellyfin, num leitor multimédia ou num dos seus sites de acompanhamento e ele aparece aqui.
home-history = Vistos desde que a aplicação foi aberta
home-watched-episode = Episódio { $episode } · { $source }
home-watched-season = Temporada { $season }, episódio { $episode } · { $source }
home-detection-heading = { $series } — temporada { $season }, episódio { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Fonte
home-detection-state = Estado
home-detection-state-unknown = página aberta, reprodução desconhecida
home-detection-state-silent = página aberta, sem som
home-detection-state-playing = a reproduzir
home-detection-state-paused = em pausa
home-detection-state-stopped = parado
home-detection-kind = Tipo
home-detection-kind-episode = episódio
home-detection-kind-movie = filme
home-detection-progress = Progresso
home-detection-percent = { $percent } %
home-detection-counted = Conta como visto
home-detection-counted-yes = sim
home-detection-counted-no = ainda não
home-detection-year = Ano
home-detection-jellyfin-ids = IDs do Jellyfin
home-detection-resolved = Resolvido
home-detection-retained-ids = IDs retidos
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Cartaz do { $site } de { $title }
home-detection-open = Abrir a página do { $site } de { $title }
home-detection-correct = Correção manual
home-detection-fix-title = Corrigir a deteção
home-detection-fix-detail = Escolha o anime certo ou introduza os IDs dele. A correção fica guardada e é aplicada às próximas deteções deste anime.
home-detection-fix-search = Pesquisar um anime
home-detection-fix-search-hint = Título do anime certo
home-detection-fix-no-results = Nenhum anime encontrado para este título
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 episódio
       *[other] { $count } episódios
    }
home-detection-fix-mal = ID do MyAnimeList
home-detection-fix-mal-hint = p. ex. 41491
home-detection-fix-anilist = ID do AniList
home-detection-fix-anilist-hint = p. ex. 116752
home-detection-fix-anidb = ID do AniDB
home-detection-fix-anidb-hint = p. ex. 15459
home-detection-fix-nautiljon = Página do Nautiljon
home-detection-fix-nautiljon-hint = Endereço da página ou slug
home-detection-fix-nautiljon-note = Se ficar vazio, a página é pesquisada pelos títulos do anime.
home-detection-fix-invalid = Os IDs são só números.
home-detection-fix-empty = Escolha um anime, ou introduza pelo menos um ID ou uma página do Nautiljon.
home-detection-fix-save = Guardar correção
home-recently-added = Adicionados recentemente

# quick search
powerbar-title = Pesquisa rápida
powerbar-open = Abrir

# search page
search-placeholder = Que anime procura?
search-submit = Pesquisar
search-hint = Escreva um título para encontrar um anime da sua lista ou para adicionar um novo.
search-running = A procurar…
search-list-only = Nada na sua lista. A base de dados de anime ainda não está pronta.
search-listed = Na sua lista
search-known = Não está na sua lista
search-add = Adicionar
search-no-matches = Nenhum anime encontrado
search-results = Resultados

# player bar
player-position = Posição

# the anime list kept on this computer
watchlist-empty = A sua lista está vazia. Adicione um anime ou veja um: ele entra quando um episódio conta como visto.
watchlist-not-loaded = Não foi possível carregar a sua lista.
watchlist-add = Adicionar um anime
watchlist-add-title = Adicionar um anime
watchlist-edit = Editar
watchlist-edit-title = Editar anime
watchlist-remove = Remover da minha lista
watchlist-remove-title = Remover da minha lista
watchlist-remove-detail = Remover “{ $name }” da sua lista? Os episódios, a classificação e as datas perdem-se aqui. A entrada nos seus serviços mantém-se.
watchlist-remove-detail-services = Remover “{ $name }” da sua lista? Os episódios, a classificação e as datas perdem-se aqui. A entrada nos seus serviços mantém-se, a menos que os marque.
watchlist-remove-from = Remover também de { $service }
watchlist-remove-from-note = Num serviço, isto é definitivo: os episódios, a classificação, as datas e as notas lá são apagados, e a aplicação não os consegue recuperar.
watchlist-remove-confirm = Remover
watchlist-next = Marcar mais um episódio como visto
watchlist-voices = Mostrar os atores de voz
home-anime = Os meus animes
home-anime-empty = A sua lista ainda não tem animes
anime-last-viewed = Visto pela última vez em { $date }
anime-not-viewed = Ainda não visto
resume-episode = Reproduzir episódio { $episode } ({ $source })
resume-film = Retomar o filme ({ $source })
anime-studio = Estúdio
anime-tag = Género
anime-sort-viewed = Visto pela última vez
anime-sort-title = Título
anime-sort-progress = Progresso
anime-sort-score = Classificação
anime-sort-count = Número de animes
anime-open-on = Abrir no { $site }
anime-reading = A ler a sua lista…
anime-none-watched = Os animes que vir aparecem aqui
anime-no-details = A base de dados de animes não diz nada aqui sobre os animes da sua lista
voices-title = Atores de voz
voices-row = { $name }, { $characters }
voices-idle = Veja um anime para ver os respetivos atores de voz
voices-language = Idioma das vozes
voices-original = { $language } (original)
voices-missing = Não se conhece nenhum ator de voz no idioma que vê ({ $language }). Estas são as originais.
voices-none = Não se conhece nenhum ator de voz neste idioma para este anime
voices-failed = O AniList não respondeu
voices-source = Ver a página dele em { $site }
voices-more = Mais
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Estado
watchlist-status-all = Todos
watchlist-status-watching = A ver
watchlist-status-rewatching = A rever
watchlist-status-completed = Concluído
watchlist-status-on-hold = Em pausa
watchlist-status-dropped = Abandonado
watchlist-status-planned = Planeado
watchlist-title-hint = Título do anime
watchlist-title-wrong = Dê um título ao anime
watchlist-nameless = Indique um título, um ID do MyAnimeList ou do AniList, ou uma página do Nautiljon
watchlist-untitled = Este anime não foi reconhecido. Indique o título para o adicionar mesmo assim
watchlist-two-anime = Estes dois IDs são de animes diferentes
watchlist-id-wrong = Escreva o número dele ou cole o endereço da página dele neste serviço
watchlist-mal-hint = Número ou endereço da página
watchlist-anilist-hint = Número ou endereço da página
watchlist-progress = Episódios vistos
watchlist-progress-hint = 0
watchlist-progress-wrong = Mais do que o anime tem
watchlist-total = Episódios
watchlist-total-hint = Desconhecido
watchlist-score = Classificação
watchlist-score-hint = Em 10
watchlist-score-wrong = A classificação vai de 0,1 a 10
watchlist-started = Começou em
watchlist-added-on = Adicionado em
watchlist-begun = Início
watchlist-finished = Terminou em
watchlist-date-hint = AAAA-MM-DD
watchlist-date-wrong = Escreva a data como AAAA-MM-DD
watchlist-dates-wrong = O fim é anterior ao início
watchlist-number-wrong = Escreva um número inteiro
watchlist-notes = Notas
watchlist-notes-hint = O que quiser lembrar
watchlist-page-hint = Endereço da página ou slug
watchlist-page-wrong = Cole o endereço da página do anime no Nautiljon, ou o respetivo slug (some+anime).
watchlist-notes-wrong = As notas são demasiado longas
watchlist-duplicate = { $title } já está na sua lista com um destes IDs
watchlist-export = Exportar a minha lista
watchlist-format-csv = CSV (folha de cálculo)
watchlist-format-json = JSON
watchlist-format-sqlite = Base de dados SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Lista do AniList
watchlist-import = Importar
watchlist-formats-open = Formatos de ficheiro, com exemplos
watchlist-formats-title = Formatos de ficheiro
watchlist-formats-detail = Um exemplo de cada ficheiro que o Teto sabe ler. Estado: watching, rewatching, completed, on_hold, dropped ou planned. Datas: AAAA-MM-DD. Classificação: de 1 a 100.
watchlist-formats-csv = A exportação do Teto para folhas de cálculo. A primeira linha indica as colunas, por qualquer ordem. Só “title” e “status” são obrigatórias.
watchlist-formats-json = A exportação própria do Teto. Só “title” e “status” são obrigatórios para cada anime.
watchlist-formats-mal = O ficheiro que o MyAnimeList exporta e importa, .xml ou .xml.gz. Os seus estados são Watching, Completed, On-Hold, Dropped e Plan to Watch, e as suas classificações vão de 1 a 10. Exportado pelo Teto, não inclui os identificadores dos outros serviços, e o MyAnimeList só reconhece os anime que têm um identificador do MyAnimeList.
watchlist-formats-anilist = O que a API do AniList responde a uma consulta MediaListCollection. O Teto lê-o e não o escreve.
watchlist-formats-sqlite = A exportação do Teto como base de dados (.db). Não é um ficheiro de texto: este SQL cria uma.
watchlist-formats-copy = Copiar o exemplo
watchlist-import-title = Importar uma lista
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime no ficheiro
   *[other] { $count } animes no ficheiro
}
watchlist-import-reading = A ler o ficheiro…
watchlist-import-writing = A importar…
watchlist-import-counts = Novos: { $new } · Diferentes: { $differ } · Já existentes: { $same } · Ilegíveis: { $refused }
watchlist-import-differ = Diferentes da sua lista ({ $count })
watchlist-import-differ-note = As suas entradas são mantidas, a não ser que as marque para substituir.
watchlist-import-replace = Substituir { $title }
watchlist-import-replace-all = Substituir todos
watchlist-import-keep-all = Manter todos os meus
watchlist-import-mine = A sua lista: { $values }
watchlist-import-theirs = O ficheiro: { $values }
watchlist-import-new = Novos ({ $count })
watchlist-import-refused = Ilegíveis ({ $count })
watchlist-import-failures = Não importados ({ $count })
watchlist-import-apply = { $count ->
    [0] Nada a importar
    [one] Importar { $count } anime
   *[other] Importar { $count } animes
}
watchlist-import-done = Adicionados: { $added } · Substituídos: { $replaced } · Mantidos como estavam: { $skipped } · Falharam: { $failed }
watchlist-import-failed = Nada foi importado: { $reason }
watchlist-import-file = Não foi possível ler o ficheiro: { $reason }
watchlist-import-large = O ficheiro é demasiado grande
watchlist-import-unknown = Esta não é uma lista que o Teto saiba ler. Lê as suas próprias exportações, o XML do MyAnimeList e uma resposta da API do AniList.
watchlist-import-broken = Este ficheiro { $format } está danificado: { $reason }
watchlist-import-new-version = Este ficheiro vem de uma versão mais recente do Teto
watchlist-import-manga = Esta é uma lista de mangas
watchlist-import-status = Estado desconhecido: { $status }
watchlist-import-value = Valor ilegível: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] e mais { $count }
   *[other] e mais { $count }
}

# the report of a sync
sync-title = Última sincronização
sync-title-uploads = Enviado para os seus serviços
sync-detail = As suas listas foram lidas para o computador deste equipamento. Nada foi enviado aos serviços.
sync-detail-ahead = As suas listas foram lidas para o computador, que tem mais do que elas. Isso só é enviado se escolher.
sync-detail-sent = As suas listas foram lidas para o computador. O que foi enviado aos serviços está listado aqui.
sync-detail-uploads = O que este computador enviou às suas listas desde que foi aberto, e o que não conseguiu enviar.
sync-detail-one = O que foi lido deste serviço e enviado para ele desde que o Teto foi aberto.
sync-detail-one-ahead = A sua lista tem mais do que este serviço. Isso só é enviado se o escolher.
sync-nothing-sent = Nada foi enviado.
sync-send = { $count ->
    [one] Enviar { $count } anime
   *[other] Enviar { $count } animes
}
sync-ahead = Para enviar ao { $service } ({ $count })
sync-ahead-new = Serão adicionados: { $stand }
sync-ahead-gone = Removidos lá. Seriam adicionados de novo: { $stand }
sync-sent = Enviados ({ $count })
sync-queued = A aguardar ({ $count })
sync-aside = Deixados como estão lá ({ $count })
sync-aside-kept = Diferentes lá e não substituídos: { $fields }. Altere-o no site dele.
sync-aside-no-place = Este site aceita um anime apenas a partir do primeiro episódio.
sync-aside-unnamed = Nada indica qual é o anime lá. Adicione o ID ou o endereço dele na entrada da sua lista.
sync-unsent = Não enviados ({ $count })
sync-removal-waiting = Será removido lá.
sync-removal-stopped = Não foi removido lá. { $reason } Também o pode remover no site dele.
sync-waiting = { $count ->
    [one] { $count } anime aguarda para ser enviado
   *[other] { $count } animes aguardam para ser enviados
}
sync-paused-user = Colocado em pausa por si. Nada é enviado até retomar.
sync-paused = Em pausa: { $reason } Nada é enviado até retomar.
sync-sending = A enviar { $title }
sync-hold-pace = { $count ->
    [one] O seguinte sai dentro de cerca de um minuto: este site fica em sossego entre dois animes.
   *[other] O seguinte sai dentro de cerca de { $count } minutos: este site fica em sossego entre dois animes.
}
sync-hold-hourly = { $count ->
    [one] O seguinte sai dentro de cerca de um minuto: já foram enviados animes suficientes para este site durante uma hora.
   *[other] O seguinte sai dentro de cerca de { $count } minutos: já foram enviados animes suficientes para este site durante uma hora.
}
sync-hold-retry = { $count ->
    [one] Volta a tentar dentro de cerca de um minuto.
   *[other] Volta a tentar dentro de cerca de { $count } minutos.
}
sync-hold-base = A aguardar a base de dados de animes offline, que distingue um anime do outro.
sync-left-moment = Falta cerca de um minuto
sync-left-minutes = { $count ->
    [one] Falta cerca de { $count } minuto
   *[other] Faltam cerca de { $count } minutos
}
sync-left-hours = { $count ->
    [one] Falta cerca de { $count } hora
   *[other] Faltam cerca de { $count } horas
}
sync-pause = Pausar
sync-resume = Retomar
sync-clear = Limpar
sync-skip = Saltar
sync-skip-detail = Deixa { $title } de fora e continua com os outros
sync-control = { $action }: { $service }
sync-skipped-paused = Não lido, porque este serviço está em pausa.
sync-skipped-recent = Lido há poucos minutos. Este site não é consultado de novo tão cedo.
sync-unrecognized = Não reconhecidos ({ $count })
sync-unrecognized-hint = Nada indica com certeza qual é o anime dessas páginas, por isso foram deixadas de lado. Para associar uma delas, indique o endereço da página na respetiva entrada da sua lista.
sync-problem-length = A sua lista conta { $here } episódios e este serviço conta { $there }. Confirme que é o mesmo anime.
sync-problem-refused = O serviço recusou (HTTP { $code }).
sync-problem-differs = O serviço respondeu outra coisa diferente do que foi enviado: { $fields }. Confirme no site dele.
upload-problem-sign-in = Volte a iniciar sessão em Definições, em Serviços de acompanhamento de animes.
upload-problem-refused = O serviço recusou.
upload-problem-unmatched = Nada indica com certeza qual é o anime neste serviço.
upload-problem-unknown = O serviço não conhece este anime.
upload-problem-busy = O serviço pediu menos pedidos.
upload-problem-down = O serviço não responde como deveria. Tente mais tarde.
upload-problem-offline = Não há ligação ao serviço.
upload-problem-length = A sua lista e o serviço não contam o mesmo número de episódios.
upload-problem-other-anime = Os IDs desta entrada pertencem a dois animes diferentes. Corrija-os na sua lista.
upload-problem-differs = O serviço não manteve o que foi enviado. Confirme no site dele.
upload-problem-challenge = O site pede que prove que não é um robô. Abra-o no navegador antes de retomar.
upload-problem-unidentified = A página dele não é conhecida com certeza. Indique o endereço dela na respetiva entrada da sua lista e tente de novo.
upload-problem-partial = O site mostra só uma parte desta lista, longa demais para ser lida por inteiro.
upload-problem-stale = Algo mudou lá ao mesmo tempo.
upload-problem-elsewhere = Está noutra das suas listas lá, como a de a ver mais tarde. Mova-o no site.
upload-problem-skipped = Saltou-o. Será enviado de novo na próxima vez que mudar.
sync-read = { $count ->
    [one] { $count } anime lido
   *[other] { $count } animes lidos
}
sync-read-same = { $count ->
    [one] { $count } anime lido, nada a alterar
   *[other] { $count } animes lidos, nada a alterar
}
sync-failed = Esta lista não pôde ser lida: { $reason }
sync-added = Adicionados ({ $count })
sync-updated = Atualizados ({ $count })
sync-kept = Diferentes lá, mantidos como aqui ({ $count })
sync-refused = Não aceites ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime que removeu aqui ficou de fora
   *[other] { $count } animes que removeu aqui ficaram de fora
}
sync-dates = Datas
sync-rewatches = Revisões
