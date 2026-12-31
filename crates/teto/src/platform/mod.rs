//! Operating-system-dependent code.
//!
//! Everything specific to Windows, Linux or macOS must stay here and be exposed to the rest of the
//! application through a stable interface. Storage paths, secret vaults, and the reading of
//! browsers and video players (Windows, Linux and FreeBSD) are implemented.

pub mod browser;
pub mod browsers;
pub mod dirs;
pub mod firewall;
pub mod gateway;
pub mod launch;
pub mod players;
pub mod sealed;
pub mod secret;

pub use browser::{open_url, open_url_in_background};
pub use secret::secret_store;

/// Platform secret vault.
///
/// The interface stays independent of the encryption mechanism, so that the integrations (MAL,
/// AniList, Jellyfin) never have to know it.
///
/// Implemented:
/// - Windows: DPAPI (`CryptProtectData` / `CryptUnprotectData`, user scope), an encrypted file per
///   key under `config\secrets\`;
/// - elsewhere: a file sealed per key ([`sealed`]), with a master key that the host application
///   keeps in the desktop keyring. Until it has been given that key, every operation returns
///   [`SecretError::Unavailable`].
pub trait SecretStore {
    /// Stores a secret under `key` (replaces the previous value).
    fn store(&self, key: &str, secret: &[u8]) -> Result<(), SecretError>;

    /// Reads back a secret. `Ok(None)` means "no value stored".
    fn load(&self, key: &str) -> Result<Option<Vec<u8>>, SecretError>;

    /// Deletes a secret. Deleting an absent key is not an error.
    fn remove(&self, key: &str) -> Result<(), SecretError>;
}

/// Secret vault errors. No message must contain a secret value: the errors end up in the log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretError {
    /// No vault available on this platform (or not implemented).
    Unavailable(&'static str),
    /// The vault refused the operation (user, policy, corruption).
    Backend(&'static str),
}

impl std::fmt::Display for SecretError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SecretError::Unavailable(reason) => {
                write!(f, "secret vault unavailable: {reason}")
            }
            SecretError::Backend(reason) => write!(f, "secret vault error: {reason}"),
        }
    }
}

impl std::error::Error for SecretError {}

/// State of the platform's capabilities, shown at startup.
///
/// These values describe the code actually present, not intentions: they will be updated at the
/// same time as the features.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub os: &'static str,
    pub secret_store: &'static str,
    pub window_detection: &'static str,
}

pub fn capabilities() -> Capabilities {
    Capabilities {
        os: std::env::consts::OS,
        secret_store: secret_store_status(),
        window_detection: window_detection_status(),
    }
}

fn secret_store_status() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "DPAPI (user scope)"
    }
    #[cfg(not(target_os = "windows"))]
    {
        "sealed files, key in the desktop's keychain"
    }
}

fn window_detection_status() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "browsers (Win32, UI Automation, media sessions)"
    }
    #[cfg(any(target_os = "linux", target_os = "freebsd"))]
    {
        "browsers (MPRIS, window titles on X11)"
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "freebsd")))]
    {
        "unavailable"
    }
}
