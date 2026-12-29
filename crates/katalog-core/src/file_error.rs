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
        match e.raw_os_error() {
            Some(
                15 | 21 | 53 | 55 | 59 | 64 | 67 | 121 | 1117 | 1167 | 1231 | 1232 | 1460 | 2250,
            ) => return Self::Offline,
            Some(39 | 112 | 1816) => return Self::Full,
            _ => {}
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
