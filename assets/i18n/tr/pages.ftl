members-title = Üyeler

# home page
home-detection = Algılama
home-detection-empty = Henüz bir şey algılanmadı. Jellyfin'de, bir medya oynatıcısında ya da takip sitelerinden birinde bir anime başlat, burada görünecek.
home-history = Uygulama açıldığından beri izlenenler
home-watched-episode = Bölüm { $episode } · { $source }
home-watched-season = Sezon { $season }, bölüm { $episode } · { $source }
home-detection-heading = { $series } — sezon { $season }, bölüm { $episode }
home-detection-heading-movie = { $series }
home-detection-source = Kaynak
home-detection-state = Durum
home-detection-state-unknown = sayfa açık, oynatma bilinmiyor
home-detection-state-silent = sayfa açık, ses yok
home-detection-state-playing = oynatılıyor
home-detection-state-paused = duraklatıldı
home-detection-state-stopped = durduruldu
home-detection-kind = Tip
home-detection-kind-episode = bölüm
home-detection-kind-movie = film
home-detection-progress = İlerleme
home-detection-percent = %{ $percent }
home-detection-counted = İzlenmiş sayılıyor
home-detection-counted-yes = evet
home-detection-counted-no = henüz değil
home-detection-year = Yıl
home-detection-jellyfin-ids = Jellyfin kimlikleri
home-detection-resolved = Çözümlendi
home-detection-retained-ids = Tutulan kimlikler
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = { $title } için { $site } afişi
home-detection-open = { $title } animesinin { $site } sayfasını aç
home-detection-correct = Elle düzeltme
home-detection-fix-title = Algılamayı düzelt
home-detection-fix-detail = Doğru animeyi seç ya da kimliklerini yaz. Düzeltme kaydedilir ve bu animenin sonraki algılamalarına uygulanır.
home-detection-fix-search = Bir anime ara
home-detection-fix-search-hint = Doğru animenin adı
home-detection-fix-no-results = Bu adla bir anime bulunamadı
home-detection-fix-choice = { $title } ({ $details })
home-detection-fix-episodes =
    { $count ->
        [one] 1 bölüm
       *[other] { $count } bölüm
    }
home-detection-fix-mal = MyAnimeList kimliği
home-detection-fix-mal-hint = örn. 41491
home-detection-fix-anilist = AniList kimliği
home-detection-fix-anilist-hint = örn. 116752
home-detection-fix-anidb = AniDB kimliği
home-detection-fix-anidb-hint = örn. 15459
home-detection-fix-nautiljon = Nautiljon sayfası
home-detection-fix-nautiljon-hint = Sayfa adresi ya da kısa ad
home-detection-fix-nautiljon-note = Boş bırakılırsa sayfa, animenin adlarına göre aranır.
home-detection-fix-invalid = Kimlikler yalnızca sayılardan oluşur.
home-detection-fix-empty = Bir anime seç ya da en az bir kimlik ya da bir Nautiljon sayfası gir.
home-detection-fix-save = Düzeltmeyi kaydet
home-recently-added = Son eklenenler

# quick search
powerbar-title = Hızlı arama
powerbar-open = Aç

# search page
search-placeholder = Hangi animeyi arıyorsun?
search-submit = Ara
search-hint = Listendeki bir animeyi bulmak ya da yenisini eklemek için bir başlık yaz.
search-running = Aranıyor…
search-list-only = Listende bir şey yok. Anime veritabanı henüz hazır değil.
search-listed = Listende
search-known = Listende değil
search-add = Ekle
search-no-matches = Anime bulunamadı
search-results = Sonuçlar

# player bar
player-position = Sıra

