//! The folders everything Teto keeps is under.
//!
//! They are the system's own. A debug build can be pointed at another folder instead, so a test
//! run never opens, changes or signs out of the accounts of the person whose computer it is.

use std::path::PathBuf;

/// The variable that names another folder for a debug build's data.
const PROFILE: &str = "TETO_PROFILE";

/// Where settings go, or `None` when the system names no such folder.
pub(crate) fn config_root() -> Option<PathBuf> {
    test_root("config").or_else(dirs::config_dir)
}

/// Where data and logs go.
pub(crate) fn data_root() -> Option<PathBuf> {
    test_root("data").or_else(dirs::data_local_dir)
}

/// Where what can be fetched again goes.
pub(crate) fn cache_root() -> Option<PathBuf> {
    test_root("cache").or_else(dirs::cache_dir)
}

/// Whether another folder than the system's is used, which then has to hold everything.
#[cfg(not(windows))]
pub(crate) fn is_test() -> bool {
    test_profile().is_some()
}

/// The folder a debug build was pointed at in the place of the system's.
pub fn test_profile() -> Option<PathBuf> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let root = std::env::var_os(PROFILE).filter(|root| !root.is_empty())?;
    Some(PathBuf::from(root))
}

fn test_root(folder: &str) -> Option<PathBuf> {
    Some(test_profile()?.join(folder))
}
