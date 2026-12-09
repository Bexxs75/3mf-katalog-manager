//! AI access to the splitter over MCP (direction A): the app side of the local bridge.
//!
//! An MCP client the user configured starts `mf-splitter-mcp`, which connects to the channel this
//! module opens while "AI access (MCP)" is switched on. The AI may only read the model the user
//! offered in the splitter window and hand in one-step plans. Approving, running, saving and
//! discarding happen only through the commands below, which only the app's own window calls; the
//! bridge has no request for any of them.
//!
//! Switching off, the app ending, a disconnect or an idle expiry revoke in this order: the access
//! gate closes (nothing new can be issued or started for the bridge), open proposals and
//! approvals are dropped, handles revoked, connections closed, bridge jobs cancelled, socket and
//! token file removed. A run that was approved is checked against the gate again right before it
//! starts and before its result is published.
//!
//! The channel does not protect against malicious programs of the same user: anything that runs
//! as the user can read the token file, as it can read the catalog itself.
use super::*;
use serde::Deserialize;
use serde_json::{json, Value};
use splitter_bridge::proto::{DescribeArgs, PlanIssueDto, ProbeArgs, ProposalArgs, ProposeArgs};
use splitter_bridge::{
    Backend, Call, ErrorBody, ErrorCode as Wire, Limits, RunningBridge, StepKind,
};
use splitter_plan::{AiPlan, ConnectorRun, Handle, ModelLimits, PlanContext, PlanStep, StepId};
use splitter_protocol::add_connectors::{ConnectorInput, ConnectorPair};
use splitter_session::{
    AccessGate, ActivationError, ApprovalBinding, ApprovalContext, ApprovalError, ApprovedResolver,
    ChainEntry, Clock, CopyLimits, HandleConfig, HandleError, HandleKind, HandleRegistry,
    HandleTarget, InputSnapshot, IssueError, JobDir, JobGuard, JobRefused, OutputTarget,
    ProposalBook, ProposalError, ProposalLimits, ProposalState, RunRequest, SystemClock,
};
use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;
use tauri::Emitter;

use super::ai_preview::{PreviewDesk, REPLY_WAIT};

/// The window refreshes its AI list and connection display on this event (no payload).
pub const AI_CHANGED_EVENT: &str = "splitter-ai-changed";
/// The window is asked for a picture of its 3D view (`{ requestId, fileId }`) and answers with
/// [`splitter_ai_preview_reply`].
pub const AI_PREVIEW_REQUEST_EVENT: &str = "splitter-ai-preview-request";
/// How long an approval stays valid between the click and the start of the run.
const APPROVAL_VALID_MS: u64 = 10 * 60 * 1000;

/// What an AI handed in, as the app keeps it until the user decides.
#[derive(Clone)]
struct Proposal {
    /// The connection that handed it in (its handles resolve the plan's printer and run).
    owner: Owner,
    kind: StepKind,
    plan: AiPlan,
    file_id: i64,
    generation: u64,
    /// The palette of the window when it was handed in; a paint proposal is only good for that one.
    palette_epoch: u64,
    /// A connectors proposal keeps the cut it names until it is decided, so the session it
    /// refers to cannot be evicted meanwhile.
    _input_pin: Option<Arc<SessionPin<Session>>>,
}

/// A finished approved run: the session the window shows and saves.
struct AiResult {
    session_id: String,
    /// The engine's answer and the output files, as the window gets them from a tool run.
    answer: Value,
    files: Vec<String>,
    file_info: Vec<RunFileInfo>,
    /// For a cut: the handle a connectors proposal of the same connection names it by.
    run_handle: Option<String>,
    /// The proposal's own pin on the session: the result stays until the user dismisses the
    /// entry; the window takes its own lease when it opens it ([`splitter_ai_open_result`]).
    _pin: SessionPin<Session>,
}

/// The model the window offers, in the catalog generation it was offered in. A reset or restore
/// of the catalog voids the offer: the same id may name another model in the new catalog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Offer {
    file_id: i64,
    generation: u64,
}

/// What `describe_model` measured, bound to exactly the bytes it measured.
struct Measured {
    file_id: i64,
    generation: u64,
    limits: ModelLimits,
    /// Length and SHA-256 of the model file as measured; a run must read the same bytes.
    input: InputSnapshot,
}

struct AiCore {
    gate: AccessGate,
    clock: Arc<SystemClock>,
    handles: HandleRegistry<HandleTarget>,
    proposals: ProposalBook<Proposal, AiResult>,
    /// The model the splitter window offers to the AI, if any.
    offered: Mutex<Option<Offer>>,
    /// What `describe_model` measured per live model handle, for checking plans. An entry goes
    /// with its handle (revoke, expiry, disconnect), so the map never outgrows the handles.
    limits: Mutex<HashMap<String, Measured>>,
    /// What the user allowed for the picture of the 3D view (see [`PreviewMode`]).
    preview: Mutex<PreviewMode>,
    /// The requests for a picture that wait for the window, and the rate per connection.
    previews: PreviewDesk,
    /// The colours the window paints with (the chosen printer's loaded spools).
    palette: Mutex<PaintPalette>,
}

/// Setting key: AI access is switched on and comes back at the next start of the app.
pub(crate) const SETTING_AI_ENABLED: &str = "splitter_ai_enabled";
/// Setting key: `off` or `always`. `session` is never written.
pub(crate) const SETTING_AI_PREVIEW: &str = "splitter_ai_preview";

/// How far the AI may see the picture of the 3D view: not at all (the default), until the
/// app ends (`Session`, never stored), or always (remembered).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PreviewMode {
    Off,
    Session,
    Always,
}

impl PreviewMode {
    fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Session => "session",
            Self::Always => "always",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "off" => Some(Self::Off),
            "session" => Some(Self::Session),
            "always" => Some(Self::Always),
            _ => None,
        }
    }

    /// What is written down: a session mode is not kept, it replaces whatever was stored.
    fn stored(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Off | Self::Session => "off",
        }
    }
}

/// One colour of the palette the window paints with: the filament number as the slicer counts it
/// (position over all units of the printer), its colour and, if the spool has one, a name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaletteSlot {
    pub filament: u32,
    pub color: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug)]
pub(crate) struct PaletteRefused;

/// Most colours of a palette, as the paint tool offers (`MAX_PAINT_SLOTS`).
const MAX_PALETTE_SLOTS: usize = 16;

#[derive(Default)]
struct PaintPalette {
    /// The catalog id of the printer the colours come from; stays in the app.
    printer: Option<String>,
    slots: Vec<PaletteSlot>,
    /// Counts changes, so a proposal made for another palette can be told.
    epoch: u64,
}

fn check_palette(printer: &Option<String>, slots: &[PaletteSlot]) -> Result<(), PaletteRefused> {
    let hex = |c: &str| {
        c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
    };
    let numbers: BTreeSet<u32> = slots.iter().map(|s| s.filament).collect();
    let ok = slots.len() <= MAX_PALETTE_SLOTS
        && numbers.len() == slots.len()
        && printer.as_ref().is_none_or(|p| p.len() <= 64)
        && slots.iter().all(|s| {
            (1..=MAX_PALETTE_SLOTS as u32).contains(&s.filament)
                && hex(&s.color)
                && s.name
                    .as_ref()
                    .is_none_or(|n| n.chars().count() <= 40 && !n.chars().any(char::is_control))
        });
    if ok {
        Ok(())
    } else {
        Err(PaletteRefused)
    }
}

impl AiCore {
    /// The window's palette changed (another printer, other spools). A different palette makes
    /// the open paint proposals void: they were made with the numbers and colours of the old one.
    /// The same palette again changes nothing. Returns whether it changed. A palette that is
    /// refused leaves no old one standing either: the window has moved on, so the AI sees none
    /// and its open paint proposals are void, too.
    fn set_palette(
        &self,
        printer: Option<String>,
        slots: Vec<PaletteSlot>,
    ) -> Result<bool, PaletteRefused> {
        if let Err(refused) = check_palette(&printer, &slots) {
            let mut palette = lock(&self.palette);
            if palette.printer.is_some() || !palette.slots.is_empty() {
                palette.printer = None;
                palette.slots.clear();
                palette.epoch += 1;
                drop(palette);
                self.reject_open_paint();
            }
            return Err(refused);
        }
        {
            let mut palette = lock(&self.palette);
            if palette.printer == printer && palette.slots == slots {
                return Ok(false);
            }
            palette.printer = printer;
            palette.slots = slots;
            palette.epoch += 1;
        }
        self.reject_open_paint();
        Ok(true)
    }

    /// Rejects the paint proposals that are still open (they depend on the palette).
    fn reject_open_paint(&self) {
        for row in self.proposals.list() {
            if row.data.kind == StepKind::Paint
                && matches!(row.state, ProposalState::Pending | ProposalState::Waiting)
            {
                let _ = self.proposals.reject(&row.id);
            }
        }
    }

    fn palette_epoch(&self) -> u64 {
        lock(&self.palette).epoch
    }

    /// Whether `proposal` was made for the palette the window has now (only paint depends on it).
    fn palette_is_current(&self, proposal: &Proposal) -> bool {
        proposal.kind != StepKind::Paint || proposal.palette_epoch == self.palette_epoch()
    }

    /// What `describe_model` says of the palette: the colours and the handle of their printer
    /// (from `printers`: catalog id and handle), never the printer's name or id.
    fn palette_answer(&self, printers: &[(String, String)]) -> (Value, Value) {
        let palette = lock(&self.palette);
        let handle = palette
            .printer
            .as_ref()
            .and_then(|id| printers.iter().find(|(p, _)| p == id))
            .map_or(Value::Null, |(_, h)| json!(h));
        (json!(palette.slots), handle)
    }
}

/// Whether AI access was switched on and stays so across starts of the app.
pub(crate) fn ai_enabled(conn: &Connection) -> bool {
    db::printer_link::get_setting(conn, SETTING_AI_ENABLED)
        .ok()
        .flatten()
        .as_deref()
        == Some("1")
}

impl AiCore {
    /// The picture of the 3D view for `owner`'s `get_preview`.
    ///
    /// Order: the user's mode (off: refused, the window is not asked), the model the window
    /// offered (none: the splitter shows nothing of the AI's), the rate per connection, the
    /// window being there (`window_ready`; `ask` sends the request with its id and the offered
    /// file's id and says whether it went out), then at most `wait` for the answer. Whatever
    /// goes wrong (no answer, "cannot", a picture that fails the checks, another model offered
    /// meanwhile) is `PreviewUnavailable`: never an empty or an old picture. The answer is the
    /// checked PNG (base64) and its size; access that ended meanwhile is `Revoked`.
    fn preview_with(
        &self,
        owner: Owner,
        window_ready: impl FnOnce() -> bool,
        ask: impl FnOnce(&str, i64) -> bool,
        wait: Duration,
    ) -> Result<Value, ErrorBody> {
        if *lock(&self.preview) == PreviewMode::Off {
            return Err(Wire::PreviewDisabled.into());
        }
        let unavailable = || ErrorBody::from(Wire::PreviewUnavailable);
        let offer = self.offered().map_err(|_| unavailable())?;
        if !self.previews.allow(owner, self.clock.now_ms()) {
            return Err(Wire::RateLimited.into());
        }
        if !window_ready() {
            return Err(unavailable());
        }
        let (id, replies) = self.previews.open().ok_or_else(unavailable)?;
        if !ask(&id, offer.file_id) {
            self.previews.close(&id);
            return Err(unavailable());
        }
        let reply = replies.recv_timeout(wait);
        self.previews.close(&id);
        self.gate
            .check(owner)
            .map_err(|_| ErrorBody::from(Wire::Revoked))?;
        // The user may have switched the picture off while the window drew it.
        if *lock(&self.preview) == PreviewMode::Off {
            return Err(Wire::PreviewDisabled.into());
        }
        let picture = reply.ok().flatten().ok_or_else(unavailable)?;
        // The picture shows the model that was offered when it was asked for.
        self.still_offered(offer).map_err(|_| unavailable())?;
        Ok(json!({
            "png": picture.png_base64,
            "width": picture.width,
            "height": picture.height,
        }))
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// AI access state of the app. Shares its access gate with the splitter's job registry, so a
/// revoke also refuses and cancels bridge jobs there.
pub struct AiBridgeState {
    core: Arc<AiCore>,
    running: Mutex<Option<RunningBridge>>,
    /// Where the bridge program was provided for the client configuration (shown in the window
    /// only); `None` while off or when providing it failed.
    program: Mutex<Option<String>>,
    /// The user's switch ("on" survives restarts); it stays on when the bridge cannot start.
    remembered: Mutex<bool>,
    /// Code of the reason the remembered start failed (shown in the status), if it did.
    start_error: Mutex<Option<String>>,
}

impl AiBridgeState {
    pub(crate) fn new(splitter: &SplitterState) -> Self {
        let gate = splitter.gate.clone();
        let clock = Arc::new(SystemClock::default());
        Self {
            core: Arc::new(AiCore {
                handles: HandleRegistry::new(
                    clock.clone(),
                    splitter.generation.clone(),
                    HandleConfig::default(),
                    gate.clone(),
                ),
                proposals: ProposalBook::new(gate.clone(), ProposalLimits::default()),
                gate,
                clock,
                offered: Mutex::new(None),
                limits: Mutex::new(HashMap::new()),
                preview: Mutex::new(PreviewMode::Off),
                previews: PreviewDesk::default(),
                palette: Mutex::new(PaintPalette::default()),
            }),
            running: Mutex::new(None),
            program: Mutex::new(None),
            remembered: Mutex::new(false),
            start_error: Mutex::new(None),
        }
    }

    /// Reads what the user chose before: whether access is remembered and the stored preview
    /// mode. Only `always` is kept; `session` and anything unknown read as `off`.
    pub(crate) fn load_settings(&self, conn: &Connection) {
        *lock(&self.remembered) = ai_enabled(conn);
        let mode = match db::printer_link::get_setting(conn, SETTING_AI_PREVIEW)
            .ok()
            .flatten()
            .as_deref()
        {
            Some("always") => PreviewMode::Always,
            _ => PreviewMode::Off,
        };
        *lock(&self.core.preview) = mode;
    }

    /// Opens the channel in `dir` with a new token. The reason of a failure goes to the log
    /// without a path; the caller only gets the code.
    fn start_bridge_in(&self, dir: &Path, backend: Arc<dyn Backend>) -> CmdResult<RunningBridge> {
        RunningBridge::start(
            dir,
            self.core.gate.clone(),
            backend,
            Limits::default(),
            self.core.clock.clone(),
        )
        .map_err(|e| {
            log::warn!(target: "splitter", "KI-Zugang (MCP) startet nicht: {:?}", e.kind());
            CmdError::coded(ErrorCode::SplitterAiStartFailed)
        })
    }

    /// Puts a started bridge in place; a second start while one runs changes nothing.
    fn install(&self, bridge: RunningBridge) {
        let mut running = lock(&self.running);
        if running.is_none() {
            log::info!(target: "splitter", "KI-Zugang (MCP) eingeschaltet");
            *running = Some(bridge);
            *lock(&self.start_error) = None;
        }
    }

    /// The user switches access on: starts it, and only if that worked, remembers it. A session
    /// preview mode of an earlier time of access does not come back.
    pub(crate) fn enable_with(
        &self,
        conn: &Connection,
        start: impl FnOnce() -> CmdResult<RunningBridge>,
    ) -> CmdResult<()> {
        if lock(&self.running).is_none() {
            let bridge = start()?;
            {
                let mut mode = lock(&self.core.preview);
                if *mode == PreviewMode::Session {
                    *mode = PreviewMode::Off;
                }
            }
            self.install(bridge);
        }
        db::printer_link::set_setting(conn, SETTING_AI_ENABLED, "1")
            .map_err(|e| CmdError::from(e.to_string()))?;
        *lock(&self.remembered) = true;
        *lock(&self.start_error) = None;
        Ok(())
    }

    /// The app starts with access remembered: tries to open it; a failure is kept as the error of
    /// the status and never stops the app, nor does it switch the remembered state off.
    pub(crate) fn autostart_with(&self, start: impl FnOnce() -> CmdResult<RunningBridge>) {
        if !*lock(&self.remembered) || lock(&self.running).is_some() {
            return;
        }
        match start() {
            Ok(bridge) => self.install(bridge),
            Err(error) => {
                log::warn!(target: "splitter", "KI-Zugang (gemerkt) startet nicht: {}", error.message);
                *lock(&self.start_error) = Some(ErrorCode::SplitterAiStartFailed.as_str().into());
            }
        }
    }

    /// The user switches access off: revoke first (the gate shuts, connections end), forget in
    /// memory, and only then write the choice down. The database is never needed to switch off:
    /// a lock poisoned by an earlier panic is taken over for this one write, and when the write
    /// fails the error is given back (the access is off anyway, but would come back at the next
    /// start, which the user must be told).
    pub(crate) fn disable_with(&self, db: &Mutex<Connection>) -> CmdResult<()> {
        self.stop();
        *lock(&self.remembered) = false;
        *lock(&self.start_error) = None;
        {
            let mut mode = lock(&self.core.preview);
            if *mode == PreviewMode::Session {
                *mode = PreviewMode::Off;
            }
        }
        let conn = lock(db);
        db::printer_link::set_setting(&conn, SETTING_AI_ENABLED, "0").map_err(|e| {
            log::warn!(target: "splitter", "KI-Zugang: Ausschalten nicht gemerkt: {e}");
            CmdError::from(e.to_string())
        })
    }

    /// Sets the preview mode (`off`, `session`, `always`) and stores it, except `session`.
    pub(crate) fn set_preview_with(&self, conn: &Connection, mode: &str) -> CmdResult<()> {
        let mode = PreviewMode::parse(mode)
            .ok_or_else(|| CmdError::coded(ErrorCode::ReqInvalidArguments))?;
        db::printer_link::set_setting(conn, SETTING_AI_PREVIEW, mode.stored())
            .map_err(|e| CmdError::from(e.to_string()))?;
        *lock(&self.core.preview) = mode;
        Ok(())
    }

    /// The status for the window; `bridge_dir` is only known with the app (the folder name).
    pub(crate) fn status(&self, bridge_dir: Option<String>) -> AiStatusDto {
        let running = lock(&self.running);
        AiStatusDto {
            enabled: running.is_some(),
            connections: running.as_ref().map_or(0, RunningBridge::connections),
            bridge_dir,
            mcp_program: lock(&self.program).clone(),
            model_offered: self.core.offered().is_ok(),
            remembered: *lock(&self.remembered),
            preview_mode: lock(&self.core.preview).as_str().to_string(),
            start_error: lock(&self.start_error).clone(),
        }
    }

    /// Switches access off (also at the end of the app); see the module doc for the order.
    pub fn stop(&self) {
        let bridge = lock(&self.running).take();
        if let Some(mut bridge) = bridge {
            bridge.stop();
            log::info!(target: "splitter", "KI-Zugang (MCP) ausgeschaltet");
        }
        lock(&self.core.limits).clear();
        self.core.previews.clear();
        *lock(&self.program) = None;
    }
}

/// Copies the bundled bridge program to its fixed place in the app data folder (an AppImage
/// mounts at a new path on every start). A failure is logged without the path and leaves the
/// access working: the window then falls back to the bare program name.
fn provide_program<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> Option<String> {
    let result = (|| -> Result<PathBuf, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let source = mcp_program::bundled_path(exe.parent().ok_or("no exe folder")?)
            .ok_or("program not bundled")?;
        let dir = app
            .path()
            .app_data_dir()
            .map_err(|e| e.to_string())?
            .join("mcp");
        mcp_program::provide(&source, &dir).map_err(|e| e.to_string())
    })();
    match result {
        Ok(path) => Some(path.to_string_lossy().into_owned()),
        Err(reason) => {
            log::warn!(target: "splitter", "Bridge-Programm nicht bereitgestellt: {reason}");
            None
        }
    }
}

/// The bridge folder of this app (derived from its identifier, so a test build has its own).
fn bridge_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> CmdResult<PathBuf> {
    splitter_bridge::default_bridge_dir(&app.config().identifier)
        .ok_or_else(|| CmdError::coded(ErrorCode::SplitterAiStartFailed))
}

/// The main window (which holds the splitter) is on screen: visible and not minimised.
fn main_window_shown<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> bool {
    app.get_webview_window(crate::settings_window::MAIN_LABEL)
        .is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(true))
}

