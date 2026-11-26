//! Long-running requests. Each one checks its cancel flag between steps and
//! reports progress; none of them ever puts a path into an error object.

use crate::ProgressSink;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use splitter_protocol::{ChecksumResult, EngineError, ErrorKind};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

fn io_error(e: &io::Error) -> EngineError {
    match e.kind() {
        io::ErrorKind::NotFound => EngineError::new(ErrorKind::FileNotFound),
        io::ErrorKind::PermissionDenied => EngineError::new(ErrorKind::PermissionDenied),
        // The kind only: the OS message may quote the path.
        kind => EngineError::new(ErrorKind::Io).detail(format!("{kind:?}")),
    }
}

/// Opens an input file named by the catalog: absolute, a regular file, within the size limit.
pub(crate) fn open_input(path: &str, max_bytes: u64) -> Result<(File, u64), EngineError> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(EngineError::new(ErrorKind::PathNotAbsolute));
    }
    let metadata = std::fs::metadata(path).map_err(|e| io_error(&e))?;
    if !metadata.is_file() {
        return Err(EngineError::new(ErrorKind::NotAFile));
    }
    if metadata.len() > max_bytes {
        return Err(EngineError::new(ErrorKind::FileTooLarge).param("size", metadata.len()).param("max", max_bytes));
    }
    let file = File::open(path).map_err(|e| io_error(&e))?;
    Ok((file, metadata.len()))
}

pub(crate) fn checksum(path: &str, max_bytes: u64, cancel: &AtomicBool, progress: &mut ProgressSink<'_>) -> Result<Value, EngineError> {
    let (mut file, size) = open_input(path, max_bytes)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    progress.report(0, Some(size));
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::new(ErrorKind::Cancelled));
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io_error(&e)),
        };
        done += read as u64;
        // A file that grows while it is read must not slip past the limit.
        if done > max_bytes {
            return Err(EngineError::new(ErrorKind::FileTooLarge).param("size", done).param("max", max_bytes));
        }
        hasher.update(&buffer[..read]);
        progress.report(done, Some(size.max(done)));
    }
    let sha256 = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(json!(ChecksumResult { size: done, sha256 }))
}

/// Diagnostic job: waits `ms` milliseconds in small steps.
pub(crate) fn wait(ms: u64, cancel: &AtomicBool, progress: &mut ProgressSink<'_>) -> Result<Value, EngineError> {
    let step = 10u64;
    let mut waited = 0u64;
    while waited < ms {
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::new(ErrorKind::Cancelled));
        }
        std::thread::sleep(Duration::from_millis(step.min(ms - waited)));
        waited = (waited + step).min(ms);
        progress.report(waited, Some(ms));
    }
    Ok(json!({ "waited": ms }))
}
