members-title = 成员

# home page
home-detection = 检测
home-detection-empty = 尚未检测到任何内容。在 Jellyfin、媒体播放器或某个追踪网站上开始观看动画，它就会显示在这里。
home-history = 本次启动后观看的内容
home-watched-episode = 第 { $episode } 集 · { $source }
home-watched-season = 第 { $season } 季，第 { $episode } 集 · { $source }
home-detection-heading = { $series } — 第 { $season } 季，第 { $episode } 集
home-detection-heading-movie = { $series }
home-detection-source = 来源
home-detection-state = 状态
home-detection-state-unknown = 页面已打开，播放状态未知
home-detection-state-silent = 页面已打开，没有声音
home-detection-state-playing = 播放中
home-detection-state-paused = 已暂停
home-detection-state-stopped = 已停止
home-detection-kind = 类型
home-detection-kind-episode = 剧集
home-detection-kind-movie = 电影
home-detection-progress = 进度
home-detection-percent = { $percent }%
home-detection-counted = 计为已看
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
home-detection-poster = { $site } 上 { $title } 的海报
home-detection-open = 打开 { $title } 在 { $site } 上的页面
home-detection-correct = 手动更正
home-detection-fix-title = 更正检测结果
home-detection-fix-detail = 选择正确的动画，或输入其 ID。更正会被保存，并应用于此动画之后的检测。
home-detection-fix-search = 搜索动画
home-detection-fix-search-hint = 正确动画的标题
home-detection-fix-no-results = 找不到此标题对应的动画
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
home-detection-fix-nautiljon = Nautiljon 页面
home-detection-fix-nautiljon-hint = 页面地址或标识
home-detection-fix-nautiljon-note = 留空时，将根据动画的标题搜索页面。
home-detection-fix-invalid = ID 只能是数字。
home-detection-fix-empty = 请选择一部动画，或至少输入一个 ID 或一个 Nautiljon 页面。
home-detection-fix-save = 保存更正
home-recently-added = 最近添加

# quick search
powerbar-title = 快速搜索
powerbar-open = 打开

# search page
search-placeholder = 你在找哪部动画？
search-submit = 搜索
search-hint = 输入标题以查找列表中的动画，或添加新动画。
search-running = 搜索中…
search-list-only = 列表中没有内容。动画数据库尚未准备好。
search-listed = 在列表中
search-known = 不在列表中
search-add = 添加
search-no-matches = 未找到动画
search-results = 结果

# player bar
player-position = 位置

