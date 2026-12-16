//! The model splitter engine: a separate program the catalog starts and drives
//! over the line protocol of `splitter-protocol`.
//!
//! This crate is the frame: session handling, version agreement, file
//! arguments with limits, progress, cancellation and error objects. The geometry
//! (cutting, capping, colour regions, ...) plugs in through [`geometry::Backend`]
//! once its library is chosen, without touching the protocol handling here.

use serde_json::{json, Value};
use splitter_protocol::{
    cmd, encode_line, negotiate, read_line_limited, CancelArgs, Capabilities, CutPlaneArgs,
    EngineError, ErrorKind, HelloArgs, HelloResult, Limits, Line, Message, PathArgs, Progress,
    ProtocolRange, Request, VersionResult, DEFAULT_MAX_FILE_BYTES, ENGINE_NAME, MAX_LINE_BYTES,
};
use std::io::{BufRead, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

mod bed;
mod caps;
pub mod geometry;
mod jobs;
pub mod mesh_io;
mod ops_add_connectors;
mod ops_check_mesh;
mod ops_colorlayer;
mod ops_colorsplit;
mod ops_describe_model;
mod ops_fit_to_printer;
mod ops_mesh;
mod ops_objects;
mod ops_paint_apply;
mod ops_probe_surface;
mod ops_repair_mesh;
mod ops_simplify_mesh;
mod ops_smooth_paint;
#[cfg_attr(not(feature = "manifold"), allow(dead_code))]
mod plate_layout;
mod project;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone)]
pub struct Config {
    pub max_file_bytes: u64,
    /// Enables the `debug.*` commands.
    pub debug: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            debug: false,
        }
    }
}

impl Config {
    pub fn from_env() -> Self {
        Self {
            debug: std::env::var(splitter_protocol::DEBUG_ENV).is_ok_and(|v| v == "1"),
            max_file_bytes: std::env::var(splitter_protocol::MAX_FILE_BYTES_ENV)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(DEFAULT_MAX_FILE_BYTES),
        }
    }
}

/// Serialised access to standard output; every message is one write plus flush.
#[derive(Clone)]
struct Out {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    broken: Arc<AtomicBool>,
}

impl Out {
    fn send(&self, message: &Message) {
        self.raw(encode_line(message).as_bytes());
    }

    fn raw(&self, bytes: &[u8]) {
        let Ok(mut writer) = self.writer.lock() else {
            return;
        };
        // A failed write means the catalog is gone; the main loop stops on it.
        if writer
            .write_all(bytes)
            .and_then(|_| writer.flush())
            .is_err()
        {
            self.broken.store(true, Ordering::Relaxed);
        }
    }

    fn result(&self, id: u64, data: Value) {
        self.send(&Message::Result { id, data });
    }

    fn error(&self, id: Option<u64>, error: EngineError) {
        self.send(&Message::Error { id, error });
    }
}

/// Throttled progress for one job: at most every 100 ms, plus the final value.
pub(crate) struct ProgressSink<'a> {
    out: &'a Out,
    id: u64,
    stage: &'static str,
    last: Option<Instant>,
}

impl ProgressSink<'_> {
    /// Switches to the next named step; its first report always goes out.
    pub(crate) fn set_stage(&mut self, stage: &'static str) {
        self.stage = stage;
        self.last = None;
    }

    pub(crate) fn report(&mut self, done: u64, total: Option<u64>) {
        let now = Instant::now();
        let finished = total.is_some_and(|t| done >= t);
        if !finished
            && self
                .last
                .is_some_and(|last| now.duration_since(last) < Duration::from_millis(100))
        {
            return;
        }
        self.last = Some(now);
        self.out.send(&Message::Progress {
            id: self.id,
            progress: Progress {
                done,
                total,
                stage: self.stage.into(),
            },
        });
    }
}

struct RunningJob {
    id: u64,
    cancel: Arc<AtomicBool>,
}

struct Session {
    out: Out,
    config: Config,
    ready: bool,
    job: Arc<Mutex<Option<RunningJob>>>,
    handle: Option<JoinHandle<()>>,
}

