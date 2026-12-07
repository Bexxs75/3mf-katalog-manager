//! The MCP bridge's end of the channel: read the token file, connect, check that the server runs
//! as this user, say hello, then send requests one at a time.
use crate::frame::{read_frame, write_frame, FrameError};
use crate::proto::{
    Call, ErrorBody, ErrorCode, Hello, HelloFrame, Request, Response, ServerHello, PROTOCOL_VERSION,
};
use crate::sys::{self, Conn, Endpoint};
use crate::TokenFile;
use serde_json::Value;
use std::io;
use std::path::Path;

/// Largest answer the client reads, bytes.
pub const MAX_RESPONSE_BYTES: usize = 8 * 1024 * 1024;
const MAX_TOKEN_FILE_BYTES: u64 = 4 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectError {
    /// No token file or nobody listening: the app is not running, or AI access is off.
    NotRunning,
    /// The folder, the token file or the server is not this user's alone.
    Untrusted,
    /// The server turned the hello down.
    Refused(ErrorCode),
    /// Anything else on the way (the kind only).
    Io(io::ErrorKind),
    /// The server answered something that is not this protocol.
    Protocol,
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotRunning => f.write_str("app not running or AI access switched off"),
            Self::Untrusted => f.write_str("bridge folder or server not private to this user"),
            Self::Refused(code) => write!(f, "refused: {}", code.as_str()),
            Self::Io(kind) => write!(f, "i/o error ({kind:?})"),
            Self::Protocol => f.write_str("protocol error"),
        }
    }
}

impl std::error::Error for ConnectError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CallError {
    /// The app answered with an error.
    Refused(ErrorBody),
    /// The connection is gone (app ended, access switched off, idle expiry).
    Lost,
    Protocol,
}

fn io_kind(e: &io::Error) -> ConnectError {
    match e.kind() {
        io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => ConnectError::NotRunning,
        io::ErrorKind::PermissionDenied => ConnectError::Untrusted,
        kind => ConnectError::Io(kind),
    }
}

pub struct BridgeClient {
    conn: Conn,
    next_id: u64,
}

impl std::fmt::Debug for BridgeClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BridgeClient")
    }
}

impl BridgeClient {
    /// Connects to the app's bridge in `dir`.
    pub fn connect(dir: &Path) -> Result<Self, ConnectError> {
        sys::verify_private_dir(dir).map_err(|e| io_kind(&e))?;
        let raw = sys::read_private_file(&dir.join(sys::TOKEN_FILE), MAX_TOKEN_FILE_BYTES)
            .map_err(|e| io_kind(&e))?;
        let file: TokenFile = serde_json::from_slice(&raw).map_err(|_| ConnectError::Protocol)?;
        if file.protocol != PROTOCOL_VERSION {
            return Err(ConnectError::Refused(ErrorCode::ProtocolVersion));
        }
        let mut conn =
            Conn::connect(dir, &Endpoint::from_pipe_name(file.pipe)).map_err(|e| io_kind(&e))?;
        if !conn.peer_is_same_user().unwrap_or(false) {
            return Err(ConnectError::Untrusted);
        }
        let hello = serde_json::to_vec(&HelloFrame {
            hello: Hello {
                protocol: PROTOCOL_VERSION,
                token: file.token,
            },
        })
        .map_err(|_| ConnectError::Protocol)?;
        write_frame(&mut conn, &hello, 4 * 1024).map_err(frame_error)?;
        let answer = read_frame(&mut conn, 4 * 1024).map_err(frame_error)?;
        let answer: ServerHello =
            serde_json::from_slice(&answer).map_err(|_| ConnectError::Protocol)?;
        match (answer.welcome, answer.error) {
            (Some(w), None) if w.protocol == PROTOCOL_VERSION => Ok(Self { conn, next_id: 0 }),
            (_, Some(e)) => Err(ConnectError::Refused(e.code)),
            _ => Err(ConnectError::Protocol),
        }
    }

    /// Sends one request and waits for its answer.
    pub fn call(&mut self, call: Call) -> Result<Value, CallError> {
        self.next_id += 1;
        let id = self.next_id;
        let body = serde_json::to_vec(&Request { id, call }).map_err(|_| CallError::Protocol)?;
        write_frame(&mut self.conn, &body, MAX_RESPONSE_BYTES).map_err(|_| CallError::Lost)?;
        let raw = read_frame(&mut self.conn, MAX_RESPONSE_BYTES).map_err(|e| match e {
            FrameError::TooLarge => CallError::Protocol,
            _ => CallError::Lost,
        })?;
        let response: Response = serde_json::from_slice(&raw).map_err(|_| CallError::Protocol)?;
        match (response.ok, response.error) {
            (_, Some(e)) if e.code == ErrorCode::Revoked => Err(CallError::Refused(e)),
            (Some(v), None) if response.id == Some(id) => Ok(v),
            (None, Some(e)) => Err(CallError::Refused(e)),
            _ => Err(CallError::Protocol),
        }
    }

    /// Sends one request without waiting for (or ever reading) its answer: for tests of a client
    /// that stops reading.
    #[doc(hidden)]
    pub fn send_only(&mut self, call: Call) -> Result<(), CallError> {
        self.next_id += 1;
        let body = serde_json::to_vec(&Request {
            id: self.next_id,
            call,
        })
        .map_err(|_| CallError::Protocol)?;
        write_frame(&mut self.conn, &body, MAX_RESPONSE_BYTES).map_err(|_| CallError::Lost)
    }

    /// Sends raw bytes as one frame and reads the raw answer: for tests that speak outside the
    /// protocol on purpose.
    #[doc(hidden)]
    pub fn raw_exchange(&mut self, body: &[u8]) -> Result<Vec<u8>, CallError> {
        write_frame(&mut self.conn, body, usize::MAX).map_err(|_| CallError::Lost)?;
        read_frame(&mut self.conn, MAX_RESPONSE_BYTES).map_err(|_| CallError::Lost)
    }
}

fn frame_error(e: FrameError) -> ConnectError {
    match e {
        FrameError::Closed => ConnectError::NotRunning,
        FrameError::TooLarge => ConnectError::Protocol,
        FrameError::Io(kind) => ConnectError::Io(kind),
    }
}
