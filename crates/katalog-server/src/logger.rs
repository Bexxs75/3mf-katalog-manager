//! Minimal stderr logger so the `log::warn!`/`log::error!` calls of the core reach
//! `docker compose logs`. No dependency; Warn and Error only.

use log::{Level, LevelFilter, Log, Metadata, Record};

struct StderrLogger;

fn enabled_level(level: Level) -> bool {
    level <= Level::Warn
}

fn format_line(level: Level, target: &str, text: &str) -> String {
    let label = if level == Level::Error {
        "ERROR"
    } else {
        "WARN"
    };
    format!("{label} [{target}] {text}")
}

impl Log for StderrLogger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        enabled_level(metadata.level())
    }

    fn log(&self, record: &Record) {
        if self.enabled(record.metadata()) {
            eprintln!(
                "{}",
                format_line(record.level(), record.target(), &record.args().to_string())
            );
        }
    }

    fn flush(&self) {}
}

static LOGGER: StderrLogger = StderrLogger;

/// Install once before the server starts; a second call or a foreign logger is ignored.
pub fn init() {
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::Warn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warn_and_error_pass_info_does_not() {
        assert!(enabled_level(Level::Error));
        assert!(enabled_level(Level::Warn));
        assert!(!enabled_level(Level::Info));
        assert!(!enabled_level(Level::Debug));
        assert!(!StderrLogger.enabled(&Metadata::builder().level(Level::Info).target("x").build()));
        assert!(StderrLogger.enabled(&Metadata::builder().level(Level::Warn).target("x").build()));
    }

    #[test]
    fn line_format_names_level_and_target() {
        assert_eq!(
            format_line(Level::Warn, "import", "could not read"),
            "WARN [import] could not read"
        );
        assert_eq!(
            format_line(Level::Error, "trash", "failed"),
            "ERROR [trash] failed"
        );
    }
}
