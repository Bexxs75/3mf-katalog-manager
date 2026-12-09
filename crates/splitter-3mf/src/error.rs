//! Error type of the crate. Every failure is reported as a value; the library never panics on input data.

use std::fmt;

/// Everything that can go wrong while reading or writing a 3MF package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The caller cancelled resolution.
    Cancelled,
    /// The ZIP container is damaged or uses an unsupported feature.
    Zip(String),
    /// An archive entry is encrypted.
    Encrypted(String),
    /// An entry name is unsafe (absolute, `..`, backslash, drive letter, NUL, symlink).
    UnsafePath(String),
    /// Two entries carry the same name.
    DuplicateEntry(String),
    /// A size, count or nesting limit of [`crate::Limits`] was exceeded.
    LimitExceeded { what: &'static str, limit: u64 },
    /// Malformed XML. `pos` is a byte offset into the part.
    Xml {
        part: String,
        pos: usize,
        msg: String,
    },
    /// The document contains a DOCTYPE declaration or a custom entity (refused: no XXE, no entity expansion).
    XmlDoctype { part: String },
    /// A required package part is missing.
    MissingPart(String),
    /// The 3MF structure is invalid (bad reference, bad number, cycle, ...).
    Invalid(String),
    /// The request cannot be fulfilled with this document (wrong arguments of the caller).
    Request(String),
    /// I/O error while reading or writing a stream.
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Cancelled => write!(f, "cancelled"),
            Error::Zip(m) => write!(f, "ZIP error: {m}"),
            Error::Encrypted(n) => write!(f, "encrypted entry not supported: {n}"),
            Error::UnsafePath(n) => write!(f, "unsafe entry name: {n:?}"),
            Error::DuplicateEntry(n) => write!(f, "duplicate entry name: {n:?}"),
            Error::LimitExceeded { what, limit } => {
                write!(f, "limit exceeded: {what} (limit {limit})")
            }
            Error::Xml { part, pos, msg } => write!(f, "XML error in {part} at byte {pos}: {msg}"),
            Error::XmlDoctype { part } => {
                write!(f, "DOCTYPE/entity declarations are refused ({part})")
            }
            Error::MissingPart(n) => write!(f, "missing package part: {n}"),
            Error::Invalid(m) => write!(f, "invalid 3MF: {m}"),
            Error::Request(m) => write!(f, "invalid request: {m}"),
            Error::Io(m) => write!(f, "I/O error: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e.to_string())
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(e: zip::result::ZipError) -> Self {
        Error::Zip(e.to_string())
    }
}

pub type Result<T> = std::result::Result<T, Error>;
