//! The icon in the system tray: what is being watched, and the way back to the window once it is
//! closed.

#[cfg(any(target_os = "macos", windows))]
mod native;
#[cfg(target_os = "linux")]
mod sni;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
mod unsupported;

use gpui::{App, AppContext as _, Context, Entity, Global, SharedString, Task};
use i18n::t;
use state::{Hub, Outcome, Toasts};
use tokio::sync::mpsc::{self, UnboundedReceiver};

#[cfg(any(target_os = "macos", windows))]
use native::Icon;
#[cfg(target_os = "linux")]
use sni::Icon;
#[cfg(not(any(target_os = "macos", target_os = "linux", windows)))]
use unsupported::Icon;

/// How the app names itself in the tray.
const APP: &str = "Teto";
/// The longest caption, in characters. Windows cuts a tooltip at 127.
const CAPTION: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Show,
    /// Show the window when it is hidden or minimized and hide it when it is visible.
    Window,
    Quit,
}

/// What the icon says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub caption: String,
    pub show: SharedString,
    pub quit: SharedString,
}

struct Installed {
    _tray: Entity<Tray>,
}

impl Global for Installed {}

/// Sets up the tray icon and its menu. Returns whether Teto may keep running once its
/// window closes, which it only does when the desktop has a tray to bring it back from.
pub fn install(
    show: impl Fn(&mut App) + 'static,
    toggle: impl Fn(&mut App) + 'static,
    cx: &mut App,
) -> bool {
    let (sender, receiver) = mpsc::unbounded_channel();
    let Some(icon) = Icon::new(sender) else {
        return false;
    };
    let tray = cx.new(|cx| Tray::new(icon, receiver, show, toggle, cx));
    cx.set_global(Installed { _tray: tray });
    Icon::hosted()
}

pub struct Tray {
    icon: Icon,
    shown: Shown,
    /// Whether the icon is in the tray now, which `place` compares against the setting.
    placed: bool,
    _events: Task<()>,
}

impl Tray {
    fn new(
        mut icon: Icon,
        mut receiver: UnboundedReceiver<Event>,
        show: impl Fn(&mut App) + 'static,
        toggle: impl Fn(&mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> Self {
        let _events = cx.spawn(async move |this, cx| {
            while let Some(event) = receiver.recv().await {
                if this.upgrade().is_none() {
                    break;
                }
                cx.update(|cx| match event {
                    Event::Show => show(cx),
                    Event::Window => toggle(cx),
                    Event::Quit => cx.quit(),
                });
            }
        });
        let teto = Hub::global(cx).teto.clone();
        cx.observe(&teto, |this, _, cx| this.publish(cx)).detach();
        // The language may change there too.
        let settings = Hub::global(cx).settings.clone();
        cx.observe(&settings, |this, _, cx| {
            this.place(cx);
            this.publish(cx);
        })
        .detach();

        let shown = shown(cx);
        icon.show(&shown);
        let mut tray = Self {
            icon,
            shown,
            placed: false,
            _events,
        };
        tray.place(cx);
        tray
    }

    /// Puts the icon in the tray, or takes it out, following `tray_icon` alone. An icon that cannot
    /// be placed turns `tray_icon` off and says so.
    fn place(&mut self, cx: &mut Context<Self>) {
        let placed = Hub::global(cx).settings.read(cx).tray_icon();
        if placed == self.placed {
            return;
        }
        if let Err(error) = self.icon.place(placed) {
            log::warn!("tray: cannot place the tray icon: {error:#}");
            if placed {
                Toasts::show(Outcome::Failed, "toast-tray-unavailable", cx);
                let settings = Hub::global(cx).settings.clone();
                settings.update(cx, |settings, cx| settings.set_tray_icon(false, cx));
                return;
            }
        }
        self.placed = placed;
    }

    fn publish(&mut self, cx: &mut Context<Self>) {
        let shown = shown(cx);
        if shown != self.shown {
            self.icon.show(&shown);
            self.shown = shown;
        }
    }
}

/// What is being watched, by the title of its anime and its episode.
fn shown(cx: &App) -> Shown {
    let caption = match Hub::global(cx).teto.read(cx).now_watching() {
        None => t!("tray-idle").to_string(),
        Some(seen) => {
            let now = &seen.now;
            let title = clip(
                now.resolved_title.as_deref().unwrap_or(&now.series),
                CAPTION,
            );
            match now.is_movie {
                true => title,
                false => {
                    let episode = now.local_episode.unwrap_or(now.episode);
                    t!("tray-watching", title = title.as_str(), episode = episode).to_string()
                }
            }
        }
    };
    Shown {
        caption,
        show: t!("tray-show"),
        quit: t!("app-quit"),
    }
}

/// `text` in at most `limit` characters, with an ellipsis when it is cut.
fn clip(text: &str, limit: usize) -> String {
    if text.chars().count() <= limit {
        return text.to_owned();
    }
    let kept: String = text.chars().take(limit.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_title_is_cut_on_a_character() {
        assert_eq!(clip("Épisode", 7), "Épisode");
        assert_eq!(clip("Épi sode", 5), "Épi…");
    }
}
