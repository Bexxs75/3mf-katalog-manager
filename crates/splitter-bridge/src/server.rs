//! The app's end of the channel.
//!
//! [`RunningBridge::start`] makes the private folder, a new session token, the token file and the
//! listening socket (pipe), and opens the [`AccessGate`]. Each connection is checked in this
//! order: same user at the other end, then the hello with the token (compared in constant time)
//! within the handshake time, then a free slot in the gate. Requests are served one at a time per
//! connection, with a size limit per frame, a rate limit (injected clock) and an idle limit.
//!
//! A connection's watchdog knows three phases: waiting for a request (the idle limit runs), the
//! backend working on one (bounded by the backend itself: size and time limits of copies and
//! engine runs), and writing the answer, which has a limit of its own (`write_timeout`). A client
//! that sends requests but stops reading cannot keep a slot that way: its write runs out, the
//! connection is closed and cleaned up like any other that ends (SEC-004). On Unix every write
//! also has `SO_SNDTIMEO`; on Windows the watchdog cancels the blocked write.
//!
//! Switching off ([`RunningBridge::stop`], also on drop) follows the revoke order: close the gate
//! (no bridge owner of any epoch is accepted from now on), let the backend drop open proposals and
//! approvals, revoke handles and cancel jobs, close every connection, stop accepting, and only then
//! remove the socket and the token file. A connection that ends (disconnect, idle expiry, a broken
//! frame) is ended in the gate first and then cleaned up by the backend the same way.
//!
//! Before a result goes out, the gate is asked again: a request that was still running when access
//! ended gets `revoked`, not its result.
use crate::frame::{read_frame, write_frame, FrameError};
use crate::proto::{
    Call, ErrorBody, ErrorCode, HelloFrame, Request, Response, ServerHello, Welcome,
    PROTOCOL_VERSION,
};
use crate::sys::{self, Closer, Conn, FileId, Listener};
use crate::token::SessionToken;
use crate::TokenFile;
use serde_json::Value;
use splitter_session::{AccessGate, Clock, Owner};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// What the app does with a request of a live, authenticated connection.
pub trait Backend: Send + Sync + 'static {
    fn call(&self, owner: Owner, call: Call) -> Result<Value, ErrorBody>;
    /// `owner`'s connection ended (it is already ended in the gate): drop its open proposals,
    /// revoke its handles, cancel its jobs.
    fn connection_ended(&self, owner: Owner);
    /// Access is being switched off (the gate is already closed): drop every open proposal and
    /// approval of the bridge, revoke every bridge handle, cancel every bridge job.
    fn revoke_all(&self);
    /// The number of live connections changed (for the app's display).
    fn connections_changed(&self, _live: usize) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Connections at the same time, authenticated or not.
    pub max_connections: usize,
    /// Largest request frame, bytes.
    pub max_request_bytes: usize,
    /// Largest answer frame, bytes.
    pub max_response_bytes: usize,
    /// Time for the hello after connecting.
    pub handshake_timeout: Duration,
    /// A connection without a request for this long is closed (its proposals go with it).
    pub idle_timeout: Duration,
    /// Longest time for writing one answer; a client that does not read it is disconnected.
    pub write_timeout: Duration,
    /// Requests allowed at once, then one per `rate_refill_ms`.
    pub rate_burst: u32,
    pub rate_refill_ms: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_connections: 2,
            max_request_bytes: 256 * 1024,
            max_response_bytes: 8 * 1024 * 1024,
            handshake_timeout: Duration::from_secs(5),
            idle_timeout: Duration::from_secs(30 * 60),
            write_timeout: Duration::from_secs(30),
            rate_burst: 30,
            rate_refill_ms: 1_000,
        }
    }
}

/// Largest hello frame, bytes.
const MAX_HELLO_BYTES: usize = 4 * 1024;

