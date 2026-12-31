use std::sync::Arc;

use anyhow::{Context as _, Result};
use tokio::sync::mpsc::UnboundedSender;
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

use super::{APP, Event, Shown};

const MENU_ON_CLICK: bool = cfg!(target_os = "macos");

/// The tray icon and its menu. The status item is built the first time it goes into the tray, so
/// an app started with the icon off never shows it, not even for a frame.
pub struct Icon {
    /// The app's logo the status item is built with.
    logo: tray_icon::Icon,
    menu: Menu,
    icon: Option<TrayIcon>,
    /// The last caption, for the tooltip of a status item built after it was shown.
    tooltip: String,
    caption: MenuItem,
    show: MenuItem,
    quit: MenuItem,
}

impl Icon {
    pub fn new(sender: UnboundedSender<Event>) -> Option<Self> {
        let logo = match logo() {
            Ok(logo) => logo,
            Err(error) => {
                log::warn!("tray: cannot build the tray icon: {error:#}");
                return None;
            }
        };
        let caption = MenuItem::with_id("caption", "", false, None);
        let show = MenuItem::with_id("show", "", true, None);
        let quit = MenuItem::with_id("quit", "", true, None);
        let menu = Menu::new();
        if let Err(error) =
            menu.append_items(&[&caption, &PredefinedMenuItem::separator(), &show, &quit])
        {
            log::warn!("tray: cannot build the tray menu: {error:#}");
            return None;
        }

        let menus = sender.clone();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            if let Some(event) = translate(&event.id) {
                menus.send(event).ok();
            }
        })));
        TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
            let TrayIconEvent::Click {
                button,
                button_state,
                ..
            } = event
            else {
                return;
            };
            if let Some(event) = click(button, button_state) {
                sender.send(event).ok();
            }
        }));

        Some(Self {
            logo,
            menu,
            icon: None,
            tooltip: APP.to_owned(),
            caption,
            show,
            quit,
        })
    }

    /// Whether there is a tray to bring the app back from, which Windows and macOS always have.
    pub fn hosted() -> bool {
        true
    }

    /// Puts the icon in the tray, or takes it out. The status item stays alive once built, so the
    /// menu and its handlers survive a round trip.
    pub fn place(&mut self, placed: bool) -> Result<()> {
        match &self.icon {
            Some(icon) => icon
                .set_visible(placed)
                .context("cannot show or hide the status item")?,
            None if placed => self.icon = Some(self.build()?),
            None => {}
        }
        Ok(())
    }

    /// Builds the status item, which puts it in the tray.
    fn build(&self) -> Result<TrayIcon> {
        TrayIconBuilder::new()
            .with_icon(self.logo.clone())
            .with_tooltip(&self.tooltip)
            .with_menu(Box::new(self.menu.clone()))
            .with_menu_on_left_click(MENU_ON_CLICK)
            .build()
            .context("cannot build the status item")
    }

    pub fn show(&mut self, shown: &Shown) {
        self.tooltip = format!("{APP}\n{}", shown.caption);
        if let Some(icon) = &self.icon
            && let Err(error) = icon.set_tooltip(Some(&self.tooltip))
        {
            log::warn!("tray: cannot set the tooltip: {error:#}");
        }
        // A lone & marks a shortcut in a menu.
        self.caption.set_text(shown.caption.replace('&', "&&"));
        self.show.set_text(&shown.show);
        self.quit.set_text(&shown.quit);
    }
}

/// Loads the artwork from the executable at the system tray's current pixel size.
#[cfg(windows)]
fn logo() -> Result<tray_icon::Icon> {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SM_CXSMICON, SM_CYSMICON};

    // SAFETY: these only read the system's metrics.
    let size = unsafe {
        let dpi = GetDpiForSystem();
        (
            GetSystemMetricsForDpi(SM_CXSMICON, dpi) as u32,
            GetSystemMetricsForDpi(SM_CYSMICON, dpi) as u32,
        )
    };
    tray_icon::Icon::from_resource(1, Some(size)).context("cannot load the tray icon resource")
}

#[cfg(target_os = "macos")]
fn logo() -> Result<tray_icon::Icon> {
    let image = image::load_from_memory(artwork!("tray/template-36.png"))
        .context("cannot decode the tray icon")?
        .into_rgba8();
    let (width, height) = image.dimensions();
    tray_icon::Icon::from_rgba(image.into_raw(), width, height)
        .context("cannot build the tray icon")
}

/// What a click on the icon asks for. A left button release toggles the window, except where the
/// icon opens its menu on a left click, and every other click is left to the system.
fn click(button: MouseButton, state: MouseButtonState) -> Option<Event> {
    match (button, state, MENU_ON_CLICK) {
        (MouseButton::Left, MouseButtonState::Up, false) => Some(Event::Window),
        _ => None,
    }
}

fn translate(id: &MenuId) -> Option<Event> {
    Some(match id.0.as_str() {
        "show" => Event::Show,
        "quit" => Event::Quit,
        _ => return None,
    })
}
