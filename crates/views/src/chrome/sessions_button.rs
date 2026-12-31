use gpui::prelude::*;
use gpui::{Context, Entity, Window};
use state::{Hub, Together};
use ui::{ActiveTheme as _, Picker, Popovers};

use crate::chrome::together;

/// The key of the button's popover among the popovers it belongs to.
const KEY: &str = "sessions";

/// The player bar's button for watching together: opening or joining a session, and, once one is
/// on, its people, its link and the way to stop it.
pub(crate) struct SessionsButton {
    together: Entity<Together>,
    popovers: Popovers,
}

impl SessionsButton {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let together = Hub::global(cx).together.clone();
        cx.observe(&together, |_, _, cx| cx.notify()).detach();
        Self {
            together,
            popovers: Popovers::default(),
        }
    }
}

impl Render for SessionsButton {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *cx.theme();
        // an accent dot over the icon says a session is on
        let watching = self.together.read(cx).party().is_some();
        Picker::icon(KEY, &self.popovers, together::ICON)
            .tooltip_above(together::TITLE)
            .tint(match watching {
                true => theme.foreground,
                false => theme.muted_foreground,
            })
            .when(watching, |picker| picker.status(theme.primary))
            .width(Picker::WIDE)
            .items(together::menu_items(&self.together, cx))
    }
}