struct Shared {
    gate: AccessGate,
    backend: Arc<dyn Backend>,
    limits: Limits,
    clock: Arc<dyn Clock>,
    token: SessionToken,
    stopping: AtomicBool,
    next_slot: AtomicU64,
    /// Every open connection (also before its hello), to close them on stop.
    conns: Mutex<HashMap<u64, Closer>>,
    threads: Mutex<Vec<JoinHandle<()>>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub struct RunningBridge {
    shared: Arc<Shared>,
    listener: Arc<Listener>,
    accept: Option<JoinHandle<()>>,
    token_path: PathBuf,
    token_id: FileId,
    stopped: bool,
}

impl std::fmt::Debug for RunningBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningBridge")
            .field("epoch", &self.shared.gate.epoch())
            .finish_non_exhaustive()
    }
}

impl RunningBridge {
    /// Switches the bridge on in `dir`: new token, new token file, new socket (pipe), gate open.
    pub fn start(
        dir: &Path,
        gate: AccessGate,
        backend: Arc<dyn Backend>,
        limits: Limits,
        clock: Arc<dyn Clock>,
    ) -> io::Result<Self> {
        sys::prepare_private_dir(dir)?;
        let token = SessionToken::generate().map_err(|_| io::Error::other("no randomness"))?;
        let (listener, endpoint) = Listener::bind(dir)?;
        let token_path = dir.join(sys::TOKEN_FILE);
        let content = serde_json::to_vec(&TokenFile {
            protocol: PROTOCOL_VERSION,
            token: token.expose().to_string(),
            pipe: endpoint.pipe_name().map(str::to_owned),
        })
        .map_err(io::Error::other)?;
        let token_id = match sys::write_private_file(&token_path, &content) {
            Ok(id) => id,
            Err(e) => {
                listener.remove();
                return Err(e);
            }
        };
        gate.open();
        let shared = Arc::new(Shared {
            gate,
            backend,
            limits,
            clock,
            token,
            stopping: AtomicBool::new(false),
            next_slot: AtomicU64::new(0),
            conns: Mutex::new(HashMap::new()),
            threads: Mutex::new(Vec::new()),
        });
        let listener = Arc::new(listener);
        let accept = {
            let (shared, listener) = (Arc::clone(&shared), Arc::clone(&listener));
            thread::Builder::new()
                .name("splitter-bridge-accept".into())
                .spawn(move || accept_loop(&shared, &listener))?
        };
        Ok(Self {
            shared,
            listener,
            accept: Some(accept),
            token_path,
            token_id,
            stopped: false,
        })
    }

    pub fn epoch(&self) -> u64 {
        self.shared.gate.epoch()
    }

    /// Authenticated connections now.
    pub fn connections(&self) -> usize {
        self.shared.gate.live_connections()
    }

    /// Switches the bridge off in the revoke order (see the module comment). Idempotent.
    pub fn stop(&mut self) {
        if self.stopped {
            return;
        }
        self.stopped = true;
        let shared = &self.shared;
        // 1. Lock access: from here on no bridge owner of any epoch gets anything.
        shared.gate.close();
        // 2. Open proposals and approvals, handles, jobs of the bridge.
        shared.backend.revoke_all();
        // 3. Close every connection (a blocked read returns at once).
        shared.stopping.store(true, Ordering::SeqCst);
        for closer in lock(&shared.conns).values() {
            closer.close();
        }
        // 4. Stop accepting and wait for every connection thread.
        self.listener.wake();
        if let Some(accept) = self.accept.take() {
            let _ = accept.join();
        }
        let threads: Vec<JoinHandle<()>> = lock(&shared.threads).drain(..).collect();
        for t in threads {
            let _ = t.join();
        }
        // 5. Only now: the socket (pipe) and the token file go.
        self.listener.remove();
        sys::remove_if_ours(&self.token_path, self.token_id);
        shared.backend.connections_changed(0);
    }
}

impl Drop for RunningBridge {
    fn drop(&mut self) {
        self.stop();
    }
}

