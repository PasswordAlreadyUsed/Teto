toast-file-dialog-failed = پنجره انتخاب فایل باز نشد
toast-background-image-failed = این تصویر به‌عنوان پس‌زمینه نمایش داده نشد

# trouble
trouble-retry = دوباره تلاش کنید
toast-settings-broken = برای ذخیره تغییرات، خط { $name } از settings.toml را اصلاح کنید
toast-tray-unavailable = سینی سیستمی برای قرار دادن آیکن وجود ندارد
toast-link-copied = پیوند کپی شد
toast-keybind-taken = { $name } دیگر آن میانبر را ندارد
toast-teto-jellyfin-saved = تنظیمات Jellyfin ذخیره شد. تشخیص به‌روز شد.
toast-teto-validate-ok = به‌عنوان { $name } متصل شد.
toast-teto-validate-failed = اعتبارسنجی ناموفق بود.
toast-detection-save-failed = اصلاح ذخیره نشد.
toast-teto-secret-saved = در گاوصندوق ذخیره شد.
toast-teto-disconnected = اتصال قطع شد.
toast-teto-secret-kept = چیزی تایپ نشده — مقدار ذخیره‌شده نگه داشته می‌شود.
toast-teto-signin-opened = ورود را در مرورگرتان کامل کنید.
toast-teto-signin-failed = ورود ناموفق بود.
toast-site-saved = { $name } ذخیره شد
toast-site-removed = { $name } حذف شد
toast-site-save-failed = سایت‌های پیگیری شما ذخیره نشدند.
toast-theme-delete-failed = نمی‌توان { $name } را حذف کرد
toast-example-copied = نمونه کپی شد
toast-settings-save-failed = تنظیمات ذخیره نشد
toast-settings-overwritten = settings.toml روی دیسک تغییر کرد، پس آخرین تغییر شما ذخیره نشد

toast-sample-plain = رویداد ساخته شد
toast-sample-done = به کتابخانه شما ذخیره شد
toast-sample-info = ۱۰ دقیقه پیش از رویداد برسید.
toast-sample-warning = جلسه شما تا پنج دقیقه دیگر به پایان می‌رسد
toast-sample-failed = به سرور دسترسی نیست
toast-sample-loading = در حال بارگذاری فهرست شما
toast-sample-event = رویداد ساخته شد
toast-sample-event-detail = یکشنبه، ۳ دسامبر، ساعت ۹:۰۰ صبح
toast-sample-delete = { $name } حذف شد
toast-sample-undo = واگرد
toast-sample-cancel = لغو
toast-sample-undone = برگردانده شد
toast-sample-queued = { $name } به فهرست شما اضافه شد
toast-sample-long = این اعلان خیلی بیشتر از بقیه حرف می‌زند، پس متن باید در خط دوم و شاید سوم هم ادامه پیدا کند، بدون اینکه دکمه بستن از کارت بیرون برود
toast-sample-saving = در حال ذخیره { $name }
toast-sample-saved = { $name } ذخیره شد
toast-sample-save-failed = { $name } ذخیره نشد
toast-sample-save-failed-detail = سرور پاسخ داد: 503 Service Unavailable
toast-sample-lasting = این یکی تا وقتی خودتان ببندید می‌ماند
toast-sample-burst = اعلان شماره { $name }
toast-watchlist-failed = فهرست شما تغییر نکرد
toast-watchlist-added = { $name } به فهرست شما اضافه شد
toast-watchlist-added-unknown = { $name } همان‌طور که نوشته بودید اضافه شد: انیمه شناسایی نشد. برای ارسال به سرویس‌های خود یک شناسه بدهید
toast-watchlist-completed = { $name } از قبل در فهرست شما بود: آنچه نوشته بودید به آن اضافه شد
toast-watchlist-known = { $name } از قبل در فهرست شما بود. چیزی تغییر نکرد
toast-removal-done = { $name } حذف شد
toast-removal-stopped = { $name } حذف نشد
toast-watchlist-exported =
    { $count ->
        [one] { $count } انیمه خروجی گرفته شد
       *[other] { $count } انیمه خروجی گرفته شد
    }
toast-sync-running = در حال خواندن فهرست { $name } شما
toast-sync-done =
    { $count ->
        [one] فهرست‌ها همگام شدند، { $count } انیمه تغییر کرد
       *[other] فهرست‌ها همگام شدند، { $count } انیمه تغییر کرد
    }
toast-sync-ahead =
    { $count ->
        [one] { $count } انیمه می‌تواند به سرویس‌های شما ارسال شود
       *[other] { $count } انیمه می‌تواند به سرویس‌های شما ارسال شود
    }
toast-upload-done =
    { $count ->
        [0] سرویس‌های شما از قبل همه‌چیز را داشتند
        [one] { $count } انیمه ارسال شد
       *[other] { $count } انیمه ارسال شد
    }
toast-upload-troubled =
    { $count ->
        [one] { $count } انیمه ارسال نشد
       *[other] { $count } انیمه ارسال نشد
    }
toast-upload-stopped = ارسال به { $name } انجام نشد
toast-secrets-locked = قفل کلیدهای سیستم شما باز نشد، بنابراین حساب‌های ذخیره‌شده خوانده نمی‌شوند. آن را باز کنید، سپس Teto را دوباره راه‌اندازی کنید.
toast-token-ends = توکن دسترسی { $name } به‌زودی منقضی می‌شود. یک توکن جدید بسازید، سپس آن را در تنظیمات، در بخش سرویس‌ها بچسبانید.
toast-upload-sign-in = دوباره به { $name } وارد شوید تا ارسال آنچه تماشا می‌کنید ادامه یابد
toast-upload-paused = ارسال به { $name } مکث شده است
toast-upload-accounts = باز کردن حساب‌ها
toast-sync-same = فهرست شما به‌روز است
toast-sync-troubled = همگام‌سازی کامل انجام نشد
toast-sync-nothing = برای همگام‌سازی فهرست، یک سرویس پیگیری متصل کنید
toast-resume-failed = قسمت در همان نقطه‌ای که رها کرده بودید باز نشد
toast-watchlist-lost = فهرست شما پیدا نشد، بنابراین یک فهرست خالی ساخته شد. برای پر کردن دوباره از سرویس‌هایتان، همگام‌سازی کنید.
toast-sync-details = جزئیات
toast-mpv-added = خط افزوده شد. برای استفاده، mpv را دوباره راه‌اندازی کنید
toast-mpv-on = mpv از قبل راه‌اندازی شده است. اگر باز بود، دوباره راه‌اندازی‌اش کنید
toast-mpv-set = پیکربندی mpv از قبل این گزینه را دارد، خاموش یا فقط برای یک پروفایل. همان‌طور که هست رها شد
toast-mpv-failed = پیکربندی mpv خوانده یا تغییر داده نشد
toast-players-saved = پخش‌کننده‌های رسانه ذخیره شدند

# discord
toast-discord-application-saved = شناسهٔ برنامه ذخیره شد
toast-discord-application-removed = شناسهٔ برنامه حذف شد. وضعیت زیر برنامهٔ Teto نمایش داده می‌شود
