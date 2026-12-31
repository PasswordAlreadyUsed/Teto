use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread::JoinHandle;

use anyhow::{Context as _, Result};
use ksni::blocking::{Handle, TrayMethods as _};
use ksni::menu::{MenuItem, StandardItem};
use ksni::{Category, ToolTip};
use tokio::sync::mpsc::UnboundedSender;

use super::{APP, Event, Shown};

const ID: &str = "teto";
const WATCHER: &str = "org.kde.StatusNotifierWatcher";

/// Whether a tray is hosted, being asked on a thread of its own from the moment the icon is made,
/// so the bus handshake runs while the rest of the tray is set up rather than after it.
static HOSTED: Mutex<Option<JoinHandle<bool>>> = Mutex::new(None);

pub struct Icon {
    /// What a fresh service is spawned from when the icon goes into the tray.
    item: Item,
    handle: Option<Handle<Item>>,
}

impl Icon {
    pub fn new(sender: UnboundedSender<Event>) -> Option<Self> {
        let asking = std::thread::Builder::new()
            .name("tray-host".to_owned())
            .spawn(ask_hosted)
            .ok();
        *HOSTED.lock().unwrap_or_else(PoisonError::into_inner) = asking;
        let item = Item {
            sender,
            pixmap: Arc::default(),
            shown: None,
        };
        Some(Self { item, handle: None })
    }

    /// Checks the session bus for a tray watcher even when the icon is hidden.
    /// The first call joins the check started by `new`.
    pub fn hosted() -> bool {
        let asking = HOSTED.lock().unwrap_or_else(PoisonError::into_inner).take();
        match asking.map(JoinHandle::join) {
            Some(Ok(hosted)) => hosted,
            _ => ask_hosted(),
        }
    }

    /// Puts the icon in the tray, or takes it out. A host draws every item that is registered, so
    /// leaving the bus is the only way out.
    pub fn place(&mut self, placed: bool) -> Result<()> {
        match (self.handle.take(), placed) {
            // the request is sent, not awaited: the item leaves the bus either way
            (Some(handle), false) => drop(handle.shutdown()),
            (None, true) => {
                let handle = self.item.clone().spawn();
                self.handle = Some(handle.context("cannot reach the status notifier host")?);
            }
            (handle, _) => self.handle = handle,
        }
        Ok(())
    }

    pub fn show(&mut self, shown: &Shown) {
        self.item.shown = Some(shown.clone());
        if let Some(handle) = &self.handle {
            let shown = shown.clone();
            handle.update(|item| item.shown = Some(shown));
        }
    }
}

#[derive(Clone)]
struct Item {
    sender: UnboundedSender<Event>,
    /// The icon in every size a host may draw, decoded on the tray's own thread the first time a
    /// host asks for it, so an icon that stays out of the tray decodes nothing.
    pixmap: Arc<OnceLock<Vec<ksni::Icon>>>,
    shown: Option<Shown>,
}

impl Item {
    fn send(&self, event: Event) {
        self.sender.send(event).ok();
    }

    fn entry(&self, label: &str, event: Event) -> MenuItem<Self> {
        StandardItem {
            label: label.to_owned(),
            activate: Box::new(move |this: &mut Self| this.send(event)),
            ..Default::default()
        }
        .into()
    }
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        ID.to_owned()
    }

    fn category(&self) -> Category {
        Category::ApplicationStatus
    }

    fn title(&self) -> String {
        APP.to_owned()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.pixmap.get_or_init(pixmap).clone()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: APP.to_owned(),
            description: self
                .shown
                .as_ref()
                .map(|shown| shown.caption.clone())
                .unwrap_or_default(),
            ..Default::default()
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(Event::Window);
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let Some(shown) = &self.shown else {
            return Vec::new();
        };
        vec![
            StandardItem {
                label: shown.caption.clone(),
                enabled: false,
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            self.entry(&shown.show, Event::Show),
            self.entry(&shown.quit, Event::Quit),
        ]
    }
}

/// Asks the session bus whether a tray is hosted, counting a bus that cannot be asked as none.
fn ask_hosted() -> bool {
    match watched() {
        Ok(hosted) => hosted,
        Err(error) => {
            log::warn!("tray: cannot ask the session bus for a tray: {error:#}");
            false
        }
    }
}

/// The app icon in the sizes a tray draws, as the ARGB pixmaps a status notifier host takes.
fn pixmap() -> Vec<ksni::Icon> {
    crate::assets::LINUX_ICONS
        .iter()
        .filter(|(size, _)| *size <= 64)
        .filter_map(|(_, png)| match image::load_from_memory(png) {
            Ok(image) => {
                let image = image.into_rgba8();
                let (width, height) = image.dimensions();
                let mut data = image.into_raw();
                for pixel in data.as_chunks_mut::<4>().0 {
                    pixel.rotate_right(1);
                }
                Some(ksni::Icon {
                    width: width as i32,
                    height: height as i32,
                    data,
                })
            }
            Err(error) => {
                log::warn!("tray: cannot decode the tray icon: {error:#}");
                None
            }
        })
        .collect()
}

fn watched() -> Result<bool> {
    let bus = zbus::blocking::Connection::session().context("cannot reach the session bus")?;
    let name = zbus::names::BusName::try_from(WATCHER).context("cannot name the watcher")?;
    zbus::blocking::fdo::DBusProxy::new(&bus)
        .context("cannot reach the bus daemon")?
        .name_has_owner(name)
        .context("cannot ask for the watcher")
}
