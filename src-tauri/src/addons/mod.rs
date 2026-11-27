//! The model splitter engine ships inside the app (next to the executable); this module only
//! knows where to look for it and which errors a missing or broken engine reports.

use std::path::{Path, PathBuf};

/// Environment variable that points at an engine program (tests, development builds).
pub const ENGINE_ENV: &str = "MFK_SPLITTER_ENGINE";

/// Platform key of the running system, or `None` where the engine does not run.
pub fn platform_key() -> Option<&'static str> {
    if cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        Some("windows-x86_64")
    } else if cfg!(target_os = "macos") {
        Some("macos-universal")
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Some("linux-x86_64")
    } else {
        None
    }
}

pub fn binary_name(platform: &str) -> &'static str {
    if platform.starts_with("windows") {
        "mf-splitter-engine.exe"
    } else {
        "mf-splitter-engine"
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum AddonError {
    /// No engine for this platform or this kind of installation.
    Unavailable,
    VersionMismatch {
        found: String,
        expected: String,
    },
    /// The program did not start or did not answer as expected.
    EngineCheck(String),
    NotInstalled,
}

impl std::fmt::Display for AddonError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AddonState {
    NotInstalled,
    Installed,
}

/// The engine program that ships inside the app: the bundler puts the sidecar next to the
/// main program. An empty file is the placeholder of a development build and counts as missing.
pub fn bundled_engine_path(exe_dir: &Path, platform: &str) -> Result<PathBuf, AddonError> {
    let path = exe_dir.join(binary_name(platform));
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() && meta.len() > 0 => Ok(path),
        _ => Err(AddonError::NotInstalled),
    }
}

#[cfg(test)]
mod tests;
