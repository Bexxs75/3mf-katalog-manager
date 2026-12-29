//! Platform-independent core of the web file operations: the error type, name rules and the
//! recovery decision table. Compiled on every system; nothing in here touches a descriptor,
//! `libc` or `/proc` (except the Unix-only `From<io::Error>` mapping). `fsops` (Linux only)
//! re-exports everything under the old paths.
use serde::{Deserialize, Serialize};
pub mod backend;
pub mod capabilities;
pub mod names;
pub mod path;
pub mod recovery;

use unicode_normalization::UnicodeNormalization;

pub const UNICODE_INSENSITIVE_PATHS: bool = cfg!(target_os = "macos");

#[cfg(any(test, feature = "test-support"))]
thread_local! {
    static FOLD_OVERRIDE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(any(test, feature = "test-support"))]
pub fn set_fold_unicode(value: Option<bool>) {
    FOLD_OVERRIDE.set(value);
}

pub fn fold_unicode() -> bool {
    #[cfg(any(test, feature = "test-support"))]
    if let Some(value) = FOLD_OVERRIDE.get() {
        return value;
    }
    UNICODE_INSENSITIVE_PATHS
}

pub fn nfc(value: &str) -> String {
    value.nfc().collect()
}
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Error {
    InvalidName,
    InvalidArguments,
    NotFound,
    Conflict,
    Changed,
    Cycle,
    Inconsistent,
    CrossDevice,
    Busy,
    Unsupported,
    TrashForeign,
    TrashMissing,
    TrashConflict,
    PathUnresolvable,
    Protected,
    HasCompanions,
    /// A companion file's name is taken at the destination, or the destination folder is not a plain folder.
    CompanionsConflict,
    /// The model's companion rows changed while the operation was under way.
    CompanionsChanged,
    /// The model already has the most companion files it may have.
    CompanionLimit,
    /// An uploaded companion file has an extension that is not on the allowlist.
    CompanionType,
    /// An uploaded companion file's content does not match its extension, or is empty.
    CompanionContent,
    /// An uploaded companion file is larger than a companion file may be.
    CompanionTooLarge,
    /// An upload's body stalled for too long.
    UploadTimeout,
    /// An upload's body is shorter or longer than announced, or broke off.
    UploadLength,
    /// Writing the upload would leave too little free space.
    InsufficientStorage,
    StorageOffline,
    RestartRequired,
    NotStarted,
    Internal,
    SourceMissing,
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            serde_json::to_value(self).unwrap().as_str().unwrap()
        )
    }
}
impl std::error::Error for Error {}
impl Error {
    /// The place could not be looked at. That says nothing about what is there, so it
    /// must never be read as "missing", "foreign" or "unsafe".
    pub fn is_unreadable(&self) -> bool {
        matches!(self, Self::Internal | Self::StorageOffline)
    }
}
#[cfg(unix)]
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::InvalidData {
            return Self::PathUnresolvable;
        }
        // A read error may just as well be a damaged disk.
        if e.raw_os_error() == Some(libc::EIO) {
            return Self::Internal;
        }
        use crate::file_error::FileError;
        match FileError::classify(&e) {
            FileError::Offline => return Self::StorageOffline,
            FileError::Full => return Self::InsufficientStorage,
            FileError::Missing => return Self::NotFound,
            FileError::Unsafe => return Self::PathUnresolvable,
            FileError::Other => {}
        }
        match e.raw_os_error() {
            Some(libc::EXDEV) => Self::CrossDevice,
            Some(libc::EBUSY) => Self::Busy,
            Some(libc::EINVAL | libc::ENOSYS | libc::EOPNOTSUPP) => Self::Unsupported,
            Some(libc::EEXIST | libc::ENOTEMPTY) => Self::Conflict,
            Some(libc::EFBIG) => Self::InsufficientStorage,
            _ => Self::Internal,
        }
    }
}
/// Other systems have no errno table to rely on, so map by `io::ErrorKind` only. Nothing calls this
/// yet; it exists so the module compiles on every host.
#[cfg(not(unix))]
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind as K;
        match e.kind() {
            K::InvalidData => Self::PathUnresolvable,
            K::AlreadyExists | K::DirectoryNotEmpty => Self::Conflict,
            K::NotFound => Self::NotFound,
            K::Unsupported => Self::Unsupported,
            K::CrossesDevices => Self::CrossDevice,
            K::ResourceBusy => Self::Busy,
            K::StorageFull | K::QuotaExceeded | K::FileTooLarge => Self::InsufficientStorage,
            _ => Self::Internal,
        }
    }
}
impl From<rusqlite::Error> for Error {
    fn from(error: rusqlite::Error) -> Self {
        match error {
            rusqlite::Error::Utf8Error(_, _) => Self::PathUnresolvable,
            _ => Self::Internal,
        }
    }
}
#[cfg(test)]
mod path_tests;
#[cfg(test)]
mod tests;
