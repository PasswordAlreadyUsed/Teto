members-title = Uczestnicy

# home page
home-detection = Wykrywanie
home-detection-empty = Nic jeszcze nie wykryto. Uruchom anime w Jellyfin, w odtwarzaczu multimedialnym albo na jednym z serwisów śledzenia, a pojawi się tutaj.
home-history = Oglądane od otwarcia aplikacji
home-watched-episode = Odcinek { $episode } · { $source }
home-watched-season = Sezon { $season }, odcinek { $episode } · { $source }
home-detection-heading = { $series } — sezon { $season }, odcinek { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Źródło
home-detection-state = Stan
home-detection-state-unknown = strona otwarta, odtwarzanie nieznane
home-detection-state-silent = strona otwarta, bez dźwięku
home-detection-state-playing = odtwarzanie
home-detection-state-paused = wstrzymane
home-detection-state-stopped = zatrzymane
home-detection-kind = Typ
home-detection-kind-episode = odcinek
home-detection-kind-movie = film
home-detection-progress = Postęp
home-detection-percent = { $percent } %
home-detection-counted = Liczy się jako obejrzane
home-detection-counted-yes = tak
home-detection-counted-no = jeszcze nie
home-detection-year = Rok
home-detection-jellyfin-ids = Identyfikatory Jellyfin
home-detection-resolved = Rozpoznane
home-detection-retained-ids = Zachowane identyfikatory
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Plakat z { $site } dla: { $title }
home-detection-open = Otwórz stronę { $site } tytułu { $title }
home-detection-correct = Ręczna korekta
home-detection-fix-title = Popraw wykrycie
home-detection-fix-detail = Wybierz właściwe anime albo wpisz jego identyfikatory. Poprawka zostanie zapisana i zastosowana przy kolejnych wykryciach tego anime.
home-detection-fix-search = Szukaj anime
home-detection-fix-search-hint = Tytuł właściwego anime
home-detection-fix-no-results = Nie znaleziono anime o tym tytule
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 odcinek
        [few] { $count } odcinki
        [many] { $count } odcinków
       *[other] { $count } odcinka
    }
home-detection-fix-mal = Identyfikator MyAnimeList
home-detection-fix-mal-hint = np. 41491
home-detection-fix-anilist = Identyfikator AniList
home-detection-fix-anilist-hint = np. 116752
home-detection-fix-anidb = Identyfikator AniDB
home-detection-fix-anidb-hint = np. 15459
home-detection-fix-nautiljon = Strona Nautiljon
home-detection-fix-nautiljon-hint = Adres strony albo slug
home-detection-fix-nautiljon-note = Jeśli zostawisz to puste, strona zostanie wyszukana po tytułach anime.
home-detection-fix-invalid = Identyfikatory to tylko liczby.
home-detection-fix-empty = Wybierz anime albo wpisz co najmniej jeden identyfikator lub stronę Nautiljon.
home-detection-fix-save = Zapisz poprawkę
home-recently-added = Ostatnio dodane

# quick search
powerbar-title = Szybkie wyszukiwanie
powerbar-open = Otwórz

# search page
search-placeholder = Jakiego anime szukasz?
search-submit = Szukaj
search-hint = Wpisz tytuł, aby znaleźć anime z Twojej listy lub dodać nowe.
search-running = Wyszukiwanie…
search-list-only = Brak na Twojej liście. Baza anime nie jest jeszcze gotowa.
search-listed = Na Twojej liście
search-known = Nie ma na Twojej liście
search-add = Dodaj
search-no-matches = Nie znaleziono anime
search-results = Wyniki

# player bar
player-position = Pozycja