# the anime list kept on this computer
watchlist-empty = 你的列表是空的。添加动画，或观看一部：剧集被计为已看后，它会自动加入列表。
watchlist-not-loaded = 无法加载你的列表。
watchlist-add = 添加动画
watchlist-add-title = 添加动画
watchlist-edit = 编辑
watchlist-edit-title = 编辑动画
watchlist-remove = 从我的列表中移除
watchlist-remove-title = 从我的列表中移除
watchlist-remove-detail = 从你的列表中移除“{ $name }”？其中的集数、评分和日期将在此处丢失。你在各服务上的记录会保留。
watchlist-remove-detail-services = 从你的列表中移除“{ $name }”？其中的集数、评分和日期将在此处丢失。除非你勾选这些服务，否则它在各服务上的记录会保留。
watchlist-remove-from = 也从 { $service } 中移除
watchlist-remove-from-note = 在服务上这是永久性的：那里的集数、评分、日期和备注都会被删除，应用无法恢复。
watchlist-remove-confirm = 移除
watchlist-next = 再标记一集为已看
watchlist-voices = 显示声优
home-anime = 我的动画
home-anime-empty = 你的列表中还没有动画
anime-last-viewed = 最近观看于 { $date }
anime-not-viewed = 尚未观看
resume-episode = 播放第 { $episode } 集（{ $source }）
resume-film = 继续观看电影（{ $source }）
anime-studio = 制作公司
anime-tag = 类型
anime-sort-viewed = 最近观看
anime-sort-title = 标题
anime-sort-progress = 进度
anime-sort-score = 评分
anime-sort-count = 动画数量
anime-open-on = 在 { $site } 上打开
anime-reading = 正在读取你的列表…
anime-none-watched = 你观看的动画会显示在这里
anime-no-details = 动画数据库中没有关于你列表中这些动画的信息
voices-title = 声优
voices-row = { $name }，{ $characters }
voices-idle = 观看一部动画，即可查看其声优
voices-language = 配音语言
voices-original = { $language }（原版）
voices-missing = 没有你所观看语言（{ $language }）的已知配音演员。这些是原版配音。
voices-none = 该动画没有此语言已知的声优
voices-failed = AniList 没有响应
voices-source = 在 { $site } 上查看其页面
voices-more = 更多
watchlist-row = { $title }，{ $status }，{ $progress }
watchlist-status = 状态
watchlist-status-all = 全部
watchlist-status-watching = 在看
watchlist-status-rewatching = 重看
watchlist-status-completed = 已看完
watchlist-status-on-hold = 搁置
watchlist-status-dropped = 弃番
watchlist-status-planned = 计划观看
watchlist-title-hint = 动画标题
watchlist-title-wrong = 请为动画填写标题
watchlist-nameless = 请输入标题、MyAnimeList 或 AniList 的 ID，或 Nautiljon 页面
watchlist-untitled = 未识别该动画。输入其标题即可仍然添加
watchlist-two-anime = 这两个 ID 属于不同的动画
watchlist-id-wrong = 请输入其编号，或粘贴该服务上页面的地址
watchlist-mal-hint = 编号或页面地址
watchlist-anilist-hint = 编号或页面地址
watchlist-progress = 已看集数
watchlist-progress-hint = 0
watchlist-progress-wrong = 超过了动画的总集数
watchlist-total = 总集数
watchlist-total-hint = 未知
watchlist-score = 评分
watchlist-score-hint = 满分 10
watchlist-score-wrong = 评分须在 0.1 到 10 之间
watchlist-started = 开始日期
watchlist-added-on = 添加日期
watchlist-begun = 开始
watchlist-finished = 完成日期
watchlist-date-hint = YYYY-MM-DD
watchlist-date-wrong = 日期请写作 YYYY-MM-DD
watchlist-dates-wrong = 结束日期早于开始日期
watchlist-number-wrong = 请输入整数
watchlist-notes = 备注
watchlist-notes-hint = 任何你想记住的内容
watchlist-page-hint = 页面地址或 slug
watchlist-page-wrong = 请粘贴该动画在 Nautiljon 上的页面地址，或其 slug（some+anime）。
watchlist-notes-wrong = 备注太长了
watchlist-duplicate = { $title } 已在你的列表中，且使用了其中某个 ID
watchlist-export = 导出我的列表
watchlist-format-csv = CSV（表格）
watchlist-format-json = JSON
watchlist-format-sqlite = SQLite 数据库
watchlist-format-mal = XML（MyAnimeList）
watchlist-format-anilist = AniList 列表
watchlist-import = 导入
watchlist-formats-open = 文件格式（附示例）
watchlist-formats-title = 文件格式
watchlist-formats-detail = Teto 可读取的每种文件的示例。状态：watching、rewatching、completed、on_hold、dropped 或 planned。日期：YYYY-MM-DD。评分：1 到 100。
watchlist-formats-csv = Teto 导出的表格文件。第一行为列名，顺序不限。只有“title”和“status”是必需的。
watchlist-formats-json = Teto 自有的导出格式。每部动画只需要“title”和“status”。
watchlist-formats-mal = MyAnimeList 导出和导入的文件，.xml 或 .xml.gz。其状态为 Watching、Completed、On-Hold、Dropped 和 Plan to Watch，评分从 1 到 10。由 Teto 导出时会省略其他服务的 ID，而 MyAnimeList 只识别带有 MyAnimeList ID 的动画。
watchlist-formats-anilist = AniList API 对 MediaListCollection 查询的响应。Teto 只读取，不写入。
watchlist-formats-sqlite = Teto 导出的数据库（.db）。它不是文本文件：此 SQL 用于创建它。
watchlist-formats-copy = 复制示例
watchlist-import-title = 导入列表
watchlist-import-detail = { $format } · 文件中有 { $count ->
   *[other] { $count } 部动画
}
watchlist-import-reading = 正在读取文件…
watchlist-import-writing = 正在导入…
watchlist-import-counts = 新增：{ $new } · 不同：{ $differ } · 已存在：{ $same } · 无法读取：{ $refused }
watchlist-import-differ = 与你的列表不同（{ $count }）
watchlist-import-differ-note = 除非你勾选，否则保留你的记录。
watchlist-import-replace = 替换 { $title }
watchlist-import-replace-all = 全部替换
watchlist-import-keep-all = 全部保留我的
watchlist-import-mine = 你的列表：{ $values }
watchlist-import-theirs = 文件：{ $values }
watchlist-import-new = 新增（{ $count }）
watchlist-import-refused = 无法读取（{ $count }）
watchlist-import-failures = 未导入（{ $count }）
watchlist-import-apply = { $count ->
    [0] 没有可导入的内容
   *[other] 导入 { $count } 部动画
}
watchlist-import-done = 已添加：{ $added } · 已替换：{ $replaced } · 保持原样：{ $skipped } · 失败：{ $failed }
watchlist-import-failed = 未导入任何内容：{ $reason }
watchlist-import-file = 无法读取文件：{ $reason }
watchlist-import-large = 文件太大
watchlist-import-unknown = 这不是 Teto 能读取的列表。它只能读取自己的导出文件、MyAnimeList 的 XML 和 AniList API 的响应。
watchlist-import-broken = 此 { $format } 文件已损坏：{ $reason }
watchlist-import-new-version = 此文件来自更新版本的 Teto
watchlist-import-manga = 这是一份漫画列表
watchlist-import-status = 未知状态：{ $status }
watchlist-import-value = 无法读取的值：{ $column }

