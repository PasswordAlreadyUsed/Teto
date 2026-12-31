members-title = 成員

# home page
home-detection = 偵測
home-detection-empty = 尚未偵測到任何內容。在 Jellyfin、媒體播放器或你的某個追蹤網站上開始觀看動畫，它就會出現在這裡。
home-history = 本次開啟應用程式後觀看的內容
home-watched-episode = 第 { $episode } 集 · { $source }
home-watched-season = 第 { $season } 季，第 { $episode } 集 · { $source }
home-detection-heading = { $series } — 第 { $season } 季，第 { $episode } 集
home-detection-heading-movie = { $series }
home-detection-source = 來源
home-detection-state = 狀態
home-detection-state-unknown = 頁面已開啟，播放狀態未知
home-detection-state-silent = 頁面已開啟，沒有聲音
home-detection-state-playing = 播放中
home-detection-state-paused = 已暫停
home-detection-state-stopped = 已停止
home-detection-kind = 類型
home-detection-kind-episode = 劇集
home-detection-kind-movie = 電影
home-detection-progress = 進度
home-detection-percent = { $percent }%
home-detection-counted = 計為已看
home-detection-counted-yes = 是
home-detection-counted-no = 尚未
home-detection-year = 年份
home-detection-jellyfin-ids = Jellyfin ID
home-detection-resolved = 已解析
home-detection-retained-ids = 保留的 ID
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = { $site } 上 { $title } 的海報
home-detection-open = 開啟 { $title } 在 { $site } 上的頁面
home-detection-correct = 手動更正
home-detection-fix-title = 更正偵測結果
home-detection-fix-detail = 選擇正確的動畫，或輸入其 ID。更正會被儲存，並套用到此動畫之後的偵測。
home-detection-fix-search = 搜尋動畫
home-detection-fix-search-hint = 正確動畫的標題
home-detection-fix-no-results = 找不到此標題對應的動畫
home-detection-fix-choice = { $title }（{ $details }）
home-detection-fix-episodes =
    { $count ->
       *[other] { $count } 集
    }
home-detection-fix-mal = MyAnimeList ID
home-detection-fix-mal-hint = 例如 41491
home-detection-fix-anilist = AniList ID
home-detection-fix-anilist-hint = 例如 116752
home-detection-fix-anidb = AniDB ID
home-detection-fix-anidb-hint = 例如 15459
home-detection-fix-nautiljon = Nautiljon 頁面
home-detection-fix-nautiljon-hint = 頁面地址或代稱
home-detection-fix-nautiljon-note = 留空時，會依動畫的標題搜尋頁面。
home-detection-fix-invalid = ID 只能是數字。
home-detection-fix-empty = 請選擇一部動畫，或至少輸入一個 ID 或一個 Nautiljon 頁面。
home-detection-fix-save = 儲存更正
home-recently-added = 最近新增

# quick search
powerbar-title = 快速搜尋
powerbar-open = 開啟

# search page
search-placeholder = 你在找哪部動畫？
search-submit = 搜尋
search-hint = 輸入標題以尋找清單中的動畫，或新增動畫。
search-running = 搜尋中…
search-list-only = 清單中沒有內容。動畫資料庫尚未準備好。
search-listed = 在清單中
search-known = 不在清單中
search-add = 新增
search-no-matches = 找不到動畫
search-results = 結果

# player bar
player-position = 位置

