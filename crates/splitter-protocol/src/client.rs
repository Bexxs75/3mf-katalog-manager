//! Starts the engine as a child process and talks to it.
//!
//! The client owns the process: every way out of a request that is not a clean
//! answer (timeout, cancellation that the engine ignores, a broken line, the
//! engine exiting) ends with the process killed, so a stuck or misbehaving engine
//! never outlives the action that started it. The engine runs in its own process
//! precisely so that its crash only ever shows up here as an error value.

use crate::{
    cmd, encode_line, negotiate, read_line_limited, redact_paths, truncate_utf8, CancelArgs,
    EngineError, ErrorKind, HelloArgs, HelloResult, Line, Message, Progress, ProtocolRange,
    Request, MAX_LINE_BYTES,
};
use serde_json::Value;
use std::collections::VecDeque;
use std::io::{BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How many lines of the engine's standard error are kept for the log.
const STDERR_TAIL_LINES: usize = 20;
const STDERR_LINE_BYTES: usize = 300;
/// How long an engine may take to answer a `cancel` before it is killed.
const CANCEL_GRACE: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(25);

#[derive(Debug, Clone)]
pub struct ClientOptions {
    pub client_name: String,
    pub client_version: String,
    /// Time for the process to start and answer `hello`.
    pub handshake_timeout: Duration,
    /// Extra environment variables for the engine (tests use the debug switch).
    pub env: Vec<(String, String)>,
}

impl ClientOptions {
    pub fn new(client_name: &str, client_version: &str) -> Self {
        Self {
            client_name: client_name.to_string(),
            client_version: client_version.to_string(),
            handshake_timeout: Duration::from_secs(10),
            env: Vec::new(),
        }
    }
}

#[derive(Debug)]
pub enum ClientError {
    /// The program could not be started (missing, not executable, blocked).
    Spawn(std::io::ErrorKind),
    /// No final answer within the time allowed; the process was killed.
    Timeout,
    /// The request was cancelled; the engine confirmed or was killed.
    Cancelled,
    /// The engine exited (or closed its output) while a request was open. `signal` is the
    /// signal that ended it (Unix only), e.g. 9 when the kernel's out-of-memory killer struck.
    Crashed {
        exit_code: Option<i32>,
        signal: Option<i32>,
    },
    /// The engine sent something that is not a protocol line; it was killed.
    Protocol(String),
    /// No protocol version both sides speak.
    Incompatible { engine: Option<ProtocolRange> },
    /// The engine answered with an error object.
    Engine(EngineError),
}

impl ClientError {
    /// Stable short name for logs and error codes.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Spawn(_) => "spawn",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
            Self::Crashed { .. } => "crashed",
            Self::Protocol(_) => "protocol",
            Self::Incompatible { .. } => "incompatible",
            Self::Engine(e) => e.code.as_str(),
        }
    }

    /// Whether the engine most likely died for lack of memory. A process that runs out of memory
    /// rarely gets to say so: the kernel ends it by signal (Linux sends SIGKILL from its
    /// out-of-memory killer), an allocation failure aborts it with a line on standard error, and
    /// Windows ends it with a "no memory" status. A panic is a bug, not memory, even though the
    /// engine aborts on it too. `stderr` is the tail of the engine's standard error.
    pub fn out_of_memory(&self, stderr: &[String]) -> bool {
        let Self::Crashed { exit_code, signal } = self else {
            return false;
        };
        if stderr.iter().any(|l| l.contains("memory allocation of")) {
            return true;
        }
        if stderr.iter().any(|l| l.contains("panicked at")) {
            return false;
        }
        if signal.is_some() {
            return true;
        }
        // STATUS_NO_MEMORY and STATUS_COMMIT_LIMIT (the page file is full).
        matches!(
            exit_code.map(|c| c as u32),
            Some(0xC000_0017) | Some(0xC000_012D)
        )
    }
}

/// Exit code and (Unix) signal of a finished process.
fn exit_details(status: Option<ExitStatus>) -> (Option<i32>, Option<i32>) {
    let code = status.and_then(|s| s.code());
    #[cfg(unix)]
    let signal = {
        use std::os::unix::process::ExitStatusExt;
        status.and_then(|s| s.signal())
    };
    #[cfg(not(unix))]
    let signal = None;
    (code, signal)
}

impl ClientError {
    fn crashed(status: Option<ExitStatus>) -> Self {
        let (exit_code, signal) = exit_details(status);
        Self::Crashed { exit_code, signal }
    }
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spawn(kind) => write!(f, "engine could not be started ({kind:?})"),
            Self::Timeout => f.write_str("engine did not answer in time"),
            Self::Cancelled => f.write_str("cancelled"),
            Self::Crashed {
                signal: Some(signal),
                ..
            } => write!(f, "engine was ended by signal {signal}"),
            Self::Crashed {
                exit_code: Some(code),
                ..
            } => write!(f, "engine exited with code {code}"),
            Self::Crashed { .. } => f.write_str("engine exited unexpectedly"),
            Self::Protocol(reason) => write!(f, "engine broke the protocol: {reason}"),
            Self::Incompatible { .. } => f.write_str("engine speaks no common protocol version"),
            Self::Engine(e) => write!(f, "engine error: {e}"),
        }
    }
}