# the anime list kept on this computer
watchlist-empty = Twoja lista jest pusta. Dodaj anime albo obejrzyj jakieś: trafi na listę, gdy odcinek zostanie uznany za obejrzany.
watchlist-not-loaded = Nie udało się wczytać twojej listy.
watchlist-add = Dodaj anime
watchlist-add-title = Dodaj anime
watchlist-edit = Edytuj
watchlist-edit-title = Edytuj anime
watchlist-remove = Usuń z mojej listy
watchlist-remove-title = Usuń z mojej listy
watchlist-remove-detail = Usunąć „{ $name }” z twojej listy? Jej odcinki, ocena i daty przepadną tutaj. Wpis w twoich serwisach zostanie.
watchlist-remove-detail-services = Usunąć „{ $name }” z twojej listy? Jej odcinki, ocena i daty przepadną tutaj. Wpis w twoich serwisach zostanie, chyba że zaznaczysz te serwisy.
watchlist-remove-from = Usuń go też z serwisu { $service }
watchlist-remove-from-note = W serwisie to jest trwałe: odcinki, ocena, daty i notatki tam zostaną usunięte, a aplikacja nie może ich przywrócić.
watchlist-remove-confirm = Usuń
watchlist-next = Oznacz jeszcze jeden odcinek jako obejrzany
watchlist-voices = Pokaż aktorów głosowych
home-anime = Moje anime
home-anime-empty = Twoja lista nie ma jeszcze żadnego anime
anime-last-viewed = Ostatnio oglądane { $date }
anime-not-viewed = Jeszcze nieoglądane
resume-episode = Odtwórz odcinek { $episode } ({ $source })
resume-film = Wznów film ({ $source })
anime-studio = Studio
anime-tag = Gatunek
anime-sort-viewed = Ostatnio oglądane
anime-sort-title = Tytuł
anime-sort-progress = Postęp
anime-sort-score = Ocena
anime-sort-count = Liczba anime
anime-open-on = Otwórz w { $site }
anime-reading = Wczytywanie twojej listy…
anime-none-watched = Anime, które oglądasz, pojawią się tutaj
anime-no-details = Baza anime nie podaje tutaj nic o anime z twojej listy
voices-title = Aktorzy głosowi
voices-row = { $name }, { $characters }
voices-idle = Obejrzyj anime, żeby zobaczyć jego aktorów głosowych
voices-language = Język głosów
voices-original = { $language } (oryginalne)
voices-missing = Nie ma znanego aktora głosowego w języku, który oglądasz ({ $language }). To są oryginalne.
voices-none = Dla tego anime nie zna się aktora głosowego w tym języku
voices-failed = AniList nie odpowiedział
voices-source = Zobacz jego stronę w serwisie { $site }
voices-more = Więcej
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Status
watchlist-status-all = Wszystkie
watchlist-status-watching = Oglądane
watchlist-status-rewatching = Powtórka
watchlist-status-completed = Obejrzane
watchlist-status-on-hold = Wstrzymane
watchlist-status-dropped = Porzucone
watchlist-status-planned = Zaplanowane
watchlist-title-hint = Tytuł anime
watchlist-title-wrong = Podaj tytuł anime
watchlist-nameless = Podaj tytuł, identyfikator z MyAnimeList lub AniList albo stronę na Nautiljonie
watchlist-untitled = Tego anime nie rozpoznano. Podaj jego tytuł, aby i tak je dodać
watchlist-two-anime = Te dwa identyfikatory należą do różnych anime
watchlist-id-wrong = Wpisz jego numer albo wklej adres jego strony w tym serwisie
watchlist-mal-hint = Numer lub adres strony
watchlist-anilist-hint = Numer lub adres strony
watchlist-progress = Obejrzane odcinki
watchlist-progress-hint = 0
watchlist-progress-wrong = Więcej, niż ma anime
watchlist-total = Odcinki
watchlist-total-hint = Nieznane
watchlist-score = Ocena
watchlist-score-hint = Na 10
watchlist-score-wrong = Ocena może wynosić od 0,1 do 10
watchlist-started = Rozpoczęto
watchlist-added-on = Dodano
watchlist-begun = Start
watchlist-finished = Ukończono
watchlist-date-hint = RRRR-MM-DD
watchlist-date-wrong = Wpisz datę w formacie RRRR-MM-DD
watchlist-dates-wrong = Koniec jest przed początkiem
watchlist-number-wrong = Wpisz liczbę całkowitą
watchlist-notes = Notatki
watchlist-notes-hint = Wszystko, co chcesz zapamiętać
watchlist-page-hint = Adres strony lub slug
watchlist-page-wrong = Wklej adres strony anime na Nautiljon albo jego slug (some+anime).
watchlist-notes-wrong = Notatki są za długie
watchlist-duplicate = { $title } jest już na twojej liście z jednym z tych identyfikatorów
watchlist-export = Eksportuj moją listę
watchlist-format-csv = CSV (arkusz)
watchlist-format-json = JSON
watchlist-format-sqlite = Baza SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Lista AniList
watchlist-import = Importuj
watchlist-formats-open = Formaty plików z przykładami
watchlist-formats-title = Formaty plików
watchlist-formats-detail = Przykład każdego pliku, który Teto potrafi odczytać. Status: watching, rewatching, completed, on_hold, dropped lub planned. Daty: RRRR-MM-DD. Ocena: od 1 do 100.
watchlist-formats-csv = Eksport Teto do arkuszy kalkulacyjnych. Pierwszy wiersz nazywa kolumny w dowolnej kolejności. Wymagane są tylko „title” i „status”.
watchlist-formats-json = Własny eksport Teto. Dla każdego anime wymagane są tylko „title” i „status”.
watchlist-formats-mal = Plik, który MyAnimeList eksportuje i importuje, .xml lub .xml.gz. Jego statusy to Watching, Completed, On-Hold, Dropped i Plan to Watch, a oceny mieszczą się w zakresie od 1 do 10. Wyeksportowany przez Teto plik nie zawiera identyfikatorów innych usług, a MyAnimeList rozpoznaje tylko anime z identyfikatorem MyAnimeList.
watchlist-formats-anilist = Odpowiedź API AniList na zapytanie MediaListCollection. Teto ją odczytuje i nie zapisuje.
watchlist-formats-sqlite = Eksport Teto jako baza danych (.db). To nie jest plik tekstowy: ten SQL ją tworzy.
watchlist-formats-copy = Skopiuj przykład
watchlist-import-title = Importuj listę
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime w pliku
   *[other] { $count } anime w pliku
}
watchlist-import-reading = Odczytywanie pliku…
watchlist-import-writing = Importowanie…
watchlist-import-counts = Nowe: { $new } · Różne: { $differ } · Już są: { $same } · Nieczytelne: { $refused }
watchlist-import-differ = Różne od twojej listy ({ $count })
watchlist-import-differ-note = Twoje wpisy zostają, chyba że je zaznaczysz.
watchlist-import-replace = Zamień { $title }
watchlist-import-replace-all = Zamień wszystkie
watchlist-import-keep-all = Zachowaj wszystkie moje
watchlist-import-mine = Twoja lista: { $values }
watchlist-import-theirs = Plik: { $values }
watchlist-import-new = Nowe ({ $count })
watchlist-import-refused = Nieczytelne ({ $count })
watchlist-import-failures = Nie zaimportowano ({ $count })
watchlist-import-apply = { $count ->
    [0] Nie ma czego importować
    [one] Importuj { $count } anime
   *[other] Importuj { $count } anime
}
watchlist-import-done = Dodano: { $added } · Zamieniono: { $replaced } · Zostawiono bez zmian: { $skipped } · Nie udało się: { $failed }
watchlist-import-failed = Nic nie zaimportowano: { $reason }
watchlist-import-file = Nie udało się odczytać pliku: { $reason }
watchlist-import-large = Plik jest za duży
watchlist-import-unknown = Teto nie potrafi odczytać tej listy. Odczytuje własne eksporty, XML z MyAnimeList i odpowiedź API AniList.
watchlist-import-broken = Ten plik { $format } jest uszkodzony: { $reason }
watchlist-import-new-version = Ten plik pochodzi z nowszej wersji Teto
watchlist-import-manga = To lista mangi
watchlist-import-status = Nieznany status: { $status }
watchlist-import-value = Nieczytelna wartość: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] i jeszcze { $count }
   *[other] i jeszcze { $count }
}