fn changed<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    let _ = app.emit(AI_CHANGED_EVENT, ());
}

struct AppBackend {
    core: Arc<AiCore>,
    app: tauri::AppHandle,
}

fn wire_handle(e: HandleError) -> ErrorBody {
    match e {
        HandleError::Unknown => Wire::UnknownHandle,
        HandleError::Expired => Wire::ExpiredHandle,
        HandleError::Stale => Wire::StaleHandle,
    }
    .into()
}

fn wire_proposal(e: ProposalError) -> ErrorBody {
    match e {
        ProposalError::Unknown => Wire::UnknownHandle,
        ProposalError::WrongState => Wire::WrongState,
        ProposalError::Revoked => Wire::Revoked,
        ProposalError::Full => Wire::Full,
        ProposalError::NoRandomness => Wire::EngineFailed,
    }
    .into()
}

/// A copy of the offered model that did not come about: too large for the engine, cancelled by a
/// revoke, or unreadable.
fn wire_copy(e: ApprovalError) -> ErrorBody {
    match e {
        ApprovalError::TooLarge => Wire::TooLarge,
        ApprovalError::Cancelled => Wire::Revoked,
        ApprovalError::TimedOut => Wire::EngineFailed,
        _ => Wire::NoModelOffered,
    }
    .into()
}

fn wire_job(e: JobRefused) -> ErrorBody {
    match e {
        JobRefused::Busy => Wire::Busy,
        JobRefused::Revoked => Wire::Revoked,
    }
    .into()
}

impl AiCore {
    /// The handle `handle` of kind `kind`, only when it was given to `owner`.
    fn own(&self, owner: Owner, kind: HandleKind, handle: &str) -> Result<HandleTarget, ErrorBody> {
        if self.handles.scope_of(kind, handle) != Some(owner) {
            return Err(Wire::UnknownHandle.into());
        }
        self.handles.resolve(kind, handle).map_err(wire_handle)
    }

    /// The offer, while the catalog it was made in is still the catalog. A stale offer is
    /// dropped here: after a reset or restore nothing is read until the window offers again.
    fn offered(&self) -> Result<Offer, ErrorBody> {
        let mut offered = lock(&self.offered);
        match *offered {
            Some(offer) if offer.generation == self.handles.generation().current() => Ok(offer),
            Some(_) => {
                *offered = None;
                Err(Wire::NoModelOffered.into())
            }
            None => Err(Wire::NoModelOffered.into()),
        }
    }

    /// Refuses when `offer` is no longer what the window offers (another model, another catalog).
    fn still_offered(&self, offer: Offer) -> Result<(), ErrorBody> {
        if self.offered()? == offer {
            Ok(())
        } else {
            Err(Wire::NoModelOffered.into())
        }
    }

    /// Keeps what was measured for the model handle `handle`, while the handle lives. Entries of
    /// handles that ended (revoked, expired, stale) are dropped on the way.
    fn remember(&self, handle: String, measured: Measured) {
        let mut limits = lock(&self.limits);
        limits.retain(|h, _| self.handles.scope_of(HandleKind::Model, h).is_some());
        // Checked under the map's lock: a revoke that ends the handle now forgets it right after.
        if self.handles.scope_of(HandleKind::Model, &handle).is_some() {
            limits.insert(handle, measured);
        }
    }

    /// The probe of a ray: refused without an offered model, the request handed to `engine` (which
    /// fills in the copy to read), and only the engine's typed answer goes on. A ray that misses is
    /// `{"hit": false}`, not an error. Nothing of the request and no path is part of the answer.
    fn probe_with(
        &self,
        ray: &ProbeArgs,
        engine: impl FnOnce(splitter_protocol::ProbeSurfaceArgs) -> Result<Value, ErrorBody>,
    ) -> Result<Value, ErrorBody> {
        let offer = self.offered()?;
        let answer = engine(splitter_protocol::ProbeSurfaceArgs {
            input: String::new(),
            object_id: None,
            origin: ray.origin(),
            direction: ray.direction(),
        })?;
        let typed: splitter_protocol::ProbeSurfaceResult =
            serde_json::from_value(answer).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        // The window may have offered another model while the engine read.
        self.still_offered(offer)?;
        Ok(json!(typed))
    }

    /// Drops what was measured for handles that ended (after a disconnect or a revoke).
    fn forget_dead_measurements(&self) {
        lock(&self.limits).retain(|h, _| self.handles.scope_of(HandleKind::Model, h).is_some());
    }

    /// `f` on what was measured for `owner`'s model handle `handle`, when it was measured for the
    /// model and catalog of `offer`.
    fn measured<T>(
        &self,
        owner: Owner,
        handle: &str,
        offer: Offer,
        f: impl FnOnce(&Measured) -> T,
    ) -> Option<T> {
        match self.own(owner, HandleKind::Model, handle) {
            Ok(HandleTarget::Model(id)) if id == offer.file_id => {}
            _ => return None,
        }
        lock(&self.limits)
            .get(handle)
            .filter(|m| m.file_id == offer.file_id && m.generation == offer.generation)
            .map(f)
    }

    /// The handles of `plan` that `owner` may use, with what is known about them. A handle that
    /// is not in the context is refused by the check as unknown, without saying why.
    fn plan_context(
        &self,
        owner: Owner,
        plan: &AiPlan,
        offer: Offer,
        sessions: &SplitterState,
    ) -> PlanContext {
        let mut context = PlanContext::default();
        if let Some(limits) = self.measured(owner, plan.model.as_str(), offer, |m| m.limits.clone())
        {
            context.models.insert(plan.model.clone(), limits);
        }
        if let Some(printer) = &plan.printer {
            if matches!(
                self.own(owner, HandleKind::Printer, printer.as_str()),
                Ok(HandleTarget::Printer(_))
            ) {
                context.printers.insert(printer.clone());
            }
        }
        for step in &plan.steps {
            if let PlanStep::Connectors { run: Some(run), .. } = step {
                if let Ok(HandleTarget::Session(id)) =
                    self.own(owner, HandleKind::Run, run.as_str())
                {
                    let usable = sessions.pin(&id, PinKind::Read).is_ok_and(|s| {
                        s.file_id == offer.file_id
                            && s.generation == offer.generation
                            && connector_parts(&s).is_some()
                    });
                    if usable {
                        context.runs.insert(run.clone());
                    }
                }
            }
        }
        context
    }

    /// The cut of the run handle `run`, kept for a proposal until the user decides: `owner` must
    /// have been given the handle.
    fn pin_run(
        &self,
        owner: Owner,
        run: &Handle,
        splitter: &SplitterState,
    ) -> Result<Arc<SessionPin<Session>>, ErrorBody> {
        match self.own(owner, HandleKind::Run, run.as_str())? {
            HandleTarget::Session(id) => splitter
                .pin(&id, PinKind::Proposal)
                .map(Arc::new)
                .map_err(|_| ErrorBody::from(Wire::UnknownHandle)),
            _ => Err(Wire::UnknownHandle.into()),
        }
    }

    /// A chain of steps handed in by `owner`, checked as a chain (structure now, the numbers of
    /// a step that waits for another only when it is its turn) and queued: one proposal per
    /// step, each holding exactly its own step; a step that comes `after` another waits. Returns
    /// the proposal id of every step, by the step's name. All or none.
    fn submit_chain(
        &self,
        owner: Owner,
        offer: Offer,
        plan: AiPlan,
        splitter: &SplitterState,
    ) -> Result<Vec<(StepId, String)>, ErrorBody> {
        let context = self.plan_context(owner, &plan, offer, splitter);
        let chain =
            splitter_plan::validate_chain(plan.clone(), &context).map_err(|issues| ErrorBody {
                code: Wire::InvalidPlan,
                issues: splitter_bridge::proto::plan_issues(&issues),
            })?;
        let mut entries = Vec::with_capacity(chain.steps.len());
        for link in &chain.steps {
            let kind =
                StepKind::of_op(link.step.name()).ok_or_else(|| ErrorBody::from(Wire::Internal))?;
            // A step that names a cut itself keeps it until the user decides.
            let _input_pin = match &link.step {
                PlanStep::Connectors { run: Some(run), .. } => {
                    Some(self.pin_run(owner, run, splitter)?)
                }
                _ => None,
            };
            entries.push(ChainEntry {
                data: Proposal {
                    owner,
                    kind,
                    plan: AiPlan {
                        steps: vec![link.step.clone()],
                        ..plan.clone()
                    },
                    file_id: offer.file_id,
                    generation: offer.generation,
                    palette_epoch: self.palette_epoch(),
                    _input_pin,
                },
                after: link
                    .after
                    .as_ref()
                    .and_then(|a| chain.steps.iter().position(|s| &s.id == a)),
            });
        }
        let ids = self
            .proposals
            .submit_chain(owner, entries)
            .map_err(wire_proposal)?;
        Ok(chain.steps.into_iter().map(|s| s.id).zip(ids).collect())
    }

    /// The step `step` of a chain has its turn: its predecessor `done` left this result. The
    /// step gets what the result left open (the cut a connectors step works on), is taken out of
    /// the chain and is checked now against what is real: the model and catalog it was made for,
    /// the handles it uses. Refused, it is rejected with the reason and its successors with it.
    fn activate_step(
        &self,
        owner: Owner,
        step: &mut Proposal,
        done: &AiResult,
        splitter: &SplitterState,
    ) -> Result<(), ActivationError> {
        let offer = Offer {
            file_id: step.file_id,
            generation: step.generation,
        };
        if self.offered().ok() != Some(offer)
            || splitter.check_generation(offer.generation).is_err()
        {
            return Err(ActivationError("model_changed"));
        }
        let [link] = step.plan.steps.as_mut_slice() else {
            return Err(ActivationError("plan_stale"));
        };
        let mut pin = None;
        if let PlanStep::Connectors { run, .. } = &mut *link {
            if run.is_none() {
                let handle = done
                    .run_handle
                    .as_deref()
                    .ok_or(ActivationError("no_run"))?;
                *run = Some(Handle::new(handle).map_err(|_| ActivationError("no_run"))?);
            }
            if let Some(run) = run.as_ref() {
                pin = Some(
                    self.pin_run(owner, run, splitter)
                        .map_err(|_| ActivationError("plan_stale"))?,
                );
            }
        }
        link.clear_after();
        let context = self.plan_context(owner, &step.plan, offer, splitter);
        splitter_plan::validate(step.plan.clone(), &context)
            .map_err(|_| ActivationError("plan_stale"))?;
        step._input_pin = pin;
        Ok(())
    }
}

/// The parts and cut-face pairs of a cut session, for connectors; none when the session is not a
/// cut with numbered cut faces.
fn connector_parts(session: &Session) -> Option<(Vec<&CutPartInfo>, Vec<ConnectorPair>)> {
    let parts: Vec<&CutPartInfo> = session
        .parts
        .iter()
        .filter(|p| p.part_id.is_some())
        .collect();
    let mut pairs = Vec::new();
    let mut seen = BTreeSet::new();
    for part in &parts {
        for cap in &part.caps {
            if let Some(other) = &cap.pair {
                let key = if cap.cap_id < other.cap_id {
                    (cap.cap_id.clone(), other.cap_id.clone())
                } else {
                    (other.cap_id.clone(), cap.cap_id.clone())
                };
                if seen.insert(key.clone()) {
                    pairs.push(ConnectorPair {
                        cap_a: key.0,
                        cap_b: key.1,
                        positions: None,
                    });
                }
            }
        }
    }
    (!parts.is_empty() && !pairs.is_empty()).then_some((parts, pairs))
}

/// The cut a connectors run works on: session id, its parts and pairs, and the pin that keeps the
/// session while the run reads it.
type ConnectorSource = (
    String,
    Vec<CutPartInfo>,
    Vec<ConnectorPair>,
    SessionPin<Session>,
);

/// The offered model as one bridge read got it: its own copy (removed with `_dir`), the bridge job
/// the read runs under (registered before the copy, so a revoke cancels the copy as well) and the
/// share of the catalog that keeps a reset or restore out while the copy is made.
struct OfferedCopy {
    offer: Offer,
    copy: PathBuf,
    input: InputSnapshot,
    job: JobGuard,
    _dir: JobDir,
    share: katalog_core::import::CatalogShare,
}

/// The box of every build object of a measurement, or none when the answer does not list them
/// all (time budget ended early, list cut at its maximum): a partial list would wrongly refuse
/// planes that cut an object it left out.
fn object_boxes(summary: &splitter_protocol::DescribeModelResult) -> Vec<([f64; 3], [f64; 3])> {
    if !summary.complete
        || summary.objects_skipped != 0
        || summary.objects.len() as u64 != summary.object_count
    {
        return Vec::new();
    }
    summary
        .objects
        .iter()
        .map(|o| (o.bbox_min, o.bbox_max))
        .collect()
}

