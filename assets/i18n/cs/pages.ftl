members-title = Účastníci

# home page
home-detection = Detekce
home-detection-empty = Zatím nic nerozpoznáno. Spusť anime v Jellyfinu, v přehrávači nebo na některé ze sledovacích služeb a objeví se to tady.
home-history = Sledováno od otevření aplikace
home-watched-episode = Díl { $episode } · { $source }
home-watched-season = Řada { $season }, díl { $episode } · { $source }
home-detection-heading = { $series } — řada { $season }, díl { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Zdroj
home-detection-state = Stav
home-detection-state-unknown = stránka otevřena, přehrávání neznámé
home-detection-state-silent = stránka otevřena, bez zvuku
home-detection-state-playing = přehrává se
home-detection-state-paused = pozastaveno
home-detection-state-stopped = zastaveno
home-detection-kind = Typ
home-detection-kind-episode = díl
home-detection-kind-movie = film
home-detection-progress = Průběh
home-detection-percent = { $percent } %
home-detection-counted = Počítá se jako zhlédnuté
home-detection-counted-yes = ano
home-detection-counted-no = zatím ne
home-detection-year = Rok
home-detection-jellyfin-ids = Identifikátory Jellyfin
home-detection-resolved = Rozpoznáno
home-detection-retained-ids = Zachované identifikátory
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = Plakát z { $site } pro: { $title }
home-detection-open = Otevřít stránku { $site } pro { $title }
home-detection-correct = Ruční oprava
home-detection-fix-title = Oprav rozpoznání
home-detection-fix-detail = Vyber správné anime nebo zadej jeho identifikátory. Oprava se uloží a použije se u dalších rozpoznání tohoto anime.
home-detection-fix-search = Hledat anime
home-detection-fix-search-hint = Název správného anime
home-detection-fix-no-results = Pro tento název se nenašlo žádné anime
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 díl
        [few] { $count } díly
        [many] { $count } dílu
       *[other] { $count } dílů
    }
home-detection-fix-mal = Identifikátor MyAnimeList
home-detection-fix-mal-hint = např. 41491
home-detection-fix-anilist = Identifikátor AniList
home-detection-fix-anilist-hint = např. 116752
home-detection-fix-anidb = Identifikátor AniDB
home-detection-fix-anidb-hint = např. 15459
home-detection-fix-nautiljon = Stránka Nautiljon
home-detection-fix-nautiljon-hint = Adresa stránky nebo slug
home-detection-fix-nautiljon-note = Pokud zůstane prázdné, stránka se hledá podle názvů anime.
home-detection-fix-invalid = Identifikátory jsou jen čísla.
home-detection-fix-empty = Vyber anime nebo zadej aspoň jeden identifikátor či stránku Nautiljon.
home-detection-fix-save = Uložit opravu
home-recently-added = Nedávno přidané

# quick search
powerbar-title = Rychlé hledání
powerbar-open = Otevřít

# search page
search-placeholder = Které anime hledáš?
search-submit = Hledat
search-hint = Napiš název a najdi anime ze svého seznamu, nebo přidej nové.
search-running = Hledání…
search-list-only = Nic ve tvém seznamu. Databáze anime ještě není připravená.
search-listed = Ve tvém seznamu
search-known = Není ve tvém seznamu
search-add = Přidat
search-no-matches = Nenalezeno žádné anime
search-results = Výsledky

# player bar
player-position = Pozice

