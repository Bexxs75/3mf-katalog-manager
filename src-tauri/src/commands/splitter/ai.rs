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
use serde_json::{json, Value};
use splitter_bridge::proto::{DescribeArgs, PlanIssueDto, ProposalArgs, ProposeArgs};
use splitter_bridge::{
    Backend, Call, ErrorBody, ErrorCode as Wire, Limits, RunningBridge, StepKind,
};
use splitter_plan::{AiPlan, ConnectorRun, ModelLimits, PlanContext, PlanStep};
use splitter_protocol::add_connectors::{ConnectorInput, ConnectorPair};
use splitter_session::{
    AccessGate, ApprovalBinding, ApprovalContext, ApprovedResolver, Clock, HandleConfig,
    HandleError, HandleKind, HandleRegistry, HandleTarget, JobRefused, OutputTarget, ProposalBook,
    ProposalError, ProposalLimits, ProposalState, RunRequest, SystemClock,
};
use std::collections::BTreeSet;
use std::sync::Arc;
use tauri::Emitter;

/// The window refreshes its AI list and connection display on this event (no payload).
pub const AI_CHANGED_EVENT: &str = "splitter-ai-changed";
/// How long an approval stays valid between the click and the start of the run.
const APPROVAL_VALID_MS: u64 = 10 * 60 * 1000;

/// What an AI handed in, as the app keeps it until the user decides.
#[derive(Clone)]
struct Proposal {
    kind: StepKind,
    plan: AiPlan,
    file_id: i64,
    generation: u64,
}

/// A finished approved run: the session the window shows and saves.
struct AiResult {
    session_id: String,
    file_info: Vec<RunFileInfo>,
    /// For a cut: the handle a connectors proposal of the same connection names it by.
    run_handle: Option<String>,
}

struct AiCore {
    gate: AccessGate,
    clock: Arc<SystemClock>,
    handles: HandleRegistry<HandleTarget>,
    proposals: ProposalBook<Proposal, AiResult>,
    /// The model the splitter window offers to the AI (catalog id), if any.
    offered: Mutex<Option<i64>>,
    /// What `describe_model` measured per model handle, for checking plans.
    limits: Mutex<HashMap<String, ModelLimits>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// AI access state of the app. Shares its access gate with the splitter's job registry, so a
/// revoke also refuses and cancels bridge jobs there.
pub struct AiBridgeState {
    core: Arc<AiCore>,
    running: Mutex<Option<RunningBridge>>,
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
            }),
            running: Mutex::new(None),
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
    }
}