/// Runs one session until `shutdown`, end of input or a broken output. Returns
/// the process exit code.
pub fn serve<R: BufRead, W: Write + Send + 'static>(
    mut input: R,
    output: W,
    config: Config,
) -> i32 {
    let out = Out {
        writer: Arc::new(Mutex::new(Box::new(output))),
        broken: Arc::new(AtomicBool::new(false)),
    };
    let mut session = Session {
        out,
        config,
        ready: false,
        job: Arc::new(Mutex::new(None)),
        handle: None,
    };
    loop {
        if session.out.broken.load(Ordering::Relaxed) {
            session.stop_job();
            return 1;
        }
        let line = match read_line_limited(&mut input, MAX_LINE_BYTES) {
            Ok(Line::Complete(line)) => line,
            Ok(Line::TooLong) => {
                session.out.error(
                    None,
                    EngineError::new(ErrorKind::LineTooLong).param("max", MAX_LINE_BYTES),
                );
                continue;
            }
            // End of input: the catalog closed the pipe or died. Nobody is left to answer.
            Ok(Line::Eof) | Err(_) => {
                session.stop_job();
                return 0;
            }
        };
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let request = match parse_request(&line) {
            Ok(request) => request,
            Err((id, error)) => {
                session.out.error(id, error);
                continue;
            }
        };
        if request.cmd == cmd::SHUTDOWN {
            session.stop_job();
            session.out.result(request.id, json!({}));
            return 0;
        }
        session.handle(request);
    }
}

fn parse_request(line: &[u8]) -> Result<Request, (Option<u64>, EngineError)> {
    let value: Value = serde_json::from_slice(line).map_err(|e| {
        (
            None,
            EngineError::new(ErrorKind::BadRequest).detail(format!("json: {:?}", e.classify())),
        )
    })?;
    let id = value.get("id").and_then(Value::as_u64);
    serde_json::from_value(value).map_err(|e| {
        (
            id,
            EngineError::new(ErrorKind::BadRequest).detail(short_serde(&e)),
        )
    })
}

fn short_serde(e: &serde_json::Error) -> String {
    let mut text = e.to_string();
    splitter_protocol::truncate_utf8(&mut text, 120);
    text
}

fn args<T: serde::de::DeserializeOwned>(value: Value) -> Result<T, EngineError> {
    serde_json::from_value(value)
        .map_err(|e| EngineError::new(ErrorKind::BadRequest).detail(short_serde(&e)))
}