# the anime list kept on this computer
watchlist-empty = Tvůj seznam je prázdný. Přidej anime nebo si nějaké pusť: přidá se, jakmile se díl započítá jako zhlédnutý.
watchlist-not-loaded = Tvůj seznam se nepodařilo načíst.
watchlist-add = Přidat anime
watchlist-add-title = Přidat anime
watchlist-edit = Upravit
watchlist-edit-title = Upravit anime
watchlist-remove = Odebrat z mého seznamu
watchlist-remove-title = Odebrat z mého seznamu
watchlist-remove-detail = Odebrat „{ $name }“ ze seznamu? Jeho díly, hodnocení a data se tady ztratí. Záznam ve tvých službách zůstane.
watchlist-remove-detail-services = Odebrat „{ $name }“ ze seznamu? Jeho díly, hodnocení a data se tady ztratí. Ve tvých službách zůstane, pokud je nezaškrtneš.
watchlist-remove-from = Odebrat i z { $service }
watchlist-remove-from-note = Na službě je to trvalé: díly, hodnocení, data a poznámky tam se smažou a aplikace je nemůže obnovit.
watchlist-remove-confirm = Odebrat
watchlist-next = Označit ještě jeden díl jako zhlédnutý
watchlist-voices = Zobrazit dabéry
home-anime = Moje anime
home-anime-empty = Tvůj seznam zatím nemá žádné anime
anime-last-viewed = Naposledy zhlédnuto { $date }
anime-not-viewed = Zatím nezhlédnuto
resume-episode = Přehrát díl { $episode } ({ $source })
resume-film = Pokračovat ve filmu ({ $source })
anime-studio = Studio
anime-tag = Žánr
anime-sort-viewed = Naposledy zhlédnuto
anime-sort-title = Název
anime-sort-progress = Průběh
anime-sort-score = Hodnocení
anime-sort-count = Počet anime
anime-open-on = Otevřít na { $site }
anime-reading = Načítání tvého seznamu…
anime-none-watched = Anime, která sleduješ, se zobrazí tady
anime-no-details = Databáze anime tu o anime z tvého seznamu nic neříká
voices-title = Dabéři
voices-row = { $name }, { $characters }
voices-idle = Pusť anime a uvidíš jeho dabéry
voices-language = Jazyk hlasů
voices-original = { $language } (originál)
voices-missing = Pro jazyk, který sleduješ ({ $language }), není znám žádný dabér. Jsou to originály.
voices-none = Pro toto anime není v tomto jazyce znám žádný dabér
voices-failed = AniList neodpověděl
voices-source = Zobrazit jeho stránku na { $site }
voices-more = Více
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Stav
watchlist-status-all = Vše
watchlist-status-watching = Sleduji
watchlist-status-rewatching = Opakované sledování
watchlist-status-completed = Dokončeno
watchlist-status-on-hold = Odloženo
watchlist-status-dropped = Opuštěno
watchlist-status-planned = Plánováno
watchlist-title-hint = Název anime
watchlist-title-wrong = Zadej název anime
watchlist-nameless = Zadej název, ID z MyAnimeList nebo AniList, nebo stránku z Nautiljonu
watchlist-untitled = Toto anime nebylo rozpoznáno. Zadej jeho název, přidáme ho i tak.
watchlist-two-anime = Tato dvě ID patří k různým animům
watchlist-id-wrong = Napiš jeho číslo, nebo vlož adresu jeho stránky na této službě
watchlist-mal-hint = Číslo nebo adresa stránky
watchlist-anilist-hint = Číslo nebo adresa stránky
watchlist-progress = Zhlédnuté díly
watchlist-progress-hint = 0
watchlist-progress-wrong = Víc, než má anime
watchlist-total = Díly
watchlist-total-hint = Neznámé
watchlist-score = Hodnocení
watchlist-score-hint = Z 10
watchlist-score-wrong = Hodnocení může být od 0,1 do 10
watchlist-started = Zahájeno
watchlist-added-on = Přidáno
watchlist-begun = Začátek
watchlist-finished = Dokončeno
watchlist-date-hint = RRRR-MM-DD
watchlist-date-wrong = Napiš datum ve formátu RRRR-MM-DD
watchlist-dates-wrong = Konec je dřív než začátek
watchlist-number-wrong = Napiš celé číslo
watchlist-notes = Poznámky
watchlist-notes-hint = Cokoli, co si chceš zapamatovat
watchlist-page-hint = Adresa stránky nebo slug
watchlist-page-wrong = Vlož adresu stránky anime na Nautiljon, nebo jeho slug (some+anime).
watchlist-notes-wrong = Poznámky jsou příliš dlouhé
watchlist-duplicate = { $title } už je ve tvém seznamu s jedním z těchto identifikátorů
watchlist-export = Exportovat můj seznam
watchlist-format-csv = CSV (tabulka)
watchlist-format-json = JSON
watchlist-format-sqlite = Databáze SQLite
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = Seznam AniList
watchlist-import = Importovat
watchlist-formats-open = Formáty souborů s příklady
watchlist-formats-title = Formáty souborů
watchlist-formats-detail = Příklad každého souboru, který Teto umí číst. Stav: watching, rewatching, completed, on_hold, dropped nebo planned. Data: RRRR-MM-DD. Hodnocení: od 1 do 100.
watchlist-formats-csv = Export z aplikace Teto pro tabulkové editory. První řádek pojmenovává sloupce v libovolném pořadí. Povinné jsou jen „title“ a „status“.
watchlist-formats-json = Vlastní export aplikace Teto. U každého anime jsou povinné jen „title“ a „status“.
watchlist-formats-mal = Soubor, který MyAnimeList exportuje a importuje, .xml nebo .xml.gz. Jeho stavy jsou Watching, Completed, On-Hold, Dropped a Plan to Watch, hodnocení jde od 1 do 10. Při exportu z aplikace Teto se vynechají ID ostatních služeb a MyAnimeList rozpozná jen anime, která mají ID MyAnimeList.
watchlist-formats-anilist = Odpověď AniList API na dotaz MediaListCollection. Teto ji čte a nezapisuje.
watchlist-formats-sqlite = Export aplikace Teto jako databáze (.db). Není to textový soubor: tento SQL příkaz ji vytvoří.
watchlist-formats-copy = Zkopírovat příklad
watchlist-import-title = Importovat seznam
watchlist-import-detail = { $format } · { $count ->
    [one] { $count } anime v souboru
   *[other] { $count } anime v souboru
}
watchlist-import-reading = Čtení souboru…
watchlist-import-writing = Importování…
watchlist-import-counts = Nové: { $new } · Jiné: { $differ } · Už tam jsou: { $same } · Nečitelné: { $refused }
watchlist-import-differ = Jiné než na tvém seznamu ({ $count })
watchlist-import-differ-note = Tvé záznamy zůstanou, pokud je nezaškrtneš.
watchlist-import-replace = Nahradit { $title }
watchlist-import-replace-all = Nahradit vše
watchlist-import-keep-all = Ponechat všechny moje
watchlist-import-mine = Tvůj seznam: { $values }
watchlist-import-theirs = Soubor: { $values }
watchlist-import-new = Nové ({ $count })
watchlist-import-refused = Nečitelné ({ $count })
watchlist-import-failures = Neimportováno ({ $count })
watchlist-import-apply = { $count ->
    [0] Není co importovat
    [one] Importovat { $count } anime
   *[other] Importovat { $count } anime
}
watchlist-import-done = Přidáno: { $added } · Nahrazeno: { $replaced } · Ponecháno beze změny: { $skipped } · Selhalo: { $failed }
watchlist-import-failed = Nic nebylo importováno: { $reason }
watchlist-import-file = Soubor nešel přečíst: { $reason }
watchlist-import-large = Soubor je příliš velký
watchlist-import-unknown = Teto neumí tento seznam přečíst. Čte své vlastní exporty, XML z MyAnimeList a odpověď API AniList.
watchlist-import-broken = Tento soubor { $format } je poškozený: { $reason }
watchlist-import-new-version = Tento soubor pochází z novější verze Teto
watchlist-import-manga = Tohle je seznam mang
watchlist-import-status = Neznámý stav: { $status }
watchlist-import-value = Nečitelná hodnota: { $column }