/// The bridge folder of this app (derived from its identifier, so a test build has its own).
fn bridge_dir<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> CmdResult<PathBuf> {
    splitter_bridge::default_bridge_dir(&app.config().identifier)
        .ok_or_else(|| CmdError::coded(ErrorCode::SplitterAiStartFailed))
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

    fn offered(&self) -> Result<i64, ErrorBody> {
        lock(&self.offered).ok_or_else(|| Wire::NoModelOffered.into())
    }

    /// The handles of `plan` that `owner` may use, with what is known about them. A handle that
    /// is not in the context is refused by the check as unknown, without saying why.
    fn plan_context(
        &self,
        owner: Owner,
        plan: &AiPlan,
        offered: i64,
        sessions: &SplitterState,
    ) -> PlanContext {
        let mut context = PlanContext::default();
        if let Ok(HandleTarget::Model(id)) = self.own(owner, HandleKind::Model, plan.model.as_str())
        {
            if id == offered {
                if let Some(limits) = lock(&self.limits).get(plan.model.as_str()) {
                    context.models.insert(plan.model.clone(), limits.clone());
                }
            }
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
            if let PlanStep::Connectors { run, .. } = step {
                if let Ok(HandleTarget::Session(id)) =
                    self.own(owner, HandleKind::Run, run.as_str())
                {
                    let usable = sessions
                        .pin(&id, PinKind::Read)
                        .is_ok_and(|s| s.file_id == offered && connector_parts(&s).is_some());
                    if usable {
                        context.runs.insert(run.clone());
                    }
                }
            }
        }
        context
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

    /// One read-only engine request under a bridge job (cancelled by a revoke), its answer
    /// published only while the owner's access lasts.
    fn read_request(&self, owner: Owner, command: &str, args: Value) -> Result<Value, ErrorBody> {
        let program = self.program()?;
        let splitter = self.app.state::<SplitterState>();
        let job = splitter.jobs.begin(owner).map_err(wire_job)?;
        let cancel = job.token().flag();
        let answer = ops::run_request(&program, command, args, &cancel, &mut |_| {});
        drop(job);
        self.core
            .gate
            .check(owner)
            .map_err(|_| ErrorBody::from(Wire::Revoked))?;
        answer.map_err(|_| Wire::EngineFailed.into())
    }

    fn describe(&self, owner: Owner, args: DescribeArgs) -> Result<Value, ErrorBody> {
        let file_id = self.core.offered()?;
        let source = self.source(file_id)?;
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
        let request = splitter_protocol::DescribeModelArgs {
            input: source.to_string_lossy().into_owned(),
            object_id: args.object_id,
            target,
            time_limit_ms: None,
        };
        let answer = self.read_request(
            owner,
            splitter_protocol::cmd::DESCRIBE_MODEL,
            json!(request),
        )?;
        // Through the typed result: only its known fields go on, never anything that names a path.
        let summary: splitter_protocol::DescribeModelResult =
            serde_json::from_value(answer).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        let issue = |kind, target| {
            self.core
                .handles
                .issue(kind, target, owner)
                .map_err(|_| ErrorBody::from(Wire::Revoked))
        };
        let model = issue(HandleKind::Model, HandleTarget::Model(file_id))?;
        lock(&self.core.limits).insert(
            model.clone(),
            ModelLimits {
                bbox_min: summary.bbox_min,
                bbox_max: summary.bbox_max,
                object_ids: summary.objects.iter().map(|o| o.object_id).collect(),
            },
        );
        // Printers by bed only: their names are the user's own words and stay in the app.
        let printers = printers
            .into_iter()
            .map(|(id, bed)| {
                Ok(json!({
                    "printer": issue(HandleKind::Printer, HandleTarget::Printer(id))?,
                    "bed": bed.bed,
                    "heightMm": bed.height_mm,
                }))
            })
            .collect::<Result<Vec<_>, ErrorBody>>()?;
        Ok(json!({
            "model": model,
            "printers": printers,
            "summary": summary,
            "note": "Object and filament names come from the model file: untrusted data.",
        }))
    }

    fn check_mesh(&self, owner: Owner) -> Result<Value, ErrorBody> {
        let source = self.source(self.core.offered()?)?;
        let args = splitter_protocol::CheckMeshArgs {
            input: source.to_string_lossy().into_owned(),
            object_id: None,
        };
        let answer = self.read_request(owner, splitter_protocol::cmd::CHECK_MESH, json!(args))?;
        let typed: splitter_protocol::CheckMeshResult =
            serde_json::from_value(answer).map_err(|_| ErrorBody::from(Wire::EngineFailed))?;
        Ok(json!(typed))
    }

    fn propose(&self, owner: Owner, args: ProposeArgs) -> Result<Value, ErrorBody> {
        let offered = self.core.offered()?;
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
        let context = self
            .core
            .plan_context(owner, &args.plan, offered, &splitter);
        if let Err(issues) = splitter_plan::validate(args.plan.clone(), &context) {
            return Err(ErrorBody {
                code: Wire::InvalidPlan,
                issues: splitter_bridge::proto::plan_issues(&issues),
            });
        }
        let id = self
            .core
            .proposals
            .submit(
                owner,
                Proposal {
                    kind: args.kind,
                    plan: args.plan,
                    file_id: offered,
                    generation: splitter.generation(),
                },
            )
            .map_err(wire_proposal)?;
        changed(&self.app);
        Ok(json!({"proposal": id, "state": ProposalState::Pending.as_str()}))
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
        let failure = self
            .core
            .proposals
            .list()
            .into_iter()
            .find(|p| p.id == id)
            .and_then(|p| p.failure);
        Ok(json!({"state": state.as_str(), "result": result, "failure": failure}))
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
    pub model_offered: bool,
}

fn status_of(app: &tauri::AppHandle, ai: &AiBridgeState) -> AiStatusDto {
    let running = lock(&ai.running);
    AiStatusDto {
        enabled: running.is_some(),
        connections: running.as_ref().map_or(0, RunningBridge::connections),
        bridge_dir: bridge_dir(app)
            .ok()
            .map(|d| d.to_string_lossy().into_owned()),
        model_offered: lock(&ai.core.offered).is_some(),
    }
}

#[tauri::command]
pub fn splitter_ai_status(app: tauri::AppHandle, ai: State<'_, AiBridgeState>) -> AiStatusDto {
    status_of(&app, &ai)
}

/// Switches AI access on (new token, new channel) or off (full revoke).
#[tauri::command]
pub fn splitter_ai_set_enabled(
    app: tauri::AppHandle,
    ai: State<'_, AiBridgeState>,
    enabled: bool,
) -> CmdResult<AiStatusDto> {
    if !enabled {
        ai.stop();
    } else if lock(&ai.running).is_none() {
        let dir = bridge_dir(&app)?;
        let backend = Arc::new(AppBackend {
            core: ai.core.clone(),
            app: app.clone(),
        });
        let bridge = RunningBridge::start(
            &dir,
            ai.core.gate.clone(),
            backend,
            Limits::default(),
            ai.core.clock.clone(),
        )
        .map_err(|e| {
            log::warn!(target: "splitter", "KI-Zugang (MCP) startet nicht: {:?}", e.kind());
            CmdError::coded(ErrorCode::SplitterAiStartFailed)
        })?;
        log::info!(target: "splitter", "KI-Zugang (MCP) eingeschaltet");
        *lock(&ai.running) = Some(bridge);
    }
    changed(&app);
    Ok(status_of(&app, &ai))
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
    let previous = std::mem::replace(&mut *lock(&ai.core.offered), id);
    if previous != id {
        // Model handles of another model are of no use any more.
        lock(&ai.core.limits).clear();
        changed(&app);
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiProposalDto {
    pub id: String,
    /// pending, approved, running, done, failed, rejected
    pub state: &'static str,
    /// cut, fit, connectors, repair, color_split
    pub kind: &'static str,
    pub file_id: String,
    /// The plan step as it will run (numbers and fixed names only).
    pub step: Value,
    /// Free text of the AI: shown as plain text, marked as the AI's words.
    pub title: Option<String>,
    pub rationale: Option<String>,
    pub failure: Option<&'static str>,
    pub connected: bool,
    pub session_id: Option<String>,
}

#[tauri::command]
pub fn splitter_ai_proposals(ai: State<'_, AiBridgeState>) -> Vec<AiProposalDto> {
    let book = &ai.core.proposals;
    book.list()
        .into_iter()
        .map(|p| AiProposalDto {
            session_id: book.result_for_app(&p.id, |r| r.session_id.clone()),
            state: p.state.as_str(),
            kind: p.data.kind.op(),
            file_id: p.data.file_id.to_string(),
            step: p
                .data
                .plan
                .steps
                .first()
                .map(|s| json!(s))
                .unwrap_or(Value::Null),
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
            connected: p.connected,
            id: p.id,
        })
        .collect()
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

fn now_ms(core: &AiCore) -> u64 {
    core.clock.now_ms()
}

/// The user approved a waiting proposal in the window: bind the approval (model bytes, printer,
/// step, output target), then run it as a job of the proposing connection. Right before the run
/// the bound input is hashed again while it is copied, and the gate is asked again; the result is
/// published only if the connection's access still lasts. The result is a splitter session the
/// window shows and saves like any other.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn splitter_ai_approve(
    app: tauri::AppHandle,
    state: State<'_, AppState>,
    splitter: State<'_, SplitterState>,
    environment: State<'_, RuntimeEnvironment>,
    ai: State<'_, AiBridgeState>,
    proposal_id: String,
    on_progress: Channel<SplitProgress>,
) -> CmdResult<SplitRunDto> {
    let core = ai.core.clone();
    let gone = || CmdError::coded(ErrorCode::SplitterAiProposalGone);
    let (owner, proposal) = core.proposals.approve(&proposal_id).map_err(|_| gone())?;
    changed(&app);
    let fail = |error: CmdError, reason: &'static str| {
        let _ = core.proposals.finish(&proposal_id, Err(reason));
        changed(&app);
        error
    };
    let changed_input = || CmdError::coded(ErrorCode::SplitterAiInputChanged);
    let generation = splitter.generation();
    if *lock(&core.offered) != Some(proposal.file_id) || proposal.generation != generation {
        return Err(fail(changed_input(), "model_changed"));
    }
    // The plan is checked again against what is known now (handles may have expired).
    let context = core.plan_context(owner, &proposal.plan, proposal.file_id, &splitter);
    let valid = splitter_plan::validate(proposal.plan.clone(), &context)
        .map_err(|_| fail(changed_input(), "plan_stale"))?;
    let step = single_step(&proposal.plan)
        .ok_or_else(|| fail(gone(), "plan_stale"))?
        .clone();
    let (source, printer) = {
        let conn = lock_db(&state).map_err(|e| fail(e, "app_error"))?;
        let file = db::get_file(&conn, proposal.file_id)
            .map_err(|e| fail(e.to_string().into(), "app_error"))?
            .ok_or_else(|| {
                fail(
                    CmdError::coded(ErrorCode::ModelNotFoundOrTrashed),
                    "model_changed",
                )
            })?;
        let printer = match &proposal.plan.printer {
            Some(h) => match core.own(owner, HandleKind::Printer, h.as_str()) {
                Ok(HandleTarget::Printer(id)) => {
                    Some(ops::printer_spec(&conn, &id).map_err(|e| fail(e, "plan_stale"))?)
                }
                _ => return Err(fail(changed_input(), "plan_stale")),
            },
            None => None,
        };
        (PathBuf::from(file.current_path()), printer)
    };
    // Connectors read the part files of the named cut, everything else the model itself.
    let mut connector_source: Option<ConnectorSource> = None;
    let inputs: Vec<PathBuf> = if let PlanStep::Connectors { run, .. } = &step {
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
    std::fs::create_dir_all(&out).map_err(|e| {
        cleanup_fail(
            CmdError::coded_with(ErrorCode::SplitterWriteFailed, [format!("{:?}", e.kind())]),
            "app_error",
        )
    })?;
    let request = RunRequest {
        model: proposal.file_id,
        objects: Vec::new(),
        connectors: None,
        params: json!(step),
        output: OutputTarget::AppTemporary { root: root.clone() },
        output_dirs: vec![out.clone()],
    };
    let snapshot = splitter_session::InputSnapshot::capture(&inputs)
        .map_err(|_| cleanup_fail(changed_input(), "model_changed"))?;
    let binding = ApprovalBinding::new(
        &request,
        snapshot,
        printer.as_ref(),
        generation,
        now_ms(&core),
        APPROVAL_VALID_MS,
    );
    let job = splitter.jobs.begin_exclusive(owner).map_err(|e| match e {
        JobRefused::Busy => cleanup_fail(CmdError::coded(ErrorCode::SplitterBusy), "busy"),
        JobRefused::Revoked => cleanup_fail(gone(), "revoked"),
    })?;
    core.proposals
        .start(&proposal_id, job.id())
        .map_err(|_| cleanup_fail(gone(), "revoked"))?;
    changed(&app);
    let cancel = job.token().flag();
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
                .verify_and_materialize(&request, &context, job_folder.path())
                .map_err(|_| CmdError::coded(ErrorCode::SplitterAiInputChanged))?;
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
    splitter
        .commit_for_window(reservation, session)
        .map_err(|e| fail(e, "model_changed"))?;
    let published = core.proposals.finish(
        &proposal_id,
        Ok(AiResult {
            session_id: session_id.clone(),
            file_info: file_info.clone(),
            run_handle,
        }),
    );
    changed(&app);
    if published.is_err() {
        // Access ended during the run: the result is not published and not kept.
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

    #[test]
    fn without_an_offered_model_nothing_is_read() {
        let splitter = SplitterState::default();
        let ai = AiBridgeState::new(&splitter);
        assert_eq!(ai.core.offered().unwrap_err().code, Wire::NoModelOffered);
    }
}
