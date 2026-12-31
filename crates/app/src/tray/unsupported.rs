use anyhow::Result;
use tokio::sync::mpsc::UnboundedSender;

use super::{Event, Shown};

/// No tray on this system: the app ends with its window.
pub enum Icon {}

impl Icon {
    pub fn new(_: UnboundedSender<Event>) -> Option<Self> {
        None
    }

    pub fn hosted() -> bool {
        false
    }

    pub fn place(&mut self, _: bool) -> Result<()> {
        match *self {}
    }

    pub fn show(&mut self, _: &Shown) {
        match *self {}
    }
}