# the rows a report leaves out
report-more = { $count ->
    [one] a ještě { $count }
   *[other] a ještě { $count }
}

# the report of a sync
sync-title = Poslední synchronizace
sync-title-uploads = Odesláno do tvých služeb
sync-detail = Tvé seznamy byly načteny do tohoto počítače. Do služeb nic neodešlo.
sync-detail-ahead = Tvé seznamy byly načteny do tohoto počítače, který má víc než ony. Odešle se to, jen pokud zvolíš.
sync-detail-sent = Tvé seznamy byly načteny do tohoto počítače. Zde je vidět, co odešlo do služeb.
sync-detail-uploads = Co tento počítač od otevření odeslal do tvých seznamů a co se odeslat nepodařilo.
sync-detail-one = Co bylo od této služby načteno a jí odesláno od otevření aplikace Teto.
sync-detail-one-ahead = Tvůj seznam obsahuje víc než tato služba. Odesílá se to, jen když to zvolíš.
sync-nothing-sent = Nic neodešlo.
sync-send = { $count ->
    [one] Odeslat { $count } anime
   *[other] Odeslat { $count } anime
}
sync-ahead = K odeslání do { $service } ({ $count })
sync-ahead-new = Bude přidáno: { $stand }
sync-ahead-gone = Tam smazáno. Bude znovu přidáno: { $stand }
sync-sent = Odesláno ({ $count })
sync-queued = Čeká ({ $count })
sync-aside = Ponecháno tak, jak je tam ({ $count })
sync-aside-kept = Tam je to jinak a nenahrazeno: { $fields }. Změň to na jeho stránce.
sync-aside-no-place = Tento web přijímá anime jen od prvního dílu.
sync-aside-unnamed = Tam není nic, co by říkalo, které anime to je. Přidej jeho identifikátor nebo adresu do záznamu v Mém seznamu.
sync-unsent = Neodesláno ({ $count })
sync-removal-waiting = Má být tam odebráno.
sync-removal-stopped = Tam odebráno nebylo. { $reason } Můžeš ho odebrat i na jeho webu.
sync-waiting = { $count ->
    [one] { $count } anime čeká na odeslání
   *[other] { $count } anime čeká na odeslání
}
sync-paused-user = Pozastaveno tebou. Nic se neodesílá, dokud nepokračuješ.
sync-paused = Pozastaveno: { $reason } Nic se neodesílá, dokud nepokračuješ.
sync-sending = Odesílání { $title }
sync-hold-pace = { $count ->
    [one] Další půjde za zhruba minutu: tento web se mezi dvěma anime nechává na pokoji.
    [few] Další půjde za zhruba { $count } minuty: tento web se mezi dvěma anime nechává na pokoji.
    [many] Další půjde za zhruba { $count } minuty: tento web se mezi dvěma anime nechává na pokoji.
   *[other] Další půjde za zhruba { $count } minut: tento web se mezi dvěma anime nechává na pokoji.
}
sync-hold-hourly = { $count ->
    [one] Další půjde za zhruba minutu: na tento web už bylo odesláno tolik anime, kolik je za hodinu povoleno.
    [few] Další půjde za zhruba { $count } minuty: na tento web už bylo odesláno tolik anime, kolik je za hodinu povoleno.
    [many] Další půjde za zhruba { $count } minuty: na tento web už bylo odesláno tolik anime, kolik je za hodinu povoleno.
   *[other] Další půjde za zhruba { $count } minut: na tento web už bylo odesláno tolik anime, kolik je za hodinu povoleno.
}
sync-hold-retry = { $count ->
    [one] Zkusí se to znovu za zhruba minutu.
    [few] Zkusí se to znovu za zhruba { $count } minuty.
    [many] Zkusí se to znovu za zhruba { $count } minuty.
   *[other] Zkusí se to znovu za zhruba { $count } minut.
}
sync-hold-base = Čeká se na offline databázi anime, která rozliší jedno anime od druhého.
sync-left-moment = Zbývá zhruba minuta
sync-left-minutes = { $count ->
    [one] Zbývá zhruba { $count } minuta
    [few] Zbývají zhruba { $count } minuty
    [many] Zbývá zhruba { $count } minuty
   *[other] Zbývá zhruba { $count } minut
}
sync-left-hours = { $count ->
    [one] Zbývá zhruba { $count } hodina
    [few] Zbývají zhruba { $count } hodiny
    [many] Zbývá zhruba { $count } hodiny
   *[other] Zbývá zhruba { $count } hodin
}
sync-pause = Pozastavit
sync-resume = Pokračovat
sync-clear = Vymazat
sync-skip = Přeskočit
sync-skip-detail = Vynechá { $title } a pokračuje s ostatními
sync-control = { $action }: { $service }
sync-skipped-paused = Nečteno, protože tato služba je pozastavena.
sync-skipped-recent = Přečteno před pár minutami. Tento web se tak brzy znovu neptá.
sync-unrecognized = Nerozpoznáno ({ $count })
sync-unrecognized-hint = Nic jistě neříká, o která anime jde, takže byly ponechány být. Abys jedno propojil, zadej adresu jeho stránky v jeho záznamu v Mém seznamu.
sync-problem-length = Tvůj seznam počítá { $here } dílů a tato služba { $there }. Ověř, že jde o stejné anime.
sync-problem-refused = Služba to odmítla (HTTP { $code }).
sync-problem-differs = Služba odpověděla něčím jiným, než co bylo odesláno: { $fields }. Ověř to na jejím webu.
upload-problem-sign-in = Přihlas se znovu v Nastavení, v Službách sledování anime.
upload-problem-refused = Služba to odmítla.
upload-problem-unmatched = Žádný zdroj s jistotou neříká, o které anime na této službě jde.
upload-problem-unknown = Služba toto anime nezná.
upload-problem-busy = Služba si vyžádala méně požadavků.
upload-problem-down = Služba neodpovídá, jak má. Zkus to později.
upload-problem-offline = Není spojení se službou.
upload-problem-length = Tvůj seznam a služba nepočítají stejný počet dílů.
upload-problem-other-anime = Identifikátory tohoto záznamu patří dvěma různým anime. Oprav je v Mém seznamu.
upload-problem-differs = Služba neuchovala to, co bylo odesláno. Ověř to na jejím webu.
upload-problem-challenge = Web žádá o potvrzení, že nejsi robot. Než pokračuješ, otevři ho v prohlížeči.
upload-problem-unidentified = Jeho stránka není jistě známá. Zadej adresu jeho stránky v záznamu v Mém seznamu a zkus to znovu.
upload-problem-partial = Web ukazuje jen část tohoto seznamu, která je příliš dlouhá, aby se načetla celá.
upload-problem-stale = Tam se zároveň něco změnilo.
upload-problem-elsewhere = Je to v jiném z tvých tamních seznamů, například v seznamu k zhlédnutí. Přesuň to na webu.
upload-problem-skipped = Přeskočil jsi ho. Odešle se znovu, až se příště změní.
sync-read = { $count ->
    [one] { $count } anime načteno
   *[other] { $count } anime načteno
}
sync-read-same = { $count ->
    [one] { $count } anime načteno, nic ke změně
   *[other] { $count } anime načteno, nic ke změně
}
sync-failed = Tento seznam nešel přečíst: { $reason }
sync-added = Přidáno ({ $count })
sync-updated = Aktualizováno ({ $count })
sync-kept = Tam jinak, zachováno jako tady ({ $count })
sync-refused = Nepřijato ({ $count })
sync-left-out = { $count ->
    [one] { $count } anime, které jsi zde odebral, bylo vynecháno
   *[other] { $count } anime, které jsi zde odebral, bylo vynecháno
}
sync-dates = Data
sync-rewatches = Opakovaná sledování
