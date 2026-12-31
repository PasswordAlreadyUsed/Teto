members-title = Участники

# home page
home-detection = Распознавание
home-detection-empty = Пока ничего не распознано. Запустите аниме в Jellyfin, медиаплеере или на одном из ваших сайтов для отслеживания, и оно появится здесь.
home-history = Просмотрено с момента открытия приложения
home-watched-episode = Серия { $episode } · { $source }
home-watched-season = Сезон { $season }, серия { $episode } · { $source }
home-detection-heading = { $series }, сезон { $season }, серия { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Источник
home-detection-state = Состояние
home-detection-state-unknown = страница открыта, воспроизведение неизвестно
home-detection-state-silent = страница открыта, звука нет
home-detection-state-playing = воспроизводится
home-detection-state-paused = на паузе
home-detection-state-stopped = остановлено
home-detection-kind = Тип
home-detection-kind-episode = серия
home-detection-kind-movie = фильм
home-detection-progress = Прогресс
home-detection-percent = { $percent } %
home-detection-counted = Засчитывается как просмотр
home-detection-counted-yes = да
home-detection-counted-no = пока нет
home-detection-year = Год
home-detection-jellyfin-ids = ID в Jellyfin
home-detection-resolved = Определено
home-detection-retained-ids = Сохранённые ID
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Постер { $site } для { $title }
home-detection-open = Открыть страницу { $title } на { $site }
home-detection-correct = Исправить вручную
home-detection-fix-title = Исправить распознавание
home-detection-fix-detail = Выберите нужное аниме или введите его ID. Исправление сохранится и будет применяться к следующим распознаваниям этого аниме.
home-detection-fix-search = Найти аниме
home-detection-fix-search-hint = Название нужного аниме
home-detection-fix-no-results = По этому названию аниме не найдено
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 серия
        [few] { $count } серии
        [many] { $count } серий
       *[other] { $count } серии
    }
home-detection-fix-mal = ID на MyAnimeList
home-detection-fix-mal-hint = например, 41491
home-detection-fix-anilist = ID на AniList
home-detection-fix-anilist-hint = например, 116752
home-detection-fix-anidb = ID на AniDB
home-detection-fix-anidb-hint = например, 15459
home-detection-fix-nautiljon = Страница на Nautiljon
home-detection-fix-nautiljon-hint = Адрес страницы или её часть
home-detection-fix-nautiljon-note = Если оставить пустым, страница будет искаться по названиям аниме.
home-detection-fix-invalid = ID состоят только из цифр.
home-detection-fix-empty = Выберите аниме или введите хотя бы один ID либо страницу Nautiljon.
home-detection-fix-save = Сохранить исправление
home-recently-added = Недавно добавленные

# quick search
powerbar-title = Быстрый поиск
powerbar-open = Открыть

# search page
search-placeholder = Какое аниме вы ищете?
search-submit = Найти
search-hint = Введите название, чтобы найти аниме из вашего списка или добавить новое.
search-running = Поиск…
search-list-only = В вашем списке ничего нет. База аниме ещё не готова.
search-listed = В вашем списке
search-known = Нет в вашем списке
search-add = Добавить
search-no-matches = Аниме не найдено
search-results = Результаты

# player bar
player-position = Позиция

