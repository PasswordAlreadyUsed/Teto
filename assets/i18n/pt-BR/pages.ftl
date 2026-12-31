members-title = Participantes

# home page
home-detection = Detecção
home-detection-empty = Nada detectado ainda. Comece um anime no Jellyfin, em um player de vídeo ou em um dos seus sites de acompanhamento e ele vai aparecer aqui.
home-history = Assistidos desde que o app foi aberto
home-watched-episode = Episódio { $episode } · { $source }
home-watched-season = Temporada { $season }, episódio { $episode } · { $source }
home-detection-heading = { $series } — temporada { $season }, episódio { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Fonte
home-detection-state = Estado
home-detection-state-unknown = página aberta, reprodução desconhecida
home-detection-state-silent = página aberta, sem som
home-detection-state-playing = reproduzindo
home-detection-state-paused = pausado
home-detection-state-stopped = parado
home-detection-kind = Tipo
home-detection-kind-episode = episódio
home-detection-kind-movie = filme
home-detection-progress = Progresso
home-detection-percent = { $percent } %
home-detection-counted = Conta como assistido
home-detection-counted-yes = sim
home-detection-counted-no = ainda não
home-detection-year = Ano
home-detection-jellyfin-ids = IDs do Jellyfin
home-detection-resolved = Resolvido
home-detection-retained-ids = IDs mantidos
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Pôster do { $site } de { $title }
home-detection-open = Abrir a página do { $site } de { $title }
home-detection-correct = Correção manual
home-detection-fix-title = Corrigir a detecção
home-detection-fix-detail = Escolha o anime certo ou digite os IDs dele. A correção é salva e aplicada às próximas detecções desse anime.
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
home-detection-fix-mal-hint = ex.: 41491
home-detection-fix-anilist = ID do AniList
home-detection-fix-anilist-hint = ex.: 116752
home-detection-fix-anidb = ID do AniDB
home-detection-fix-anidb-hint = ex.: 15459
home-detection-fix-nautiljon = Página do Nautiljon
home-detection-fix-nautiljon-hint = Endereço da página ou slug
home-detection-fix-nautiljon-note = Se ficar vazio, a página é pesquisada pelos títulos do anime.
home-detection-fix-invalid = Os IDs são somente números.
home-detection-fix-empty = Escolha um anime, ou digite pelo menos um ID ou uma página do Nautiljon.
home-detection-fix-save = Salvar correção
home-recently-added = Adicionados recentemente

# quick search
powerbar-title = Pesquisa rápida
powerbar-open = Abrir

# search page
search-placeholder = Qual anime você está procurando?
search-submit = Buscar
search-hint = Digite um título para encontrar um anime da sua lista ou para adicionar um novo.
search-running = Pesquisando…
search-list-only = Nada na sua lista. O banco de dados de animes ainda não está pronto.
search-listed = Na sua lista
search-known = Não está na sua lista
search-add = Adicionar
search-no-matches = Nenhum anime encontrado
search-results = Resultados

# player bar
player-position = Posição

# the anime list kept on this computer
watchlist-empty = Sua lista está vazia. Adicione um anime ou assista a um: ele entra quando um episódio conta como assistido.
watchlist-not-loaded = Não foi possível carregar sua lista.
watchlist-add = Adicionar um anime
watchlist-add-title = Adicionar um anime
watchlist-edit = Editar
watchlist-edit-title = Editar anime
watchlist-remove = Remover da minha lista
watchlist-remove-title = Remover da minha lista
watchlist-remove-detail = Remover “{ $name }” da sua lista? Os episódios, a nota e as datas dele se perdem aqui. A entrada nos seus serviços continua lá.
watchlist-remove-detail-services = Remover “{ $name }” da sua lista? Os episódios, a nota e as datas dele se perdem aqui. A entrada nos seus serviços continua lá, a menos que você marque esses serviços.
watchlist-remove-from = Remover também de { $service }
watchlist-remove-from-note = Num serviço isso é definitivo: os episódios, a nota, as datas e as anotações lá são apagados, e o aplicativo não consegue recuperá-los.
watchlist-remove-confirm = Remover
watchlist-next = Marcar mais um episódio como assistido
watchlist-voices = Mostrar os dubladores
home-anime = Meus animes
home-anime-empty = Sua lista ainda não tem animes
anime-last-viewed = Último assistido em { $date }
anime-not-viewed = Ainda não assistido
resume-episode = Reproduzir episódio { $episode } ({ $source })
resume-film = Retomar o filme ({ $source })
anime-studio = Estúdio
anime-tag = Gênero
anime-sort-viewed = Último assistido
anime-sort-title = Título
anime-sort-progress = Progresso
anime-sort-score = Nota
anime-sort-count = Número de animes
anime-open-on = Abrir no { $site }
anime-reading = Lendo sua lista…
anime-none-watched = Os animes que você assistir vão aparecer aqui
anime-no-details = O banco de dados de animes não traz nada aqui sobre os animes da sua lista
voices-title = Dubladores
voices-row = { $name }, { $characters }
voices-idle = Assista a um anime para ver os dubladores dele
voices-language = Idioma das vozes
voices-original = { $language } (original)
voices-missing = Não se conhece nenhum dublador no idioma que você assiste ({ $language }). Estas são as originais.
voices-none = Não se conhece nenhum dublador neste idioma para este anime
voices-failed = O AniList não respondeu
voices-source = Ver a página dele em { $site }
voices-more = Mais
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Status
watchlist-status-all = Todos
watchlist-status-watching = Assistindo
watchlist-status-rewatching = Reassistindo
watchlist-status-completed = Concluído
watchlist-status-on-hold = Em espera
watchlist-status-dropped = Abandonado
watchlist-status-planned = Planejado
watchlist-title-hint = Título do anime
watchlist-title-wrong = Dê um título ao anime
watchlist-nameless = Informe um título, um ID do MyAnimeList ou do AniList, ou uma página do Nautiljon
watchlist-untitled = Este anime não foi reconhecido. Informe o título para adicioná-lo mesmo assim
watchlist-two-anime = Estes dois IDs são de animes diferentes
watchlist-id-wrong = Digite o número dele ou cole o endereço da página dele neste serviço
watchlist-mal-hint = Número ou endereço da página
watchlist-anilist-hint = Número ou endereço da página
watchlist-progress = Episódios assistidos
watchlist-progress-hint = 0
watchlist-progress-wrong = Mais do que o anime tem
watchlist-total = Episódios
watchlist-total-hint = Desconhecido
watchlist-score = Nota
watchlist-score-hint = De 10
watchlist-score-wrong = A nota vai de 0,1 a 10
watchlist-started = Começou em
watchlist-added-on = Adicionado em
watchlist-begun = Início
watchlist-finished = Terminou em
watchlist-date-hint = AAAA-MM-DD
watchlist-date-wrong = Escreva a data como AAAA-MM-DD
watchlist-dates-wrong = O fim vem antes do início
watchlist-number-wrong = Escreva um número inteiro
watchlist-notes = Notas
watchlist-notes-hint = O que você quiser lembrar
watchlist-page-hint = Endereço da página ou slug
watchlist-page-wrong = Cole o endereço da página do anime no Nautiljon, ou o slug dele (some+anime).
watchlist-notes-wrong = As notas estão longas demais
watchlist-duplicate = { $title } já está na sua lista com um desses IDs
watchlist-export = Exportar minha lista
watchlist-format-csv = CSV (planilha)
watchlist-format-json = JSON
watchlist-format-sqlite = Banco de dados SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Lista do AniList
watchlist-import = Importar
watchlist-formats-open = Formatos de arquivo, com exemplos
watchlist-formats-title = Formatos de arquivo
watchlist-formats-detail = Um exemplo de cada arquivo que o Teto consegue ler. Status: watching, rewatching, completed, on_hold, dropped ou planned. Datas: AAAA-MM-DD. Nota: de 1 a 100.
watchlist-formats-csv = A exportação do Teto para planilhas. A primeira linha nomeia as colunas, em qualquer ordem. Só “title” e “status” são obrigatórias.
watchlist-formats-json = A exportação própria do Teto. Só “title” e “status” são obrigatórios para cada anime.
watchlist-formats-mal = O arquivo que o MyAnimeList exporta e importa, .xml ou .xml.gz. Os status dele são Watching, Completed, On-Hold, Dropped e Plan to Watch, e as notas vão de 1 a 10. Exportado pelo Teto, ele não inclui os IDs dos outros serviços, e o MyAnimeList só reconhece os animes que têm um ID do MyAnimeList.
watchlist-formats-anilist = O que a API do AniList responde a uma consulta MediaListCollection. O Teto lê e não escreve.
watchlist-formats-sqlite = A exportação do Teto como banco de dados (.db). Não é um arquivo de texto: este SQL cria um.
watchlist-formats-copy = Copiar o exemplo
watchlist-import-title = Importar uma lista
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime no arquivo
   *[other] { $count } animes no arquivo
}
watchlist-import-reading = Lendo o arquivo…
watchlist-import-writing = Importando…
watchlist-import-counts = Novos: { $new } · Diferentes: { $differ } · Já existentes: { $same } · Ilegíveis: { $refused }
watchlist-import-differ = Diferentes da sua lista ({ $count })
watchlist-import-differ-note = Suas entradas são mantidas, a menos que você marque para substituí-las.
watchlist-import-replace = Substituir { $title }
watchlist-import-replace-all = Substituir todos
watchlist-import-keep-all = Manter todos os meus
watchlist-import-mine = Sua lista: { $values }
watchlist-import-theirs = O arquivo: { $values }
watchlist-import-new = Novos ({ $count })
watchlist-import-refused = Ilegíveis ({ $count })
watchlist-import-failures = Não importados ({ $count })
watchlist-import-apply = { $count ->
    [0] Nada para importar
    [one] Importar { $count } anime
   *[other] Importar { $count } animes
}
watchlist-import-done = Adicionados: { $added } · Substituídos: { $replaced } · Mantidos como estavam: { $skipped } · Falharam: { $failed }
watchlist-import-failed = Nada foi importado: { $reason }
watchlist-import-file = Não foi possível ler o arquivo: { $reason }
watchlist-import-large = O arquivo é grande demais
watchlist-import-unknown = Esta não é uma lista que o Teto consegue ler. Ele lê as próprias exportações, o XML do MyAnimeList e uma resposta da API do AniList.
watchlist-import-broken = Este arquivo { $format } está danificado: { $reason }
watchlist-import-new-version = Este arquivo vem de uma versão mais nova do Teto
watchlist-import-manga = Esta é uma lista de mangás
watchlist-import-status = Status desconhecido: { $status }
watchlist-import-value = Valor ilegível: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] e mais { $count }
   *[other] e mais { $count }
}