# the anime list kept on this computer
watchlist-empty = 你的清單是空的。新增動畫，或觀看一部：劇集被計為已看後，它會自動加入清單。
watchlist-not-loaded = 無法載入你的清單。
watchlist-add = 新增動畫
watchlist-add-title = 新增動畫
watchlist-edit = 編輯
watchlist-edit-title = 編輯動畫
watchlist-remove = 從我的清單移除
watchlist-remove-title = 從我的清單移除
watchlist-remove-detail = 要從你的清單移除「{ $name }」嗎？其中的集數、評分和日期將在此遺失。你在各服務上的紀錄會保留。
watchlist-remove-detail-services = 要從你的清單移除「{ $name }」嗎？其中的集數、評分和日期將在此遺失。除非你勾選這些服務，否則它在各服務上的紀錄會保留。
watchlist-remove-from = 也從 { $service } 中移除
watchlist-remove-from-note = 在服務上這是永久的：那裡的集數、評分、日期和備註都會被刪除，應用程式無法復原。
watchlist-remove-confirm = 移除
watchlist-next = 再標記一集為已看
watchlist-voices = 顯示聲優
home-anime = 我的動畫
home-anime-empty = 你的清單中還沒有動畫
anime-last-viewed = 最近觀看於 { $date }
anime-not-viewed = 尚未觀看
resume-episode = 播放第 { $episode } 集（{ $source }）
resume-film = 繼續觀看電影（{ $source }）
anime-studio = 製作公司
anime-tag = 類型
anime-sort-viewed = 最近觀看
anime-sort-title = 標題
anime-sort-progress = 進度
anime-sort-score = 評分
anime-sort-count = 動畫數量
anime-open-on = 在 { $site } 上開啟
anime-reading = 正在讀取你的清單…
anime-none-watched = 你觀看的動畫會顯示在這裡
anime-no-details = 動畫資料庫中沒有關於你清單中這些動畫的資訊
voices-title = 聲優
voices-row = { $name }，{ $characters }
voices-idle = 觀看一部動畫，即可查看其聲優
voices-language = 配音語言
voices-original = { $language }（原版）
voices-missing = 沒有你所觀看語言（{ $language }）的已知配音員。這些是原版配音。
voices-none = 此動畫沒有此語言已知的聲優
voices-failed = AniList 沒有回應
voices-source = 在 { $site } 上查看其頁面
voices-more = 更多
watchlist-row = { $title }，{ $status }，{ $progress }
watchlist-status = 狀態
watchlist-status-all = 全部
watchlist-status-watching = 觀看中
watchlist-status-rewatching = 重看
watchlist-status-completed = 已看完
watchlist-status-on-hold = 暫停
watchlist-status-dropped = 棄番
watchlist-status-planned = 計畫觀看
watchlist-title-hint = 動畫標題
watchlist-title-wrong = 請為動畫填寫標題
watchlist-nameless = 請輸入標題、MyAnimeList 或 AniList 的 ID，或 Nautiljon 頁面
watchlist-untitled = 未辨識此動畫。輸入其標題即可仍然新增
watchlist-two-anime = 這兩個 ID 屬於不同的動畫
watchlist-id-wrong = 請輸入其編號，或貼上該服務上頁面的地址
watchlist-mal-hint = 編號或頁面地址
watchlist-anilist-hint = 編號或頁面地址
watchlist-progress = 已看集數
watchlist-progress-hint = 0
watchlist-progress-wrong = 超過動畫的總集數
watchlist-total = 總集數
watchlist-total-hint = 未知
watchlist-score = 評分
watchlist-score-hint = 滿分 10
watchlist-score-wrong = 評分須在 0.1 到 10 之間
watchlist-started = 開始日期
watchlist-added-on = 新增日期
watchlist-begun = 開始
watchlist-finished = 完成日期
watchlist-date-hint = YYYY-MM-DD
watchlist-date-wrong = 日期請寫成 YYYY-MM-DD
watchlist-dates-wrong = 結束日期早於開始日期
watchlist-number-wrong = 請輸入整數
watchlist-notes = 備註
watchlist-notes-hint = 任何你想記住的內容
watchlist-page-hint = 頁面地址或 slug
watchlist-page-wrong = 請貼上該動畫在 Nautiljon 上的頁面地址，或其 slug（some+anime）。
watchlist-notes-wrong = 備註太長了
watchlist-duplicate = { $title } 已在你的清單中，且使用了其中某個 ID
watchlist-export = 匯出我的清單
watchlist-format-csv = CSV（試算表）
watchlist-format-json = JSON
watchlist-format-sqlite = SQLite 資料庫
watchlist-format-mal = XML（MyAnimeList）
watchlist-format-anilist = AniList 清單
watchlist-import = 匯入
watchlist-formats-open = 檔案格式（附範例）
watchlist-formats-title = 檔案格式
watchlist-formats-detail = Teto 可讀取的每種檔案範例。狀態：watching、rewatching、completed、on_hold、dropped 或 planned。日期：YYYY-MM-DD。評分：1 到 100。
watchlist-formats-csv = Teto 匯出的試算表檔案。第一行為欄位名稱，順序不限。只有「title」和「status」是必填的。
watchlist-formats-json = Teto 自有的匯出格式。每部動畫只需要「title」和「status」。
watchlist-formats-mal = MyAnimeList 匯出與匯入的檔案，.xml 或 .xml.gz。其狀態為 Watching、Completed、On-Hold、Dropped 和 Plan to Watch，評分從 1 到 10。由 Teto 匯出時會省略其他服務的 ID，而 MyAnimeList 只能辨識具有 MyAnimeList ID 的動畫。
watchlist-formats-anilist = AniList API 對 MediaListCollection 查詢的回應。Teto 只讀取，不寫入。
watchlist-formats-sqlite = Teto 匯出的資料庫（.db）。它不是文字檔：此 SQL 用來建立它。
watchlist-formats-copy = 複製範例
watchlist-import-title = 匯入清單
watchlist-import-detail = { $format } · 檔案中有 { $count ->
   *[other] { $count } 部動畫
}
watchlist-import-reading = 正在讀取檔案…
watchlist-import-writing = 正在匯入…
watchlist-import-counts = 新增：{ $new } · 不同：{ $differ } · 已存在：{ $same } · 無法讀取：{ $refused }
watchlist-import-differ = 與你的清單不同（{ $count }）
watchlist-import-differ-note = 除非你勾選，否則會保留你的紀錄。
watchlist-import-replace = 取代 { $title }
watchlist-import-replace-all = 全部取代
watchlist-import-keep-all = 全部保留我的
watchlist-import-mine = 你的清單：{ $values }
watchlist-import-theirs = 檔案：{ $values }
watchlist-import-new = 新增（{ $count }）
watchlist-import-refused = 無法讀取（{ $count }）
watchlist-import-failures = 未匯入（{ $count }）
watchlist-import-apply =
    { $count ->
        [0] 沒有可匯入的內容
       *[other] 匯入 { $count } 部動畫
    }
