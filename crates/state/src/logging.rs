//! Where the log file lives, for the About page's open-the-log row.

use std::path::PathBuf;

/// The log file's path, in Teto's own data folder.
pub fn log_file() -> Option<PathBuf> {
    crate::roots::data_root().map(|root| root.join("teto").join("teto.log"))
}
