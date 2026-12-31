//! Self-updates as the update card draws them: this build never looks for or installs one.

use gpui::{Context, Entity};

use crate::{AppSettings, Io};

/// Where the source of Teto is, and where its users write to its authors.
pub const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");

/// The package's displayed version.
pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// One newer release on offer, as the card over the window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    pub version: String,
    pub page: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UpdateState {
    Quiet,
    Offered(Release),
    /// The user asked to install the release, which is downloading.
    Fetching(Release),
    /// The release is downloaded and prepared, and goes in at the next start.
    Ready(Release),
    Failed,
}

/// The update check: quiet, and checking finds nothing.
pub struct Updates {
    state: UpdateState,
    _settings: Entity<AppSettings>,
    _io: Io,
}

impl Updates {
    pub fn new(settings: Entity<AppSettings>, io: Io, _cx: &mut Context<Self>) -> Self {
        Self {
            state: UpdateState::Quiet,
            _settings: settings,
            _io: io,
        }
    }

    pub fn state(&self) -> &UpdateState {
        &self.state
    }

    pub fn offered(&self) -> Option<&Release> {
        match &self.state {
            UpdateState::Offered(release) => Some(release),
            _ => None,
        }
    }

    pub fn installable(&self) -> bool {
        false
    }

    pub fn progress(&self) -> Option<f32> {
        None
    }

    pub fn dismiss(&mut self, _cx: &mut Context<Self>) {}

    pub fn install(&mut self, _cx: &mut Context<Self>) {}

    pub fn restart(&mut self, _cx: &mut Context<Self>) {}
}