/// The one step of a proposal (AI proposals carry exactly one).
fn single_step(plan: &AiPlan) -> Option<&PlanStep> {
    match plan.steps.as_slice() {
        [step] => Some(step),
        _ => None,
    }
}

impl AppBackend {
    fn source(&self, file_id: i64) -> Result<PathBuf, ErrorBody> {
        let state = self.app.state::<AppState>();
        let conn = lock_db(&state).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        let file = db::get_file(&conn, file_id)
            .ok()
            .flatten()
            .ok_or_else(|| ErrorBody::from(Wire::NoModelOffered))?;
        let path = PathBuf::from(file.current_path());
        // Formats the engine cannot read itself are not offered: no conversion copies for the AI.
        if !path.is_file() || !is_engine_format(&path) {
            return Err(Wire::NoModelOffered.into());
        }
        Ok(path)
    }

    fn program(&self) -> Result<PathBuf, ErrorBody> {
        engine_program(&self.app.state::<RuntimeEnvironment>())
            .map_err(|_| Wire::EngineUnavailable.into())
    }

    /// One read-only engine request under the bridge job `job` (cancelled by a revoke), its answer
    /// published only while the owner's access lasts.
    fn read_request(
        &self,
        owner: Owner,
        job: JobGuard,
        command: &str,
        args: Value,
    ) -> Result<Value, ErrorBody> {
        let answer = self.engine_request(&job, command, args);
        drop(job);
        self.core
            .gate
            .check(owner)
            .map_err(|_| ErrorBody::from(Wire::Revoked))?;
        answer
    }

    /// One engine request under `job`, without the access check; for a read that needs a second
    /// request under the same job.
    fn engine_request(
        &self,
        job: &JobGuard,
        command: &str,
        args: Value,
    ) -> Result<Value, ErrorBody> {
        let program = self.program()?;
        let cancel = job.token().flag();
        ops::run_request(&program, command, args, &cancel, &mut |_| {})
            .map_err(|_| Wire::EngineFailed.into())
    }

    /// The offered model, copied for one bridge read. The lookup and the copy happen under a
    /// share of the catalog, so no reset or restore can come in between: the copy is the model
    /// the offer named in the catalog of the offer. The engine then reads only this copy, and
    /// `input` says which bytes that were.
    ///
    /// The job is registered first, so switching off or a disconnect cancels the copy (and
    /// `RunningBridge::stop` does not wait for it); the copy is bounded by the engine's input
    /// limit and a time limit, and a copy that does not come about is removed again (SEC-002).
    fn offered_copy(&self, owner: Owner) -> Result<OfferedCopy, ErrorBody> {
        let job = self
            .app
            .state::<SplitterState>()
            .jobs
            .begin(owner)
            .map_err(wire_job)?;
        let state = self.app.state::<AppState>();
        let share = state.import_jobs.gate.import();
        let offer = self.core.offered()?;
        let source = self.source(offer.file_id)?;
        let root = sessions_root(&self.app).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        let dir = job_dir(&root.join("jobs")).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        let cancel = job.token().flag();
        let (input, copies) = InputSnapshot::copy_into(
            std::slice::from_ref(&source),
            dir.path(),
            &CopyLimits::for_job(&cancel),
        )
        .map_err(wire_copy)?;
        let copy = copies
            .into_iter()
            .next()
            .ok_or_else(|| ErrorBody::from(Wire::EngineFailed))?;
        self.core.still_offered(offer)?;
        Ok(OfferedCopy {
            offer,
            copy,
            input,
            job,
            _dir: dir,
            share,
        })
    }

    /// A handle for something read in the catalog generation of `offer`; refused once the
    /// catalog moved on, so an old measurement never gets a handle of the new catalog.
    fn issue(
        &self,
        owner: Owner,
        offer: Offer,
        kind: HandleKind,
        target: HandleTarget,
    ) -> Result<String, ErrorBody> {
        self.core
            .handles
            .issue_in(kind, target, owner, offer.generation)
            .map_err(|e| match e {
                IssueError::Stale => Wire::NoModelOffered.into(),
                _ => Wire::Revoked.into(),
            })
    }

    fn describe(&self, owner: Owner, args: DescribeArgs) -> Result<Value, ErrorBody> {
        let read = self.offered_copy(owner)?;
        let offer = read.offer;
        let (target, printers) = {
            let state = self.app.state::<AppState>();
            let conn = lock_db(&state).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
            let target = match &args.printer {
                Some(handle) => match self.core.own(owner, HandleKind::Printer, handle.as_str())? {
                    HandleTarget::Printer(id) => Some(
                        ops::target_bed(&conn, &id, None)
                            .map_err(|_| ErrorBody::from(Wire::UnknownHandle))?,
                    ),
                    _ => return Err(Wire::UnknownHandle.into()),
                },
                None => None,
            };
            let printers: Vec<(String, splitter_protocol::TargetBed)> =
                super::super::printers::list_printers_with_conn(&conn)
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|p| {
                        ops::target_bed(&conn, &p.id, None)
                            .ok()
                            .map(|bed| (p.id, bed))
                    })
                    .collect();
            (target, printers)
        };
        // The catalog may change again from here on: everything below is checked against the
        // generation of the offer before it is handed out.
        let OfferedCopy {
            copy,
            input,
            job,
            _dir,
            share,
            ..
        } = read;
        drop(share);
        // The engine would only say it failed for an id the file does not have; the AI should
        // hear that its argument was wrong.
        if let Some(id) = args.object_id {
            let listed = self
                .engine_request(
                    &job,
                    splitter_protocol::cmd::LIST_OBJECTS,
                    json!(splitter_protocol::ListObjectsArgs {
                        input: copy.to_string_lossy().into_owned(),
                    }),
                )
                .and_then(|answer| {
                    serde_json::from_value::<splitter_protocol::ListObjectsResult>(answer)
                        .map_err(|_| ErrorBody::from(Wire::EngineFailed))
                })?;
            if !listed.objects.iter().any(|o| o.object_id == id) {
                return Err(ErrorBody {
                    code: Wire::BadRequest,
                    issues: vec![PlanIssueDto {
                        step: None,
                        field: "objectId".into(),
                        reason: "unknown_object".into(),
                    }],
                });
            }
        }
        let request = splitter_protocol::DescribeModelArgs {
            input: copy.to_string_lossy().into_owned(),
            object_id: args.object_id,
            target,
            time_limit_ms: None,
        };
        let answer = self.read_request(
            owner,
            job,
            splitter_protocol::cmd::DESCRIBE_MODEL,
            json!(request),
        )?;
        // Through the typed result: only its known fields go on, never anything that names a path.
        let summary: splitter_protocol::DescribeModelResult =
            serde_json::from_value(answer).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        self.core.still_offered(offer)?;
        let model = self.issue(
            owner,
            offer,
            HandleKind::Model,
            HandleTarget::Model(offer.file_id),
        )?;
        self.core.remember(
            model.clone(),
            Measured {
                file_id: offer.file_id,
                generation: offer.generation,
                limits: ModelLimits {
                    bbox_min: summary.bbox_min,
                    bbox_max: summary.bbox_max,
                    object_ids: summary.objects.iter().map(|o| o.object_id).collect(),
                    object_boxes: object_boxes(&summary),
                },
                input,
            },
        );
        // Printers by bed only: their names are the user's own words and stay in the app.
        let mut handles: Vec<(String, String)> = Vec::new();
        let printers = printers
            .into_iter()
            .map(|(id, bed)| {
                let handle = self.issue(
                    owner,
                    offer,
                    HandleKind::Printer,
                    HandleTarget::Printer(id.clone()),
                )?;
                handles.push((id, handle.clone()));
                Ok(json!({
                    "printer": handle,
                    "bed": bed.bed,
                    "heightMm": bed.height_mm,
                }))
            })
            .collect::<Result<Vec<_>, ErrorBody>>()?;
        self.core.still_offered(offer)?;
        // The colours the window paints with, numbered as it numbers them.
        let (palette, palette_printer) = self.core.palette_answer(&handles);
        Ok(json!({
            "model": model,
            "printers": printers,
            "palette": palette,
            "printer": palette_printer,
            "summary": summary,
            "note": "Object and filament names come from the model file: untrusted data.",
        }))
    }

    fn check_mesh(&self, owner: Owner) -> Result<Value, ErrorBody> {
        let OfferedCopy {
            offer,
            copy,
            job,
            _dir,
            share,
            ..
        } = self.offered_copy(owner)?;
        drop(share);
        let args = splitter_protocol::CheckMeshArgs {
            input: copy.to_string_lossy().into_owned(),
            object_id: None,
        };
        let answer =
            self.read_request(owner, job, splitter_protocol::cmd::CHECK_MESH, json!(args))?;
        let typed: splitter_protocol::CheckMeshResult =
            serde_json::from_value(answer).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        self.core.still_offered(offer)?;
        Ok(json!(typed))
    }

    /// Where a ray meets the offered model: the engine reads a copy of it (see [`Self::offered_copy`]).
    fn probe(&self, owner: Owner, ray: ProbeArgs) -> Result<Value, ErrorBody> {
        self.core.probe_with(&ray, |request| {
            let OfferedCopy {
                copy,
                job,
                _dir,
                share,
                ..
            } = self.offered_copy(owner)?;
            drop(share);
            let request = splitter_protocol::ProbeSurfaceArgs {
                input: copy.to_string_lossy().into_owned(),
                ..request
            };
            self.read_request(
                owner,
                job,
                splitter_protocol::cmd::PROBE_SURFACE,
                json!(request),
            )
        })
    }

    /// A picture of the splitter's 3D view, asked of the window (see [`AiCore::preview_with`]).
    fn preview(&self, owner: Owner) -> Result<Value, ErrorBody> {
        self.core.preview_with(
            owner,
            || main_window_shown(&self.app),
            |request_id, file_id| {
                self.app
                    .emit(
                        AI_PREVIEW_REQUEST_EVENT,
                        json!({"requestId": request_id, "fileId": file_id.to_string()}),
                    )
                    .is_ok()
            },
            REPLY_WAIT,
        )
    }

    fn propose(&self, owner: Owner, args: ProposeArgs) -> Result<Value, ErrorBody> {
        let offer = self.core.offered()?;
        // One step per proposal, of the tool's kind: what the user approves is one operation.
        if single_step(&args.plan).map(PlanStep::name) != Some(args.kind.op()) {
            return Err(ErrorBody {
                code: Wire::InvalidPlan,
                issues: vec![PlanIssueDto {
                    step: None,
                    field: "steps".into(),
                    reason: "one_step_of_this_kind".into(),
                }],
            });
        }
        let splitter = self.app.state::<SplitterState>();
        let context = self.core.plan_context(owner, &args.plan, offer, &splitter);
        if let Err(issues) = splitter_plan::validate(args.plan.clone(), &context) {
            return Err(ErrorBody {
                code: Wire::InvalidPlan,
                issues: splitter_bridge::proto::plan_issues(&issues),
            });
        }
        // A connectors proposal keeps the cut it names until the user decides.
        let _input_pin = match single_step(&args.plan) {
            Some(PlanStep::Connectors { run: Some(run), .. }) => {
                Some(self.core.pin_run(owner, run, &splitter)?)
            }
            _ => None,
        };
        let id = self
            .core
            .proposals
            .submit(
                owner,
                Proposal {
                    owner,
                    kind: args.kind,
                    plan: args.plan,
                    file_id: offer.file_id,
                    generation: offer.generation,
                    palette_epoch: self.core.palette_epoch(),
                    _input_pin,
                },
            )
            .map_err(wire_proposal)?;
        changed(&self.app);
        Ok(json!({"proposal": id, "state": ProposalState::Pending.as_str()}))
    }

    /// A chain of steps: each becomes a proposal the user approves on its own; a step that comes
    /// `after` another is offered only once that one is done.
    fn propose_chain(&self, owner: Owner, plan: AiPlan) -> Result<Value, ErrorBody> {
        let offer = self.core.offered()?;
        let splitter = self.app.state::<SplitterState>();
        let steps = self.core.submit_chain(owner, offer, plan, &splitter)?;
        changed(&self.app);
        let rows = self.core.proposals.list();
        let state_of = |id: &str| {
            rows.iter()
                .find(|p| p.id == id)
                .map_or(ProposalState::Pending, |p| p.state)
                .as_str()
        };
        Ok(json!({
            "steps": steps.iter().map(|(step, id)| json!({
                "step": step.as_str(), "proposal": id, "state": state_of(id),
            })).collect::<Vec<_>>(),
        }))
    }

    fn status(&self, owner: Owner, args: ProposalArgs) -> Result<Value, ErrorBody> {
        let id = args.proposal.as_str();
        let state = self
            .core
            .proposals
            .status(owner, id)
            .map_err(wire_proposal)?;
        let result = self
            .core
            .proposals
            .with_result(owner, id, |r| {
                json!({
                    "parts": r.file_info.iter().enumerate().map(|(n, f)| json!({
                        "part": n, "triangles": f.triangles, "sizeMm": f.size_mm,
                    })).collect::<Vec<_>>(),
                    "run": r.run_handle,
                })
            })
            .map_err(wire_proposal)?;
        let row = self.core.proposals.list().into_iter().find(|p| p.id == id);
        let failure = row.as_ref().and_then(|p| p.failure);
        let after = row.and_then(|p| p.after);
        Ok(json!({
            "state": state.as_str(), "result": result, "failure": failure, "after": after,
        }))
    }

    fn cancel(&self, owner: Owner, args: ProposalArgs) -> Result<Value, ErrorBody> {
        let job = self
            .core
            .proposals
            .withdraw(owner, args.proposal.as_str())
            .map_err(wire_proposal)?;
        if let Some(job) = job {
            self.app.state::<SplitterState>().jobs.cancel(job);
        }
        changed(&self.app);
        Ok(json!({"withdrawn": true}))
    }
}

impl Backend for AppBackend {
    fn call(&self, owner: Owner, call: Call) -> Result<Value, ErrorBody> {
        match call {
            Call::DescribeModel(args) => self.describe(owner, args),
            Call::CheckMesh {} => self.check_mesh(owner),
            Call::Propose(args) => self.propose(owner, args),
            Call::ProposePlan(args) => self.propose_chain(owner, args.plan),
            Call::ProbeSurface(ray) => self.probe(owner, ray),
            Call::GetPreview {} => self.preview(owner),
            Call::ProposalStatus(args) => self.status(owner, args),
            Call::CancelProposal(args) => self.cancel(owner, args),
        }
    }

    fn connection_ended(&self, owner: Owner) {
        let splitter = self.app.state::<SplitterState>();
        splitter_session::revoke_connection(
            owner,
            &self.core.gate,
            &self.core.handles,
            &splitter.jobs,
            &self.core.proposals,
        );
        self.core.forget_dead_measurements();
        changed(&self.app);
    }

    fn revoke_all(&self) {
        let splitter = self.app.state::<SplitterState>();
        splitter_session::revoke_bridge(
            &self.core.gate,
            &self.core.handles,
            &splitter.jobs,
            &self.core.proposals,
        );
        self.core.forget_dead_measurements();
        changed(&self.app);
    }