# the rows a report leaves out
report-more =
    { $count ->
       *[other] 以及另外 { $count } 项
    }

# the report of a sync
sync-title = 上次同步
sync-title-uploads = 已发送到你的服务
sync-detail = 你的列表已读入此电脑。没有任何内容发送到服务。
sync-detail-ahead = 你的列表已读入此电脑，此电脑上的内容比服务上的更多。只有在你选择时才会发送。
sync-detail-sent = 你的列表已读入此电脑。已发送到服务的内容列在此处。
sync-detail-uploads = 自打开以来，此电脑发送到你列表的内容，以及未能发送的内容。
sync-detail-one = 自打开 Teto 以来，从此服务读取并发送给它的内容。
sync-detail-one-ahead = 你的列表比此服务的多。只有在你选择时才会发送。
sync-nothing-sent = 没有发送任何内容。
sync-send =
    { $count ->
       *[other] 发送 { $count } 部动画
    }
sync-ahead = 待发送到 { $service }（{ $count }）
sync-ahead-new = 将会添加：{ $stand }
sync-ahead-gone = 服务上已移除。将会重新添加：{ $stand }
sync-sent = 已发送（{ $count }）
sync-queued = 等待中（{ $count }）
sync-aside = 保留服务上的原样（{ $count }）
sync-aside-kept = 服务上的内容不同，未被替换：{ $fields }。请在其网站上修改。
sync-aside-no-place = 该服务只接受从第一集开始的动画。
sync-aside-unnamed = 服务上没有说明这是哪部动画。请在“我的列表”的条目中添加它的 ID 或地址。
sync-unsent = 未发送（{ $count }）
sync-removal-waiting = 将在那边移除。
sync-removal-stopped = 那边未移除。{ $reason } 你也可以到其网站上移除。
sync-waiting =
    { $count ->
       *[other] { $count } 部动画等待发送
    }
