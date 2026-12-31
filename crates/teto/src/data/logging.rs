//! File logging and error output.
//!
//! A single log, appended to, in `logs/teto.log`, without rotation. The app does not use it: its
//! own log is in `crates/app/src/logging.rs`.
//!
//! No secret must be logged. The error messages of the services must be written accordingly.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::sync::Mutex;

use log::{LevelFilter, Log, Metadata, Record};

use crate::data::paths::AppPaths;

/// Initializes the global log. To be called only once, at startup.
pub fn init(paths: &AppPaths) -> io::Result<()> {
    let file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(paths.log_file())?;

    log::set_boxed_logger(Box::new(FileLogger {
        file: Mutex::new(file),
    }))
    .map_err(|error| io::Error::new(io::ErrorKind::AlreadyExists, error.to_string()))?;
    log::set_max_level(LevelFilter::Debug);

    install_panic_hook();
    Ok(())
}

/// Formats a log line. Kept apart from the writing so that it can be tested.
pub fn format_line(record: &Record<'_>) -> String {
    let timestamp = jiff::Timestamp::now();
    format!(
        "{timestamp} {:<5} {}: {}",
        record.level(),
        record.target(),
        record.args()
    )
}

fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log::error!("panic: {info}");
        default_hook(info);
    }));
}

struct FileLogger {
    file: Mutex<File>,
}

/// Level ceiling per target.
///
/// The application's messages are accepted up to `Debug`; those of the dependencies (network,
/// interface) are limited to `Warn`, so as not to drown the log in the internal traces of `ureq` or
/// GPUI.
fn level_ceiling(target: &str) -> LevelFilter {
    if target.starts_with("teto_core") {
        LevelFilter::Debug
    } else {
        LevelFilter::Warn
    }
}

impl Log for FileLogger {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.level() <= level_ceiling(metadata.target())
    }

    fn log(&self, record: &Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let line = format_line(record);
        // A windowed application (Windows subsystem) has no console: writing to the error output
        // fails with no visible effect. We deliberately ignore the result: `eprintln!` would panic
        // in that case, and a panic in the log would cause an abort.
        let _ = writeln!(io::stderr(), "{line}");
        if let Ok(mut file) = self.file.lock() {
            let _ = writeln!(file, "{line}");
        }
    }

    fn flush(&self) {
        if let Ok(mut file) = self.file.lock() {
            let _ = file.flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use log::Level;

    #[test]
    fn line_contains_level_target_and_message() {
        let record = Record::builder()
            .args(format_args!("started"))
            .level(Level::Info)
            .target("teto_core::test")
            .build();

        let line = format_line(&record);
        assert!(line.contains("INFO"), "no level: {line}");
        assert!(line.contains("teto_core::test"), "no target: {line}");
        assert!(line.contains("started"), "no message: {line}");
    }

    #[test]
    fn timestamp_leads_the_line() {
        let record = Record::builder()
            .args(format_args!("x"))
            .level(Level::Warn)
            .target("t")
            .build();

        let line = format_line(&record);
        // 2026-12-10T12:34:56Z
        assert!(
            line.len() > 20 && line.as_bytes()[4] == b'-' && line.as_bytes()[10] == b'T',
            "unexpected timestamp: {line}"
        );
    }

    #[test]
    fn dependency_debug_logs_are_filtered() {
        assert_eq!(
            level_ceiling("teto_core::services::odb"),
            LevelFilter::Debug
        );
        assert_eq!(level_ceiling("ureq::run"), LevelFilter::Warn);
        assert_eq!(level_ceiling("gpui"), LevelFilter::Warn);
    }
}