watchlist-import-done = 已新增：{ $added } · 已取代：{ $replaced } · 維持原樣：{ $skipped } · 失敗：{ $failed }
watchlist-import-failed = 未匯入任何內容：{ $reason }
watchlist-import-file = 無法讀取檔案：{ $reason }
watchlist-import-large = 檔案太大
watchlist-import-unknown = 這不是 Teto 能讀取的清單。它只能讀取自己的匯出檔、MyAnimeList 的 XML 和 AniList API 的回應。
watchlist-import-broken = 此 { $format } 檔案已損壞：{ $reason }
watchlist-import-new-version = 此檔案來自較新版本的 Teto
watchlist-import-manga = 這是一份漫畫清單
watchlist-import-status = 未知狀態：{ $status }
watchlist-import-value = 無法讀取的值：{ $column }

# the rows a report leaves out
report-more =
    { $count ->
       *[other] 以及另外 { $count } 項
    }

# the report of a sync
sync-title = 上次同步
sync-title-uploads = 已傳送到你的服務
sync-detail = 你的清單已讀入此電腦。沒有任何內容傳送到服務。
sync-detail-ahead = 你的清單已讀入此電腦，而此電腦上的內容比服務上多。只有在你選擇時才會傳送。
sync-detail-sent = 你的清單已讀入此電腦。已傳送到服務的內容列在此處。
sync-detail-uploads = 自開啟以來，此電腦傳送到你清單的內容，以及無法傳送的內容。
sync-detail-one = 自開啟 Teto 以來，從此服務讀取並傳送給它的內容。
sync-detail-one-ahead = 你的清單比此服務的多。只有在你選擇時才會傳送。
sync-nothing-sent = 沒有傳送任何內容。
sync-send =
    { $count ->
       *[other] 傳送 { $count } 部動畫
    }
sync-ahead = 待傳送到 { $service }（{ $count }）
sync-ahead-new = 將會新增：{ $stand }
sync-ahead-gone = 服務上已移除。將會重新新增：{ $stand }
sync-sent = 已傳送（{ $count }）
sync-queued = 等待中（{ $count }）
sync-aside = 保留服務上的原樣（{ $count }）
sync-aside-kept = 服務上的內容不同，未被取代：{ $fields }。請到其網站上修改。
sync-aside-no-place = 此服務只接受從第一集開始的動畫。
sync-aside-unnamed = 服務上沒有說明這是哪部動畫。請在你「我的清單」的條目中新增它的 ID 或地址。
sync-unsent = 未傳送（{ $count }）
sync-removal-waiting = 將在那邊移除。
sync-removal-stopped = 那邊未移除。{ $reason } 你也可以到其網站上移除。
sync-waiting =
    { $count ->
       *[other] { $count } 部動畫等待傳送
    }