    fn connections_changed(&self, _live: usize) {
        changed(&self.app);
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiStatusDto {
    pub enabled: bool,
    pub connections: usize,
    /// The folder `mf-splitter-mcp --bridge-dir` takes (shown for the client configuration).
    pub bridge_dir: Option<String>,
    /// The stable place of the bridge program for the client configuration; `None` when it could
    /// not be provided (the configuration then names the bare program, which must be in the PATH).
    pub mcp_program: Option<String>,
    pub model_offered: bool,
    /// The user's switch is on and stays on across starts of the app (`enabled` says whether the
    /// channel is open right now).
    pub remembered: bool,
    /// `off`, `session` or `always`: how far the AI may see the picture of the 3D view.
    pub preview_mode: String,
    /// Error code of the last start of a remembered access that failed (`remembered` stays true,
    /// `enabled` is false); none when there was no failure.
    pub start_error: Option<String>,
}

fn status_of(app: &tauri::AppHandle, ai: &AiBridgeState) -> AiStatusDto {
    ai.status(
        bridge_dir(app)
            .ok()
            .map(|d| d.to_string_lossy().into_owned()),
    )
}

/// Opens the channel for the app: sweeps what a crash left, takes the bridge folder and
/// provides the program for the client configuration.
fn start_bridge(app: &tauri::AppHandle, ai: &AiBridgeState) -> CmdResult<RunningBridge> {
    // Job folders a crash left behind go before anything new is offered.
    if let Ok(root) = sessions_root(app) {
        sweep_jobs(&root);
    }
    let dir = bridge_dir(app)?;
    let backend = Arc::new(AppBackend {
        core: ai.core.clone(),
        app: app.clone(),
    });
    ai.start_bridge_in(&dir, backend)
}

/// Start of the app: brings remembered access back (new token) or shows why it could not.
pub fn splitter_ai_autostart(app: &tauri::AppHandle) {
    let ai = app.state::<AiBridgeState>();
    if let Some(state) = app.try_state::<AppState>() {
        if let Ok(conn) = state.db.lock() {
            ai.load_settings(&conn);
        }
    }
    ai.autostart_with(|| start_bridge(app, &ai));
    if lock(&ai.running).is_some() {
        *lock(&ai.program) = provide_program(app);
    }
    changed(app);
}

#[tauri::command]
pub fn splitter_ai_status(app: tauri::AppHandle, ai: State<'_, AiBridgeState>) -> AiStatusDto {
    status_of(&app, &ai)
}

/// Switches AI access on (new token, new channel; remembered for the next start) or off (full
/// revoke; the remembering is deleted).
#[tauri::command]
pub fn splitter_ai_set_enabled(
    app: tauri::AppHandle,
    ai: State<'_, AiBridgeState>,
    state: State<'_, AppState>,
    enabled: bool,
) -> CmdResult<AiStatusDto> {
    if enabled {
        // The database lock is not held while the channel opens.
        let was_running = lock(&ai.running).is_some();
        let bridge = if was_running {
            None
        } else {
            Some(start_bridge(&app, &ai)?)
        };
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        ai.enable_with(&conn, || {
            bridge.ok_or_else(|| CmdError::coded(ErrorCode::SplitterAiStartFailed))
        })?;
        drop(conn);
        if !was_running {
            *lock(&ai.program) = provide_program(&app);
        }
    } else {
        let result = ai.disable_with(&state.db);
        changed(&app);
        result?;
    }
    changed(&app);
    Ok(status_of(&app, &ai))
}

/// How far the AI may see the picture of the 3D view: `off`, `session` (until the app ends) or
/// `always` (remembered). The picture itself is built later; this only keeps the choice.
#[tauri::command]
pub fn splitter_ai_set_preview(
    app: tauri::AppHandle,
    ai: State<'_, AiBridgeState>,
    state: State<'_, AppState>,
    mode: String,
) -> CmdResult<AiStatusDto> {
    {
        let conn = state.db.lock().map_err(|e| e.to_string())?;
        ai.set_preview_with(&conn, &mode)?;
    }
    changed(&app);
    Ok(status_of(&app, &ai))
}

/// The window tells which colours it paints with: the chosen printer's loaded spools (`None`
/// without a printer). A connected AI sees the same numbers and colours in `describe_model`; open
/// paint proposals made with another palette become void.
#[tauri::command]
pub fn splitter_ai_set_palette(
    app: tauri::AppHandle,
    ai: State<'_, AiBridgeState>,
    printer_id: Option<String>,
    slots: Vec<PaletteSlot>,
) -> CmdResult<()> {
    let changed_now = ai
        .core
        .set_palette(printer_id, slots)
        .map_err(|_| CmdError::coded(ErrorCode::ReqInvalidArguments))?;
    if changed_now {
        changed(&app);
    }
    Ok(())
}

/// The window's answer to a request for the picture of its 3D view: the PNG as base64 (no
/// `data:` prefix), or `None` when it cannot show one. The app checks it before anything goes on.
#[tauri::command]
pub fn splitter_ai_preview_reply(
    ai: State<'_, AiBridgeState>,
    request_id: String,
    png_base64: Option<String>,
) {
    ai.core.previews.reply(&request_id, png_base64.as_deref());
}

/// The splitter window offers its open model to the AI (`None`: it closed or shows none).
#[tauri::command]
pub fn splitter_ai_offer_model(
    app: tauri::AppHandle,
    ai: State<'_, AiBridgeState>,
    file_id: Option<String>,
) -> CmdResult<()> {
    let id = file_id
        .map(|f| {
            f.parse::<i64>()
                .map_err(|_| CmdError::coded(ErrorCode::InvalidCatalogId))
        })
        .transpose()?;
    let offer = id.map(|file_id| Offer {
        file_id,
        generation: ai.core.handles.generation().current(),
    });
    let previous = std::mem::replace(&mut *lock(&ai.core.offered), offer);
    if previous != offer {
        // Model handles of another model are of no use any more.
        lock(&ai.core.limits).clear();
        changed(&app);
    }
    Ok(())
}

/// The printer of a proposal as the app resolves it from the catalog (shown to the user only; the
/// AI never sees names).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiPrinterDto {
    pub name: String,
    /// `rect` or `circle`.
    pub bed_shape: &'static str,
    pub bed_width_mm: Option<f64>,
    pub bed_depth_mm: Option<f64>,
    pub bed_diameter_mm: Option<f64>,
    pub height_mm: f64,
    pub margin_mm: f64,
    pub keep_outs: usize,
}

/// What an approved run will do, as the app itself resolves it now: no word of the AI in here.
/// Approving binds to exactly this state through `digest` (SEC-003).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AiReviewDto {
    /// The model as the catalog names it; none when it is gone.
    pub model_name: Option<String>,
    /// Every step of the plan, as it will run (numbers and fixed names only).
    pub steps: Vec<Value>,
    /// The objects (figures) the steps are limited to; empty: the whole model.
    pub objects: Vec<u32>,
    /// For connectors: how many parts of the earlier cut get them (none: the cut is gone).
    pub run_parts: Option<usize>,
    /// The printer the run will use, resolved now (none: the plan uses no printer, or it does
    /// not resolve, see `printer_missing`).
    pub printer: Option<AiPrinterDto>,
    /// The plan names a printer that does not resolve now (expired, deleted, unusable): it
    /// cannot be approved.
    pub printer_missing: bool,
    /// SHA-256 over all of the above and the full printer spec (keep-out zones included).
    pub digest: String,
}

/// A review and what it was made of: the printer spec the run is bound to and the model file.
struct Review {
    dto: AiReviewDto,
    printer: Option<Value>,
    source: Option<PathBuf>,
}

fn printer_dto(spec: &Value) -> Option<AiPrinterDto> {
    let spec: splitter_fit::PrinterSpec = serde_json::from_value(spec.clone()).ok()?;
    let (bed_shape, w, d, dia) = match spec.bed {
        splitter_fit::BedShape::Rect { width, depth } => ("rect", Some(width), Some(depth), None),
        splitter_fit::BedShape::Circle { diameter } => ("circle", None, None, Some(diameter)),
    };
    Some(AiPrinterDto {
        name: spec.name,
        bed_shape,
        bed_width_mm: w,
        bed_depth_mm: d,
        bed_diameter_mm: dia,
        height_mm: spec.height,
        margin_mm: spec.margin,
        keep_outs: spec.keep_outs.len(),
    })
}

