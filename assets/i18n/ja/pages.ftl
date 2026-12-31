members-title = メンバー

# home page
home-detection = 検出
home-detection-empty = まだ何も検出されていません。Jellyfin、メディアプレーヤー、または追跡サイトのいずれかで作品を再生すると、ここに表示されます。
home-history = アプリを開いてから視聴した作品
home-watched-episode = エピソード { $episode } · { $source }
home-watched-season = シーズン { $season } エピソード { $episode } · { $source }
home-detection-heading = { $series } — シーズン { $season } エピソード { $episode }
home-detection-heading-movie = { $series }
home-detection-source = ソース
home-detection-state = 状態
home-detection-state-unknown = ページは開いていますが、再生状況は不明
home-detection-state-silent = ページは開いていますが、音は出ていません
home-detection-state-playing = 再生中
home-detection-state-paused = 一時停止中
home-detection-state-stopped = 停止中
home-detection-kind = 種類
home-detection-kind-episode = エピソード
home-detection-kind-movie = 映画
home-detection-progress = 進行状況
home-detection-percent = { $percent } %
home-detection-counted = 視聴済みとして数える
home-detection-counted-yes = はい
home-detection-counted-no = まだ
home-detection-year = 年
home-detection-jellyfin-ids = Jellyfin の ID
home-detection-resolved = 特定済み
home-detection-retained-ids = 保持している ID
home-detection-none = —
home-detection-site-mal = MAL
home-detection-site-anilist = AniList
home-detection-site-nautiljon = Nautiljon
home-detection-poster = { $title } の { $site } のポスター
home-detection-open = { $title } の { $site } のページを開く
home-detection-correct = 手動で修正
home-detection-fix-title = 検出結果を修正
home-detection-fix-detail = 正しい作品を選ぶか、その ID を入力してください。修正は保存され、この作品の次回以降の検出に適用されます。
home-detection-fix-search = 作品を検索
home-detection-fix-search-hint = 正しい作品のタイトル
home-detection-fix-no-results = このタイトルの作品は見つかりませんでした
home-detection-fix-choice = { $title }（{ $details }）
home-detection-fix-episodes =
    { $count ->
       *[other] { $count } エピソード
    }
home-detection-fix-mal = MyAnimeList の ID
home-detection-fix-mal-hint = 例: 41491
home-detection-fix-anilist = AniList の ID
home-detection-fix-anilist-hint = 例: 116752
home-detection-fix-anidb = AniDB の ID
home-detection-fix-anidb-hint = 例: 15459
home-detection-fix-nautiljon = Nautiljon のページ
home-detection-fix-nautiljon-hint = ページのアドレスまたはスラッグ
home-detection-fix-nautiljon-note = 空欄のままにすると、作品のタイトルからページを検索します。
home-detection-fix-invalid = ID は数字のみです。
home-detection-fix-empty = 作品を選ぶか、ID または Nautiljon のページを 1 つ以上入力してください。
home-detection-fix-save = 修正を保存
home-recently-added = 最近追加した項目

# quick search
powerbar-title = クイック検索
powerbar-open = 開く

# search page
search-placeholder = どのアニメをお探しですか？
search-submit = 検索
search-hint = タイトルを入力して、リストのアニメを探すか、新しいアニメを追加します。
search-running = 検索中…
search-list-only = リストには何もありません。アニメのデータベースはまだ準備できていません。
search-listed = リストにあります
search-known = リストにありません
search-add = 追加
search-no-matches = アニメが見つかりません
search-results = 検索結果

# player bar
player-position = 順位