sync-paused-user = 你已暫停。恢復之前不會傳送任何內容。
sync-paused = 已暫停：{ $reason } 恢復之前不會傳送任何內容。
sync-sending = 正在傳送 { $title }
sync-hold-pace =
    { $count ->
       *[other] 下一部約 { $count } 分鐘後送出：兩部動畫之間會讓此網站暫停。
    }
sync-hold-hourly =
    { $count ->
       *[other] 下一部約 { $count } 分鐘後送出：一小時內已傳送到此網站的動畫數量已達上限。
    }
sync-hold-retry =
    { $count ->
       *[other] 約 { $count } 分鐘後重試。
    }
sync-hold-base = 正在等待離線動畫資料庫，它用來區分不同的動畫。
sync-left-moment = 約剩 1 分鐘
sync-left-minutes =
    { $count ->
       *[other] 約剩 { $count } 分鐘
    }
sync-left-hours =
    { $count ->
       *[other] 約剩 { $count } 小時
    }
sync-pause = 暫停
sync-resume = 繼續
sync-clear = 清除
sync-skip = 跳過
sync-skip-detail = 跳過 { $title }，繼續處理其他動畫
sync-control = { $action }：{ $service }
sync-skipped-paused = 未讀取，因為此服務已暫停。
sync-skipped-recent = 幾分鐘前才讀取過。不會這麼快再次請求此網站。
sync-unrecognized = 無法辨識（{ $count }）
sync-unrecognized-hint = 無法確定這些頁面是哪些動畫，因此未作處理。要關聯其中一個，請在「我的清單」的條目中提供其頁面地址。
sync-problem-length = 你的清單記錄了 { $here } 集，而此服務記錄了 { $there } 集。請確認是同一部動畫。
sync-problem-refused = 服務拒絕了此請求（HTTP { $code }）。
sync-problem-differs = 服務回傳的內容與傳送的不一致：{ $fields }。請到其網站上檢查。
upload-problem-sign-in = 請在「設定」的「動畫追蹤服務」中重新登入。
upload-problem-refused = 服務拒絕了此請求。
upload-problem-unmatched = 沒有任何資訊能確定它在此服務上對應哪部動畫。
upload-problem-unknown = 服務不認得這部動畫。
upload-problem-busy = 服務要求降低請求頻率。
upload-problem-down = 服務未正常回應。請稍後再試。
upload-problem-offline = 無法連線到服務。
upload-problem-length = 你的清單與服務記錄的集數不一致。
upload-problem-other-anime = 此條目的 ID 屬於兩部不同的動畫。請在「我的清單」中更正。
upload-problem-differs = 服務沒有保存所傳送的內容。請到其網站上檢查。
upload-problem-challenge = 此網站要求證明你不是機器人。請在恢復前用瀏覽器開啟它。
upload-problem-unidentified = 無法確定其頁面對應哪部動畫。請在「我的清單」的條目中提供其頁面地址，然後再試一次。
upload-problem-partial = 此網站只顯示此清單的一部分，內容太長，無法完整讀取。
upload-problem-stale = 同一時間那邊發生了變化。
upload-problem-elsewhere = 它在服務上的另一份清單中，例如待看清單。請到網站上將其移動。
upload-problem-skipped = 你跳過了它。下次它有變化時會再次傳送。
sync-read =
    { $count ->
       *[other] 已讀取 { $count } 部動畫
    }
sync-read-same =
    { $count ->
       *[other] 已讀取 { $count } 部動畫，無需變更
    }
sync-failed = 無法讀取此清單：{ $reason }
sync-added = 已新增（{ $count }）
sync-updated = 已更新（{ $count }）
sync-kept = 服務上的內容不同，保留此處的（{ $count }）
sync-refused = 未接受（{ $count }）
sync-left-out =
    { $count ->
       *[other] 你在此處移除的 { $count } 部動畫已被略過
    }
sync-dates = 日期
sync-rewatches = 重看