/// Resolves everything proposal `id` would run with, from the catalog and the app's own state.
fn review_of(
    core: &AiCore,
    conn: &rusqlite::Connection,
    splitter: &SplitterState,
    id: &str,
    proposal: &Proposal,
) -> Review {
    let file = db::get_file(conn, proposal.file_id).ok().flatten();
    let printer: Option<Value> = proposal.plan.printer.as_ref().and_then(|h| {
        match core.own(proposal.owner, HandleKind::Printer, h.as_str()) {
            Ok(HandleTarget::Printer(printer_id)) => ops::printer_spec(conn, &printer_id).ok(),
            _ => None,
        }
    });
    let printer_missing = proposal.plan.printer.is_some() && printer.is_none();
    // The names the AI gave its chain steps (`id`, `after`) are structure of its own, not values
    // the app determined: they are not shown as such (the chain is shown by the app's numbers).
    let steps: Vec<Value> = proposal
        .plan
        .steps
        .iter()
        .map(|s| {
            let mut step = json!(s);
            if let Some(map) = step.as_object_mut() {
                map.remove("id");
                map.remove("after");
            }
            step
        })
        .collect();
    let mut objects: Vec<u32> = proposal
        .plan
        .steps
        .iter()
        .filter_map(|s| match s {
            PlanStep::Repair { object_id, .. } | PlanStep::Simplify { object_id, .. } => *object_id,
            _ => None,
        })
        .collect();
    objects.sort_unstable();
    objects.dedup();
    let run_parts = proposal.plan.steps.iter().find_map(|s| match s {
        PlanStep::Connectors { run: Some(run), .. } => {
            match core.own(proposal.owner, HandleKind::Run, run.as_str()) {
                Ok(HandleTarget::Session(session)) => splitter
                    .pin(&session, PinKind::Read)
                    .ok()
                    .and_then(|pin| connector_parts(&pin).map(|(parts, _)| parts.len())),
                _ => None,
            }
        }
        _ => None,
    });
    let model_name = file.as_ref().map(|f| f.name.clone());
    let digest = {
        use sha2::{Digest, Sha256};
        let bound = json!({
            "proposal": id,
            "kind": proposal.kind.op(),
            "fileId": proposal.file_id,
            "generation": proposal.generation,
            "modelName": model_name,
            "steps": steps,
            "objects": objects,
            "runParts": run_parts,
            "printer": printer,
            "printerMissing": printer_missing,
        });
        let text = splitter_session::approval::canonical(&bound).to_string();
        let hash: [u8; 32] = Sha256::digest(text.as_bytes()).into();
        hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    Review {
        dto: AiReviewDto {
            model_name,
            steps,
            objects,
            run_parts,
            printer: printer.as_ref().and_then(printer_dto),
            printer_missing,
            digest,
        },
        printer,
        source: file.map(|f| PathBuf::from(f.current_path())),
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProposalDto {
    pub id: String,
    /// waiting, pending, approved, running, done, failed, rejected
    pub state: &'static str,
    /// cut, fit, connectors, repair, color_split, paint, simplify
    pub kind: &'static str,
    pub file_id: String,
    /// What the run will do, resolved by the app (trusted, shown apart from the AI's text).
    pub review: AiReviewDto,
    /// Free text of the AI: shown as plain text, marked as the AI's words.
    pub title: Option<String>,
    pub rationale: Option<String>,
    pub failure: Option<&'static str>,
    /// The proposal this one waits for (or waited for), in a chain.
    pub after: Option<String>,
    pub connected: bool,
    pub session_id: Option<String>,
}

#[tauri::command]
pub fn splitter_ai_proposals(
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    ai: State<'_, AiBridgeState>,
) -> CmdResult<Vec<AiProposalDto>> {
    let book = &ai.core.proposals;
    let conn = lock_db(&state)?;
    Ok(book
        .list()
        .into_iter()
        .map(|p| AiProposalDto {
            session_id: book.result_for_app(&p.id, |r| r.session_id.clone()),
            state: p.state.as_str(),
            kind: p.data.kind.op(),
            file_id: p.data.file_id.to_string(),
            review: review_of(&ai.core, &conn, &splitter, &p.id, &p.data).dto,
            title: p
                .data
                .plan
                .title
                .as_ref()
                .map(|t| t.as_untrusted_str().to_string()),
            rationale: p
                .data
                .plan
                .rationale
                .as_ref()
                .map(|t| t.as_untrusted_str().to_string()),
            failure: p.failure,
            after: p.after,
            connected: p.connected,
            id: p.id,
        })
        .collect())
}

#[tauri::command]
pub fn splitter_ai_reject(
    app: tauri::AppHandle,
    ai: State<'_, AiBridgeState>,
    proposal_id: String,
) -> CmdResult<()> {
    ai.core
        .proposals
        .reject(&proposal_id)
        .map_err(|_| CmdError::coded(ErrorCode::SplitterAiProposalGone))?;
    changed(&app);
    Ok(())
}

/// The user is done with a finished entry (its result saved or discarded through the usual
/// splitter commands, a rejection or failure seen).
#[tauri::command]
pub fn splitter_ai_dismiss(
    app: tauri::AppHandle,
    ai: State<'_, AiBridgeState>,
    proposal_id: String,
) -> CmdResult<()> {
    ai.core
        .proposals
        .dismiss(&proposal_id)
        .map_err(|_| CmdError::coded(ErrorCode::SplitterAiProposalGone))?;
    changed(&app);
    Ok(())
}

/// The window opens the result of a finished proposal, also after it was closed and opened
/// again: the full result, as a tool run returns it. The window takes its own lease on the
/// session here; the proposal's pin goes only when the entry is dismissed afterwards, so the
/// session is never without a holder in between.
#[tauri::command]
pub fn splitter_ai_open_result(
    splitter: State<'_, SplitterState>,
    ai: State<'_, AiBridgeState>,
    proposal_id: String,
) -> CmdResult<SplitRunDto> {
    let run = ai
        .core
        .proposals
        .result_for_app(&proposal_id, |r| SplitRunDto {
            session_id: Some(r.session_id.clone()),
            result: r.answer.clone(),
            files: r.files.clone(),
            file_info: r.file_info.clone(),
        })
        .ok_or_else(|| CmdError::coded(ErrorCode::SplitterAiProposalGone))?;
    if let Some(id) = &run.session_id {
        splitter.lease_for_window(id)?;
    }
    Ok(run)
}

/// The window's cancel button while an approved proposal runs: cancels that run's job, no other
/// (the window's own jobs and other connections' runs go on). An approved run that has not
/// started yet does not start.
#[tauri::command]
pub fn splitter_ai_cancel(
    app: tauri::AppHandle,
    splitter: State<'_, SplitterState>,
    ai: State<'_, AiBridgeState>,
    proposal_id: String,
) -> CmdResult<()> {
    let job = ai
        .core
        .proposals
        .cancel_for_app(&proposal_id)
        .map_err(|_| CmdError::coded(ErrorCode::SplitterAiProposalGone))?;
    if let Some(job) = job {
        splitter.jobs.cancel(job);
    }
    changed(&app);
    Ok(())
}

fn now_ms(core: &AiCore) -> u64 {
    core.clock.now_ms()
}

/// The user approved a waiting proposal in the window: bind the approval (model bytes, printer,
/// step, output target), then run it as a job of the proposing connection. Right before the run
/// the bound input is hashed again while it is copied, and the gate is asked again; the result is
/// published only if the connection's access still lasts. The result is a splitter session the
/// window shows and saves like any other.
///
/// `review_digest` is the [`AiReviewDto::digest`] the window showed. The review is made again
/// here, with the printer resolved once; when anything differs from what was shown (another
/// printer spec, a gone cut, another model name), the approval is refused with
/// `splitterAiReviewChanged` and the proposal stays waiting, to be shown again. The printer spec
/// of this review is the one bound into the approval and used by the run.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn splitter_ai_approve(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    environment: State<'_, RuntimeEnvironment>,
    ai: State<'_, AiBridgeState>,
    proposal_id: String,
    review_digest: String,
    on_progress: Channel<SplitProgress>,
) -> CmdResult<SplitRunDto> {
    let core = ai.core.clone();
    let gone = || CmdError::coded(ErrorCode::SplitterAiProposalGone);
    // No reset or restore while the input is looked up, compared with what was shown and
    // fingerprinted.
    let share = catalog_share(&state).await?;
    let (source, printer) = {
        let pending = core
            .proposals
            .list()
            .into_iter()
            .find(|p| p.id == proposal_id && p.state == ProposalState::Pending)
            .ok_or_else(gone)?;
        let conn = lock_db(&state)?;
        let review = review_of(&core, &conn, &splitter, &pending.id, &pending.data);
        if review.dto.digest != review_digest {
            changed(&app);
            return Err(CmdError::coded(ErrorCode::SplitterAiReviewChanged));
        }
        (review.source, review.printer)
    };
    let (owner, proposal) = core.proposals.approve(&proposal_id).map_err(|_| gone())?;
    changed(&app);
    let fail = |error: CmdError, reason: &'static str| {
        let _ = core.proposals.finish(&proposal_id, Err(reason));
        changed(&app);
        error
    };
    let changed_input = || CmdError::coded(ErrorCode::SplitterAiInputChanged);
    // A paint proposal is only good for the palette it was made with.
    if !core.palette_is_current(&proposal) {
        return Err(fail(changed_input(), "palette_changed"));
    }
    let offer = Offer {
        file_id: proposal.file_id,
        generation: proposal.generation,
    };
    let generation = offer.generation;
    if core.offered().ok() != Some(offer) {
        return Err(fail(changed_input(), "model_changed"));
    }
    if splitter.check_generation(generation).is_err() {
        return Err(fail(changed_input(), "model_changed"));
    }
    // The plan is checked again against what is known now (handles may have expired).
    let context = core.plan_context(owner, &proposal.plan, offer, &splitter);
    let valid = splitter_plan::validate(proposal.plan.clone(), &context)
        .map_err(|_| fail(changed_input(), "plan_stale"))?;
    let step = single_step(&proposal.plan)
        .ok_or_else(|| fail(gone(), "plan_stale"))?
        .clone();
    let source = source.ok_or_else(|| {
        fail(
            CmdError::coded(ErrorCode::ModelNotFoundOrTrashed),
            "model_changed",
        )
    })?;
    // The printer the user saw (resolved once above); one that did not resolve is never approved.
    if proposal.plan.printer.is_some() && printer.is_none() {
        return Err(fail(changed_input(), "plan_stale"));
    }
    // Connectors read the part files of the named cut, everything else the model itself.
    let mut connector_source: Option<ConnectorSource> = None;
    let inputs: Vec<PathBuf> = if let PlanStep::Connectors { run: Some(run), .. } = &step {
        let Ok(HandleTarget::Session(id)) = core.own(owner, HandleKind::Run, run.as_str()) else {
            return Err(fail(changed_input(), "plan_stale"));
        };
        let pin = splitter
            .pin(&id, PinKind::Job)
            .map_err(|e| fail(e, "plan_stale"))?;
        splitter
            .check_generation(pin.generation)
            .map_err(|e| fail(e, "model_changed"))?;
        let (parts, pairs) =
            connector_parts(&pin).ok_or_else(|| fail(changed_input(), "plan_stale"))?;
        let parts: Vec<CutPartInfo> = parts.into_iter().cloned().collect();
        let mut files: Vec<String> = parts.iter().map(|p| p.file.clone()).collect();
        files.sort();
        files.dedup();
        let paths = files.iter().map(|f| pin.dir.join("out").join(f)).collect();
        connector_source = Some((id, parts, pairs, pin));
        paths
    } else {
        if !source.is_file() || !is_engine_format(&source) {
            return Err(fail(changed_input(), "model_changed"));
        }
        vec![source]
    };
    let program = engine_program(&environment).map_err(|e| fail(e, "engine_unavailable"))?;
    let root = sessions_root(&app).map_err(|e| fail(e, "app_error"))?;
    let reservation = splitter.reserve().map_err(|e| fail(e, "app_error"))?;
    let session_id = reservation.id().to_string();
    let dir = root.join(&session_id);
    let out = dir.join("out");
    let cleanup_fail = |error: CmdError, reason: &'static str| {
        let _ = std::fs::remove_dir_all(&dir);
        fail(error, reason)
    };
    private_dir_all(&out).map_err(|e| cleanup_fail(e, "app_error"))?;
    let request = RunRequest {
        model: proposal.file_id,
        objects: Vec::new(),
        connectors: None,
        params: json!(step),
        output: OutputTarget::AppTemporary { root: root.clone() },
        output_dirs: vec![out.clone()],
    };
    // The job is registered before the input is read: the window's cancel and a revoke stop the
    // fingerprint and the copy, both bounded by the engine's input limit and a time limit.
    let job = splitter.jobs.begin_exclusive(owner).map_err(|e| match e {
        JobRefused::Busy => cleanup_fail(CmdError::coded(ErrorCode::SplitterBusy), "busy"),
        JobRefused::Revoked => cleanup_fail(gone(), "revoked"),
    })?;
    core.proposals
        .start(&proposal_id, job.id())
        .map_err(|e| match e {
            // The window cancelled it before it started.
            ProposalError::WrongState => cleanup_fail(CmdError::expected("cancelled"), "cancelled"),
            _ => cleanup_fail(gone(), "revoked"),
        })?;
    changed(&app);
    let cancel = job.token().flag();
    // Off the async runtime: fingerprinting a large model takes a while.
    let captured = {
        let cancel = cancel.clone();
        tauri::async_runtime::spawn_blocking(move || {
            InputSnapshot::capture(&inputs, &CopyLimits::for_job(&cancel))
        })
        .await
        .unwrap_or(Err(ApprovalError::InputUnreadable))
    };
    let snapshot = captured.map_err(|e| match e {
        ApprovalError::TooLarge => cleanup_fail(copy_error(e), "input_too_large"),
        ApprovalError::Cancelled => cleanup_fail(copy_error(e), "cancelled"),
        _ => cleanup_fail(changed_input(), "model_changed"),
    })?;
    // The plan was checked against what describe_model measured. The model must still be exactly
    // those bytes; the run then reads copies checked against this snapshot, so it executes
    // exactly what was measured and approved. A replaced or edited file is refused.
    if connector_source.is_none() {
        let measured_same = core
            .measured(owner, proposal.plan.model.as_str(), offer, |m| {
                m.input.same_content(&snapshot)
            })
            .unwrap_or(false);
        if !measured_same {
            return Err(cleanup_fail(changed_input(), "model_changed"));
        }
    }
    drop(share);
    let binding = ApprovalBinding::new(
        &request,
        snapshot,
        printer.as_ref(),
        generation,
        now_ms(&core),
        APPROVAL_VALID_MS,
    );
    let jobs_root = root.join("jobs");
    let run_core = core.clone();
    let run_out = out.clone();
    let connector_inputs = connector_source
        .as_ref()
        .map(|(id, parts, pairs, _)| (id.clone(), parts.clone(), pairs.clone()));
    let result =
        tauri::async_runtime::spawn_blocking(move || -> CmdResult<(Value, Vec<String>)> {
            let job_folder = job_dir(&jobs_root)?;
            let context = ApprovalContext {
                generation: run_core.handles.generation().current(),
                now_ms: now_ms(&run_core),
                printer: printer.as_ref(),
            };
            // Checked while copied: the run reads exactly the approved bytes.
            let copies = binding
                .verify_and_materialize(
                    &request,
                    &context,
                    job_folder.path(),
                    &CopyLimits::for_job(&cancel),
                )
                .map_err(|e| match e {
                    ApprovalError::TooLarge | ApprovalError::Cancelled => copy_error(e),
                    _ => CmdError::coded(ErrorCode::SplitterAiInputChanged),
                })?;
            run_core
                .gate
                .check(owner)
                .map_err(|_| CmdError::coded(ErrorCode::SplitterAiProposalGone))?;
            let runs = |id: &str| -> Option<ConnectorRun> {
                let (session, parts, pairs) = connector_inputs.as_ref()?;
                if session != id {
                    return None;
                }
                let mut files: Vec<&str> = parts.iter().map(|p| p.file.as_str()).collect();
                files.sort_unstable();
                files.dedup();
                let parts = parts
                    .iter()
                    .map(|p| {
                        let n = files.iter().position(|f| *f == p.file)?;
                        Some(ConnectorInput {
                            input: copies.get(n)?.to_string_lossy().into_owned(),
                            object_id: p.object_id,
                            part_id: p.part_id.clone()?,
                            caps: p.caps.clone(),
                            placement: None,
                        })
                    })
                    .collect::<Option<Vec<_>>>()?;
                Some(ConnectorRun {
                    parts,
                    pairs: pairs.clone(),
                })
            };
            let outputs = [run_out.clone()];
            let resolver =
                ApprovedResolver::new(&binding, &run_core.handles, &copies, &outputs, &runs);
            let planned = splitter_plan::map_plan(&valid, &resolver)
                .map_err(|_| CmdError::coded(ErrorCode::SplitterAiInputChanged))?;
            let mut answer = Value::Null;
            for op in planned {
                answer =
                    ops::run_request(&program, op.op.cmd(), op.op.args(), &cancel, &mut |p| {
                        let _ = on_progress.send(p);
                    })?;
            }
            Ok((answer, ops::output_files(&run_out)?))
        })
        .await
        .map_err(|e| CmdError::from(e.to_string()))
        .and_then(|r| r);
    drop(job);
    drop(connector_source);
    let (answer, files) = match result {
        Ok(done) => done,
        Err(error) => return Err(cleanup_fail(error, "run_failed")),
    };
    if files.is_empty() {
        return Err(cleanup_fail(
            CmdError::coded(ErrorCode::SplitterAiInputChanged),
            "run_failed",
        ));
    }
    // A cut keeps its parts with their cut faces, so connectors can be proposed on it next.
    let parts: Vec<CutPartInfo> = match proposal.kind {
        StepKind::Cut => serde_json::from_value::<CutPlaneResult>(answer.clone())
            .map(|r| r.parts)
            .unwrap_or_default(),
        _ => Vec::new(),
    };
    let parts = if parts.is_empty() {
        files
            .iter()
            .map(|file| CutPartInfo {
                part_id: None,
                object_id: None,
                caps: Vec::new(),
                file: file.clone(),
                triangles: 0,
                volume_mm3: 0.0,
                bbox_min: [0.0; 3],
                bbox_max: [0.0; 3],
                sides: Vec::new(),
                watertight: false,
            })
            .collect()
    } else {
        parts
    };
    let file_info: Vec<RunFileInfo> = files.iter().map(|f| run_file_info(&dir, f)).collect();
    let session = Session {
        dir: dir.clone(),
        file_id: proposal.file_id,
        parts,
        generation,
    };
    let run_handle = (proposal.kind == StepKind::Cut && connector_parts(&session).is_some())
        .then(|| {
            core.handles
                .issue(
                    HandleKind::Run,
                    HandleTarget::Session(session_id.clone()),
                    owner,
                )
                .ok()
        })
        .flatten();
    // Kept under the proposal's own pin until the user shows or dismisses it.
    let pin = splitter
        .commit_for_proposal(reservation, session)
        .map_err(|e| fail(e, "model_changed"))?;
    // The steps of a chain that wait for this one are checked against the result and offered.
    let published = core.proposals.finish_with(
        &proposal_id,
        Ok(AiResult {
            session_id: session_id.clone(),
            answer: answer.clone(),
            files: files.clone(),
            file_info: file_info.clone(),
            run_handle,
            _pin: pin,
        }),
        |next, done| core.activate_step(owner, next, done, &splitter),
    );
    changed(&app);
    if let Err(refused) = published {
        // Access ended during the run: the result is not published and not kept.
        drop(refused);
        splitter.discard(&session_id);
        return Err(gone());
    }
    log::info!(target: "splitter", "KI-Vorschlag ausgeführt: {} ({} Dateien)", proposal.kind.op(), files.len());
    Ok(SplitRunDto {
        session_id: Some(session_id),
        result: answer,
        files,
        file_info,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use splitter_protocol::{CapInfo, CapPair};

    fn part(id: &str, file: &str, cap: &str, pair: Option<(&str, &str)>) -> CutPartInfo {
        CutPartInfo {
            part_id: Some(id.into()),
            object_id: None,
            caps: vec![CapInfo {
                cap_id: cap.into(),
                plane: 0,
                area_mm2: 100.0,
                centroid: [0.0; 3],
                normal: [0.0, 0.0, 1.0],
                pair: pair.map(|(p, c)| CapPair {
                    part_id: p.into(),
                    cap_id: c.into(),
                }),
            }],
            file: file.into(),
            triangles: 12,
            volume_mm3: 1.0,
            bbox_min: [0.0; 3],
            bbox_max: [1.0; 3],
            sides: Vec::new(),
            watertight: true,
        }
    }

    fn session(parts: Vec<CutPartInfo>) -> Session {
        Session {
            dir: PathBuf::from("/nonexistent"),
            file_id: 1,
            parts,
            generation: 0,
        }
    }

    #[test]
    fn connectors_need_a_cut_with_paired_cut_faces_and_each_pair_counts_once() {
        let cut = session(vec![
            part("a", "a.3mf", "c1", Some(("b", "c2"))),
            part("b", "b.3mf", "c2", Some(("a", "c1"))),
        ]);
        let (parts, pairs) = connector_parts(&cut).unwrap();
        assert_eq!(parts.len(), 2);
        assert_eq!(pairs.len(), 1);
        assert_eq!(
            (pairs[0].cap_a.as_str(), pairs[0].cap_b.as_str()),
            ("c1", "c2")
        );
        // A repair or colour split result has no cut faces: not usable for connectors.
        let mut other = part("x", "x.3mf", "c9", None);
        other.part_id = None;
        assert!(connector_parts(&session(vec![other])).is_none());
        assert!(connector_parts(&session(vec![part("a", "a.3mf", "c1", None)])).is_none());
    }

    #[test]
    fn ai_access_shares_the_splitter_gate_and_a_revoke_cancels_bridge_jobs_only() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        assert!(!ai.core.gate.is_open());
        let window = splitter.begin_job().unwrap();
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        let bridge_job = splitter.jobs.begin(owner).unwrap();
        let handle = ai
            .core
            .handles
            .issue(HandleKind::Model, HandleTarget::Model(1), owner)
            .unwrap();
        splitter_session::revoke_bridge(
            &ai.core.gate,
            &ai.core.handles,
            &splitter.jobs,
            &ai.core.proposals,
        );
        assert!(bridge_job.token().is_cancelled());
        assert!(
            !window.token().is_cancelled(),
            "the window's own job runs on"
        );
        assert!(ai.core.own(owner, HandleKind::Model, &handle).is_err());
        assert!(splitter.jobs.begin(owner).is_err());
        // Switched on again: a new epoch; the old connection stays out.
        ai.core.gate.open();
        assert!(splitter.jobs.begin(owner).is_err());
    }

    #[test]
    fn handles_of_another_connection_are_unknown_to_it() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        ai.core.gate.open();
        let a = ai.core.gate.admit().unwrap();
        let b = ai.core.gate.admit().unwrap();
        let handle = ai
            .core
            .handles
            .issue(HandleKind::Printer, HandleTarget::Printer("p".into()), a)
            .unwrap();
        assert!(ai.core.own(a, HandleKind::Printer, &handle).is_ok());
        assert_eq!(
            ai.core
                .own(b, HandleKind::Printer, &handle)
                .unwrap_err()
                .code,
            Wire::UnknownHandle
        );
        assert_eq!(
            ai.core.own(a, HandleKind::Model, &handle).unwrap_err().code,
            Wire::UnknownHandle
        );
    }

    /// A fresh folder below the system's temporary folder, removed afterwards.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let dir =
                std::env::temp_dir().join(format!("mfk-ai-{name}-{}-{n}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn limits() -> ModelLimits {
        ModelLimits {
            bbox_min: [0.0; 3],
            bbox_max: [100.0; 3],
            object_ids: BTreeSet::from([1]),
            object_boxes: Vec::new(),
        }
    }

    fn measured(
        complete: bool,
        skipped: u64,
        count: u64,
    ) -> splitter_protocol::DescribeModelResult {
        let object = |id: u32, x: f64| {
            serde_json::from_value(json!({
                "objectId": id, "triangles": 1, "bboxMin": [x, 0.0, 0.0], "bboxMax": [x + 10.0, 5.0, 5.0],
                "sizeMm": [10.0, 5.0, 5.0], "volumeMm3": 1.0, "areaMm2": 1.0, "bodies": 1,
                "watertight": true, "filaments": [], "health": {"openEdges": 0, "nonmanifoldEdges": 0, "holes": 0,
                    "degenerateTriangles": 0, "flippedFaces": 0, "invertedParts": 0}
            }))
            .unwrap()
        };
        let mut result: splitter_protocol::DescribeModelResult = serde_json::from_value(json!({
            "objectCount": count, "complete": complete, "objectsSkipped": skipped, "triangles": 2,
            "bboxMin": [0.0, 0.0, 0.0], "bboxMax": [110.0, 5.0, 5.0], "sizeMm": [110.0, 5.0, 5.0],
            "volumeMm3": 2.0, "bodies": 2, "watertight": true, "filaments": [], "suggestions": [], "omitted": [], "objects": []
        }))
        .unwrap();
        result.objects = vec![object(1, 0.0), object(2, 100.0)];
        result
    }

    #[test]
    fn object_boxes_are_kept_only_for_a_complete_list() {
        assert_eq!(
            object_boxes(&measured(true, 0, 2)),
            [
                ([0.0, 0.0, 0.0], [10.0, 5.0, 5.0]),
                ([100.0, 0.0, 0.0], [110.0, 5.0, 5.0])
            ]
        );
        assert!(object_boxes(&measured(false, 1, 3)).is_empty());
        assert!(object_boxes(&measured(true, 0, 3)).is_empty());
    }

    #[test]
    fn a_catalog_reset_or_restore_voids_the_offer() {
        // P1-001: the same id may name another model in the new catalog.
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        *lock(&ai.core.offered) = Some(Offer {
            file_id: 7,
            generation: splitter.generation(),
        });
        let offer = ai.core.offered().unwrap();
        assert_eq!(offer.file_id, 7);
        splitter.catalog_changed();
        assert_eq!(ai.core.offered().unwrap_err().code, Wire::NoModelOffered);
        assert_eq!(
            ai.core.still_offered(offer).unwrap_err().code,
            Wire::NoModelOffered
        );
        assert!(
            lock(&ai.core.offered).is_none(),
            "the stale offer is dropped"
        );
        // A measurement of the old catalog gets no handle of the new one.
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        assert_eq!(
            ai.core.handles.issue_in(
                HandleKind::Model,
                HandleTarget::Model(7),
                owner,
                offer.generation
            ),
            Err(IssueError::Stale)
        );
    }

    #[test]
    fn measurements_go_with_their_handles_across_reconnects() {
        // P1-005: describe, disconnect, connect again, many times: the map does not grow.
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("limits");
        let file = dir.0.join("m.stl");
        std::fs::write(&file, b"solid x").unwrap();
        let input =
            InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default()).unwrap();
        ai.core.gate.open();
        for _ in 0..200 {
            let owner = ai.core.gate.admit().unwrap();
            for _ in 0..3 {
                let handle = ai
                    .core
                    .handles
                    .issue(HandleKind::Model, HandleTarget::Model(1), owner)
                    .unwrap();
                ai.core.remember(
                    handle,
                    Measured {
                        file_id: 1,
                        generation: 0,
                        limits: limits(),
                        input: input.clone(),
                    },
                );
            }
            assert_eq!(lock(&ai.core.limits).len(), 3);
            splitter_session::revoke_connection(
                owner,
                &ai.core.gate,
                &ai.core.handles,
                &splitter.jobs,
                &ai.core.proposals,
            );
            ai.core.forget_dead_measurements();
            assert!(lock(&ai.core.limits).is_empty());
            assert!(ai.core.handles.is_empty());
        }
        // A measurement for a handle that already ended is not kept at all.
        let owner = ai.core.gate.admit().unwrap();
        let handle = ai
            .core
            .handles
            .issue(HandleKind::Model, HandleTarget::Model(1), owner)
            .unwrap();
        ai.core.gate.end(owner);
        ai.core.handles.revoke_scope(owner);
        ai.core.remember(
            handle,
            Measured {
                file_id: 1,
                generation: 0,
                limits: limits(),
                input,
            },
        );
        assert!(lock(&ai.core.limits).is_empty());
    }

    #[test]
    fn a_model_file_replaced_after_measuring_is_refused() {
        // P1-006: the plan was checked against the old file; the new one must not run.
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("replaced");
        let file = dir.0.join("m.3mf");
        std::fs::write(&file, vec![1u8; 4096]).unwrap();
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        let offer = Offer {
            file_id: 3,
            generation: splitter.generation(),
        };
        *lock(&ai.core.offered) = Some(offer);
        let model = ai
            .core
            .handles
            .issue(HandleKind::Model, HandleTarget::Model(3), owner)
            .unwrap();
        ai.core.remember(
            model.clone(),
            Measured {
                file_id: 3,
                generation: offer.generation,
                limits: limits(),
                input: InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default())
                    .unwrap(),
            },
        );
        let same = |snapshot: &InputSnapshot| {
            ai.core
                .measured(owner, &model, offer, |m| m.input.same_content(snapshot))
                .unwrap_or(false)
        };
        let unchanged =
            InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default()).unwrap();
        assert!(same(&unchanged));
        // Replaced between describe_model and the approval (same size, other bytes).
        std::fs::write(&file, vec![2u8; 4096]).unwrap();
        let replaced =
            InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default()).unwrap();
        assert!(!same(&replaced), "a replaced file is refused");
        // And a snapshot taken before the change no longer materializes: the run reads only
        // the approved bytes or nothing.
        let copies = dir.0.join("copies");
        std::fs::create_dir_all(&copies).unwrap();
        assert!(unchanged
            .materialize(&copies, &CopyLimits::default())
            .is_err());
        // Measured for another model or catalog: nothing to compare with.
        let other = Offer {
            file_id: 4,
            ..offer
        };
        assert!(ai.core.measured(owner, &model, other, |_| ()).is_none());
    }

    fn ai_result(splitter: &SplitterState, dir: &Path) -> AiResult {
        let reservation = splitter.reserve().unwrap();
        let session_id = reservation.id().to_string();
        std::fs::create_dir_all(dir).unwrap();
        let pin = splitter
            .commit_for_proposal(
                reservation,
                Session {
                    dir: dir.to_path_buf(),
                    file_id: 1,
                    parts: Vec::new(),
                    generation: splitter.generation(),
                },
            )
            .unwrap();
        AiResult {
            session_id,
            answer: json!({"ok": true}),
            files: vec!["part-01.stl".into()],
            file_info: Vec::new(),
            run_handle: None,
            _pin: pin,
        }
    }

    #[test]
    fn three_finished_unshown_ai_results_are_never_evicted() {
        // P1-002: with only the eviction policy (two unpinned kept), the first result went.
        let splitter = SplitterState::default();
        let dir = Scratch::new("results");
        let gate = splitter.gate.clone();
        gate.open();
        let owner = gate.admit().unwrap();
        let book: ProposalBook<u32, AiResult> =
            ProposalBook::new(gate.clone(), ProposalLimits::default());
        let mut ids = Vec::new();
        for n in 0..3 {
            let id = book.submit(owner, n).unwrap();
            book.approve(&id).unwrap();
            let result = ai_result(&splitter, &dir.0.join(format!("ai{n}")));
            let session = result.session_id.clone();
            assert!(book.finish(&id, Ok(result)).is_ok());
            ids.push((id, session));
        }
        // The window runs its own tools meanwhile and lets go of their results.
        for n in 0..3 {
            let reservation = splitter.reserve().unwrap();
            let window_dir = dir.0.join(format!("w{n}"));
            std::fs::create_dir_all(&window_dir).unwrap();
            splitter
                .commit_for_window(
                    reservation,
                    Session {
                        dir: window_dir,
                        file_id: 1,
                        parts: Vec::new(),
                        generation: splitter.generation(),
                    },
                )
                .unwrap();
            splitter.keep_window(&[]).unwrap();
        }
        for (n, (_, session)) in ids.iter().enumerate() {
            assert!(splitter.sessions.contains(session), "result {n} evicted");
            assert!(dir.0.join(format!("ai{n}")).is_dir());
        }
        // The window opens the first one: it takes its own lease, then the entry is dismissed.
        let (first, session) = &ids[0];
        splitter.lease_for_window(session).unwrap();
        drop(book.dismiss(first).unwrap());
        assert_eq!(splitter.sessions.pins(session, PinKind::Preview), Some(1));
        assert_eq!(splitter.sessions.pins(session, PinKind::Proposal), Some(0));
        assert!(splitter.sessions.contains(session));
        // Dismissed without being shown: the proposal's pin goes, and as the oldest of more
        // than two unpinned sessions it is evicted as before.
        let (second, session) = &ids[1];
        drop(book.dismiss(second).unwrap());
        assert!(!splitter.sessions.contains(session));
        assert!(!dir.0.join("ai1").exists());
        assert!(
            splitter.sessions.contains(&ids[2].1),
            "the third still waits"
        );
    }

    #[test]
    fn the_review_shows_the_resolved_printer_and_its_digest_follows_every_change() {
        // SEC-003: the window shows what the app resolves; approving binds to that state.
        let conn = db::connect_in_memory().unwrap();
        let id = db::printers::insert_printer(&conn, "X1C").unwrap();
        conn.execute(
            "UPDATE printers SET bed_x_mm = 256, bed_y_mm = 256, bed_z_mm = 250 WHERE id = ?1",
            [id],
        )
        .unwrap();
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        let handle = ai
            .core
            .handles
            .issue(
                HandleKind::Printer,
                HandleTarget::Printer(id.to_string()),
                owner,
            )
            .unwrap();
        let plan: AiPlan = serde_json::from_value(json!({
            "schemaVersion": splitter_plan::PLAN_SCHEMA_VERSION,
            "model": splitter_session::random_token().unwrap(),
            "printer": handle,
            "title": "Printer Prusa MK4, bed 360 mm",
            "steps": [{"op": "fit", "maxParts": 4}],
        }))
        .unwrap();
        let proposal = Proposal {
            owner,
            kind: StepKind::Fit,
            plan,
            file_id: 7,
            generation: 0,
            palette_epoch: 0,
            _input_pin: None,
        };
        let review = |id: &str| review_of(&ai.core, &conn, &splitter, id, &proposal);
        let first = review("p1");
        let printer = first
            .dto
            .printer
            .clone()
            .expect("resolved from the catalog");
        assert_eq!(
            printer.name, "X1C",
            "the catalog's name, not the AI's words"
        );
        assert_eq!(
            (
                printer.bed_shape,
                printer.bed_width_mm,
                printer.bed_depth_mm,
                printer.height_mm
            ),
            ("rect", Some(256.0), Some(256.0), 250.0)
        );
        assert!(!first.dto.printer_missing);
        assert_eq!(first.dto.steps, vec![json!({"op": "fit", "maxParts": 4})]);
        assert_eq!(first.dto.digest.len(), 64);
        assert_eq!(
            first.printer,
            Some(ops::printer_spec(&conn, &id.to_string()).unwrap()),
            "the spec the run is bound to is the one the review shows"
        );
        assert_eq!(review("p1").dto, first.dto, "same state, same review");
        assert_ne!(review("p2").dto.digest, first.dto.digest);

        // The printer is edited after the list was shown: another digest, the approval is refused.
        conn.execute("UPDATE printers SET bed_z_mm = 180 WHERE id = ?1", [id])
            .unwrap();
        let taller = review("p1");
        assert_ne!(taller.dto.digest, first.dto.digest);
        assert_eq!(taller.dto.printer.unwrap().height_mm, 180.0);
        // A keep-out zone alone changes it too (it is not in the short display, but in the spec).
        conn.execute(
            "INSERT INTO printer_keep_outs (printer_id, position, outline_json) VALUES (?1, 0, '[[0,0],[20,0],[20,20],[0,20]]')",
            [id],
        )
        .unwrap();
        let zoned = review("p1");
        assert_eq!(zoned.dto.printer.as_ref().map(|p| p.keep_outs), Some(1));
        assert_ne!(zoned.dto.digest, taller.dto.digest);
        // Gone: shown as missing, never approvable.
        conn.execute("DELETE FROM printers WHERE id = ?1", [id])
            .unwrap();
        let gone = review("p1");
        assert!(gone.dto.printer_missing && gone.dto.printer.is_none() && gone.printer.is_none());
        assert_ne!(gone.dto.digest, zoned.dto.digest);
    }

    /// The review of a proposal holding `steps` as given (no printer, no catalog entries needed).
    fn review_of_steps(steps: Value) -> AiReviewDto {
        let conn = db::connect_in_memory().unwrap();
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        let plan: AiPlan = serde_json::from_value(json!({
            "schemaVersion": splitter_plan::PLAN_SCHEMA_VERSION,
            "model": splitter_session::random_token().unwrap(),
            "steps": steps,
        }))
        .unwrap();
        let proposal = Proposal {
            owner,
            kind: StepKind::Simplify,
            plan,
            file_id: 7,
            generation: 0,
            palette_epoch: 0,
            _input_pin: None,
        };
        review_of(&ai.core, &conn, &splitter, "p1", &proposal).dto
    }

    #[test]
    fn review_steps_carry_no_chain_ids() {
        // The names the AI gives its steps are no value of the app: they stay out of the box
        // that says "determined by the app".
        let review = review_of_steps(json!([
            {"op": "simplify", "id": "geprueft_harmlos", "after": "vorher", "keepPercent": 50},
        ]));
        let step = review.steps[0].as_object().unwrap();
        assert!(
            !step.contains_key("id") && !step.contains_key("after"),
            "{step:?}"
        );
        assert_eq!(step["keepPercent"], 50.0);
    }

    #[test]
    fn simplify_review_names_its_object() {
        let one = review_of_steps(json!([{"op": "simplify", "objectId": 3, "keepPercent": 5}]));
        assert_eq!(one.objects, vec![3]);
        let whole = review_of_steps(json!([{"op": "simplify", "keepPercent": 5}]));
        assert!(whole.objects.is_empty());
    }

    #[test]
    fn without_an_offered_model_nothing_is_read() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        assert_eq!(ai.core.offered().unwrap_err().code, Wire::NoModelOffered);
    }

    /// An open gate, one connection, the offered model 1 and a measured handle for it.
    fn chain_setup(
        splitter: &SplitterState,
        ai: &AiBridgeState,
        dir: &Scratch,
    ) -> (Owner, Offer, String) {
        let file = dir.0.join("m.3mf");
        std::fs::write(&file, vec![1u8; 512]).unwrap();
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        let offer = Offer {
            file_id: 1,
            generation: splitter.generation(),
        };
        *lock(&ai.core.offered) = Some(offer);
        let model = ai
            .core
            .handles
            .issue(HandleKind::Model, HandleTarget::Model(1), owner)
            .unwrap();
        ai.core.remember(
            model.clone(),
            Measured {
                file_id: 1,
                generation: offer.generation,
                limits: limits(),
                input: InputSnapshot::capture(std::slice::from_ref(&file), &CopyLimits::default())
                    .unwrap(),
            },
        );
        (owner, offer, model)
    }

    fn chain_plan(model: &str, steps: Value) -> AiPlan {
        serde_json::from_value(json!({"schemaVersion": 1, "model": model, "steps": steps})).unwrap()
    }

    fn cut_step(id: &str) -> Value {
        json!({"op": "cut", "id": id, "planes": [{"kind": "axis", "axis": "x", "offsetMm": 50}],
            "cap": true, "separatePieces": false})
    }

    fn pegs_after(id: &str, after: &str) -> Value {
        json!({"op": "connectors", "id": id, "after": after, "connectors": {
            "shape": "cuboid", "peg": "body", "sizeMm": 6, "lengthMm": 12, "clearanceMm": 0.2,
            "count": {"kind": "fixed", "count": 3}}})
    }

    /// A finished cut of model 1 with one pair of cut faces, and the run handle for it.
    fn cut_result(
        splitter: &SplitterState,
        ai: &AiBridgeState,
        owner: Owner,
        dir: &Path,
    ) -> AiResult {
        let reservation = splitter.reserve().unwrap();
        let session_id = reservation.id().to_string();
        std::fs::create_dir_all(dir).unwrap();
        let pin = splitter
            .commit_for_proposal(
                reservation,
                Session {
                    dir: dir.to_path_buf(),
                    file_id: 1,
                    parts: vec![
                        part("a", "a.3mf", "c1", Some(("b", "c2"))),
                        part("b", "b.3mf", "c2", Some(("a", "c1"))),
                    ],
                    generation: splitter.generation(),
                },
            )
            .unwrap();
        let run_handle = ai
            .core
            .handles
            .issue(
                HandleKind::Run,
                HandleTarget::Session(session_id.clone()),
                owner,
            )
            .ok();
        AiResult {
            session_id,
            answer: json!({"ok": true}),
            files: vec!["a.3mf".into(), "b.3mf".into()],
            file_info: Vec::new(),
            run_handle,
            _pin: pin,
        }
    }

    /// The user approves the proposal and its run starts (the part of the command that matters
    /// for the book).
    fn start_run(splitter: &SplitterState, ai: &AiBridgeState, id: &str) -> JobGuard {
        let (owner, _) = ai.core.proposals.approve(id).unwrap();
        let job = splitter.jobs.begin(owner).unwrap();
        ai.core.proposals.start(id, job.id()).unwrap();
        job
    }

    fn states(ai: &AiBridgeState) -> Vec<(&'static str, Option<&'static str>)> {
        ai.core
            .proposals
            .list()
            .iter()
            .map(|p| (p.state.as_str(), p.failure))
            .collect()
    }

    #[test]
    fn propose_chain_creates_one_waiting_proposal_per_dependent_step() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("chain");
        let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
        let plan = chain_plan(
            &model,
            json!([cut_step("cut1"), pegs_after("pegs", "cut1")]),
        );
        let ids = ai.core.submit_chain(owner, offer, plan, &splitter).unwrap();
        assert_eq!(
            ids.iter()
                .map(|(step, _)| step.as_str())
                .collect::<Vec<_>>(),
            ["cut1", "pegs"]
        );
        let rows = ai.core.proposals.list();
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].state, rows[1].state),
            (ProposalState::Pending, ProposalState::Waiting)
        );
        assert_eq!(rows[0].after, None);
        assert_eq!(rows[1].after.as_deref(), Some(ids[0].1.as_str()));
        assert_eq!(
            (rows[0].data.kind, rows[1].data.kind),
            (StepKind::Cut, StepKind::Connectors)
        );
        // Each proposal holds exactly its own step; the dependent one has no run yet.
        assert!(matches!(
            single_step(&rows[1].data.plan),
            Some(PlanStep::Connectors { run: None, .. })
        ));
        // A waiting step cannot be approved from the window.
        assert!(ai.core.proposals.approve(&ids[1].1).is_err());
    }

    // ---- remembered access, autostart, preview mode (Task 5) -------------------------------

    /// Answers nothing: these tests are about the switch, not about what the AI may ask.
    struct NoBackend;

    impl Backend for NoBackend {
        fn call(&self, _owner: Owner, _call: Call) -> Result<Value, ErrorBody> {
            Err(Wire::NoModelOffered.into())
        }
        fn connection_ended(&self, _owner: Owner) {}
        fn revoke_all(&self) {}
    }

    fn settings_conn() -> Connection {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE TABLE app_settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);",
        )
        .unwrap();
        conn
    }

    fn stored(conn: &Connection, key: &str) -> Option<String> {
        db::printer_link::get_setting(conn, key).unwrap()
    }

    fn start_in(ai: &AiBridgeState, dir: &Path) -> CmdResult<RunningBridge> {
        ai.start_bridge_in(dir, Arc::new(NoBackend))
    }

    #[test]
    fn enabling_is_remembered_in_settings() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let conn = settings_conn();
        let dir = Scratch::new("remember");
        // Off by default: nothing stored, nothing remembered.
        assert!(!ai_enabled(&conn));
        assert!(!ai.status(None).remembered);
        ai.enable_with(&conn, || start_in(&ai, &dir.0)).unwrap();
        assert_eq!(stored(&conn, SETTING_AI_ENABLED).as_deref(), Some("1"));
        assert!(ai_enabled(&conn));
        let status = ai.status(None);
        assert!(status.enabled && status.remembered);
        assert_eq!(status.start_error, None);
        ai.stop();
    }

    #[test]
    fn app_start_with_remembered_flag_starts_the_bridge() {
        let conn = settings_conn();
        db::printer_link::set_setting(&conn, SETTING_AI_ENABLED, "1").unwrap();
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("autostart");
        // Before the start of the app the bridge is closed and the gate refuses everyone.
        assert!(!ai.status(None).enabled);
        ai.load_settings(&conn);
        ai.autostart_with(|| start_in(&ai, &dir.0));
        let status = ai.status(None);
        assert!(status.enabled && status.remembered, "{status:?}");
        assert_eq!(status.start_error, None);
        assert!(ai.core.gate.admit().is_ok(), "the gate is open again");
        ai.stop();
        // Nothing remembered: the autostart does nothing and shows no error.
        let off = AiBridgeState::new(&SplitterState::default());
        off.load_settings(&settings_conn());
        off.autostart_with(|| panic!("must not start"));
        assert!(!off.status(None).enabled && !off.status(None).remembered);
    }

    /// Review focus 1: the remembered start fails (socket taken, no rights): the switch stays on,
    /// the status says why, the app goes on.
    #[test]
    fn start_failure_keeps_flag_and_reports_error() {
        let conn = settings_conn();
        db::printer_link::set_setting(&conn, SETTING_AI_ENABLED, "1").unwrap();
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        ai.load_settings(&conn);
        // A real failure: the bridge folder is a plain file.
        let scratch = Scratch::new("autostart-fail");
        let blocked = scratch.0.join("taken");
        std::fs::write(&blocked, b"x").unwrap();
        ai.autostart_with(|| start_in(&ai, &blocked));
        let status = ai.status(None);
        assert!(!status.enabled, "no bridge is running");
        assert!(status.remembered, "the switch stays on");
        assert_eq!(status.start_error.as_deref(), Some("splitterAiStartFailed"));
        assert_eq!(stored(&conn, SETTING_AI_ENABLED).as_deref(), Some("1"));
        assert!(
            ai.core.gate.admit().is_err(),
            "nobody is let in while it is not running"
        );
        // The error is not a path or a message of the system.
        assert!(!format!("{status:?}").contains("taken"));
        // A later start (the user switches it on again) works and clears the error.
        let dir = Scratch::new("autostart-retry");
        ai.enable_with(&conn, || start_in(&ai, &dir.0)).unwrap();
        let status = ai.status(None);
        assert!(status.enabled && status.remembered && status.start_error.is_none());
        ai.stop();
    }

    fn offer_model(ai: &AiBridgeState) {
        *lock(&ai.core.offered) = Some(Offer {
            file_id: 1,
            generation: ai.core.handles.generation().current(),
        });
    }

    fn ray() -> ProbeArgs {
        ProbeArgs::new([-5.0, 0.5, 0.5], [1.0, 0.0, 0.0]).unwrap()
    }

    #[test]
    fn probe_without_offered_model_is_refused() {
        let ai = AiBridgeState::new(&SplitterState::default());
        let mut asked = false;
        let refused = ai.core.probe_with(&ray(), |_| {
            asked = true;
            Ok(json!({"hit": false}))
        });
        assert_eq!(refused.unwrap_err().code, Wire::NoModelOffered);
        assert!(!asked, "the engine is not asked without an offered model");
        // An offer of an earlier catalog does not count either.
        offer_model(&ai);
        ai.core.handles.generation().bump();
        assert_eq!(
            ai.core
                .probe_with(&ray(), |_| Ok(json!({"hit": false})))
                .unwrap_err()
                .code,
            Wire::NoModelOffered
        );
    }

    #[test]
    fn a_probe_hands_the_engine_the_ray_and_passes_on_only_the_typed_answer() {
        let ai = AiBridgeState::new(&SplitterState::default());
        offer_model(&ai);
        let answer = ai
            .core
            .probe_with(&ray(), |request| {
                assert_eq!(request.origin, [-5.0, 0.5, 0.5]);
                assert_eq!(request.direction, [1.0, 0.0, 0.0]);
                // Whatever else the engine put in (a path, a stray field) goes no further.
                Ok(json!({
                    "hit": true, "point": [0.0, 0.5, 0.5], "normal": [-1.0, 0.0, 0.0],
                    "faceGroup": 3, "path": "/home/someone/model.3mf"
                }))
            })
            .unwrap();
        assert_eq!(
            answer,
            json!({"hit": true, "point": [0.0, 0.5, 0.5], "normal": [-1.0, 0.0, 0.0], "faceGroup": 3})
        );
        // A miss is an answer, not an error.
        let miss = ai
            .core
            .probe_with(&ray(), |_| Ok(json!({"hit": false})))
            .unwrap();
        assert_eq!(miss, json!({"hit": false}));
        // An answer that is not the engine's result is a failure, with nothing of it passed on.
        let broken = ai
            .core
            .probe_with(&ray(), |_| Ok(json!({"unexpected": "/home/x"})))
            .unwrap_err();
        assert_eq!(broken.code, Wire::EngineFailed);
        // The model offered changes while the engine reads: the answer is dropped.
        let moved = ai.core.probe_with(&ray(), |_| {
            *lock(&ai.core.offered) = None;
            Ok(json!({"hit": false}))
        });
        assert_eq!(moved.unwrap_err().code, Wire::NoModelOffered);
    }

    fn palette_slot(filament: u32, color: &str, name: Option<&str>) -> PaletteSlot {
        PaletteSlot {
            filament,
            color: color.into(),
            name: name.map(Into::into),
        }
    }

    fn paint_proposal(owner: Owner, epoch: u64) -> Proposal {
        let plan: AiPlan = serde_json::from_value(json!({
            "schemaVersion": splitter_plan::PLAN_SCHEMA_VERSION,
            "model": splitter_session::random_token().unwrap(),
            "steps": [{"op": "paint", "strokes": [
                {"mode": "height_range", "color": 2, "zMinMm": 0.0, "zMaxMm": 5.0}]}],
        }))
        .unwrap();
        Proposal {
            owner,
            kind: StepKind::Paint,
            plan,
            file_id: 1,
            generation: 0,
            palette_epoch: epoch,
            _input_pin: None,
        }
    }

    #[test]
    fn describe_model_lists_palette_of_chosen_printer() {
        let ai = AiBridgeState::new(&SplitterState::default());
        let printers = [
            ("p1".to_string(), "H1".to_string()),
            ("p2".to_string(), "H2".to_string()),
        ];
        // Nothing chosen in the window: no palette, no printer.
        let none = ai.core.palette_answer(&printers);
        assert_eq!(none, (json!([]), Value::Null));
        // The window's choice: the same numbers and colours, the printer only as its handle.
        let slots = vec![
            palette_slot(1, "#ff0000", Some("Red")),
            palette_slot(3, "#00ff00", None),
        ];
        ai.core.set_palette(Some("p2".into()), slots).unwrap();
        let (palette, printer) = ai.core.palette_answer(&printers);
        assert_eq!(
            palette,
            json!([{"filament": 1, "color": "#ff0000", "name": "Red"}, {"filament": 3, "color": "#00ff00"}])
        );
        assert_eq!(printer, json!("H2"));
        assert!(
            !palette.to_string().contains("p2"),
            "no catalog id goes out"
        );
        // A printer the catalog no longer has is not named.
        ai.core
            .set_palette(Some("gone".into()), vec![palette_slot(1, "#ff0000", None)])
            .unwrap();
        assert_eq!(ai.core.palette_answer(&printers).1, Value::Null);
    }

    #[test]
    fn a_changed_palette_voids_open_paint_proposals_and_their_approval() {
        let ai = AiBridgeState::new(&SplitterState::default());
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        let slots = vec![palette_slot(1, "#ff0000", None)];
        ai.core
            .set_palette(Some("p1".into()), slots.clone())
            .unwrap();
        let epoch = ai.core.palette_epoch();
        let paint = ai
            .core
            .proposals
            .submit(owner, paint_proposal(owner, epoch))
            .unwrap();
        let mut cut_proposal = paint_proposal(owner, epoch);
        cut_proposal.kind = StepKind::Cut;
        cut_proposal.plan = chain_plan(
            &splitter_session::random_token().unwrap(),
            json!([{"op": "cut", "planes": [{"kind": "axis", "axis": "x", "offsetMm": 50}], "cap": true, "separatePieces": false}]),
        );
        let cut = ai.core.proposals.submit(owner, cut_proposal).unwrap();
        let state = |id: &str| ai.core.proposals.status(owner, id).unwrap();
        // The same palette again changes nothing.
        ai.core.set_palette(Some("p1".into()), slots).unwrap();
        assert_eq!(ai.core.palette_epoch(), epoch);
        assert_eq!(state(&paint), ProposalState::Pending);
        // Another printer or another colour: the open paint proposal is void, the cut is not.
        ai.core
            .set_palette(Some("p1".into()), vec![palette_slot(1, "#0000ff", None)])
            .unwrap();
        assert_ne!(ai.core.palette_epoch(), epoch);
        assert_eq!(state(&paint), ProposalState::Rejected);
        assert_eq!(state(&cut), ProposalState::Pending);
        // A proposal made for the old palette is not approvable even if it were still pending.
        assert!(!ai.core.palette_is_current(&paint_proposal(owner, epoch)));
        assert!(ai
            .core
            .palette_is_current(&paint_proposal(owner, ai.core.palette_epoch())));
        assert!(ai.core.palette_is_current(&{
            let mut other = paint_proposal(owner, epoch);
            other.kind = StepKind::Cut;
            other
        }));
    }

    #[test]
    fn a_refused_palette_leaves_no_old_palette_and_no_open_paint_proposal() {
        let ai = AiBridgeState::new(&SplitterState::default());
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        ai.core
            .set_palette(Some("p1".into()), vec![palette_slot(1, "#ff0000", None)])
            .unwrap();
        let epoch = ai.core.palette_epoch();
        let paint = ai
            .core
            .proposals
            .submit(owner, paint_proposal(owner, epoch))
            .unwrap();
        // The window moved on to a palette the app refuses (a name that is too long).
        let refused = ai.core.set_palette(
            Some("p2".into()),
            vec![palette_slot(1, "#00ff00", Some(&"x".repeat(100)))],
        );
        assert!(refused.is_err());
        assert_eq!(
            ai.core.proposals.status(owner, &paint).unwrap(),
            ProposalState::Rejected
        );
        assert_eq!(ai.core.palette_answer(&[]), (json!([]), Value::Null));
        assert!(!ai.core.palette_is_current(&paint_proposal(owner, epoch)));
    }

    #[test]
    fn a_palette_from_the_window_is_checked() {
        let ai = AiBridgeState::new(&SplitterState::default());
        let many: Vec<PaletteSlot> = (1..=17).map(|n| palette_slot(n, "#ffffff", None)).collect();
        let bad: Vec<Vec<PaletteSlot>> = vec![
            many,
            vec![palette_slot(0, "#ffffff", None)],
            vec![palette_slot(17, "#ffffff", None)],
            vec![
                palette_slot(1, "#ffffff", None),
                palette_slot(1, "#000000", None),
            ],
            vec![palette_slot(1, "red", None)],
            vec![palette_slot(1, "#fff", None)],
            vec![palette_slot(1, "#ffffff", Some(&"x".repeat(100)))],
            vec![palette_slot(1, "#ffffff", Some("line\nbreak"))],
        ];
        for slots in bad {
            assert!(ai.core.set_palette(Some("p1".into()), slots).is_err());
        }
        assert!(ai.core.set_palette(Some("p".repeat(200)), vec![]).is_err());
        assert_eq!(
            ai.core.palette_epoch(),
            0,
            "a refused palette changes nothing"
        );
    }

    #[test]
    fn session_preview_mode_resets_to_off_on_start() {
        let conn = settings_conn();
        let ai = AiBridgeState::new(&SplitterState::default());
        assert_eq!(ai.status(None).preview_mode, "off");
        ai.set_preview_with(&conn, "session").unwrap();
        assert_eq!(ai.status(None).preview_mode, "session");
        // `session` is never written; an earlier `always` is replaced by `off`.
        assert_eq!(stored(&conn, SETTING_AI_PREVIEW).as_deref(), Some("off"));
        db::printer_link::set_setting(&conn, SETTING_AI_PREVIEW, "session").unwrap();
        let restarted = AiBridgeState::new(&SplitterState::default());
        restarted.load_settings(&conn);
        assert_eq!(restarted.status(None).preview_mode, "off");
        // Anything else in the store is read as off, too.
        db::printer_link::set_setting(&conn, SETTING_AI_PREVIEW, "banana").unwrap();
        let again = AiBridgeState::new(&SplitterState::default());
        again.load_settings(&conn);
        assert_eq!(again.status(None).preview_mode, "off");
    }

    #[test]
    fn always_preview_mode_survives_restart() {
        let conn = settings_conn();
        let ai = AiBridgeState::new(&SplitterState::default());
        ai.set_preview_with(&conn, "always").unwrap();
        assert_eq!(stored(&conn, SETTING_AI_PREVIEW).as_deref(), Some("always"));
        let restarted = AiBridgeState::new(&SplitterState::default());
        restarted.load_settings(&conn);
        assert_eq!(restarted.status(None).preview_mode, "always");
        // Unknown modes are refused and change nothing.
        for bad in ["", "ALWAYS", "on", "session ", "all"] {
            assert!(restarted.set_preview_with(&conn, bad).is_err(), "{bad:?}");
        }
        assert_eq!(restarted.status(None).preview_mode, "always");
        assert_eq!(stored(&conn, SETTING_AI_PREVIEW).as_deref(), Some("always"));
    }

    #[test]
    fn disabling_clears_remembered_flag_and_revokes_gate() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let conn = settings_conn();
        let dir = Scratch::new("disable");
        ai.enable_with(&conn, || start_in(&ai, &dir.0)).unwrap();
        ai.set_preview_with(&conn, "session").unwrap();
        let owner = ai.core.gate.admit().unwrap();
        let db = Mutex::new(conn);
        ai.disable_with(&db).unwrap();
        let conn = db.into_inner().unwrap();
        assert_eq!(stored(&conn, SETTING_AI_ENABLED).as_deref(), Some("0"));
        let status = ai.status(None);
        assert!(!status.enabled && !status.remembered && status.start_error.is_none());
        assert!(
            ai.core.gate.admit().is_err() && !ai.core.gate.allows(owner),
            "the gate is shut and the connection is gone"
        );
        // The session mode ends with the access.
        assert_eq!(status.preview_mode, "off");
    }

    #[test]
    fn disabling_stops_the_bridge_even_when_the_database_lock_is_poisoned() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let db = Arc::new(Mutex::new(settings_conn()));
        let dir = Scratch::new("disable-poisoned");
        ai.enable_with(&db.lock().unwrap(), || start_in(&ai, &dir.0))
            .unwrap();
        let owner = ai.core.gate.admit().unwrap();
        let held = db.clone();
        let _ = std::thread::spawn(move || {
            let _guard = held.lock().unwrap();
            panic!("poison the lock");
        })
        .join();
        assert!(db.is_poisoned());
        let result = ai.disable_with(&db);
        // Looked at before anything else stops the bridge, so a failure does not hide behind a cleanup.
        let status = ai.status(None);
        let shut = ai.core.gate.admit().is_err() && !ai.core.gate.allows(owner);
        ai.stop();
        result.unwrap();
        assert!(!status.enabled && !status.remembered);
        assert!(shut, "the gate is shut and the connection is gone");
        let conn = lock(&db);
        assert_eq!(stored(&conn, SETTING_AI_ENABLED).as_deref(), Some("0"));
    }

    #[test]
    fn disabling_reports_when_off_could_not_be_remembered() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let db = Mutex::new(settings_conn());
        let dir = Scratch::new("disable-unsaved");
        ai.enable_with(&lock(&db), || start_in(&ai, &dir.0))
            .unwrap();
        let owner = ai.core.gate.admit().unwrap();
        // The write fails (read-only or full storage); here: the table is gone.
        lock(&db).execute_batch("DROP TABLE app_settings").unwrap();
        let result = ai.disable_with(&db);
        let status = ai.status(None);
        let shut = ai.core.gate.admit().is_err() && !ai.core.gate.allows(owner);
        ai.stop();
        assert!(result.is_err(), "the failure is not swallowed");
        assert!(!status.enabled && !status.remembered, "off all the same");
        assert!(shut);
    }

    #[test]
    fn the_ai_access_settings_are_the_ones_an_incoming_catalog_may_not_bring() {
        for key in [SETTING_AI_ENABLED, SETTING_AI_PREVIEW] {
            assert!(
                katalog_core::catalog_restore::AI_ACCESS_SETTING_KEYS.contains(&key),
                "{key}"
            );
        }
    }

    use super::super::ai_preview::tests::{b64, png};

    /// What the window answers to a request: nothing, "cannot", or this base64 text.
    enum Window {
        Silent,
        Cannot,
        Sends(String),
    }

    /// One `get_preview` of `owner`, with the window as given (the wait is short in tests).
    fn ask_preview(ai: &AiBridgeState, owner: Owner, window: Window) -> Result<Value, ErrorBody> {
        ai.core.preview_with(
            owner,
            || true,
            |id, _file| {
                match &window {
                    Window::Silent => {}
                    Window::Cannot => ai.core.previews.reply(id, None),
                    Window::Sends(text) => ai.core.previews.reply(id, Some(text)),
                }
                true
            },
            Duration::from_millis(40),
        )
    }

    fn preview_ready(mode: &str) -> (AiBridgeState, Owner) {
        let ai = AiBridgeState::new(&SplitterState::default());
        let conn = settings_conn();
        ai.set_preview_with(&conn, mode).unwrap();
        offer_model(&ai);
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        (ai, owner)
    }

    #[test]
    fn preview_is_refused_when_mode_is_off() {
        let (ai, owner) = preview_ready("off");
        let mut asked = false;
        let refused = ai.core.preview_with(
            owner,
            || true,
            |_, _| {
                asked = true;
                true
            },
            Duration::from_millis(40),
        );
        assert_eq!(refused.unwrap_err().code, Wire::PreviewDisabled);
        assert!(!asked, "the window is not even asked while it is off");
    }

    #[test]
    fn preview_times_out_when_no_window_answers() {
        // Review focus 2: the splitter is not open (nobody listens): a clear error, no picture.
        for mode in ["session", "always"] {
            let (ai, owner) = preview_ready(mode);
            let started = std::time::Instant::now();
            let refused = ask_preview(&ai, owner, Window::Silent);
            assert_eq!(
                refused.unwrap_err().code,
                Wire::PreviewUnavailable,
                "{mode}"
            );
            assert!(started.elapsed() >= Duration::from_millis(40));
            assert_eq!(ai.core.previews.waiting(), 0, "the request is over");
        }
        // The window cannot show one (no WebGL, other model): the same error at once.
        let (ai, owner) = preview_ready("always");
        let refused = ask_preview(&ai, owner, Window::Cannot);
        assert_eq!(refused.unwrap_err().code, Wire::PreviewUnavailable);
    }

    #[test]
    fn preview_is_unavailable_without_a_window_to_ask_or_a_model() {
        // The window is minimised or hidden: it is not asked.
        let (ai, owner) = preview_ready("always");
        let hidden = ai.core.preview_with(
            owner,
            || false,
            |_, _| panic!("a minimised window is not asked"),
            Duration::from_millis(40),
        );
        assert_eq!(hidden.unwrap_err().code, Wire::PreviewUnavailable);
        // The event could not be sent.
        let (ai, owner) = preview_ready("always");
        let failed = ai
            .core
            .preview_with(owner, || true, |_, _| false, Duration::from_millis(40));
        assert_eq!(failed.unwrap_err().code, Wire::PreviewUnavailable);
        assert_eq!(ai.core.previews.waiting(), 0);
        // No model offered means the splitter shows nothing of the AI's.
        let ai = AiBridgeState::new(&SplitterState::default());
        ai.set_preview_with(&settings_conn(), "always").unwrap();
        ai.core.gate.open();
        let owner = ai.core.gate.admit().unwrap();
        let none = ai.core.preview_with(
            owner,
            || true,
            |_, _| panic!("nothing offered, nothing asked"),
            Duration::from_millis(40),
        );
        assert_eq!(none.unwrap_err().code, Wire::PreviewUnavailable);
    }

    #[test]
    fn preview_rejects_non_png_and_oversized_replies() {
        let wrong = [
            "garbage".to_string(),
            b64(b"GIF89a not a png"),
            b64(&png(513, 100, &[], &[1])),
            b64(&png(100, 100, &[], &vec![7u8; 1024 * 1024])),
            "A".repeat(3 * 1024 * 1024),
        ];
        for text in wrong {
            let (ai, owner) = preview_ready("always");
            let refused = ask_preview(&ai, owner, Window::Sends(text));
            assert_eq!(refused.unwrap_err().code, Wire::PreviewUnavailable);
        }
    }

    #[test]
    fn preview_switched_off_while_waiting_is_not_handed_out() {
        let (ai, owner) = preview_ready("always");
        let sent = b64(&png(64, 64, &[], &[1, 2, 3]));
        let refused = ai.core.preview_with(
            owner,
            || true,
            |id, _file| {
                // The user switches the picture off after the request went out.
                *lock(&ai.core.preview) = PreviewMode::Off;
                ai.core.previews.reply(id, Some(&sent));
                true
            },
            Duration::from_millis(40),
        );
        assert_eq!(refused.unwrap_err().code, Wire::PreviewDisabled);
    }

    #[test]
    fn a_good_preview_goes_on_without_metadata_and_with_its_size() {
        let (ai, owner) = preview_ready("always");
        let text = chunk_text();
        let sent = png(320, 200, &[text], &[5, 6, 7]);
        let answer = ask_preview(&ai, owner, Window::Sends(b64(&sent))).unwrap();
        assert_eq!(answer["width"], 320);
        assert_eq!(answer["height"], 200);
        let png_text = answer["png"].as_str().unwrap();
        let decoded =
            base64::Engine::decode(&base64::engine::general_purpose::STANDARD, png_text).unwrap();
        assert!(!decoded.windows(4).any(|w| w == b"tEXt"));
        assert_eq!(answer.as_object().unwrap().len(), 3, "{answer}");
    }

    /// A text chunk with a valid checksum, as a window's engine might add.
    fn chunk_text() -> Vec<u8> {
        let body = b"Comment\0from /home/someone";
        let mut out = (body.len() as u32).to_be_bytes().to_vec();
        out.extend_from_slice(b"tEXt");
        out.extend_from_slice(body);
        // The checksum is checked, so it must be right: computed as the PNG one.
        let mut crc = 0xFFFF_FFFFu32;
        for byte in b"tEXt".iter().chain(body.iter()) {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 == 1 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        out.extend_from_slice(&(!crc).to_be_bytes());
        out
    }

    #[test]
    fn preview_is_rate_limited() {
        let (ai, owner) = preview_ready("always");
        let good = b64(&png(16, 16, &[], &[1]));
        assert!(ask_preview(&ai, owner, Window::Sends(good.clone())).is_ok());
        let second = ask_preview(&ai, owner, Window::Sends(good.clone()));
        assert_eq!(second.unwrap_err().code, Wire::RateLimited);
        // Another connection has its own allowance.
        let other = ai.core.gate.admit().unwrap();
        assert!(ask_preview(&ai, other, Window::Sends(good)).is_ok());
    }

    #[test]
    fn a_preview_for_a_revoked_connection_is_not_handed_out() {
        let (ai, owner) = preview_ready("always");
        let good = b64(&png(16, 16, &[], &[1]));
        let revoked = ai.core.preview_with(
            owner,
            || true,
            |id, _| {
                ai.core.gate.close();
                ai.core.previews.reply(id, Some(&good));
                true
            },
            Duration::from_millis(40),
        );
        assert_eq!(revoked.unwrap_err().code, Wire::Revoked);
    }

    #[test]
    fn a_chain_with_a_bad_value_is_refused_whole_and_echoes_nothing() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("chain-bad");
        let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
        let mut bad = pegs_after("s", "cut1");
        bad["connectors"]["sizeMm"] = json!(500.123456);
        let plan = chain_plan(&model, json!([cut_step("cut1"), bad]));
        let error = ai
            .core
            .submit_chain(owner, offer, plan, &splitter)
            .unwrap_err();
        assert_eq!(error.code, Wire::InvalidPlan);
        assert!(!error.issues.is_empty());
        let wire = serde_json::to_string(&error).unwrap();
        assert!(!wire.contains("500.123456"), "a value is never given back");
        assert!(
            ai.core.proposals.is_empty(),
            "nothing of a refused chain is queued"
        );
        // An unknown `after` and a cycle are refused the same way.
        let unknown = chain_plan(&model, json!([cut_step("a"), pegs_after("b", "zzz")]));
        assert_eq!(
            ai.core
                .submit_chain(owner, offer, unknown, &splitter)
                .unwrap_err()
                .code,
            Wire::InvalidPlan
        );
        assert!(ai.core.proposals.is_empty());
    }

    #[test]
    fn a_chain_refuses_more_open_proposals_than_the_connection_may_hold() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("chain-full");
        let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
        for _ in 0..2 {
            let plan = chain_plan(
                &model,
                json!([
                    cut_step("a"),
                    pegs_after("b", "a"),
                    cut_step("c"),
                    pegs_after("d", "c")
                ]),
            );
            ai.core.submit_chain(owner, offer, plan, &splitter).unwrap();
        }
        let plan = chain_plan(&model, json!([cut_step("a")]));
        assert_eq!(
            ai.core
                .submit_chain(owner, offer, plan, &splitter)
                .unwrap_err()
                .code,
            Wire::Full
        );
        assert_eq!(ai.core.proposals.len(), 8);
    }

    #[test]
    fn activating_a_connectors_step_takes_the_run_handle_of_its_cut() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("chain-run");
        let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
        let plan = chain_plan(
            &model,
            json!([cut_step("cut1"), pegs_after("pegs", "cut1")]),
        );
        let ids = ai.core.submit_chain(owner, offer, plan, &splitter).unwrap();
        let _job = start_run(&splitter, &ai, &ids[0].1);
        let result = cut_result(&splitter, &ai, owner, &dir.0.join("cut"));
        let run = result.run_handle.clone().unwrap();
        let session = result.session_id.clone();
        ai.core
            .proposals
            .finish_with(&ids[0].1, Ok(result), |step, result| {
                ai.core.activate_step(owner, step, result, &splitter)
            })
            .unwrap();
        let rows = ai.core.proposals.list();
        assert_eq!(rows[1].state, ProposalState::Pending);
        match single_step(&rows[1].data.plan) {
            Some(PlanStep::Connectors {
                run: Some(handle),
                after: None,
                ..
            }) => assert_eq!(handle.as_str(), run),
            other => panic!("not completed: {other:?}"),
        }
        assert!(rows[1].data._input_pin.is_some(), "the cut stays pinned");
        assert_eq!(splitter.sessions.pins(&session, PinKind::Proposal), Some(2));
    }

    #[test]
    fn a_dependent_step_after_a_result_without_cut_faces_is_rejected_with_its_reason() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("chain-norun");
        let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
        let plan = chain_plan(
            &model,
            json!([cut_step("cut1"), pegs_after("pegs", "cut1")]),
        );
        let ids = ai.core.submit_chain(owner, offer, plan, &splitter).unwrap();
        let _job = start_run(&splitter, &ai, &ids[0].1);
        let mut result = ai_result(&splitter, &dir.0.join("plain"));
        result.run_handle = None;
        ai.core
            .proposals
            .finish_with(&ids[0].1, Ok(result), |step, result| {
                ai.core.activate_step(owner, step, result, &splitter)
            })
            .unwrap();
        assert_eq!(states(&ai), [("done", None), ("rejected", Some("no_run"))]);
    }

    #[test]
    fn a_run_handle_of_another_connection_is_never_used_for_a_step() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("chain-foreign");
        let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
        let other = ai.core.gate.admit().unwrap();
        let plan = chain_plan(
            &model,
            json!([cut_step("cut1"), pegs_after("pegs", "cut1")]),
        );
        let ids = ai.core.submit_chain(owner, offer, plan, &splitter).unwrap();
        let _job = start_run(&splitter, &ai, &ids[0].1);
        // The result carries a run handle that belongs to the other connection.
        let result = cut_result(&splitter, &ai, other, &dir.0.join("cut"));
        ai.core
            .proposals
            .finish_with(&ids[0].1, Ok(result), |step, result| {
                ai.core.activate_step(owner, step, result, &splitter)
            })
            .unwrap();
        assert_eq!(states(&ai)[1], ("rejected", Some("plan_stale")));
    }

    #[test]
    fn stale_model_generation_invalidates_whole_chain() {
        for how in ["catalog_reset", "another_model_offered"] {
            let splitter = SplitterState::default();
            let ai = AiBridgeState::new(&splitter);
            let dir = Scratch::new("chain-stale");
            let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
            let plan = chain_plan(
                &model,
                json!([cut_step("cut1"), pegs_after("pegs", "cut1")]),
            );
            let ids = ai.core.submit_chain(owner, offer, plan, &splitter).unwrap();
            let _job = start_run(&splitter, &ai, &ids[0].1);
            if how == "catalog_reset" {
                splitter.catalog_changed();
            } else {
                *lock(&ai.core.offered) = Some(Offer {
                    file_id: 2,
                    ..offer
                });
            }
            let result = cut_result(&splitter, &ai, owner, &dir.0.join("cut"));
            let _ = ai
                .core
                .proposals
                .finish_with(&ids[0].1, Ok(result), |step, result| {
                    ai.core.activate_step(owner, step, result, &splitter)
                });
            let rows = states(&ai);
            assert_eq!(rows[1], ("rejected", Some("model_changed")), "{how}");
            // Nothing of the old chain is offered for approval on the new model.
            assert!(
                ai.core
                    .proposals
                    .list()
                    .iter()
                    .all(|p| p.state != ProposalState::Pending),
                "{how}"
            );
        }
    }

    #[test]
    fn revoking_access_mid_chain_removes_every_step_and_nothing_activates_later() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        let dir = Scratch::new("chain-revoke");
        let (owner, offer, model) = chain_setup(&splitter, &ai, &dir);
        let plan = chain_plan(
            &model,
            json!([cut_step("cut1"), pegs_after("pegs", "cut1")]),
        );
        let ids = ai.core.submit_chain(owner, offer, plan, &splitter).unwrap();
        let job = start_run(&splitter, &ai, &ids[0].1);
        splitter_session::revoke_bridge(
            &ai.core.gate,
            &ai.core.handles,
            &splitter.jobs,
            &ai.core.proposals,
        );
        assert!(job.token().is_cancelled());
        assert!(
            ai.core.proposals.is_empty(),
            "running, pending and waiting steps are gone"
        );
        let result = cut_result(&splitter, &ai, owner, &dir.0.join("cut"));
        let mut activated = false;
        let refused = ai
            .core
            .proposals
            .finish_with(&ids[0].1, Ok(result), |step, result| {
                activated = true;
                ai.core.activate_step(owner, step, result, &splitter)
            });
        assert!(refused.is_err());
        assert!(!activated, "nothing runs or activates after the revoke");
        assert!(ai.core.proposals.is_empty());
    }
}
