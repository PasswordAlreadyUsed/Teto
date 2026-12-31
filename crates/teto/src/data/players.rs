//! What the user chose about the media players of this computer, `config\\players.json`. VLC's
//! password is in the vault, never in this file.

use std::fs;
use std::io;

use serde::{Deserialize, Serialize};

use crate::data::atomic::write_atomic;
use crate::data::paths::AppPaths;
use crate::domain::site::SiteRule;
use crate::platform::players::VlcAccess;

/// The vault key of the password of VLC's web interface.
pub const VLC_PASSWORD_SECRET: &str = "vlc.password";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayerSettings {
    /// Whether the players are looked at.
    pub enabled: bool,
    pub vlc_port: u16,
    /// Whether the user said no to the line in `mpv.conf`: they are not asked again on their own.
    pub mpv_declined: bool,
    /// The user's own rules for what mpv shows, tried before the usual reading of names.
    pub mpv_rules: Vec<SiteRule>,
}

impl Default for PlayerSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            vlc_port: VlcAccess::PORT,
            mpv_declined: false,
            mpv_rules: Vec::new(),
        }
    }
}

/// The saved choices, or the defaults without a file that can be read.
pub fn load_players(paths: &AppPaths) -> PlayerSettings {
    match fs::read(paths.players_config()) {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            log::warn!("teto: cannot read the player settings ({error}), using the defaults");
            PlayerSettings::default()
        }),
        Err(error) => {
            if error.kind() != io::ErrorKind::NotFound {
                log::warn!("teto: cannot open the player settings ({error}), using the defaults");
            }
            PlayerSettings::default()
        }
    }
}

pub fn save_players(paths: &AppPaths, settings: &PlayerSettings) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(settings)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    write_atomic(&paths.players_config(), &bytes)
}
