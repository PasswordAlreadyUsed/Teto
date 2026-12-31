# common
common-left = Слева
common-right = Справа
common-search = Поиск
common-unavailable = { $name } (недоступна)
common-cancel = Отмена
common-save = Сохранить
common-delete = Удалить
common-play = Играть
common-previous = Назад
common-next = Вперёд
common-dismiss = Закрыть
common-clear = Очистить
common-undo = Отменить
common-cut = Вырезать
common-copy = Копировать
common-paste = Вставить
common-open-named = Открыть { $name }
common-teto = Teto
common-more-count = +{ $count }
option-variants = Варианты: { $name }
table-sorted-ascending = Сортировка по возрастанию
table-sorted-descending = Сортировка по убыванию
rail-back = Прокрутить назад
rail-forward = Прокрутить вперёд

# units
unit-percent = { $value }%
unit-px = { $value } px
runtime-seconds = { $seconds } с
runtime-minutes = { $minutes } мин { $seconds } с
runtime-hours = { $hours } ч { $minutes } мин

# navigation
nav-history = Недавние
nav-home = Главная
nav-search = Поиск
sidebar-library = Медиатека
nav-settings = Настройки
account-manage = Мои аккаунты
account-local = На этом компьютере
nav-watchlist = Мой список
nav-anime = Все аниме
nav-studios = Студии
nav-tags = Жанры
nav-back = Назад
nav-forward = Вперёд
nav-sidebar = Показать или скрыть боковую панель
nav-sidebar-right = Показать или скрыть участников и актёров озвучки

# customizing the bars
panels-customize = Настроить панели
panels-title = Настройка панелей
panels-offers = Что можно добавить
panels-remove = Убрать { $name }
panels-restore = Сбросить
panels-done = Готово
panels-separator = Разделитель
toolbar-menu = Панель инструментов
toolbar-sidebar = Боковая панель
toolbar-sidebar-right = Участники и актёры озвучки
panels-slot-title-start = Заголовок, начало
panels-slot-title-center = Заголовок, центр
panels-slot-title-end = Заголовок, конец
panels-slot-sidebar = Боковая панель
panels-slot-library = Библиотека в боковой панели
panels-slot-player = Панель плеера
library-no-matches = Ничего не найдено

# app menu
app-refresh = Обновить
app-sync = Синхронизировать мои списки
app-quit = Выход
app-settings = Настройки…
app-hide = Скрыть Teto
app-hide-others = Скрыть остальные
app-show-all = Показать все
app-edit = Правка
app-select-all = Выбрать все
app-window = Окно
app-close-window = Закрыть окно
app-minimize = Свернуть
app-zoom = Изменить масштаб
window-maximize = Развернуть
window-restore = Восстановить

# tray menu
tray-show = Показать Teto
tray-idle = Ничего не играет
tray-watching = { $title } · Серия { $episode }

# table columns
column-index = #
column-title = Название
column-modified = Изменён

# filters
filter-history = Фильтр просмотренных серий
filter-watchlist = Фильтр моего списка
filter-anime = Фильтр этой страницы
history-empty = Здесь появятся серии, которые вы смотрите.
history-anime = Аниме
history-episode = Серия
history-seen = Просмотрено
history-episode-number = Серия { $episode }
history-episodes = Серии с { $first } по { $last }
history-clear = Очистить
history-clear-title = Очистить просмотренные серии
history-clear-confirm = Эта страница будет очищена и не может быть восстановлена. Ваш список сохраняет всё: статус, серии, оценки и даты остаются без изменений.

# view
view-list = Список
view-cards = Сетка

# toolbar
tool-sort = Сортировка
tool-account = Аккаунт

# languages
language-ar = Арабский
language-de = Немецкий
language-en = Английский
language-es = Испанский
language-fr = Французский
language-hi = Хинди
language-it = Итальянский
language-ja = Японский
language-ko = Корейский
language-pt = Португальский
language-ru = Русский
language-tr = Турецкий
language-uk = Украинский
language-zh = Китайский
language-zxx = Без слов
language-ca = Каталонский
language-nl = Нидерландский
language-tl = Филиппинский
language-fi = Финский
language-he = Иврит
language-hu = Венгерский
language-id = Индонезийский
language-ms = Малайский
language-ne = Непальский
language-pl = Польский
language-sv = Шведский
language-th = Тайский
language-ur = Урду
language-vi = Вьетнамский

# counts
count-anime =
    { $count ->
        [0] Нет аниме
        [one] { $count } аниме
       *[other] { $count } аниме
    }
count-studios =
    { $count ->
        [0] Нет студий
        [one] { $count } студия
        [few] { $count } студии
        [many] { $count } студий
       *[other] { $count } студии
    }
count-tags =
    { $count ->
        [0] Нет жанров
        [one] { $count } жанр
        [few] { $count } жанра
        [many] { $count } жанров
       *[other] { $count } жанра
    }
count-episodes-seen =
    { $count ->
        [one] { $count } серия просмотрена
        [few] { $count } серии просмотрены
        [many] { $count } серий просмотрено
       *[other] { $count } серии просмотрены
    }

# dates
date-just-now = Только что
date-minute-ago = Минуту назад
date-minutes-ago =
    { $count ->
        [one] { $count } минуту назад
        [few] { $count } минуты назад
       *[other] { $count } минут назад
    }
date-today = Сегодня в { $time }
date-yesterday = Вчера в { $time }
date-time = { $date }, { $time }
date-full = { $day } { $month } { $year }
month-1 = янв.
month-2 = фев.
month-3 = мар.
month-4 = апр.
month-5 = мая
month-6 = июн.
month-7 = июл.
month-8 = авг.
month-9 = сен.
month-10 = окт.
month-11 = ноя.
month-12 = дек.

nav-return-top = Наверх
