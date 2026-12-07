//! The local channel between the 3MF Katalog Manager (server) and `mf-splitter-mcp` (client), the
//! bridge an MCP client of the user (Claude Desktop, Claude Code, others) starts.
//!
//! * Local only: a Unix domain socket (Linux, macOS) or a named pipe (Windows) in a folder only
//!   the user can open. No TCP, no network.
//! * Authenticated: a 256-bit session token, new at every switch-on, in a token file only the user
//!   can read; the hello is compared in constant time, and each side checks that the other end of
//!   the socket (pipe) runs as the same operating-system user.
//! * Revocable at once: an [`splitter_session::AccessGate`] with a connection epoch; switching off
//!   locks access first and only then cleans up (see [`server`]).
//! * Bounded: at most two connections, a size limit per frame, a request rate and an idle limit.
//!
//! Known limit, stated openly: the token file and the same-user check authenticate the
//! operating-system user, not one particular program. Any process that runs as the same user can
//! read the token file and connect, just as it could read the user's files directly. The bridge
//! does not defend against malicious software running under the user's own account.
#![deny(unsafe_op_in_unsafe_fn)]

pub mod client;
pub mod frame;
pub mod proto;
pub mod server;
pub mod sys;
pub mod token;

pub use client::{BridgeClient, CallError, ConnectError};
pub use proto::{Call, ErrorBody, ErrorCode, StepKind, PROTOCOL_VERSION};
pub use server::{Backend, Limits, RunningBridge};

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The content of the token file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TokenFile {
    pub protocol: u32,
    pub token: String,
    /// The pipe to open (Windows only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pipe: Option<String>,
}

/// Identifier of the released app (test builds have their own; the app shows the folder it uses).
pub const APP_IDENTIFIER: &str = "com.thebexxs.mfkatalogmanager";

/// The bridge folder of the app with Tauri identifier `identifier`, as both ends derive it:
///
/// * Linux: `$XDG_RUNTIME_DIR/<identifier>/mcp` (a per-user, 0700, in-memory folder), else
///   `$XDG_DATA_HOME` or `~/.local/share`, `/<identifier>/mcp`.
/// * macOS: `~/Library/Application Support/<identifier>/mcp`.
/// * Windows: `%LOCALAPPDATA%\<identifier>\mcp`.
///
/// None when the needed environment is missing or not absolute.
pub fn default_bridge_dir(identifier: &str) -> Option<PathBuf> {
    let env_dir = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = if cfg!(windows) {
        env_dir("LOCALAPPDATA")?
    } else if cfg!(target_os = "macos") {
        env_dir("HOME")?.join("Library").join("Application Support")
    } else {
        env_dir("XDG_RUNTIME_DIR")
            .or_else(|| env_dir("XDG_DATA_HOME"))
            .or_else(|| env_dir("HOME").map(|h| h.join(".local").join("share")))?
    };
    Some(base.join(identifier).join("mcp"))
}