# the anime list kept on this computer
watchlist-empty = マイリストは空です。作品を追加するか、視聴してください。エピソードが視聴済みとして数えられると自動的に追加されます。
watchlist-not-loaded = マイリストを読み込めませんでした。
watchlist-add = 作品を追加
watchlist-add-title = 作品を追加
watchlist-edit = 編集
watchlist-edit-title = 作品を編集
watchlist-remove = マイリストから削除
watchlist-remove-title = マイリストから削除
watchlist-remove-detail = 「{ $name }」をマイリストから削除しますか？ ここにあるエピソード、評価、日付は失われます。各サービスの記録は残ります。
watchlist-remove-detail-services = 「{ $name }」をマイリストから削除しますか？ ここにあるエピソード、評価、日付は失われます。各サービスの記録は、チェックを入れない限り残ります。
watchlist-remove-from = { $service } からも削除する
watchlist-remove-from-note = サービス上では完全に削除されます。そこにあるエピソード、評価、日付、メモは消え、このアプリでは復元できません。
watchlist-remove-confirm = 削除
watchlist-next = エピソードを 1 話、視聴済みにする
watchlist-voices = 声優を表示
home-anime = マイアニメ
home-anime-empty = マイリストにはまだ作品がありません
anime-last-viewed = 最終視聴日 { $date }
anime-not-viewed = まだ視聴していません
resume-episode = エピソード { $episode } を再生（{ $source }）
resume-film = 映画を再開（{ $source }）
anime-studio = スタジオ
anime-tag = ジャンル
anime-sort-viewed = 最終視聴日
anime-sort-title = タイトル
anime-sort-progress = 進行状況
anime-sort-score = 評価
anime-sort-count = 作品数
anime-open-on = { $site } で開く
anime-reading = マイリストを読み込んでいます…
anime-none-watched = 視聴した作品がここに表示されます
anime-no-details = アニメデータベースには、マイリストの作品に関する情報がありません
voices-title = 声優
voices-row = { $name }（{ $characters }）
voices-idle = 作品を視聴すると、声優が表示されます
voices-language = 音声の言語
voices-original = { $language }（オリジナル）
voices-missing = ご覧の言語（{ $language }）の声優情報はありません。オリジナルの音声を表示しています。
voices-none = この作品には、この言語の声優情報がありません
voices-failed = AniList から応答がありませんでした
voices-source = { $site } の詳細ページを見る
voices-more = その他
watchlist-row = { $title }、{ $status }、{ $progress }
watchlist-status = 状態
watchlist-status-all = すべて
watchlist-status-watching = 視聴中
watchlist-status-rewatching = 再視聴中
watchlist-status-completed = 視聴完了
watchlist-status-on-hold = 保留中
watchlist-status-dropped = 視聴中止
watchlist-status-planned = 視聴予定
watchlist-title-hint = 作品のタイトル
watchlist-title-wrong = 作品のタイトルを入力してください
watchlist-nameless = タイトル、MyAnimeList または AniList の ID、または Nautiljon のページを入力してください
watchlist-untitled = この作品は認識されませんでした。このまま追加するには、タイトルを入力してください
watchlist-two-anime = この 2 つの ID は別の作品のものです
watchlist-id-wrong = 番号を入力するか、このサービスのページのアドレスを貼り付けてください
watchlist-mal-hint = 番号またはページのアドレス
watchlist-anilist-hint = 番号またはページのアドレス
watchlist-progress = 視聴済みのエピソード
watchlist-progress-hint = 0
watchlist-progress-wrong = 作品のエピソード数を超えています
watchlist-total = エピソード数
watchlist-total-hint = 不明
watchlist-score = 評価
watchlist-score-hint = 10 点満点
watchlist-score-wrong = 評価は 0.1 から 10 の間で入力してください
watchlist-started = 開始
watchlist-added-on = 追加日
watchlist-begun = 開始
watchlist-finished = 完了
watchlist-date-hint = YYYY-MM-DD
watchlist-date-wrong = 日付は YYYY-MM-DD の形式で入力してください
watchlist-dates-wrong = 終了日が開始日より前になっています
watchlist-number-wrong = 整数を入力してください
watchlist-notes = メモ
watchlist-notes-hint = 覚えておきたいこと
watchlist-page-hint = ページのアドレスまたは slug
watchlist-page-wrong = Nautiljon の作品ページのアドレス、または slug（some+anime）を貼り付けてください。
watchlist-notes-wrong = メモが長すぎます
watchlist-duplicate = { $title } は、これらの ID のいずれかで既にマイリストに登録されています
watchlist-export = マイリストをエクスポート
watchlist-format-csv = CSV（表計算ソフト）
watchlist-format-json = JSON
watchlist-format-sqlite = SQLite データベース
watchlist-format-mal = XML (MyAnimeList)
watchlist-format-anilist = AniList のリスト
watchlist-import = インポート
watchlist-formats-open = ファイル形式（例付き）
watchlist-formats-title = ファイル形式
watchlist-formats-detail = Teto が読み込めるファイルごとの例です。ステータス: watching, rewatching, completed, on_hold, dropped, planned のいずれか。日付: YYYY-MM-DD。評価: 1 から 100。
watchlist-formats-csv = 表計算ソフト用の Teto のエクスポートです。1行目は列名で、順番は問いません。「title」と「status」だけが必須です。
watchlist-formats-json = Teto 独自のエクスポートです。各アニメに必要なのは「title」と「status」だけです。
watchlist-formats-mal = MyAnimeList が書き出し、読み込むファイルです（.xml または .xml.gz）。ステータスは Watching、Completed、On-Hold、Dropped、Plan to Watch で、評価は 1 から 10 です。Teto が書き出す場合、他サービスの ID は含まれず、MyAnimeList は MyAnimeList ID を持つアニメだけを認識します。
watchlist-formats-anilist = AniList の API が MediaListCollection クエリに返す内容です。Teto はこれを読み込みますが、書き込みはしません。
watchlist-formats-sqlite = Teto のデータベース（.db）としてのエクスポートです。テキストファイルではありません。この SQL で作成されます。
watchlist-formats-copy = 例をコピー
watchlist-import-title = リストをインポート
watchlist-import-detail = { $format } · { $count ->
   *[other] ファイル内の作品 { $count } 件
}
watchlist-import-reading = ファイルを読み込んでいます…
watchlist-import-writing = インポートしています…
watchlist-import-counts = 新規: { $new } · 異なる: { $differ } · 既に存在: { $same } · 読み取れない: { $refused }
watchlist-import-differ = マイリストと異なる項目（{ $count }）
watchlist-import-differ-note = チェックしない限り、既存の項目は残ります。
watchlist-import-replace = { $title } を置き換え
watchlist-import-replace-all = すべて置き換え
watchlist-import-keep-all = すべて残す
watchlist-import-mine = マイリスト: { $values }
watchlist-import-theirs = ファイル: { $values }
watchlist-import-new = 新規（{ $count }）
watchlist-import-refused = 読み取れない（{ $count }）
watchlist-import-failures = インポートされない（{ $count }）
watchlist-import-apply = { $count ->
    [0] インポートするものはありません
   *[other] 作品 { $count } 件をインポート
}
watchlist-import-done = 追加: { $added } · 置き換え: { $replaced } · 変更なし: { $skipped } · 失敗: { $failed }
watchlist-import-failed = 何もインポートされませんでした: { $reason }
watchlist-import-file = ファイルを読み込めませんでした: { $reason }
watchlist-import-large = ファイルが大きすぎます
watchlist-import-unknown = Teto が読み込めないリストです。読み込めるのは Teto 自身のエクスポート、MyAnimeList の XML、AniList API の応答です。
watchlist-import-broken = この { $format } ファイルは壊れています: { $reason }
watchlist-import-new-version = このファイルは、より新しいバージョンの Teto で作成されています
watchlist-import-manga = これはマンガのリストです
watchlist-import-status = 不明な状態: { $status }
watchlist-import-value = 読み取れない値: { $column }

