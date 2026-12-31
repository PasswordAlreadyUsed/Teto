toast-file-dialog-failed = 無法開啟檔案對話方塊
toast-background-image-failed = 無法將此圖片設為背景

# trouble
trouble-retry = 重試
toast-settings-broken = 請修正 settings.toml 的第 { $name } 行以儲存更改
toast-tray-unavailable = 沒有可放置圖示的系統匣
toast-link-copied = 連結已複製
toast-keybind-taken = { $name } 不再使用該快捷鍵
toast-teto-jellyfin-saved = Jellyfin 設定已儲存。偵測已更新。
toast-teto-validate-ok = 已以 { $name } 連線。
toast-teto-validate-failed = 驗證失敗。
toast-detection-save-failed = 無法儲存更正。
toast-teto-secret-saved = 已儲存到保險庫。
toast-teto-disconnected = 已中斷連線。
toast-teto-secret-kept = 未輸入任何內容，保留已儲存的值。
toast-teto-signin-opened = 請在瀏覽器中完成登入。
toast-teto-signin-failed = 登入失敗。
toast-site-saved = 已儲存 { $name }
toast-site-removed = 已移除 { $name }
toast-site-save-failed = 無法儲存你的追蹤網站。
toast-theme-delete-failed = 無法刪除 { $name }
toast-example-copied = 範例已複製
toast-settings-save-failed = 設定無法儲存
toast-settings-overwritten = settings.toml 已在磁碟上被修改，因此你的上一次更改未儲存

toast-sample-plain = 活動已建立
toast-sample-done = 已儲存到你的收藏庫
toast-sample-info = 請在活動開始前 10 分鐘到場。
toast-sample-warning = 你的工作階段將在五分鐘後結束
toast-sample-failed = 無法連線到伺服器
toast-sample-loading = 正在上傳你的清單
toast-sample-event = 活動已建立
toast-sample-event-detail = 12月3日星期日 上午 9:00
toast-sample-delete = 已刪除 { $name }
toast-sample-undo = 復原
toast-sample-cancel = 取消
toast-sample-undone = 已復原
toast-sample-queued = { $name } 已加入你的清單
toast-sample-long = 這條通知比其他通知長得多，因此文字需要換到第二行甚至第三行，同時不能把關閉按鈕擠出卡片
toast-sample-saving = 正在儲存 { $name }
toast-sample-saved = 已儲存 { $name }
toast-sample-save-failed = { $name } 無法儲存
toast-sample-save-failed-detail = 伺服器返回了 503 Service Unavailable
toast-sample-lasting = 此通知會一直保留，直到你關閉它
toast-sample-burst = 第 { $name } 條通知
toast-watchlist-failed = 無法變更你的清單
toast-watchlist-added = 已將 { $name } 新增到你的清單
toast-watchlist-added-unknown = 已依你輸入的內容新增 { $name }：未辨識此動畫。請輸入 ID，以便傳送到你的服務
toast-watchlist-completed = { $name } 已在你的清單中：你輸入的內容已加入其中
toast-watchlist-known = { $name } 已在你的清單中。未作任何變更
toast-removal-done = 已移除 { $name }
toast-removal-stopped = 未移除 { $name }
toast-watchlist-exported =
    { $count ->
       *[other] 已匯出 { $count } 部動畫
    }
toast-sync-running = 正在讀取你的 { $name } 清單
toast-sync-done =
    { $count ->
       *[other] 清單已同步，{ $count } 部動畫已變更
    }
toast-sync-ahead =
    { $count ->
       *[other] { $count } 部動畫可以傳送到你的服務
    }
toast-upload-done =
    { $count ->
        [0] 你的服務已有全部內容
       *[other] 已傳送 { $count } 部動畫
    }
toast-upload-troubled =
    { $count ->
       *[other] { $count } 部動畫未傳送
    }
toast-upload-stopped = { $name } 未傳送
toast-secrets-locked = 系統鑰匙圈未能開啟，因此無法讀取已儲存的帳號。請解鎖後重新啟動 Teto。
toast-token-ends = 你的 { $name } 存取權杖即將到期。請建立新的，然後貼到設定的服務頁中。
toast-upload-sign-in = 請重新登入 { $name }，以繼續傳送你觀看的內容
toast-upload-paused = 傳送到 { $name } 已暫停
toast-upload-accounts = 開啟帳號
toast-sync-same = 你的清單已是最新
toast-sync-troubled = 同步未完全完成
toast-sync-nothing = 連結一個追蹤服務即可同步你的清單
toast-resume-failed = 無法在你上次觀看的位置打開該集
toast-watchlist-lost = 找不到你的清單，因此已建立一份空清單。同步即可從你的服務重新填入。
toast-sync-details = 詳細資料
toast-mpv-added = 已加入該行。請重新啟動 mpv 以使用
toast-mpv-on = mpv 已設定完成。如果它當時已開啟，請將其重新啟動
toast-mpv-set = mpv 的設定中已有此選項，但已關閉或只適用於某個設定檔。已維持原樣
toast-mpv-failed = 無法讀取或變更 mpv 的設定
toast-players-saved = 媒體播放器已儲存

# discord
toast-discord-application-saved = Application ID 已儲存
toast-discord-application-removed = Application ID 已移除。狀態將顯示在 Teto 的應用程式下
