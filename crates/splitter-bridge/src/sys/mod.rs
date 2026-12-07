//! The platform part of the channel: the private folder, the token file, the listening end, one
//! connection and the same-user check. Unix domain sockets on Linux and macOS, named pipes on
//! Windows; never TCP.
pub mod pipe_rules;

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::*;

/// Name of the token file in the bridge folder.
pub const TOKEN_FILE: &str = "token";