# the report of a sync
sync-title = Última sincronização
sync-title-uploads = Enviado para seus serviços
sync-detail = Suas listas foram lidas para o computador deste aparelho. Nada foi enviado aos serviços.
sync-detail-ahead = Suas listas foram lidas para o computador, que tem mais do que elas. Isso só é enviado se você escolher.
sync-detail-sent = Suas listas foram lidas para o computador. O que foi enviado aos serviços está listado aqui.
sync-detail-uploads = O que este computador enviou às suas listas desde que foi aberto, e o que não conseguiu enviar.
sync-detail-one = O que foi lido deste serviço e enviado a ele desde que o Teto foi aberto.
sync-detail-one-ahead = Sua lista tem mais do que este serviço. Isso só é enviado se você escolher.
sync-nothing-sent = Nada foi enviado.
sync-send = { $count ->
    [one] Enviar { $count } anime
   *[other] Enviar { $count } animes
}
sync-ahead = Para enviar ao { $service } ({ $count })
sync-ahead-new = Serão adicionados: { $stand }
sync-ahead-gone = Removidos lá. Seriam adicionados de novo: { $stand }
sync-sent = Enviados ({ $count })
sync-queued = Aguardando ({ $count })
sync-aside = Deixados como estão lá ({ $count })
sync-aside-kept = Diferentes lá e não substituídos: { $fields }. Altere no site deles.
sync-aside-no-place = Este site aceita um anime apenas a partir do primeiro episódio.
sync-aside-unnamed = Nada indica qual anime é esse lá. Adicione o ID ou o endereço dele na entrada da sua Minha lista.
sync-unsent = Não enviados ({ $count })
sync-removal-waiting = Será removido lá.
sync-removal-stopped = Não foi removido lá. { $reason } Você também pode removê-lo no site dele.
sync-waiting = { $count ->
    [one] { $count } anime aguarda para ser enviado
   *[other] { $count } animes aguardam para ser enviados
}
sync-paused-user = Você pausou. Nada é enviado até você retomar.
sync-paused = Pausado: { $reason } Nada é enviado até você retomar.
sync-sending = Enviando { $title }
sync-hold-pace = { $count ->
    [one] O próximo sai em cerca de um minuto: este site fica em paz entre dois animes.
   *[other] O próximo sai em cerca de { $count } minutos: este site fica em paz entre dois animes.
}
sync-hold-hourly = { $count ->
    [one] O próximo sai em cerca de um minuto: já foram enviados animes suficientes para este site nesta hora.
   *[other] O próximo sai em cerca de { $count } minutos: já foram enviados animes suficientes para este site nesta hora.
}
sync-hold-retry = { $count ->
    [one] Será tentado de novo em cerca de um minuto.
   *[other] Será tentado de novo em cerca de { $count } minutos.
}
sync-hold-base = Aguardando o banco de dados de animes offline, que diferencia um anime do outro.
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
sync-skip = Pular
sync-skip-detail = Deixa { $title } de fora e segue com os outros
sync-control = { $action }: { $service }
sync-skipped-paused = Não lido, pois este serviço está pausado.
sync-skipped-recent = Lido há poucos minutos. Este site não é consultado de novo tão cedo.
sync-unrecognized = Não reconhecidos ({ $count })
sync-unrecognized-hint = Nada indica com certeza qual anime são essas páginas, então elas foram deixadas de lado. Para vincular uma delas, informe o endereço da página na entrada dela na Minha lista.
sync-problem-length = Sua lista conta { $here } episódios e este serviço conta { $there }. Confira se é o mesmo anime.
sync-problem-refused = O serviço recusou (HTTP { $code }).
sync-problem-differs = O serviço respondeu outra coisa além do que foi enviado: { $fields }. Confira no site dele.
upload-problem-sign-in = Entre de novo em Configurações, em Serviços de acompanhamento de animes.
upload-problem-refused = O serviço recusou.
upload-problem-unmatched = Nada indica com certeza qual anime é esse neste serviço.
upload-problem-unknown = O serviço não conhece este anime.
upload-problem-busy = O serviço pediu menos requisições.
upload-problem-down = O serviço não está respondendo como deveria. Tente de novo mais tarde.
upload-problem-offline = Não há conexão com o serviço.
upload-problem-length = Sua lista e o serviço não contam o mesmo número de episódios.
upload-problem-other-anime = Os IDs desta entrada pertencem a dois animes diferentes. Corrija-os na Minha lista.
upload-problem-differs = O serviço não manteve o que foi enviado. Confira no site dele.
upload-problem-challenge = O site pede para provar que você não é um robô. Abra-o no navegador antes de retomar.
upload-problem-unidentified = A página dele não é conhecida com certeza. Informe o endereço dela na entrada da Minha lista e tente de novo.
upload-problem-partial = O site mostra só uma parte desta lista, longa demais para ser lida inteira.
upload-problem-stale = Algo mudou lá ao mesmo tempo.
upload-problem-elsewhere = Ele está em outra lista sua lá, como a de para assistir. Mova-o no site.
upload-problem-skipped = Você o pulou. Ele será enviado de novo na próxima vez que mudar.
sync-read = { $count ->
    [one] { $count } anime lido
   *[other] { $count } animes lidos
}
sync-read-same = { $count ->
    [one] { $count } anime lido, nada para mudar
   *[other] { $count } animes lidos, nada para mudar
}
sync-failed = Esta lista não pôde ser lida: { $reason }
sync-added = Adicionados ({ $count })
sync-updated = Atualizados ({ $count })
sync-kept = Diferentes lá, mantidos como aqui ({ $count })
sync-refused = Não aceitos ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime que você removeu aqui ficou de fora
   *[other] { $count } animes que você removeu aqui ficaram de fora
}
sync-dates = Datas
sync-rewatches = Reassistidos