# the anime list kept on this computer
watchlist-empty = Listen boş. Bir anime ekle ya da birini izle: bir bölüm izlenmiş sayıldığında eklenir.
watchlist-not-loaded = Listen yüklenemedi.
watchlist-add = Anime ekle
watchlist-add-title = Anime ekle
watchlist-edit = Düzenle
watchlist-edit-title = Animeyi düzenle
watchlist-remove = Listemden çıkar
watchlist-remove-title = Listemden çıkar
watchlist-remove-detail = “{ $name }” listenden çıkarılsın mı? Bölümleri, puanı ve tarihleri burada kaybolur. Servislerindeki kayıt kalır.
watchlist-remove-detail-services = “{ $name }” listenden çıkarılsın mı? Bölümleri, puanı ve tarihleri burada kaybolur. Servislerindeki kayıt, işaretlemediğin sürece kalır.
watchlist-remove-from = { $service } servisinden de çıkar
watchlist-remove-from-note = Bir serviste bu kalıcıdır: oradaki bölümler, puan, tarihler ve notlar silinir, uygulama bunları geri getiremez.
watchlist-remove-confirm = Çıkar
watchlist-next = Bir bölüm daha izlendi olarak işaretle
watchlist-voices = Seslendirme sanatçılarını göster
home-anime = Animelerim
home-anime-empty = Listende henüz anime yok
anime-last-viewed = Son izleme: { $date }
anime-not-viewed = Henüz izlenmedi
resume-episode = Bölüm { $episode }'i oynat ({ $source })
resume-film = Filmi devam ettir ({ $source })
anime-studio = Stüdyo
anime-tag = Tür
anime-sort-viewed = Son izleme
anime-sort-title = Ad
anime-sort-progress = İlerleme
anime-sort-score = Puan
anime-sort-count = Anime sayısı
anime-open-on = { $site } üzerinde aç
anime-reading = Listen okunuyor…
anime-none-watched = İzlediğin animeler burada görünecek
anime-no-details = Anime veritabanı, listendeki anime hakkında burada bir şey söylemiyor
voices-title = Seslendirme sanatçıları
voices-row = { $name }, { $characters }
voices-idle = Seslendirme sanatçılarını görmek için bir anime izle
voices-language = Seslerin dili
voices-original = { $language } (orijinal)
voices-missing = İzlediğin dilde ({ $language }) bilinen bir seslendirme sanatçısı yok. Bunlar orijinal seslerdir.
voices-none = Bu anime için bu dilde bilinen bir seslendirme sanatçısı yok
voices-failed = AniList yanıt vermedi
voices-source = { $site } üzerindeki sayfasına bak
voices-more = Daha fazla
watchlist-row = { $title }, { $status }, { $progress }
watchlist-status = Durum
watchlist-status-all = Tümü
watchlist-status-watching = İzleniyor
watchlist-status-rewatching = Yeniden izleniyor
watchlist-status-completed = Tamamlandı
watchlist-status-on-hold = Beklemede
watchlist-status-dropped = Bırakıldı
watchlist-status-planned = Planlandı
watchlist-title-hint = Animenin adı
watchlist-title-wrong = Animeye bir ad ver
watchlist-nameless = Bir başlık, bir MyAnimeList ya da AniList kimliği ya da bir Nautiljon sayfası gir
watchlist-untitled = Bu anime tanınmadı. Yine de eklemek için başlığını gir
watchlist-two-anime = Bu iki kimlik farklı animelere ait
watchlist-id-wrong = Numarasını yaz ya da bu servisteki sayfasının adresini yapıştır
watchlist-mal-hint = Numara ya da sayfa adresi
watchlist-anilist-hint = Numara ya da sayfa adresi
watchlist-progress = İzlenen bölümler
watchlist-progress-hint = 0
watchlist-progress-wrong = Animenin sahip olduğundan fazla
watchlist-total = Bölüm
watchlist-total-hint = Bilinmiyor
watchlist-score = Puan
watchlist-score-hint = 10 üzerinden
watchlist-score-wrong = Puan 0,1 ile 10 arasında olmalı
watchlist-started = Başlangıç
watchlist-added-on = Eklenme tarihi
watchlist-begun = Başlangıç
watchlist-finished = Bitiş
watchlist-date-hint = YYYY-AA-GG
watchlist-date-wrong = Tarihi YYYY-AA-GG biçiminde yaz
watchlist-dates-wrong = Bitiş, başlangıçtan önce geliyor
watchlist-number-wrong = Tam bir sayı yaz
watchlist-notes = Notlar
watchlist-notes-hint = Hatırlamak istediğin her şey
watchlist-page-hint = Sayfa adresi ya da slug
watchlist-page-wrong = Animenin Nautiljon sayfasının adresini ya da slug'ını (some+anime) yapıştır.
watchlist-notes-wrong = Notlar çok uzun
watchlist-duplicate = { $title } zaten listende, bu kimliklerden biriyle var
watchlist-export = Listemi dışa aktar
watchlist-format-csv = CSV (tablo)
watchlist-format-json = JSON
watchlist-format-sqlite = SQLite veritabanı
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = AniList listesi
watchlist-import = İçe aktar
watchlist-formats-open = Dosya biçimleri, örneklerle
watchlist-formats-title = Dosya biçimleri
watchlist-formats-detail = Teto'nun okuduğu her dosyanın bir örneği. Durum: watching, rewatching, completed, on_hold, dropped veya planned. Tarihler: YYYY-AA-GG. Puan: 1 ile 100 arası.
watchlist-formats-csv = Teto'nun elektronik tablolar için dışa aktarımı. İlk satır sütun adlarını içerir, sıra önemli değil. Yalnızca “title” ve “status” zorunludur.
watchlist-formats-json = Teto'nun kendi dışa aktarımı. Her anime için yalnızca “title” ve “status” zorunludur.
watchlist-formats-mal = MyAnimeList'in dışa ve içe aktardığı dosya, .xml veya .xml.gz. Durumları Watching, Completed, On-Hold, Dropped ve Plan to Watch'tır, puanları 1 ile 10 arasındadır. Teto tarafından dışa aktarıldığında diğer servislerin kimliklerini içermez ve MyAnimeList yalnızca MyAnimeList kimliği olan animeleri tanır.
watchlist-formats-anilist = AniList API'sinin bir MediaListCollection sorgusuna verdiği yanıt. Teto bunu okur, yazmaz.
watchlist-formats-sqlite = Teto'nun veritabanı olarak dışa aktarımı (.db). Bu bir metin dosyası değil: bu SQL bir tane oluşturur.
watchlist-formats-copy = Örneği kopyala
watchlist-import-title = Bir liste içe aktar
watchlist-import-detail = { $format } · { $count ->
    [one] Dosyada { $count } anime
   *[other] Dosyada { $count } anime
}
watchlist-import-reading = Dosya okunuyor…
watchlist-import-writing = İçe aktarılıyor…
watchlist-import-counts = Yeni: { $new } · Farklı: { $differ } · Zaten var: { $same } · Okunamayan: { $refused }
watchlist-import-differ = Listenden farklı ({ $count })
watchlist-import-differ-note = Senin kayıtların, işaretlemediğin sürece korunur.
watchlist-import-replace = { $title } yerine koy
watchlist-import-replace-all = Hepsinin yerine koy
watchlist-import-keep-all = Hepsini benimkiyle tut
watchlist-import-mine = Listen: { $values }
watchlist-import-theirs = Dosya: { $values }
watchlist-import-new = Yeni ({ $count })
watchlist-import-refused = Okunamayan ({ $count })
watchlist-import-failures = İçe aktarılmayan ({ $count })
watchlist-import-apply = { $count ->
    [0] İçe aktarılacak bir şey yok
    [one] { $count } anime içe aktar
   *[other] { $count } anime içe aktar
}
watchlist-import-done = Eklenen: { $added } · Değiştirilen: { $replaced } · Olduğu gibi bırakılan: { $skipped } · Başarısız: { $failed }
watchlist-import-failed = Hiçbir şey içe aktarılmadı: { $reason }
watchlist-import-file = Dosya okunamadı: { $reason }
watchlist-import-large = Dosya çok büyük
watchlist-import-unknown = Bu, Teto'nun okuyabileceği bir liste değil. Teto kendi dışa aktarımlarını, MyAnimeList'in XML'ini ve bir AniList API yanıtını okur.
watchlist-import-broken = Bu { $format } dosyası bozuk: { $reason }
watchlist-import-new-version = Bu dosya Teto'nun daha yeni bir sürümünden geliyor
watchlist-import-manga = Bu bir manga listesi
watchlist-import-status = Bilinmeyen durum: { $status }
watchlist-import-value = Okunamayan değer: { $column }

