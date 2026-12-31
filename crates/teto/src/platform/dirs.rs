//! Computing the storage roots specific to the operating system.
//!
//! This is the only part of the project that knows the path conventions of each platform. The rest
//! of the code only handles [`PlatformDirs`].

use std::io;
use std::path::{Path, PathBuf};

/// System storage roots, **without** the application name.
///
/// [`crate::data::paths::AppPaths`] adds `Teto` under each of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformDirs {
    pub config_root: PathBuf,
    pub data_root: PathBuf,
    pub cache_root: PathBuf,
}

/// Roots of the current platform.
///
/// Windows: everything under `%APPDATA%` (roaming profile), as requested to keep a single, simple
/// tree. Linux: XDG conventions (`XDG_CONFIG_HOME`, `XDG_DATA_HOME`, `XDG_CACHE_HOME`) with
/// fallback to `~/.config`, `~/.local/share`, `~/.cache`. macOS: `~/Library/Application Support`
/// and `~/Library/Caches`.
pub fn platform_dirs() -> io::Result<PlatformDirs> {
    #[cfg(target_os = "windows")]
    {
        let appdata = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "no APPDATA environment variable")
            })?;
        Ok(PlatformDirs {
            config_root: appdata.clone(),
            data_root: appdata.clone(),
            cache_root: appdata,
        })
    }

    #[cfg(target_os = "macos")]
    {
        let home = home_dir()?;
        Ok(PlatformDirs {
            config_root: home.join("Library").join("Application Support"),
            data_root: home.join("Library").join("Application Support"),
            cache_root: home.join("Library").join("Caches"),
        })
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let home = home_dir()?;
        Ok(PlatformDirs {
            config_root: first_dir_override(
                std::env::var("XDG_CONFIG_HOME").ok(),
                &home,
                ".config",
            ),
            data_root: first_dir_override(
                std::env::var("XDG_DATA_HOME").ok(),
                &home,
                ".local/share",
            ),
            cache_root: first_dir_override(std::env::var("XDG_CACHE_HOME").ok(), &home, ".cache"),
        })
    }

    #[cfg(not(any(
        target_os = "windows",
        target_os = "macos",
        all(unix, not(target_os = "macos"))
    )))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unsupported platform",
        ))
    }
}

#[cfg(any(target_os = "macos", all(unix, not(target_os = "macos"))))]
fn home_dir() -> io::Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no HOME environment variable"))
}

/// Resolves an XDG root: the variable wins if it is set and not empty, otherwise it falls back to
/// `home/<suffix>`.
///
/// Public because it is tested on all platforms, including those where the XDG branch is not
/// compiled.
pub fn first_dir_override(value: Option<String>, home: &Path, fallback_suffix: &str) -> PathBuf {
    match value.map(PathBuf::from) {
        Some(path) if !path.as_os_str().is_empty() => path,
        _ => home.join(fallback_suffix),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_xdg_var_falls_back_to_home() {
        let home = Path::new("/home/test");
        assert_eq!(
            first_dir_override(None, home, ".config"),
            PathBuf::from("/home/test/.config")
        );
    }

    #[test]
    fn empty_xdg_var_falls_back_to_home() {
        let home = Path::new("/home/test");
        assert_eq!(
            first_dir_override(Some(String::new()), home, ".cache"),
            PathBuf::from("/home/test/.cache")
        );
    }

    #[test]
    fn explicit_xdg_var_is_respected() {
        let home = Path::new("/home/test");
        assert_eq!(
            first_dir_override(Some("/donnees/ailleurs".to_string()), home, ".config"),
            PathBuf::from("/donnees/ailleurs")
        );
    }
}