# the rows a report leaves out
report-more = { $count ->
   *[other] ほか { $count } 件
}

# the report of a sync
sync-title = 最終同期
sync-title-uploads = 各サービスへの送信
sync-detail = リストをこのコンピュータに読み込みました。サービスへは何も送信していません。
sync-detail-ahead = リストをこのコンピュータに読み込みました。このコンピュータのほうがサービスより多くの情報を持っています。送信するかどうかは選べます。
sync-detail-sent = リストをこのコンピュータに読み込みました。サービスへ送信した内容を、ここに表示しています。
sync-detail-uploads = このコンピュータが起動後にリストへ送信した内容と、送信できなかった内容です。
sync-detail-one = Teto を開いてから、このサービスから読み込まれた内容と、このサービスへ送信された内容です。
sync-detail-one-ahead = あなたのリストには、このサービスより多くの項目があります。送信は、あなたが選んだ場合だけ行われます。
sync-nothing-sent = 何も送信されていません。
sync-send = { $count ->
   *[other] 作品 { $count } 件を送信
}
sync-ahead = { $service } へ送信（{ $count }）
sync-ahead-new = 追加されます: { $stand }
sync-ahead-gone = そちらでは削除済み。再び追加されます: { $stand }
sync-sent = 送信済み（{ $count }）
sync-queued = 待機中（{ $count }）
sync-aside = そちらのまま残す（{ $count }）
sync-aside-kept = そちらでは異なっていますが、置き換えていません: { $fields }。そのサイトで変更してください。
sync-aside-no-place = このサイトは、最初のエピソードからの作品のみ受け付けます。
sync-aside-unnamed = そちらでは、どの作品かわかりません。マイリストの項目に、ID またはアドレスを追加してください。
sync-unsent = 未送信（{ $count }）
sync-removal-waiting = あちらで削除される予定です。
sync-removal-stopped = あちらでは削除されませんでした。{ $reason } サービス側のサイトからも削除できます。
sync-waiting = { $count ->
   *[other] 作品 { $count } 件が送信待ちです
}
sync-paused-user = 一時停止しています。再開するまで何も送信されません。
sync-paused = 一時停止中: { $reason } 再開するまで何も送信されません。
sync-sending = { $title } を送信中
sync-hold-pace = { $count ->
   *[other] 次の作品は約 { $count } 分後に送信されます。作品の間は、このサイトへのアクセスを控えます。
}
sync-hold-hourly = { $count ->
   *[other] 次の作品は約 { $count } 分後に送信されます。このサイトへの 1 時間分の送信上限に達しました。
}
sync-hold-retry = { $count ->
   *[other] 約 { $count } 分後に再試行されます。
}
sync-hold-base = オフラインのアニメデータベースを待っています。作品同士を見分けるために必要です。
sync-left-moment = あと約 1 分
sync-left-minutes = { $count ->
   *[other] あと約 { $count } 分
}
sync-left-hours = { $count ->
   *[other] あと約 { $count } 時間
}
sync-pause = 一時停止
sync-resume = 再開
sync-clear = クリア
sync-skip = スキップ
sync-skip-detail = { $title } を除外して、ほかの作品の処理を続けます
sync-control = { $action }: { $service }
sync-skipped-paused = このサービスは一時停止中のため、読み込まれませんでした。
sync-skipped-recent = 数分前に読み込みました。このサイトには、しばらく再度のリクエストは行いません。
sync-unrecognized = 認識されない（{ $count }）
sync-unrecognized-hint = これらのページがどの作品か確実にはわからないため、そのままにしてあります。紐付けるには、マイリストの項目に、その作品のページのアドレスを入力してください。
sync-problem-length = マイリストは { $here } エピソード、このサービスは { $there } エピソードと数えています。同じ作品か確認してください。
sync-problem-refused = サービスがリクエストを拒否しました（HTTP { $code }）。
sync-problem-differs = サービスは送信した内容とは異なる応答を返しました: { $fields }。そのサイトで確認してください。
upload-problem-sign-in = 設定の「アニメ追跡サービス」で、もう一度サインインしてください。
upload-problem-refused = サービスがリクエストを拒否しました。
upload-problem-unmatched = このサービスでどの作品かを確実に示すものはありません。
upload-problem-unknown = サービスがこの作品を認識していません。
upload-problem-busy = サービスからリクエストの頻度を下げるよう求められました。
upload-problem-down = サービスが正常に応答していません。後でもう一度お試しください。
upload-problem-offline = サービスに接続できません。
upload-problem-length = マイリストとサービスで、エピソード数が一致しません。
upload-problem-other-anime = この項目の ID は、2 つの異なる作品のものです。マイリストで修正してください。
upload-problem-differs = サービスは送信した内容を保持しませんでした。そのサイトで確認してください。
upload-problem-challenge = サイトがロボットではないことの確認を求めています。再開する前に、ブラウザでサイトを開いてください。
upload-problem-unidentified = そのページは確実には特定できません。マイリストの項目にそのページのアドレスを入力してから、もう一度お試しください。
upload-problem-partial = サイトはこのリストの一部しか表示しておらず、全体は長すぎて読み取れません。
upload-problem-stale = 同じ時期に、そちらで内容が変更されました。
upload-problem-elsewhere = そちらでは、「視聴予定」など別のリストに入っています。サイトで移動してください。
upload-problem-skipped = スキップしました。次に変更されたとき、再び送信されます。
sync-read = { $count ->
   *[other] 作品 { $count } 件を読み込みました
}
sync-read-same = { $count ->
   *[other] 作品 { $count } 件を読み込みました。変更はありません
}
sync-failed = このリストを読み込めませんでした: { $reason }
sync-added = 追加（{ $count }）
sync-updated = 更新（{ $count }）
sync-kept = そちらでは異なるが、そのまま残す（{ $count }）
sync-refused = 取り込まれない（{ $count }）
sync-left-out = { $count ->
   *[other] ここで削除した作品 { $count } 件は除外されました
}
sync-dates = 日付
sync-rewatches = 再視聴