# the anime list kept on this computer
watchlist-empty = Ваш список пуст. Добавьте аниме или посмотрите его: оно появится в списке, когда одна из серий засчитается как просмотренная.
watchlist-not-loaded = Не удалось загрузить ваш список.
watchlist-add = Добавить аниме
watchlist-add-title = Добавить аниме
watchlist-edit = Изменить
watchlist-edit-title = Изменить аниме
watchlist-remove = Убрать из моего списка
watchlist-remove-title = Убрать из моего списка
watchlist-remove-detail = Убрать «{ $name }» из вашего списка? Серии, оценка и даты здесь пропадут. Запись на ваших сервисах останется.
watchlist-remove-detail-services = Убрать «{ $name }» из вашего списка? Серии, оценка и даты здесь пропадут. Запись на ваших сервисах останется, если вы не отметите их.
watchlist-remove-from = Убрать также из сервиса { $service }
watchlist-remove-from-note = В сервисе это необратимо: серии, оценка, даты и заметки там будут удалены, и приложение не сможет их вернуть.
watchlist-remove-confirm = Убрать
watchlist-next = Отметить ещё одну серию как просмотренную
watchlist-voices = Показать актёров озвучки
home-anime = Моё аниме
home-anime-empty = В вашем списке пока нет аниме
anime-last-viewed = Последний просмотр: { $date }
anime-not-viewed = Ещё не смотрели
resume-episode = Включить серию { $episode } ({ $source })
resume-film = Продолжить фильм ({ $source })
anime-studio = Студия
anime-tag = Жанр
anime-sort-viewed = Последний просмотр
anime-sort-title = Название
anime-sort-progress = Прогресс
anime-sort-score = Оценка
anime-sort-count = Количество аниме
anime-open-on = Открыть на { $site }
anime-reading = Читаем ваш список…
anime-none-watched = Здесь появится аниме, которое вы смотрите
anime-no-details = База данных аниме ничего не сообщает об аниме из вашего списка
voices-title = Актёры озвучки
voices-row = { $name }, { $characters }
voices-idle = Посмотрите аниме, чтобы увидеть его актёров озвучки
voices-language = Язык озвучки
voices-original = { $language } (оригинал)
voices-missing = Для языка, на котором вы смотрите ({ $language }), озвучка не известна. Показана оригинальная.
voices-none = Для этого аниме актёр озвучки на этом языке не известен
voices-failed = AniList не ответил
voices-source = Открыть его страницу на { $site }
voices-more = Ещё
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Статус
watchlist-status-all = Все
watchlist-status-watching = Смотрю
watchlist-status-rewatching = Пересматриваю
watchlist-status-completed = Просмотрено
watchlist-status-on-hold = Отложено
watchlist-status-dropped = Брошено
watchlist-status-planned = Запланировано
watchlist-title-hint = Название аниме
watchlist-title-wrong = Укажите название аниме
watchlist-nameless = Укажите название, ID из MyAnimeList или AniList либо страницу на Nautiljon
watchlist-untitled = Аниме не распознано. Укажите его название, чтобы добавить всё равно
watchlist-two-anime = Эти два ID относятся к разным аниме
watchlist-id-wrong = Напишите номер или вставьте адрес его страницы на этом сервисе
watchlist-mal-hint = Номер или адрес страницы
watchlist-anilist-hint = Номер или адрес страницы
watchlist-progress = Просмотрено серий
watchlist-progress-hint = 0
watchlist-progress-wrong = Больше, чем серий у аниме
watchlist-total = Серий
watchlist-total-hint = Неизвестно
watchlist-score = Оценка
watchlist-score-hint = Из 10
watchlist-score-wrong = Оценка — от 0,1 до 10
watchlist-started = Начато
watchlist-added-on = Добавлено
watchlist-begun = Начало
watchlist-finished = Завершено
watchlist-date-hint = ГГГГ-ММ-ДД
watchlist-date-wrong = Укажите дату в формате ГГГГ-ММ-ДД
watchlist-dates-wrong = Конец раньше начала
watchlist-number-wrong = Введите целое число
watchlist-notes = Заметки
watchlist-notes-hint = Всё, что хотите запомнить
watchlist-page-hint = Адрес страницы или slug
watchlist-page-wrong = Вставьте адрес страницы аниме на Nautiljon или его slug (some+anime).
watchlist-notes-wrong = Заметки слишком длинные
watchlist-duplicate = { $title } уже есть в вашем списке с одним из этих ID
watchlist-export = Экспортировать мой список
watchlist-format-csv = CSV (таблица)
watchlist-format-json = JSON
watchlist-format-sqlite = База данных SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Список AniList
watchlist-import = Импорт
watchlist-formats-open = Форматы файлов с примерами
watchlist-formats-title = Форматы файлов
watchlist-formats-detail = Пример каждого файла, который читает Teto. Статус: watching, rewatching, completed, on_hold, dropped или planned. Даты: ГГГГ-ММ-ДД. Оценка: от 1 до 100.
watchlist-formats-csv = Экспорт Teto для таблиц. Первая строка задаёт названия столбцов в любом порядке. Обязательны только «title» и «status».
watchlist-formats-json = Собственный экспорт Teto. Для каждого аниме обязательны только «title» и «status».
watchlist-formats-mal = Файл, который MyAnimeList экспортирует и импортирует, .xml или .xml.gz. Его статусы: Watching, Completed, On-Hold, Dropped и Plan to Watch, а оценки идут от 1 до 10. При экспорте из Teto идентификаторы других сервисов не включаются, и MyAnimeList распознаёт только аниме с идентификатором MyAnimeList.
watchlist-formats-anilist = Ответ API AniList на запрос MediaListCollection. Teto читает его и не записывает.
watchlist-formats-sqlite = Экспорт Teto в виде базы данных (.db). Это не текстовый файл: этот SQL-скрипт её создаёт.
watchlist-formats-copy = Скопировать пример
watchlist-import-title = Импорт списка
watchlist-import-detail = { $format } · { $count ->
        [one] { $count } аниме в файле
       *[other] { $count } аниме в файле
    }
