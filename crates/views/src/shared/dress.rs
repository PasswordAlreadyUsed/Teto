use gpui::{Context, Entity};
use state::{AppSettings, Hub, Reloaded};
use ui::{Theme, ThemeKind};

/// Fades the window into the theme the settings name whenever they name another.
pub(crate) struct Dress {
    settings: Entity<AppSettings>,
    /// The kind last put on, since the theme itself does not carry it.
    worn: Option<ThemeKind>,
}

impl Dress {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let settings = Hub::global(cx).settings.clone();
        cx.observe(&settings, |this, _, cx| this.follow(cx))
            .detach();
        // A reload can change what the theme is built from without changing its kind.
        cx.subscribe(&settings, |this, _, _: &Reloaded, cx| {
            this.worn = None;
            this.follow(cx);
        })
        .detach();
        let mut dress = Self {
            settings,
            worn: None,
        };
        dress.follow(cx);
        dress
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.read(cx);
        let look = settings.look();
        if self.worn == Some(look.kind) {
            return;
        }
        self.worn = Some(look.kind);
        let overrides = settings.theme_overrides();
        Theme::fade(look, &overrides, cx);
    }
}