# the rows a report leaves out
report-more =
    { $count ->
        [one] ve { $count } tane daha
       *[other] ve { $count } tane daha
    }

# the report of a sync
sync-title = Son eşitleme
sync-title-uploads = Servislerine gönderilenler
sync-detail = Listelerin bu bilgisayara okundu. Servislere hiçbir şey gönderilmedi.
sync-detail-ahead = Listelerin bu bilgisayara okundu; bilgisayarda onlardan daha fazlası var. Bu yalnızca sen seçersen gönderilir.
sync-detail-sent = Listelerin bu bilgisayara okundu. Servislere gönderilenler burada listelenir.
sync-detail-uploads = Bu bilgisayarın açıldığı andan beri listelerine gönderdikleri ve gönderemedikleri.
sync-detail-one = Teto açıldığından beri bu servisten okunanlar ve ona gönderilenler.
sync-detail-one-ahead = Listende bu servisten daha fazlası var. Bu yalnızca sen seçersen gönderilir.
sync-nothing-sent = Hiçbir şey gönderilmedi.
sync-send =
    { $count ->
        [one] { $count } anime gönder
       *[other] { $count } anime gönder
    }
sync-ahead = { $service } servisine gönderilecekler ({ $count })
sync-ahead-new = Eklenecek: { $stand }
sync-ahead-gone = Orada silinmiş. Yeniden eklenecek: { $stand }
sync-sent = Gönderildi ({ $count })
sync-queued = Bekliyor ({ $count })
sync-aside = Orada olduğu gibi bırakıldı ({ $count })
sync-aside-kept = Orada farklı ve değiştirilmedi: { $fields }. Bunu sitesinde değiştir.
sync-aside-no-place = Bu site yalnızca ilk bölümünden itibaren bir anime alır.
sync-aside-unnamed = Orada bunun hangi anime olduğu yazmıyor. Kimliğini ya da adresini listendeki kaydına ekle.
sync-unsent = Gönderilmedi ({ $count })
sync-removal-waiting = Orada çıkarılacak.
sync-removal-stopped = Orada çıkarılmadı. { $reason } Sitesinden de çıkarabilirsin.
sync-waiting =
    { $count ->
        [one] { $count } anime gönderilmeyi bekliyor
       *[other] { $count } anime gönderilmeyi bekliyor
    }
