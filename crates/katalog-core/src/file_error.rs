//! Shared interpretation of filesystem failures before transport-specific wording.
use crate::error_code::ErrorCode;
use std::io::{Error, ErrorKind as K};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileError {
    Offline,
    Full,
    Missing,
    Unsafe,
    Other,
}

#[cfg(any(windows, test))]
fn windows_error(code: i32) -> Option<FileError> {
    match code {
        // Device not ready, bad network path/name, lost connection, network,
        // host, protocol or port unreachable, and disconnected mapped drives.
        15 | 21 | 51 | 53 | 55 | 58 | 59 | 64 | 67 | 121 | 1117 | 1167 | 1201 | 1203 | 1222
        | 1225 | 1231 | 1232 | 1233 | 1234 | 1236 | 1460 | 2250 => Some(FileError::Offline),
        39 | 112 | 1816 => Some(FileError::Full),
        _ => None,
    }
}

impl FileError {
    pub fn classify(e: &Error) -> Self {
        #[cfg(unix)]
        match e.raw_os_error() {
            Some(libc::EHOSTDOWN | libc::ESTALE | libc::EIO | libc::ENODEV | libc::ENXIO) => {
                return Self::Offline
            }
            Some(libc::ELOOP | libc::ENOTDIR) => return Self::Unsafe,
            _ => {}
        }
        #[cfg(windows)]
        if let Some(cause) = e.raw_os_error().and_then(windows_error) {
            return cause;
        }
        match e.kind() {
            K::StorageFull | K::QuotaExceeded => Self::Full,
            K::NotFound => Self::Missing,
            K::NotADirectory => Self::Unsafe,
            K::TimedOut
            | K::NotConnected
            | K::HostUnreachable
            | K::NetworkUnreachable
            | K::NetworkDown
            | K::ConnectionAborted
            | K::ConnectionReset
            | K::ConnectionRefused => Self::Offline,
            _ => Self::Other,
        }
    }

    /// Older readers return the Display string of io::Error.
    pub fn from_message(message: &str) -> Option<Self> {
        let (_, code) = message.strip_suffix(')')?.rsplit_once("(os error ")?;
        let error = Error::from_raw_os_error(code.parse().ok()?);
        (error.to_string() == message).then(|| Self::classify(&error))
    }

    pub fn code(self) -> Option<ErrorCode> {
        match self {
            Self::Offline => Some(ErrorCode::StorageOffline),
            Self::Full => Some(ErrorCode::StorageFull),
            _ => None,
        }
    }

    pub fn reason(self) -> &'static str {
        match self {
            Self::Missing => "sourceMissing",
            Self::Full => "storageFull",
            Self::Unsafe => "unsafe",
            Self::Offline | Self::Other => "sourceUnreachable",
        }
    }
}

#[cfg(all(test, unix))]
#[test]
fn filesystem_failures_keep_their_cause() {
    for (errno, cause) in [
        (libc::EHOSTDOWN, FileError::Offline),
        (libc::ESTALE, FileError::Offline),
        (libc::ENOSPC, FileError::Full),
        (libc::EDQUOT, FileError::Full),
        (libc::ENOENT, FileError::Missing),
        (libc::ELOOP, FileError::Unsafe),
    ] {
        let e = Error::from_raw_os_error(errno);
        assert_eq!(FileError::classify(&e), cause);
        assert_eq!(FileError::from_message(&e.to_string()), Some(cause));
        if let Some(code) = cause.code() {
            assert_eq!(
                crate::import::ImportError::from(e.to_string()).message,
                code.as_str()
            );
        }
    }
}

#[test]
fn windows_share_errors_are_distinct_from_missing_access_and_space() {
    for code in [
        51, 53, 55, 58, 59, 64, 67, 1201, 1203, 1222, 1225, 1231, 1232, 1233, 1234, 1236, 2250,
    ] {
        assert_eq!(windows_error(code), Some(FileError::Offline));
    }
    assert_eq!(windows_error(112), Some(FileError::Full));
    for code in [2, 3, 5, 32, 1326] {
        assert_eq!(windows_error(code), None);
    }
}