watchlist-import-reading = Читаем файл…
watchlist-import-writing = Импортируем…
watchlist-import-counts = Новые: { $new } · Отличаются: { $differ } · Уже есть: { $same } · Не прочитаны: { $refused }
watchlist-import-differ = Отличаются от вашего списка ({ $count })
watchlist-import-differ-note = Ваши записи сохранятся, если их не отметить.
watchlist-import-replace = Заменить { $title }
watchlist-import-replace-all = Заменить все
watchlist-import-keep-all = Оставить все мои
watchlist-import-mine = Ваш список: { $values }
watchlist-import-theirs = Файл: { $values }
watchlist-import-new = Новые ({ $count })
watchlist-import-refused = Не прочитаны ({ $count })
watchlist-import-failures = Не импортированы ({ $count })
watchlist-import-apply = { $count ->
        [0] Нечего импортировать
        [one] Импортировать { $count } аниме
       *[other] Импортировать { $count } аниме
    }
watchlist-import-done = Добавлено: { $added } · Заменено: { $replaced } · Оставлено как было: { $skipped } · С ошибкой: { $failed }
watchlist-import-failed = Ничего не импортировано: { $reason }
watchlist-import-file = Не удалось прочитать файл: { $reason }
watchlist-import-large = Файл слишком большой
watchlist-import-unknown = Teto не может прочитать этот список. Он читает собственные экспорты, XML из MyAnimeList и ответ API AniList.
watchlist-import-broken = Файл { $format } повреждён: { $reason }
watchlist-import-new-version = Этот файл создан в более новой версии Teto
watchlist-import-manga = Это список манги
watchlist-import-status = Неизвестный статус: { $status }
watchlist-import-value = Нечитаемое значение: { $column }

# the rows a report leaves out
report-more = { $count ->
        [one] и ещё { $count }
       *[other] и ещё { $count }
    }

# the report of a sync
sync-title = Последняя синхронизация
sync-title-uploads = Отправлено на ваши сервисы
sync-detail = Ваши списки прочитаны в список этого компьютера. На сервисы ничего не отправлено.
sync-detail-ahead = Ваши списки прочитаны в список этого компьютера, в котором записей больше, чем на сервисах. Это отправится, только если вы выберете.
sync-detail-sent = Ваши списки прочитаны в список этого компьютера. Здесь показано, что отправлено на сервисы.
sync-detail-uploads = Что этот компьютер отправил в ваши списки с момента запуска и что не смог отправить.
sync-detail-one = Что было прочитано из этого сервиса и отправлено в него с момента открытия Teto.
sync-detail-one-ahead = В вашем списке больше, чем в этом сервисе. Это отправляется, только если вы сами это выберете.
sync-nothing-sent = Ничего не отправлено.
sync-send = { $count ->
        [one] Отправить { $count } аниме
       *[other] Отправить { $count } аниме
    }
sync-ahead = Отправить на { $service } ({ $count })
sync-ahead-new = Будет добавлено: { $stand }
sync-ahead-gone = Удалено там. Будет добавлено снова: { $stand }
sync-sent = Отправлено ({ $count })
sync-queued = Ожидает ({ $count })
sync-aside = Оставлено там как есть ({ $count })
sync-aside-kept = Там записано иначе и не заменено: { $fields }. Измените на сайте.
sync-aside-no-place = Этот сайт принимает аниме только с первой серии.
sync-aside-unnamed = Там не сказано, какое это аниме. Добавьте его ID или адрес в запись «Моего списка».
sync-unsent = Не отправлено ({ $count })
sync-removal-waiting = Будет убрано там.
sync-removal-stopped = Там не убрано. { $reason } Вы также можете убрать его на сайте сервиса.
sync-waiting = { $count ->
        [one] { $count } аниме ждёт отправки
       *[other] { $count } аниме ждут отправки
    }
sync-paused-user = Вы приостановили синхронизацию. Ничего не отправляется, пока вы не возобновите.
sync-paused = Приостановлено: { $reason } Ничего не отправляется, пока вы не возобновите.
sync-sending = Отправляем { $title }
sync-hold-pace = { $count ->
        [one] Следующее уйдёт примерно через минуту: сайт не трогают между двумя аниме.
        [few] Следующее уйдёт примерно через { $count } минуты: сайт не трогают между двумя аниме.
        [many] Следующее уйдёт примерно через { $count } минут: сайт не трогают между двумя аниме.
       *[other] Следующее уйдёт примерно через { $count } минуты: сайт не трогают между двумя аниме.
    }