# the report of a sync
sync-title = Ostatnia synchronizacja
sync-title-uploads = Wysłano do twoich serwisów
sync-detail = Twoje listy zostały odczytane do tego komputera. Do serwisów nic nie wysłano.
sync-detail-ahead = Twoje listy zostały odczytane do tego komputera, który ma więcej niż one. Wysłane zostanie to tylko wtedy, gdy zdecydujesz.
sync-detail-sent = Twoje listy zostały odczytane do tego komputera. Tutaj widać, co wysłano do serwisów.
sync-detail-uploads = Co ten komputer wysłał do twoich list od otwarcia i czego nie udało się wysłać.
sync-detail-one = Co zostało odczytane z tej usługi i do niej wysłane od otwarcia Teto.
sync-detail-one-ahead = Twoja lista zawiera więcej niż ta usługa. Wysyłane jest to tylko wtedy, gdy wybierzesz taką opcję.
sync-nothing-sent = Nic nie wysłano.
sync-send = { $count ->
    [one] Wyślij { $count } anime
   *[other] Wyślij { $count } anime
}
sync-ahead = Do wysłania do { $service } ({ $count })
sync-ahead-new = Zostanie dodane: { $stand }
sync-ahead-gone = Usunięte tam. Zostanie dodane ponownie: { $stand }
sync-sent = Wysłane ({ $count })
sync-queued = Czeka ({ $count })
sync-aside = Zostawione tak, jak jest tam ({ $count })
sync-aside-kept = Tam jest inaczej i nie zamieniono: { $fields }. Zmień to na stronie serwisu.
sync-aside-no-place = Ten serwis przyjmuje anime tylko od pierwszego odcinka.
sync-aside-unnamed = Nic tam nie wskazuje, które to anime. Dodaj jego identyfikator albo adres we wpisie na swojej liście.
sync-unsent = Nie wysłano ({ $count })
sync-removal-waiting = Do usunięcia tam.
sync-removal-stopped = Tam nie usunięto. { $reason } Możesz też usunąć je na jego stronie.
sync-waiting = { $count ->
    [one] { $count } anime czeka na wysłanie
   *[other] { $count } anime czeka na wysłanie
}
sync-paused-user = Wstrzymano to przez ciebie. Nic nie jest wysyłane, dopóki nie wznowisz.
sync-paused = Wstrzymano: { $reason } Nic nie jest wysyłane, dopóki nie wznowisz.
sync-sending = Wysyłanie { $title }
sync-hold-pace = { $count ->
    [one] Następne pójdzie za około minutę: ten serwis jest zostawiony w spokoju między dwoma anime.
    [few] Następne pójdzie za około { $count } minuty: ten serwis jest zostawiony w spokoju między dwoma anime.
    [many] Następne pójdzie za około { $count } minut: ten serwis jest zostawiony w spokoju między dwoma anime.
   *[other] Następne pójdzie za około { $count } minuty: ten serwis jest zostawiony w spokoju między dwoma anime.
}
sync-hold-hourly = { $count ->
    [one] Następne pójdzie za około minutę: na ten serwis wysłano już tyle anime, ile wolno w ciągu godziny.
    [few] Następne pójdzie za około { $count } minuty: na ten serwis wysłano już tyle anime, ile wolno w ciągu godziny.
    [many] Następne pójdzie za około { $count } minut: na ten serwis wysłano już tyle anime, ile wolno w ciągu godziny.
   *[other] Następne pójdzie za około { $count } minuty: na ten serwis wysłano już tyle anime, ile wolno w ciągu godziny.
}
sync-hold-retry = { $count ->
    [one] Spróbujemy ponownie za około minutę.
    [few] Spróbujemy ponownie za około { $count } minuty.
    [many] Spróbujemy ponownie za około { $count } minut.
   *[other] Spróbujemy ponownie za około { $count } minuty.
}
sync-hold-base = Czekanie na bazę anime offline, która odróżnia jedno anime od drugiego.
sync-left-moment = Około minuty do końca
sync-left-minutes = { $count ->
    [one] Około { $count } minuta do końca
    [few] Około { $count } minuty do końca
    [many] Około { $count } minut do końca
   *[other] Około { $count } minuty do końca
}
sync-left-hours = { $count ->
    [one] Około { $count } godzina do końca
    [few] Około { $count } godziny do końca
    [many] Około { $count } godzin do końca
   *[other] Około { $count } godziny do końca
}
sync-pause = Wstrzymaj
sync-resume = Wznów
sync-clear = Wyczyść
sync-skip = Pomiń
sync-skip-detail = Pomija { $title } i idzie dalej z resztą
sync-control = { $action }: { $service }
sync-skipped-paused = Nie odczytano, bo ten serwis jest wstrzymany.
sync-skipped-recent = Odczytano kilka minut temu. Tego serwisu nie pyta się tak szybko ponownie.
sync-unrecognized = Nierozpoznane ({ $count })
sync-unrecognized-hint = Nic nie wskazuje na pewno, które anime to te strony, więc zostawiono je w spokoju. Żeby którąś powiązać, podaj adres jej strony we wpisie na swojej liście.
sync-problem-length = Twoja lista liczy { $here } odcinków, a ten serwis { $there }. Sprawdź, czy to to samo anime.
sync-problem-refused = Serwis to odrzucił (HTTP { $code }).
sync-problem-differs = Serwis odpowiedział czymś innym niż wysłano: { $fields }. Sprawdź to na jego stronie.
upload-problem-sign-in = Zaloguj się ponownie w Ustawieniach, w Serwisach śledzenia anime.
upload-problem-refused = Serwis to odrzucił.
upload-problem-unmatched = Nic nie wskazuje z pewnością, które to anime w tym serwisie.
upload-problem-unknown = Serwis nie zna tego anime.
upload-problem-busy = Serwis poprosił o mniej żądań.
upload-problem-down = Serwis nie odpowiada tak, jak powinien. Spróbuj ponownie później.
upload-problem-offline = Brak połączenia z serwisem.
upload-problem-length = Twoja lista i serwis nie liczą tej samej liczby odcinków.
upload-problem-other-anime = Identyfikatory tego wpisu należą do dwóch różnych anime. Popraw je na swojej liście.
upload-problem-differs = Serwis nie zachował tego, co wysłano. Sprawdź to na jego stronie.
upload-problem-challenge = Serwis prosi o potwierdzenie, że nie jesteś robotem. Otwórz go w przeglądarce, zanim wznowisz.
upload-problem-unidentified = Jego strona nie jest pewnie znana. Podaj adres tej strony we wpisie na swojej liście i spróbuj ponownie.
upload-problem-partial = Serwis pokazuje tylko część tej listy, która jest za długa, żeby odczytać ją w całości.
upload-problem-stale = Tam jednocześnie coś się zmieniło.
upload-problem-elsewhere = Jest na innej z twoich list w tym serwisie, na przykład na liście do obejrzenia. Przenieś to na stronie serwisu.
upload-problem-skipped = Pominięto go. Zostanie wysłany ponownie, gdy się następnym razem zmieni.
sync-read = { $count ->
    [one] { $count } anime odczytane
   *[other] { $count } anime odczytane
}
sync-read-same = { $count ->
    [one] { $count } anime odczytane, nic do zmiany
   *[other] { $count } anime odczytane, nic do zmiany
}
sync-failed = Nie udało się odczytać tej listy: { $reason }
sync-added = Dodane ({ $count })
sync-updated = Zaktualizowane ({ $count })
sync-kept = Tam inaczej, zostawiono jak tutaj ({ $count })
sync-refused = Nie przyjęte ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime, które tutaj usunięto, pominięto
   *[other] { $count } anime, które tutaj usunięto, pominięto
}
sync-dates = Daty
sync-rewatches = Powtórki