sync-paused-user = Sen duraklattın. Devam ettirene kadar hiçbir şey gönderilmez.
sync-paused = Duraklatıldı: { $reason } Devam ettirene kadar hiçbir şey gönderilmez.
sync-sending = { $title } gönderiliyor
sync-hold-pace =
    { $count ->
        [one] Sıradakinin gönderilmesine yaklaşık bir dakika var: bu site iki anime arasında rahat bırakılır.
       *[other] Sıradakinin gönderilmesine yaklaşık { $count } dakika var: bu site iki anime arasında rahat bırakılır.
    }
sync-hold-hourly =
    { $count ->
        [one] Sıradakinin gönderilmesine yaklaşık bir dakika var: bu siteye bir saatte yeterince anime gönderildi.
       *[other] Sıradakinin gönderilmesine yaklaşık { $count } dakika var: bu siteye bir saatte yeterince anime gönderildi.
    }
sync-hold-retry =
    { $count ->
        [one] Yaklaşık bir dakika sonra yeniden denenecek.
       *[other] Yaklaşık { $count } dakika sonra yeniden denenecek.
    }
sync-hold-base = Çevrimdışı anime veritabanı bekleniyor; animeleri birbirinden ayıran bu.
sync-left-moment = Yaklaşık bir dakika kaldı
sync-left-minutes =
    { $count ->
        [one] Yaklaşık { $count } dakika kaldı
       *[other] Yaklaşık { $count } dakika kaldı
    }