sync-hold-hourly = { $count ->
        [one] Следующее уйдёт примерно через минуту: за час на этот сайт отправлено достаточно аниме.
        [few] Следующее уйдёт примерно через { $count } минуты: за час на этот сайт отправлено достаточно аниме.
        [many] Следующее уйдёт примерно через { $count } минут: за час на этот сайт отправлено достаточно аниме.
       *[other] Следующее уйдёт примерно через { $count } минуты: за час на этот сайт отправлено достаточно аниме.
    }
sync-hold-retry = { $count ->
        [one] Повторная попытка примерно через минуту.
        [few] Повторная попытка примерно через { $count } минуты.
        [many] Повторная попытка примерно через { $count } минут.
       *[other] Повторная попытка примерно через { $count } минуты.
    }
sync-hold-base = Ждём офлайн-базу аниме, по которой различают одно аниме от другого.
sync-left-moment = Около минуты осталось
sync-left-minutes = Осталось примерно: { $count } { $count ->
        [one] минута
        [few] минуты
        [many] минут
       *[other] минуты
    }
sync-left-hours = Осталось примерно: { $count } { $count ->
        [one] час
        [few] часа
        [many] часов
       *[other] часа
    }
sync-pause = Пауза
sync-resume = Продолжить
sync-clear = Очистить
sync-skip = Пропустить
sync-skip-detail = Пропускает { $title } и продолжает с остальными
sync-control = { $action }: { $service }
sync-skipped-paused = Не прочитано, так как этот сервис на паузе.
sync-skipped-recent = Прочитано несколько минут назад. Сайт не спрашивают так скоро снова.
sync-unrecognized = Не распознано ({ $count })
sync-unrecognized-hint = Точно не сказано, какое аниме на этих страницах, поэтому их не трогали. Чтобы привязать страницу, укажите её адрес в записи «Моего списка».
sync-problem-length = В вашем списке { $here } серий, а на этом сервисе { $there }. Проверьте, что это одно и то же аниме.
sync-problem-refused = Сервис отклонил запрос (HTTP { $code }).
sync-problem-differs = Сервис ответил иначе, чем было отправлено: { $fields }. Проверьте на его сайте.
upload-problem-sign-in = Войдите снова в Настройках, в разделе «Сервисы отслеживания аниме».
upload-problem-refused = Сервис отклонил запрос.
upload-problem-unmatched = Ничто не указывает точно, какое это аниме в этом сервисе.
upload-problem-unknown = Сервис не знает это аниме.
upload-problem-busy = Сервис попросил делать запросы реже.
upload-problem-down = Сервис отвечает не так, как должен. Попробуйте позже.
upload-problem-offline = Нет связи с сервисом.
upload-problem-length = Ваш список и сервис считают разное число серий.
upload-problem-other-anime = ID этой записи относятся к двум разным аниме. Исправьте их в «Моём списке».
upload-problem-differs = Сервис не сохранил отправленное. Проверьте на его сайте.
upload-problem-challenge = Сайт просит подтвердить, что вы не робот. Откройте его в браузере, прежде чем продолжить.
upload-problem-unidentified = Его страница точно не определена. Укажите адрес страницы в записи «Моего списка» и попробуйте снова.
upload-problem-partial = Сайт показывает только часть этого списка, слишком длинного, чтобы прочитать его целиком.
upload-problem-stale = Там в это же время что-то изменилось.
upload-problem-elsewhere = Оно есть в другом вашем списке на сайте, например в списке «Что посмотреть». Перенесите его на сайте.
upload-problem-skipped = Вы его пропустили. Он будет отправлен снова, когда изменится в следующий раз.
sync-read = { $count ->
        [one] Прочитано { $count } аниме
       *[other] Прочитано { $count } аниме
    }
sync-read-same = { $count ->
        [one] Прочитано { $count } аниме, менять нечего
       *[other] Прочитано { $count } аниме, менять нечего
    }
sync-failed = Этот список не удалось прочитать: { $reason }
sync-added = Добавлено ({ $count })
sync-updated = Обновлено ({ $count })
sync-kept = Там записано иначе, оставлено как здесь ({ $count })
sync-refused = Не принято ({ $count })
sync-left-out = { $count ->
        [one] { $count } аниме, которое вы убрали здесь, пропущено
       *[other] { $count } аниме, которые вы убрали здесь, пропущены
    }
sync-dates = Даты
sync-rewatches = Пересмотры
