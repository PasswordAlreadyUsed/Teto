toast-file-dialog-failed = Не удалось открыть окно выбора файла
toast-background-image-failed = Не удалось показать это изображение как фон

# trouble
trouble-retry = Повторить
toast-settings-broken = Исправьте строку { $name } в settings.toml, чтобы сохранять изменения
toast-tray-unavailable = Системного трея нет, значок некуда поместить
toast-link-copied = Ссылка скопирована
toast-keybind-taken = Сочетание снято с действия «{ $name }»
toast-teto-jellyfin-saved = Настройки Jellyfin сохранены. Распознавание обновлено.
toast-teto-validate-ok = Подключено как { $name }.
toast-teto-validate-failed = Проверка не пройдена.
toast-detection-save-failed = Не удалось сохранить исправление.
toast-teto-secret-saved = Сохранено в хранилище.
toast-teto-disconnected = Отключено.
toast-teto-secret-kept = Ничего не введено — сохранённое значение остаётся.
toast-teto-signin-opened = Завершите вход в браузере.
toast-teto-signin-failed = Не удалось войти.
toast-site-saved = { $name } сохранён
toast-site-removed = { $name } убран
toast-site-save-failed = Не удалось сохранить сайты отслеживания.
toast-theme-delete-failed = Не удалось удалить { $name }
toast-example-copied = Пример скопирован
toast-settings-save-failed = Не удалось сохранить настройки
toast-settings-overwritten = settings.toml изменён на диске, поэтому последнее изменение не сохранено

toast-sample-plain = Событие создано
toast-sample-done = Сохранено в медиатеку
toast-sample-info = Приходите за 10 минут до начала.
toast-sample-warning = Сессия закончится через пять минут
toast-sample-failed = Не удалось связаться с сервером
toast-sample-loading = Отправка вашего списка
toast-sample-event = Событие создано
toast-sample-event-detail = Воскресенье, 3 декабря, 9:00
toast-sample-delete = Удалено: { $name }
toast-sample-undo = Отменить
toast-sample-cancel = Отмена
toast-sample-undone = Отменено
toast-sample-queued = { $name } добавлено в ваш список
toast-sample-long = Это уведомление говорит куда больше остальных, поэтому текст должен переноситься на вторую, а то и третью строку, не выталкивая кнопку закрытия из карточки
toast-sample-saving = Сохранение { $name }
toast-sample-saved = Сохранено: { $name }
toast-sample-save-failed = Не удалось сохранить { $name }
toast-sample-save-failed-detail = Сервер ответил 503 Service Unavailable
toast-sample-lasting = Это уведомление не исчезнет, пока вы его не закроете
toast-sample-burst = Уведомление номер { $name }
toast-watchlist-failed = Не удалось изменить ваш список
toast-watchlist-added = { $name } добавлено в ваш список
toast-watchlist-added-unknown = { $name } добавлено так, как вы ввели: аниме не распознано. Укажите ID, чтобы отправить его в ваши сервисы
toast-watchlist-completed = { $name } уже было в вашем списке: введённое вами добавлено к нему
toast-watchlist-known = { $name } уже есть в вашем списке. Ничего не изменилось
toast-removal-done = { $name } убрано
toast-removal-stopped = { $name } не убрано
toast-watchlist-exported = { $count ->
        [one] Экспортировано { $count } аниме
       *[other] Экспортировано { $count } аниме
    }
toast-sync-running = Читаем ваш список { $name }
toast-sync-done = { $count ->
        [one] Списки синхронизированы, изменено аниме: { $count }
       *[other] Списки синхронизированы, изменено аниме: { $count }
    }
toast-sync-ahead = { $count ->
        [one] { $count } аниме можно отправить на ваши сервисы
       *[other] { $count } аниме можно отправить на ваши сервисы
    }
toast-upload-done = { $count ->
        [0] Ваши сервисы уже всё имеют
        [one] Отправлено { $count } аниме
       *[other] Отправлено { $count } аниме
    }
toast-upload-troubled = { $count ->
        [one] { $count } аниме не отправлено
       *[other] { $count } аниме не отправлено
    }
toast-upload-stopped = { $name } не отправлено
toast-secrets-locked = Хранилище ключей системы не открылось, поэтому сохранённые аккаунты прочитать нельзя. Разблокируйте его и запустите Teto снова.
toast-token-ends = Срок действия токена доступа { $name } скоро истечёт. Создайте новый и вставьте его в Настройках, в разделе Сервисы.
toast-upload-sign-in = Войдите в { $name } снова, чтобы продолжить отправлять то, что вы смотрите
toast-upload-paused = Отправка в { $name } на паузе
toast-upload-accounts = Открыть аккаунты
toast-sync-same = Ваш список актуален
toast-sync-troubled = Синхронизация прошла не до конца
toast-sync-nothing = Подключите сервис отслеживания, чтобы синхронизировать список
toast-resume-failed = Не удалось открыть серию с того места, где вы остановились
toast-watchlist-lost = Ваш список не найден, поэтому создан пустой. Синхронизируйте, чтобы заполнить его снова с ваших сервисов.
toast-sync-details = Подробности
toast-mpv-added = Строка добавлена. Перезапустите mpv, чтобы её использовать
toast-mpv-on = mpv уже настроен. Перезапустите его, если он был открыт
toast-mpv-set = В настройках mpv уже есть эта опция, выключенная или только для одного профиля. Её оставили как есть
toast-mpv-failed = Не удалось прочитать или изменить настройки mpv
toast-players-saved = Медиаплееры сохранены

# discord
toast-discord-application-saved = Application ID сохранён
toast-discord-application-removed = Application ID убран. Статус отображается от приложения Teto
