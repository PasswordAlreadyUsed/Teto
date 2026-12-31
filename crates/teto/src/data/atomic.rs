//! Atomic writing of flat files.
//!
//! The content is written to `<name>.tmp`, then renamed to the destination. `std::fs::rename`
//! replaces the existing target on Windows (`MoveFileExW` + `MOVEFILE_REPLACE_EXISTING`) as on
//! Unix: a sudden stop never leaves a half-written file.

use std::fs;
use std::io;
use std::path::Path;

pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid path: {}", path.display()),
            )
        })?;
    let temporary = path.with_file_name(format!("{file_name}.tmp"));

    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&temporary, bytes)?;

    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }
    Ok(())
}