impl Session {
    fn handle(&mut self, request: Request) {
        let Request {
            id,
            cmd: command,
            args: raw,
        } = request;
        if command != cmd::HELLO && !self.ready {
            self.out
                .error(Some(id), EngineError::new(ErrorKind::NotReady));
            return;
        }
        let answer: Result<Value, EngineError> = match command.as_str() {
            cmd::HELLO => self.hello(raw),
            cmd::VERSION => Ok(json!(VersionResult {
                engine: ENGINE_NAME.into(),
                version: VERSION.into(),
                protocol: ProtocolRange::SUPPORTED
            })),
            cmd::CAPABILITIES => Ok(json!(self.capabilities())),
            cmd::PING => Ok(json!({ "pong": true, "echo": raw })),
            cmd::CANCEL => self.cancel(raw),
            cmd::CHECKSUM => {
                return match args::<PathArgs>(raw) {
                    Ok(path) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            jobs::checksum(&path.path, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::FIT_TO_PRINTER | cmd::PLAN_FIT => {
                let preview = command == cmd::PLAN_FIT;
                return match args::<splitter_protocol::FitToPrinterArgs>(raw) {
                    Ok(fit) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_fit_to_printer::run(fit, preview, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::CHECK_MESH => {
                return match args::<splitter_protocol::CheckMeshArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_check_mesh::run(args, max, cancel, progress)
                        })
                    }
                    Err(_) => self.out.error(
                        Some(id),
                        EngineError::new(ErrorKind::BadRequest).detail("invalid_arguments"),
                    ),
                };
            }
            cmd::REPAIR_MESH => {
                return match args::<splitter_protocol::RepairMeshArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_repair_mesh::run(args, max, cancel, progress)
                        })
                    }
                    Err(_) => self.out.error(
                        Some(id),
                        EngineError::new(ErrorKind::BadRequest).detail("invalid_arguments"),
                    ),
                };
            }
            cmd::SIMPLIFY_MESH => {
                return match args::<splitter_protocol::SimplifyMeshArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_simplify_mesh::run(args, max, cancel, progress)
                        })
                    }
                    Err(_) => self.out.error(
                        Some(id),
                        EngineError::new(ErrorKind::BadRequest).detail("invalid_arguments"),
                    ),
                };
            }
            cmd::ADD_CONNECTORS | cmd::PLAN_CONNECTORS => {
                let plan = command == cmd::PLAN_CONNECTORS;
                return match args::<splitter_protocol::AddConnectorsArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            if plan {
                                ops_add_connectors::plan(args, max, cancel, progress)
                            } else {
                                ops_add_connectors::run(args, max, cancel, progress)
                            }
                        })
                    }
                    Err(_) => self.out.error(
                        Some(id),
                        EngineError::new(ErrorKind::BadRequest).detail("invalid_arguments"),
                    ),
                };
            }
            cmd::CUT_PLANE => {
                let Some(backend) =
                    geometry::backend().filter(|b| b.offers(splitter_protocol::OP_PLANE_CUT))
                else {
                    return self.out.error(
                        Some(id),
                        EngineError::new(ErrorKind::Unsupported)
                            .param("operation", splitter_protocol::OP_PLANE_CUT),
                    );
                };
                return match args::<CutPlaneArgs>(raw) {
                    Ok(cut) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            jobs::cut_plane(cut, backend, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::LIST_OBJECTS => {
                return match args::<splitter_protocol::ListObjectsArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_objects::list(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::DESCRIBE_MODEL => {
                return match args::<splitter_protocol::DescribeModelArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_describe_model::run(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::PROBE_SURFACE => {
                return match args::<splitter_protocol::ProbeSurfaceArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_probe_surface::run(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::SELECT_OBJECTS => {
                return match args::<splitter_protocol::SelectObjectsArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_objects::select(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::ANALYZE_COLORS => {
                return match args::<splitter_protocol::AnalyzeColorsArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_colorsplit::analyze(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::COLOR_SPLIT => {
                return match args::<splitter_protocol::ColorSplitArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_colorsplit::split(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::SMOOTH_PAINT => {
                return match args::<splitter_protocol::SmoothPaintArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_smooth_paint::smooth(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::PAINT_APPLY => {
                return match args::<splitter_protocol::PaintApplyArgs>(raw) {
                    Ok(args) => {
                        let max = self.config.max_file_bytes;
                        self.start_job(id, "read", move |cancel, progress| {
                            ops_paint_apply::apply(args, max, cancel, progress)
                        })
                    }
                    Err(e) => self.out.error(Some(id), e),
                };
            }
            cmd::DEBUG_WAIT if self.config.debug => {
                let ms = raw.get("ms").and_then(Value::as_u64).unwrap_or(1000);
                return self.start_job(id, "wait", move |cancel, progress| {
                    jobs::wait(ms, cancel, progress)
                });
            }
            cmd::DEBUG_CRASH if self.config.debug => std::process::exit(101),
            cmd::DEBUG_GARBAGE if self.config.debug => {
                self.out.raw(b"this is not a protocol line\n");
                return;
            }
            _ => {
                let mut name = command.clone();
                splitter_protocol::truncate_utf8(&mut name, 64);
                Err(EngineError::new(ErrorKind::UnknownCommand).param("cmd", name))
            }
        };
        match answer {
            Ok(data) => self.out.result(id, data),
            Err(error) => self.out.error(Some(id), error),
        }
    }

    fn hello(&mut self, raw: Value) -> Result<Value, EngineError> {
        let hello: HelloArgs = args(raw)?;
        let Some(protocol) = negotiate(ProtocolRange::SUPPORTED, hello.protocol) else {
            return Err(EngineError::new(ErrorKind::ProtocolUnsupported)
                .param("min", ProtocolRange::SUPPORTED.min)
                .param("max", ProtocolRange::SUPPORTED.max));
        };
        self.ready = true;
        Ok(json!(HelloResult {
            protocol,
            engine: ENGINE_NAME.into(),
            version: VERSION.into(),
            limits: Limits {
                max_line_bytes: MAX_LINE_BYTES as u64,
                max_file_bytes: self.config.max_file_bytes
            },
        }))
    }

    fn capabilities(&self) -> Capabilities {
        let mut commands: Vec<String> = [
            cmd::HELLO,
            cmd::VERSION,
            cmd::CAPABILITIES,
            cmd::PING,
            cmd::SHUTDOWN,
            cmd::CANCEL,
            cmd::CHECKSUM,
            cmd::ANALYZE_COLORS,
            cmd::COLOR_SPLIT,
            cmd::COLOR_SPLIT_INTERLOCK,
            cmd::COLOR_SPLIT_PARTS,
            cmd::SMOOTH_PAINT,
            cmd::PAINT_APPLY,
            cmd::FIT_TO_PRINTER,
            cmd::PLAN_FIT,
            cmd::CHECK_MESH,
            cmd::REPAIR_MESH,
            cmd::SIMPLIFY_MESH,
            cmd::ADD_CONNECTORS,
            cmd::PLAN_CONNECTORS,
            cmd::LIST_OBJECTS,
            cmd::SELECT_OBJECTS,
            cmd::DESCRIBE_MODEL,
            cmd::PROBE_SURFACE,
        ]
        .iter()
        .map(|c| c.to_string())
        .collect();
        if geometry::backend().is_some_and(|b| b.offers(splitter_protocol::OP_PLANE_CUT)) {
            commands.push(cmd::CUT_PLANE.to_string());
        }
        if cfg!(feature = "manifold") {
            commands.push(cmd::COLOR_SPLIT_LAYER.to_string());
            commands.push(cmd::COLOR_SPLIT_LAYER_CLEARANCE.to_string());
            commands.push(cmd::COLOR_SPLIT_LAYER_PEGS.to_string());
            commands.push(cmd::COLOR_SPLIT_LAYER_REBATE.to_string());
            commands.push(cmd::COLOR_SPLIT_LAYER_RIBS.to_string());
        }
        if self.config.debug {
            commands.extend(
                [cmd::DEBUG_WAIT, cmd::DEBUG_CRASH, cmd::DEBUG_GARBAGE]
                    .iter()
                    .map(|c| c.to_string()),
            );
        }
        let mut features = vec![splitter_protocol::FEATURE_CONNECTOR_TILT.into()];
        if geometry::backend().is_some_and(|backend| backend.supports_cut_region()) {
            features.push(splitter_protocol::FEATURE_CUT_REGION.into());
        }
        Capabilities {
            formats: vec!["stl".into(), "3mf".into()],
            commands,
            geometry: geometry::backend().map(|backend| backend.info()),
            features,
        }
    }

    fn cancel(&mut self, raw: Value) -> Result<Value, EngineError> {
        let CancelArgs { target } = args(raw)?;
        let guard = self
            .job
            .lock()
            .map_err(|_| EngineError::new(ErrorKind::Internal))?;
        let hit = guard.as_ref().filter(|job| job.id == target);
        if let Some(job) = hit {
            job.cancel.store(true, Ordering::Relaxed);
        }
        Ok(json!({ "cancelled": hit.is_some() }))
    }

    /// One job at a time: the geometry work is memory-bound, and two parallel
    /// cuts of the same model would only compete for it.
    fn start_job<F>(&mut self, id: u64, stage: &'static str, work: F)
    where
        F: FnOnce(&AtomicBool, &mut ProgressSink<'_>) -> Result<Value, EngineError>
            + Send
            + 'static,
    {
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let Ok(mut slot) = self.job.lock() else {
                self.out
                    .error(Some(id), EngineError::new(ErrorKind::Internal));
                return;
            };
            if let Some(running) = slot.as_ref() {
                self.out.error(
                    Some(id),
                    EngineError::new(ErrorKind::Busy).param("running", running.id),
                );
                return;
            }
            *slot = Some(RunningJob {
                id,
                cancel: Arc::clone(&cancel),
            });
        }
        if let Some(previous) = self.handle.take() {
            let _ = previous.join();
        }
        let out = self.out.clone();
        let slot = Arc::clone(&self.job);
        self.handle = Some(std::thread::spawn(move || {
            let mut progress = ProgressSink {
                out: &out,
                id,
                stage,
                last: None,
            };
            let result = work(&cancel, &mut progress);
            // Free the slot before answering, so a client that sends the next
            // job right after the answer never sees `busy`.
            if let Ok(mut slot) = slot.lock() {
                *slot = None;
            }
            match result {
                Ok(data) => out.result(id, data),
                Err(error) => out.error(Some(id), error),
            }
        }));
    }

    fn stop_job(&mut self) {
        if let Ok(slot) = self.job.lock() {
            if let Some(job) = slot.as_ref() {
                job.cancel.store(true, Ordering::Relaxed);
            }
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests;