fn accept_loop(shared: &Arc<Shared>, listener: &Arc<Listener>) {
    loop {
        let accepted = listener.accept();
        if shared.stopping.load(Ordering::SeqCst) {
            break;
        }
        let conn = match accepted {
            Ok(conn) => conn,
            Err(_) => {
                // Out of descriptors or a client that went away during accept: do not spin.
                thread::sleep(Duration::from_millis(50));
                continue;
            }
        };
        let Ok(closer) = conn.closer() else { continue };
        // Also bounds the refusal below, written on this thread.
        if conn.set_write_timeout(shared.limits.write_timeout).is_err() {
            continue;
        }
        let slot = shared.next_slot.fetch_add(1, Ordering::SeqCst);
        {
            let mut conns = lock(&shared.conns);
            if conns.len() >= shared.limits.max_connections {
                drop(conns);
                refuse(conn, ErrorCode::TooManyConnections);
                continue;
            }
            conns.insert(slot, closer);
        }
        let worker = {
            let shared = Arc::clone(shared);
            thread::Builder::new()
                .name("splitter-bridge-conn".into())
                .spawn(move || serve(&shared, slot, conn))
        };
        match worker {
            Ok(handle) => {
                let mut threads = lock(&shared.threads);
                threads.retain(|t| !t.is_finished());
                threads.push(handle);
            }
            Err(_) => {
                lock(&shared.conns).remove(&slot);
            }
        }
    }
}

/// Tells a client why it is turned away, then closes. Best effort.
fn refuse(mut conn: Conn, code: ErrorCode) {
    let hello = ServerHello {
        welcome: None,
        error: Some(code.into()),
    };
    if let Ok(body) = serde_json::to_vec(&hello) {
        let _ = write_frame(&mut conn, &body, MAX_HELLO_BYTES);
    }
}

/// Ticks for the watchdog of one connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tick {
    /// The backend works on a request (its own limits bound it): no idle limit meanwhile.
    Busy,
    /// An answer is being written: the write limit runs.
    Writing,
    /// Waiting for the next request: the idle limit runs.
    Waiting,
}

/// How long the watchdog lets a phase last before it closes the connection; `None`: no limit.
fn phase_limit(tick: Tick, idle: Duration, write: Duration) -> Option<Duration> {
    match tick {
        Tick::Busy => None,
        Tick::Writing => Some(write),
        Tick::Waiting => Some(idle),
    }
}

/// Closes the connection when the client stays silent too long (handshake, then idle) or does
/// not take an answer in time.
struct Watchdog {
    tx: Option<Sender<Tick>>,
    handle: Option<JoinHandle<()>>,
}

impl Watchdog {
    fn start(closer: Closer, first: Duration, idle: Duration, write: Duration) -> io::Result<Self> {
        let (tx, rx) = channel();
        let handle = thread::Builder::new()
            .name("splitter-bridge-watchdog".into())
            .spawn(move || {
                let mut wait = Some(first);
                loop {
                    let tick = match wait {
                        Some(t) => rx.recv_timeout(t),
                        None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };
                    match tick {
                        Ok(tick) => wait = phase_limit(tick, idle, write),
                        Err(RecvTimeoutError::Timeout) => {
                            closer.close();
                            break;
                        }
                        Err(RecvTimeoutError::Disconnected) => break,
                    }
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            handle: Some(handle),
        })
    }

    fn tick(&self, tick: Tick) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(tick);
        }
    }
}

impl Drop for Watchdog {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

/// Requests a connection may still make: a bucket of `burst` requests that refills by one every
/// `refill_ms`, measured with the injected clock.
struct RateLimit {
    capacity_ms: u64,
    refill_ms: u64,
    level_ms: u64,
    last_ms: u64,
}

impl RateLimit {
    fn new(limits: &Limits, now_ms: u64) -> Self {
        let refill_ms = limits.rate_refill_ms.max(1);
        let capacity_ms = refill_ms.saturating_mul(u64::from(limits.rate_burst.max(1)));
        Self {
            capacity_ms,
            refill_ms,
            level_ms: capacity_ms,
            last_ms: now_ms,
        }
    }