sync-left-hours =
    { $count ->
        [one] Yaklaşık { $count } saat kaldı
       *[other] Yaklaşık { $count } saat kaldı
    }
sync-pause = Duraklat
sync-resume = Devam et
sync-clear = Temizle
sync-skip = Atla
sync-skip-detail = { $title } dışarıda bırakılır, diğerleriyle devam edilir
sync-control = { $action }: { $service }
sync-skipped-paused = Okunmadı, çünkü bu servis duraklatıldı.
sync-skipped-recent = Birkaç dakika önce okundu. Bu site, bu kadar kısa sürede yeniden sorulmaz.
sync-unrecognized = Tanınmadı ({ $count })
sync-unrecognized-hint = Bu sayfaların hangi anime olduğu kesin değil, bu yüzden dokunulmadı. Birini bağlamak için listendeki kaydına sayfasının adresini yaz.
sync-problem-length = Listende { $here } bölüm var, bu serviste ise { $there }. Aynı anime olduğundan emin ol.
sync-problem-refused = Servis reddetti (HTTP { $code }).
sync-problem-differs = Servis, gönderilenden farklı bir şey yanıtladı: { $fields }. Sitesinde kontrol et.
upload-problem-sign-in = Ayarlar, Anime takip servisleri bölümünden yeniden oturum aç.
upload-problem-refused = Servis bunu reddetti.
upload-problem-unmatched = Bu serviste bunun hangi anime olduğunu kesin olarak gösteren bir şey yok.
upload-problem-unknown = Servis bu animeyi tanımıyor.
upload-problem-busy = Servis daha az istek istedi.
upload-problem-down = Servis beklendiği gibi yanıt vermiyor. Daha sonra yeniden dene.
upload-problem-offline = Servisle bağlantı yok.
upload-problem-length = Listen ve servis, bölüm sayısını aynı saymıyor.
upload-problem-other-anime = Bu kaydın kimlikleri iki farklı animeye ait. Listende düzelt.
upload-problem-differs = Servis, gönderilenleri tutmadı. Sitesinde kontrol et.
upload-problem-challenge = Site, robot olmadığını kanıtlamanı istiyor. Devam etmeden önce tarayıcında aç.
upload-problem-unidentified = Sayfası kesin olarak bilinmiyor. Listendeki kaydına sayfasının adresini yaz, sonra yeniden dene.
upload-problem-partial = Site bu listenin yalnızca bir kısmını gösteriyor; tamamı okunamayacak kadar uzun.
upload-problem-stale = Orada aynı anda bir şey değişti.
upload-problem-elsewhere = Orada, izlenecekler listesi gibi başka bir listende. Sitede taşı.
upload-problem-skipped = Bunu atladın. Bir sonraki değişikliğinde yeniden gönderilecek.
sync-read =
    { $count ->
        [one] { $count } anime okundu
       *[other] { $count } anime okundu
    }
sync-read-same =
    { $count ->
        [one] { $count } anime okundu, değiştirilecek bir şey yok
       *[other] { $count } anime okundu, değiştirilecek bir şey yok
    }
sync-failed = Bu liste okunamadı: { $reason }
sync-added = Eklenen ({ $count })
sync-updated = Güncellenen ({ $count })
sync-kept = Orada farklı, burada olduğu gibi tutuldu ({ $count })
sync-refused = Alınmadı ({ $count })
sync-left-out =
    { $count ->
        [one] Burada sildiğin { $count } anime dışarıda bırakıldı
       *[other] Burada sildiğin { $count } anime dışarıda bırakıldı
    }
sync-dates = Tarihler
sync-rewatches = Yeniden izlemeler