impl std::error::Error for ClientError {}

enum Incoming {
    Message(Message),
    Invalid(String),
    Eof,
}

/// Per-request settings.
pub struct RequestOptions<'a> {
    pub timeout: Duration,
    /// Set from any thread to cancel the request.
    pub cancel: Option<&'a AtomicBool>,
    pub on_progress: Option<&'a mut dyn FnMut(&Progress)>,
}

impl RequestOptions<'_> {
    pub fn timeout(timeout: Duration) -> Self {
        Self {
            timeout,
            cancel: None,
            on_progress: None,
        }
    }
}

pub struct EngineClient {
    child: Child,
    stdin: Option<ChildStdin>,
    incoming: Receiver<Incoming>,
    next_id: u64,
    hello: Option<HelloResult>,
    stderr_tail: Arc<Mutex<VecDeque<String>>>,
    /// Set once the process was killed or reaped, so drop does not wait twice.
    finished: bool,
}

impl EngineClient {
    /// Starts the engine and performs the `hello` handshake.
    pub fn spawn(program: &Path, options: &ClientOptions) -> Result<Self, ClientError> {
        let mut command = Command::new(program);
        command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (key, value) in &options.env {
            command.env(key, value);
        }
        if let Some(dir) = program.parent() {
            command.current_dir(dir);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // No console window flashing up for a helper process.
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn().map_err(|e| ClientError::Spawn(e.kind()))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("stdout is piped");
        let stderr = child.stderr.take().expect("stderr is piped");

        let (tx, incoming) = mpsc::channel();
        std::thread::Builder::new()
            .name("splitter-engine-out".into())
            .spawn(move || {
                let mut reader = BufReader::new(stdout);
                loop {
                    let item = match read_line_limited(&mut reader, MAX_LINE_BYTES) {
                        Ok(Line::Complete(bytes)) => {
                            match serde_json::from_slice::<Message>(&bytes) {
                                Ok(message) => Incoming::Message(message),
                                Err(e) => Incoming::Invalid(format!(
                                    "unparsable line ({:?})",
                                    e.classify()
                                )),
                            }
                        }
                        Ok(Line::TooLong) => Incoming::Invalid("line too long".into()),
                        Ok(Line::Eof) | Err(_) => Incoming::Eof,
                    };
                    let stop = matches!(item, Incoming::Eof);
                    if tx.send(item).is_err() || stop {
                        return;
                    }
                }
            })
            .map_err(|e| ClientError::Spawn(e.kind()))?;

        let stderr_tail = Arc::new(Mutex::new(VecDeque::new()));
        let tail = Arc::clone(&stderr_tail);
        // Draining standard error keeps a chatty engine from blocking on a full pipe.
        let _ = std::thread::Builder::new()
            .name("splitter-engine-err".into())
            .spawn(move || {
                let mut reader = BufReader::new(stderr);
                loop {
                    let bytes = match read_line_limited(&mut reader, 64 * 1024) {
                        Ok(Line::Complete(bytes)) => bytes,
                        Ok(Line::TooLong) => b"<long line>".to_vec(),
                        Ok(Line::Eof) | Err(_) => return,
                    };
                    let mut text = redact_paths(&String::from_utf8_lossy(&bytes));
                    truncate_utf8(&mut text, STDERR_LINE_BYTES);
                    if let Ok(mut tail) = tail.lock() {
                        if tail.len() == STDERR_TAIL_LINES {
                            tail.pop_front();
                        }
                        tail.push_back(text);
                    }
                }
            });

        let mut client = Self {
            child,
            stdin,
            incoming,
            next_id: 1,
            hello: None,
            stderr_tail,
            finished: false,
        };
        let args = HelloArgs {
            protocol: ProtocolRange::SUPPORTED,
            client: options.client_name.clone(),
            client_version: options.client_version.clone(),
        };
        let data = match client.request(
            cmd::HELLO,
            serde_json::to_value(args).expect("hello args serialise"),
            RequestOptions::timeout(options.handshake_timeout),
        ) {
            Ok(data) => data,
            Err(ClientError::Engine(e)) if e.code == ErrorKind::ProtocolUnsupported => {
                let engine = match (
                    e.params.get("min").and_then(|v| v.parse().ok()),
                    e.params.get("max").and_then(|v| v.parse().ok()),
                ) {
                    (Some(min), Some(max)) => Some(ProtocolRange { min, max }),
                    _ => None,
                };
                client.kill();
                return Err(ClientError::Incompatible { engine });
            }
            Err(e) => return Err(e),
        };
        let hello: HelloResult = match serde_json::from_value(data) {
            Ok(hello) => hello,
            Err(e) => {
                client.kill();
                return Err(ClientError::Protocol(format!(
                    "bad hello answer ({:?})",
                    e.classify()
                )));
            }
        };
        // A well-behaved engine never agrees on a version we did not offer; trust nothing.
        if negotiate(
            ProtocolRange::SUPPORTED,
            ProtocolRange {
                min: hello.protocol,
                max: hello.protocol,
            },
        )
        .is_none()
        {
            client.kill();
            return Err(ClientError::Incompatible { engine: None });
        }
        client.hello = Some(hello);
        Ok(client)
    }

    pub fn hello(&self) -> &HelloResult {
        self.hello.as_ref().expect("set by spawn")
    }

    /// Last lines the engine wrote to standard error, paths already redacted.
    pub fn stderr_tail(&self) -> Vec<String> {
        self.stderr_tail
            .lock()
            .map(|tail| tail.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    fn send(&mut self, request: &Request) -> Result<(), ClientError> {
        let line = encode_line(request);
        let Some(stdin) = self.stdin.as_mut() else {
            return Err(ClientError::Crashed {
                exit_code: None,
                signal: None,
            });
        };
        if stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.flush())
            .is_err()
        {
            // A closed pipe means the engine is gone; report it like a crash.
            let status = self.reap(Duration::from_millis(500));
            return Err(ClientError::crashed(status));
        }
        Ok(())
    }

    /// Sends one request and waits for its final answer.
    pub fn request(
        &mut self,
        command: &str,
        args: Value,
        mut options: RequestOptions<'_>,
    ) -> Result<Value, ClientError> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&Request {
            id,
            cmd: command.to_string(),
            args,
        })?;
        let deadline = Instant::now() + options.timeout;
        let mut cancel_deadline: Option<Instant> = None;
        loop {
            let now = Instant::now();
            if cancel_deadline.is_none()
                && options
                    .cancel
                    .is_some_and(|flag| flag.load(Ordering::Relaxed))
            {
                let cancel_id = self.next_id;
                self.next_id += 1;
                let args =
                    serde_json::to_value(CancelArgs { target: id }).expect("cancel args serialise");
                if self
                    .send(&Request {
                        id: cancel_id,
                        cmd: cmd::CANCEL.into(),
                        args,
                    })
                    .is_err()
                {
                    self.kill();
                    return Err(ClientError::Cancelled);
                }
                cancel_deadline = Some(now + CANCEL_GRACE);
            }
            if let Some(limit) = cancel_deadline {
                if now >= limit {
                    self.kill();
                    return Err(ClientError::Cancelled);
                }
            }
            if now >= deadline {
                self.kill();
                return Err(ClientError::Timeout);
            }
            match self.incoming.recv_timeout(POLL.min(deadline - now)) {
                Ok(Incoming::Message(message)) => match message {
                    Message::Progress { id: got, progress } if got == id => {
                        if let Some(callback) = options.on_progress.as_mut() {
                            callback(&progress);
                        }
                    }
                    Message::Result { id: got, data } if got == id => return Ok(data),
                    Message::Error {
                        id: Some(got),
                        error,
                    } if got == id => {
                        return Err(if error.code == ErrorKind::Cancelled {
                            ClientError::Cancelled
                        } else {
                            ClientError::Engine(error)
                        });
                    }
                    // An error the engine could not tie to a request answers the line we just sent.
                    Message::Error { id: None, error } => return Err(ClientError::Engine(error)),
                    // Answers to an earlier, abandoned request or to our cancel.
                    _ => {}
                },
                Ok(Incoming::Invalid(reason)) => {
                    self.kill();
                    return Err(ClientError::Protocol(reason));
                }
                Ok(Incoming::Eof) | Err(RecvTimeoutError::Disconnected) => {
                    let status = self.reap(Duration::from_secs(1));
                    return Err(ClientError::crashed(status));
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
        }
    }

    /// Asks the engine to exit and waits for it; kills it if it does not.
    pub fn shutdown(mut self, timeout: Duration) -> Result<(), ClientError> {
        let result = self
            .request(cmd::SHUTDOWN, Value::Null, RequestOptions::timeout(timeout))
            .map(|_| ());
        // Closing stdin is the second signal: the engine also exits at end of input.
        self.stdin = None;
        if self.reap(timeout).is_none() {
            self.kill();
        }
        result
    }

    /// Waits up to `timeout` for the process to exit on its own.
    fn reap(&mut self, timeout: Duration) -> Option<ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.finished = true;
                    return Some(status);
                }
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(10))
                }
                _ => return None,
            }
        }
    }

    pub fn kill(&mut self) {
        if self.finished {
            return;
        }
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
        self.finished = true;
    }
}

impl Drop for EngineClient {
    fn drop(&mut self) {
        self.kill();
    }
}