sync-paused-user = 你已暂停。恢复之前不会发送任何内容。
sync-paused = 已暂停：{ $reason } 恢复之前不会发送任何内容。
sync-sending = 正在发送 { $title }
sync-hold-pace =
    { $count ->
       *[other] 下一部约 { $count } 分钟后发出：两部动画之间会让该网站暂停。
    }
sync-hold-hourly =
    { $count ->
       *[other] 下一部约 { $count } 分钟后发出：一小时内已发送到该网站的动画数量已达上限。
    }
sync-hold-retry =
    { $count ->
       *[other] 约 { $count } 分钟后重试。
    }
sync-hold-base = 正在等待离线动画数据库，它用于区分不同的动画。
sync-left-moment = 约剩 1 分钟
sync-left-minutes =
    { $count ->
       *[other] 约剩 { $count } 分钟
    }
sync-left-hours =
    { $count ->
       *[other] 约剩 { $count } 小时
    }
sync-pause = 暂停
sync-resume = 继续
sync-clear = 清除
sync-skip = 跳过
sync-skip-detail = 跳过 { $title }，继续处理其他动画
sync-control = { $action }：{ $service }
sync-skipped-paused = 未读取，因为此服务已暂停。
sync-skipped-recent = 几分钟前刚读取过。不会这么快再次请求该网站。
sync-unrecognized = 无法识别（{ $count }）
sync-unrecognized-hint = 无法确定这些页面对应的动画，因此未作处理。要关联其中一个，请在“我的列表”的条目中提供其页面地址。
sync-problem-length = 你的列表记录了 { $here } 集，而此服务记录了 { $there } 集。请确认是同一部动画。
sync-problem-refused = 服务拒绝了该请求（HTTP { $code }）。
sync-problem-differs = 服务返回的内容与发送的不一致：{ $fields }。请在其网站上检查。
upload-problem-sign-in = 请在“设置”的“动画追踪服务”中重新登录。
upload-problem-refused = 服务拒绝了该请求。
upload-problem-unmatched = 没有任何信息能确定它在此服务上对应哪部动画。
upload-problem-unknown = 服务不认识这部动画。
upload-problem-busy = 服务要求降低请求频率。
upload-problem-down = 服务未正常响应。请稍后再试。
upload-problem-offline = 无法连接到服务。
upload-problem-length = 你的列表与服务记录的集数不一致。
upload-problem-other-anime = 此条目的 ID 属于两部不同的动画。请在“我的列表”中更正。
upload-problem-differs = 服务没有保存所发送的内容。请在其网站上检查。
upload-problem-challenge = 该网站要求证明你不是机器人。请在恢复前用浏览器打开它。
upload-problem-unidentified = 无法确定其页面对应哪部动画。请在“我的列表”的条目中提供其页面地址，然后重试。
upload-problem-partial = 该网站只显示此列表的一部分，内容太长无法完整读取。
upload-problem-stale = 同一时间那边发生了变化。
upload-problem-elsewhere = 它在服务上的另一个列表中，例如待看列表。请在网站上将其移动。
upload-problem-skipped = 你跳过了它。下次它有变化时会再次发送。
sync-read =
    { $count ->
       *[other] 已读取 { $count } 部动画
    }
sync-read-same =
    { $count ->
       *[other] 已读取 { $count } 部动画，无需更改
    }
sync-failed = 无法读取此列表：{ $reason }
sync-added = 已添加（{ $count }）
sync-updated = 已更新（{ $count }）
sync-kept = 服务上的内容不同，保留此处的（{ $count }）
sync-refused = 未接受（{ $count }）
sync-left-out =
    { $count ->
       *[other] 你在此处移除的 { $count } 部动画已被跳过
    }
sync-dates = 日期
sync-rewatches = 重看
