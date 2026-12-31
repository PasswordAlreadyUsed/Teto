toast-file-dialog-failed = 无法打开文件对话框
toast-background-image-failed = 无法将该图片设为背景

# trouble
trouble-retry = 重试
toast-settings-broken = 请修正 settings.toml 的第 { $name } 行以保存更改
toast-tray-unavailable = 没有可放置图标的系统托盘
toast-link-copied = 链接已复制
toast-keybind-taken = { $name } 不再使用该快捷键
toast-teto-jellyfin-saved = Jellyfin 设置已保存。检测已更新。
toast-teto-validate-ok = 已以 { $name } 连接。
toast-teto-validate-failed = 验证失败。
toast-detection-save-failed = 无法保存更正。
toast-teto-secret-saved = 已保存到保险库。
toast-teto-disconnected = 已断开连接。
toast-teto-secret-kept = 未输入任何内容，保留已保存的值。
toast-teto-signin-opened = 请在浏览器中完成登录。
toast-teto-signin-failed = 登录失败。
toast-site-saved = 已保存 { $name }
toast-site-removed = 已移除 { $name }
toast-site-save-failed = 无法保存你的追踪网站。
toast-theme-delete-failed = 无法删除 { $name }
toast-example-copied = 示例已复制
toast-settings-save-failed = 设置无法保存
toast-settings-overwritten = settings.toml 已在磁盘上被修改，因此你的上一次更改未保存

toast-sample-plain = 活动已创建
toast-sample-done = 已保存到你的收藏库
toast-sample-info = 请在活动开始前 10 分钟到场。
toast-sample-warning = 你的会话将在五分钟后结束
toast-sample-failed = 无法连接到服务器
toast-sample-loading = 正在上传你的列表
toast-sample-event = 活动已创建
toast-sample-event-detail = 12月3日星期日 上午 9:00
toast-sample-delete = 已删除 { $name }
toast-sample-undo = 撤销
toast-sample-cancel = 取消
toast-sample-undone = 已撤销
toast-sample-queued = { $name } 已添加到你的列表
toast-sample-long = 这条通知比其他通知长得多，因此文字需要换到第二行甚至第三行，同时不能把关闭按钮挤出卡片
toast-sample-saving = 正在保存 { $name }
toast-sample-saved = 已保存 { $name }
toast-sample-save-failed = { $name } 无法保存
toast-sample-save-failed-detail = 服务器返回了 503 Service Unavailable
toast-sample-lasting = 此通知会一直保留，直到你关闭它
toast-sample-burst = 第 { $name } 条通知
toast-watchlist-failed = 无法更改你的列表
toast-watchlist-added = 已将 { $name } 添加到你的列表
toast-watchlist-added-unknown = 已按你输入的内容添加 { $name }：未识别该动画。请输入 ID，以便发送到你的服务
toast-watchlist-completed = { $name } 已在你的列表中：你输入的内容已添加到其中
toast-watchlist-known = { $name } 已在你的列表中。未作任何更改
toast-removal-done = 已移除 { $name }
toast-removal-stopped = 未移除 { $name }
toast-watchlist-exported =
    { $count ->
       *[other] 已导出 { $count } 部动画
    }
toast-sync-running = 正在读取你的 { $name } 列表
toast-sync-done =
    { $count ->
       *[other] 列表已同步，{ $count } 部动画已更改
    }
toast-sync-ahead =
    { $count ->
       *[other] { $count } 部动画可以发送到你的服务
    }
toast-upload-done =
    { $count ->
        [0] 你的服务已包含全部内容
       *[other] 已发送 { $count } 部动画
    }
toast-upload-troubled =
    { $count ->
       *[other] { $count } 部动画未发送
    }
toast-upload-stopped = { $name } 未发送
toast-secrets-locked = 系统钥匙串未能打开，因此无法读取已保存的账号。请解锁后重新启动 Teto。
toast-token-ends = 你的 { $name } 访问令牌即将到期。请新建一个，然后粘贴到设置的服务页中。
toast-upload-sign-in = 请重新登录 { $name }，以继续发送你的观看记录
toast-upload-paused = 发送到 { $name } 已暂停
toast-upload-accounts = 打开账号
toast-sync-same = 你的列表已是最新
toast-sync-troubled = 同步未完全完成
toast-sync-nothing = 连接一个追踪服务即可同步你的列表
toast-resume-failed = 无法在你上次观看的位置打开该集
toast-watchlist-lost = 未找到你的列表，因此已创建一个空列表。同步即可从你的服务中重新填充。
toast-sync-details = 详情
toast-mpv-added = 已添加该行。请重启 mpv 以使其生效
toast-mpv-on = mpv 已设置完毕。如果它当时已打开，请将其重启
toast-mpv-set = mpv 的配置中已有此选项，但已关闭或仅适用于某个配置文件。已保持原样
toast-mpv-failed = 无法读取或更改 mpv 的配置
toast-players-saved = 媒体播放器已保存

# discord
toast-discord-application-saved = Application ID 已保存
toast-discord-application-removed = Application ID 已移除。状态将显示在 Teto 的应用下