    fn take(&mut self, now_ms: u64) -> bool {
        let gained = now_ms.saturating_sub(self.last_ms);
        self.last_ms = self.last_ms.max(now_ms);
        self.level_ms = self.level_ms.saturating_add(gained).min(self.capacity_ms);
        if self.level_ms >= self.refill_ms {
            self.level_ms -= self.refill_ms;
            true
        } else {
            false
        }
    }
}

fn send(conn: &mut Conn, response: &Response, max: usize) -> Result<(), FrameError> {
    let body =
        serde_json::to_vec(response).map_err(|_| FrameError::Io(io::ErrorKind::InvalidData))?;
    if body.len() > max {
        let too_big = Response {
            id: response.id,
            ok: None,
            error: Some(ErrorCode::TooLarge.into()),
        };
        let body =
            serde_json::to_vec(&too_big).map_err(|_| FrameError::Io(io::ErrorKind::InvalidData))?;
        return write_frame(conn, &body, max);
    }
    write_frame(conn, &body, max)
}

fn error(id: Option<u64>, body: ErrorBody) -> Response {
    Response {
        id,
        ok: None,
        error: Some(body),
    }
}

/// The id of a request that did not parse, if it has a plain numeric one (nothing else is read
/// from a refused request).
fn id_of(raw: &[u8]) -> Option<u64> {
    serde_json::from_slice::<Value>(raw)
        .ok()?
        .get("id")?
        .as_u64()
}

fn serve(shared: &Arc<Shared>, slot: u64, mut conn: Conn) {
    let owner = match conn.closer() {
        Ok(closer) => match Watchdog::start(
            closer,
            shared.limits.handshake_timeout,
            shared.limits.idle_timeout,
            shared.limits.write_timeout,
        ) {
            Ok(watchdog) => {
                let owner = serve_with(shared, &mut conn, &watchdog);
                drop(watchdog);
                owner
            }
            Err(_) => None,
        },
        Err(_) => None,
    };
    let _ = conn.flush();
    drop(conn);
    lock(&shared.conns).remove(&slot);
    if let Some(owner) = owner {
        // Ended in the gate first, then cleaned up: nothing new for this owner meanwhile.
        shared.gate.end(owner);
        shared.backend.connection_ended(owner);
        shared
            .backend
            .connections_changed(shared.gate.live_connections());
    }
}

/// Serves one connection; returns its owner once it was admitted.
fn serve_with(shared: &Arc<Shared>, conn: &mut Conn, watchdog: &Watchdog) -> Option<Owner> {
    // The other end must run as this user; otherwise it learns nothing, not even an error code.
    if !conn.peer_is_same_user().unwrap_or(false) {
        return None;
    }
    let hello = match read_frame(conn, MAX_HELLO_BYTES) {
        Ok(raw) => raw,
        Err(FrameError::TooLarge) => {
            refuse_on(conn, ErrorCode::TooLarge);
            return None;
        }
        Err(_) => return None,
    };
    let Ok(hello) = serde_json::from_slice::<HelloFrame>(&hello) else {
        refuse_on(conn, ErrorCode::Unauthorized);
        return None;
    };
    // The token is checked before the version, so a client without it learns nothing.
    if !shared.token.matches(&hello.hello.token) {
        refuse_on(conn, ErrorCode::Unauthorized);
        return None;
    }
    if hello.hello.protocol != PROTOCOL_VERSION {
        refuse_on(conn, ErrorCode::ProtocolVersion);
        return None;
    }
    let Ok(owner) = shared.gate.admit() else {
        refuse_on(conn, ErrorCode::Revoked);
        return None;
    };
    let welcome = ServerHello {
        welcome: Some(Welcome {
            protocol: PROTOCOL_VERSION,
        }),
        error: None,
    };
    let Ok(body) = serde_json::to_vec(&welcome) else {
        return Some(owner);
    };
    if write_frame(conn, &body, MAX_HELLO_BYTES).is_err() {
        return Some(owner);
    }
    watchdog.tick(Tick::Waiting);
    shared
        .backend
        .connections_changed(shared.gate.live_connections());
    let mut rate = RateLimit::new(&shared.limits, shared.clock.now_ms());
    let max_out = shared.limits.max_response_bytes;
    loop {
        let raw = match read_frame(conn, shared.limits.max_request_bytes) {
            Ok(raw) => raw,
            Err(FrameError::TooLarge) => {
                watchdog.tick(Tick::Writing);
                let _ = send(conn, &error(None, ErrorCode::TooLarge.into()), max_out);
                return Some(owner);
            }
            Err(_) => return Some(owner),
        };
        if !shared.gate.allows(owner) {
            watchdog.tick(Tick::Writing);
            let _ = send(
                conn,
                &error(id_of(&raw), ErrorCode::Revoked.into()),
                max_out,
            );
            return Some(owner);
        }
        if !rate.take(shared.clock.now_ms()) {
            watchdog.tick(Tick::Writing);
            if send(
                conn,
                &error(id_of(&raw), ErrorCode::RateLimited.into()),
                max_out,
            )
            .is_err()
            {
                return Some(owner);
            }
            watchdog.tick(Tick::Waiting);
            continue;
        }
        let response = match serde_json::from_slice::<Request>(&raw) {
            Err(_) => error(id_of(&raw), ErrorCode::BadRequest.into()),
            Ok(request) => {
                let id = Some(request.id);
                // Only the backend's own work runs without a watchdog limit.
                watchdog.tick(Tick::Busy);
                let outcome = shared.backend.call(owner, request.call);
                watchdog.tick(Tick::Writing);
                // Asked again before anything goes out: access may have ended meanwhile.
                if !shared.gate.allows(owner) {
                    let _ = send(conn, &error(id, ErrorCode::Revoked.into()), max_out);
                    return Some(owner);
                }
                match outcome {
                    Ok(value) => Response {
                        id,
                        ok: Some(value),
                        error: None,
                    },
                    Err(body) => error(id, body),
                }
            }
        };
        watchdog.tick(Tick::Writing);
        if send(conn, &response, max_out).is_err() {
            return Some(owner);
        }
        watchdog.tick(Tick::Waiting);
    }
}

fn refuse_on(conn: &mut Conn, code: ErrorCode) {
    let hello = ServerHello {
        welcome: None,
        error: Some(code.into()),
    };
    if let Ok(body) = serde_json::to_vec(&hello) {
        let _ = write_frame(conn, &body, MAX_HELLO_BYTES);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_limit_counts_requests_against_the_injected_clock() {
        let limits = Limits {
            rate_burst: 3,
            rate_refill_ms: 100,
            ..Limits::default()
        };
        let mut rate = RateLimit::new(&limits, 1_000);
        assert!(rate.take(1_000) && rate.take(1_000) && rate.take(1_000));
        assert!(!rate.take(1_000), "burst used up");
        assert!(!rate.take(1_099));
        assert!(rate.take(1_100), "one more after one refill");
        assert!(!rate.take(1_100));
        assert!(rate.take(10_000) && rate.take(10_000) && rate.take(10_000));
        assert!(!rate.take(10_000), "never more than the burst");
        assert!(!rate.take(5_000), "a clock going back gives nothing");
    }

    #[test]
    fn only_backend_work_runs_without_a_watchdog_limit() {
        let (idle, write) = (Duration::from_secs(1800), Duration::from_secs(30));
        assert_eq!(phase_limit(Tick::Busy, idle, write), None);
        assert_eq!(phase_limit(Tick::Writing, idle, write), Some(write));
        assert_eq!(phase_limit(Tick::Waiting, idle, write), Some(idle));
        assert_eq!(Limits::default().write_timeout, write);
    }

    #[test]
    fn refused_requests_name_only_a_plain_id() {
        assert_eq!(id_of(br#"{"id": 7, "call": "x"}"#), Some(7));
        assert_eq!(id_of(br#"{"id": "7"}"#), None);
        assert_eq!(id_of(b"not json"), None);
    }
}
