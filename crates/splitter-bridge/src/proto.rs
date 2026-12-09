//! What travels over the channel: one JSON document per frame ([`crate::frame`]).
//!
//! 1. The client sends [`Hello`] with the session token; the server answers [`ServerHello`].
//! 2. Then the client sends [`Request`]s, one at a time, and gets one [`Response`] each.
//!
//! Every type is strict (`deny_unknown_fields`, closed enums). There is no request that approves,
//! applies or saves anything, and none that names a path: models, printers, runs and proposals
//! are opaque handles. Error answers carry a code and, for a refused plan, the fields and reasons
//! (static names); never a value from the request.
use serde::{Deserialize, Serialize};
use splitter_plan::{AiPlan, Handle};

/// Version of this channel protocol; a hello with another version is refused.
pub const PROTOCOL_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Hello {
    pub protocol: u32,
    /// The session token from the token file, 64 hex digits.
    pub token: String,
}

/// The first frame of the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HelloFrame {
    pub hello: Hello,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Welcome {
    pub protocol: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServerHello {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub welcome: Option<Welcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

/// The kind of step a proposal holds: one proposal tool per kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Cut,
    Fit,
    Connectors,
    Repair,
    ColorSplit,
    Paint,
    Simplify,
}

impl StepKind {
    pub const ALL: [StepKind; 7] = [
        Self::Cut,
        Self::Fit,
        Self::Connectors,
        Self::Repair,
        Self::ColorSplit,
        Self::Paint,
        Self::Simplify,
    ];

    /// The kind of the plan step with this `op` tag.
    pub fn of_op(op: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.op() == op)
    }

    /// The `op` tag of the plan step (`splitter-plan`).
    pub fn op(self) -> &'static str {
        match self {
            Self::Cut => "cut",
            Self::Fit => "fit",
            Self::Connectors => "connectors",
            Self::Repair => "repair",
            Self::ColorSplit => "color_split",
            Self::Paint => "paint",
            Self::Simplify => "simplify",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribeArgs {
    /// A printer handle from an earlier answer: adds the fit check and cut suggestions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printer: Option<Handle>,
    /// Limits the answer to one build object.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProposeArgs {
    pub kind: StepKind,
    pub plan: AiPlan,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ProposalArgs {
    pub proposal: Handle,
}

/// A chain of steps (`propose_plan`): the plan's steps are named and may come `after` another.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanArgs {
    pub plan: AiPlan,
}

/// Largest coordinate of a probe ray's origin or direction, mm (far outside any print bed).
pub const PROBE_LIMIT_MM: f64 = 1.0e6;

/// A ray for `probe_surface`: where it starts and which way it goes, in the model's world
/// coordinates (mm). Refused, never adjusted, when a number is not finite or too large, or when
/// the direction is the zero vector; that holds for a request read off the wire as well.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "RawProbe")]
pub struct ProbeArgs {
    origin: [f64; 3],
    direction: [f64; 3],
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RawProbe {
    origin: [f64; 3],
    direction: [f64; 3],
}

impl TryFrom<RawProbe> for ProbeArgs {
    type Error = &'static str;
    fn try_from(raw: RawProbe) -> Result<Self, Self::Error> {
        Self::new(raw.origin, raw.direction).ok_or("invalid probe ray")
    }
}

impl ProbeArgs {
    pub fn new(origin: [f64; 3], direction: [f64; 3]) -> Option<Self> {
        let sane = |v: &[f64; 3]| v.iter().all(|c| c.is_finite() && c.abs() <= PROBE_LIMIT_MM);
        let moves = direction.iter().any(|c| c.abs() > 1e-9);
        (sane(&origin) && sane(&direction) && moves).then_some(Self { origin, direction })
    }
    pub fn origin(&self) -> [f64; 3] {
        self.origin
    }
    pub fn direction(&self) -> [f64; 3] {
        self.direction
    }
}

/// Everything a bridge client can ask. Reading and proposing only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "tool",
    content = "args",
    rename_all = "snake_case",
    deny_unknown_fields
)]
pub enum Call {
    /// Summary of the model the user offered in the app (handles, sizes, filaments, health).
    DescribeModel(DescribeArgs),
    /// Mesh health of the offered model.
    CheckMesh {},
    /// Hand in a one-step plan; it is checked and then waits for the user in the app.
    Propose(ProposeArgs),
    /// Hand in a chain of up to four named steps; each becomes a proposal the user approves on
    /// its own, and a step that comes `after` another waits for it.
    ProposePlan(PlanArgs),
    /// Where a ray from outside hits the offered model: point, normal and surface group.
    ProbeSurface(ProbeArgs),
    /// A small picture of the splitter's 3D view, when the user allows it.
    GetPreview {},
    /// State and result figures of one of the client's own proposals.
    ProposalStatus(ProposalArgs),
    /// Withdraw one of the client's own proposals (or cancel its running job).
    CancelProposal(ProposalArgs),
}

impl Call {
    pub fn name(&self) -> &'static str {
        match self {
            Self::DescribeModel(_) => "describe_model",
            Self::CheckMesh {} => "check_mesh",
            Self::Propose(_) => "propose",
            Self::ProposePlan(_) => "propose_plan",
            Self::ProbeSurface(_) => "probe_surface",
            Self::GetPreview {} => "get_preview",
            Self::ProposalStatus(_) => "proposal_status",
            Self::CancelProposal(_) => "cancel_proposal",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Request {
    pub id: u64,
    pub call: Call,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Response {
    /// The request's id; none when the request could not be read at all.
    #[serde(default)]
    pub id: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ok: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorBody>,
}

/// Why something was refused. Codes only; no text, no value from the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Wrong or missing token, or a peer of another user.
    Unauthorized,
    ProtocolVersion,
    TooManyConnections,
    /// A frame over the size limit.
    TooLarge,
    RateLimited,
    /// Not a request of this protocol (unknown tool, unknown field, wrong type).
    BadRequest,
    /// Access was switched off or this connection ended.
    Revoked,
    UnknownHandle,
    ExpiredHandle,
    /// The catalog changed since the handle was given out.
    StaleHandle,
    /// The user has no model open for the AI in the app.
    NoModelOffered,
    /// The plan was checked and refused; `issues` says where and why.
    InvalidPlan,
    /// The connector step needs a finished cut of this connection as its `run`.
    RunNotUsable,
    EngineUnavailable,
    EngineFailed,
    Busy,
    /// Too many open proposals.
    Full,
    /// The proposal is not in a state that allows this.
    WrongState,
    /// The splitter shows no 3D view right now (not open, minimised, no model).
    PreviewUnavailable,
    /// The user has not allowed the AI to see the preview picture.
    PreviewDisabled,
    Internal,
}

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unauthorized => "unauthorized",
            Self::ProtocolVersion => "protocol_version",
            Self::TooManyConnections => "too_many_connections",
            Self::TooLarge => "too_large",
            Self::RateLimited => "rate_limited",
            Self::BadRequest => "bad_request",
            Self::Revoked => "revoked",
            Self::UnknownHandle => "unknown_handle",
            Self::ExpiredHandle => "expired_handle",
            Self::StaleHandle => "stale_handle",
            Self::NoModelOffered => "no_model_offered",
            Self::InvalidPlan => "invalid_plan",
            Self::RunNotUsable => "run_not_usable",
            Self::EngineUnavailable => "engine_unavailable",
            Self::EngineFailed => "engine_failed",
            Self::Busy => "busy",
            Self::Full => "full",
            Self::WrongState => "wrong_state",
            Self::PreviewUnavailable => "preview_unavailable",
            Self::PreviewDisabled => "preview_disabled",
            Self::Internal => "internal",
        }
    }
}

/// One refused field of a plan: step index, field name and reason (both fixed names).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlanIssueDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<usize>,
    pub field: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ErrorBody {
    pub code: ErrorCode,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<PlanIssueDto>,
}

impl ErrorBody {
    pub fn code(code: ErrorCode) -> Self {
        Self {
            code,
            issues: Vec::new(),
        }
    }
}

impl From<ErrorCode> for ErrorBody {
    fn from(code: ErrorCode) -> Self {
        Self::code(code)
    }
}

/// The plan issues of `splitter-plan` as they go over the wire: only the static field name and
/// the kind, so a refused plan can never echo what it contained.
pub fn plan_issues(issues: &[splitter_plan::PlanIssue]) -> Vec<PlanIssueDto> {
    use splitter_plan::PlanIssueKind as K;
    issues
        .iter()
        .map(|i| PlanIssueDto {
            step: i.step,
            field: i.field.to_string(),
            reason: match i.kind {
                K::SchemaVersion => "schema_version",
                K::StepCount => "step_count",
                K::PlaneCount => "plane_count",
                K::UnknownHandle => "unknown_handle",
                K::MissingPrinter => "missing_printer",
                K::OutOfRange => "out_of_range",
                K::PlaneOutsideModel => "plane_outside_model",
                K::PlaneBetweenObjects => "plane_between_objects",
                K::DegenerateNormal => "degenerate_normal",
                K::UnknownObject => "unknown_object",
                K::TextTooLong => "text_too_long",
                K::TextHasControlCharacters => "text_has_control_characters",
                K::ConflictingValues => "conflicting_values",
                K::StrokeOutsideModel => "stroke_outside_model",
                K::ChainTooLong => "chain_too_long",
                K::ChainCycle => "chain_cycle",
                K::UnknownAfter => "unknown_after",
                K::DuplicateId => "duplicate_id",
                K::MissingId => "missing_id",
                K::ChainStepUnsupported => "chain_step_unsupported",
            }
            .to_string(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn calls_are_strict_and_there_is_no_approve() {
        let ok: Request = serde_json::from_value(json!({
            "id": 1, "call": {"tool": "describe_model", "args": {}}
        }))
        .unwrap();
        assert_eq!(ok.call.name(), "describe_model");
        for bad in [
            json!({"id": 1, "call": {"tool": "approve", "args": {"proposal": "abc"}}}),
            json!({"id": 1, "call": {"tool": "apply_proposal", "args": {"proposal": "abc"}}}),
            json!({"id": 1, "call": {"tool": "save_to_catalog", "args": {}}}),
            json!({"id": 1, "call": {"tool": "describe_model", "args": {"path": "/etc/passwd"}}}),
            json!({"id": 1, "call": {"tool": "describe_model", "args": {}}, "approve": true}),
            json!({"id": 1, "call": {"tool": "proposal_status", "args": {"proposal": "../x"}}}),
        ] {
            assert!(serde_json::from_value::<Request>(bad).is_err());
        }
    }

    #[test]
    fn error_codes_spell_like_their_wire_names() {
        for code in [
            ErrorCode::Unauthorized,
            ErrorCode::InvalidPlan,
            ErrorCode::NoModelOffered,
            ErrorCode::PreviewUnavailable,
            ErrorCode::PreviewDisabled,
        ] {
            assert_eq!(json!(code), json!(code.as_str()));
        }
        assert_eq!(
            ErrorCode::PreviewUnavailable.as_str(),
            "preview_unavailable"
        );
        assert_eq!(ErrorCode::PreviewDisabled.as_str(), "preview_disabled");
    }

    #[test]
    fn the_new_calls_are_strict_too() {
        let ok = |call: serde_json::Value| {
            serde_json::from_value::<Request>(json!({"id": 1, "call": call}))
        };
        let probe = ok(json!({"tool": "probe_surface",
            "args": {"origin": [0, 0, 9], "direction": [0, 0, -1]}}))
        .unwrap();
        assert_eq!(probe.call.name(), "probe_surface");
        assert_eq!(
            ok(json!({"tool": "get_preview", "args": {}}))
                .unwrap()
                .call
                .name(),
            "get_preview"
        );
        for bad in [
            json!({"tool": "probe_surface", "args": {"origin": [0, 0, 9], "direction": [0, 0, 0]}}),
            json!({"tool": "probe_surface", "args": {"origin": [0, 0, 9], "direction": [0, 0, -1], "path": "/x"}}),
            json!({"tool": "probe_surface", "args": {"origin": [1e30, 0, 9], "direction": [0, 0, -1]}}),
            json!({"tool": "get_preview", "args": {"size": 9000}}),
            json!({"tool": "propose_plan", "args": {"plan": {"schemaVersion": 1, "model": "m", "steps": [], "x": 1}}}),
            json!({"tool": "propose_plan", "args": {}}),
        ] {
            assert!(ok(bad).is_err());
        }
        let plan = ok(json!({"tool": "propose_plan", "args": {"plan": {
            "schemaVersion": 1, "model": "m",
            "steps": [{"op": "simplify", "id": "s", "keepPercent": 50}]}}}))
        .unwrap();
        assert_eq!(plan.call.name(), "propose_plan");
    }

    #[test]
    fn unsupported_chain_step_has_its_own_wire_reason() {
        let issues = plan_issues(&[splitter_plan::PlanIssue {
            step: Some(1),
            field: "after",
            kind: splitter_plan::PlanIssueKind::ChainStepUnsupported,
        }]);
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0].step, Some(1));
        assert_eq!(issues[0].field, "after");
        assert_eq!(issues[0].reason, "chain_step_unsupported");
    }

    #[test]
    fn probe_rays_are_checked_not_adjusted() {
        assert!(ProbeArgs::new([0.0, 0.0, 10.0], [0.0, 0.0, -1.0]).is_some());
        assert!(ProbeArgs::new([0.0; 3], [0.0; 3]).is_none());
        assert!(ProbeArgs::new([f64::NAN, 0.0, 0.0], [0.0, 0.0, 1.0]).is_none());
        assert!(ProbeArgs::new([0.0; 3], [f64::INFINITY, 0.0, 0.0]).is_none());
        assert!(ProbeArgs::new([2.0e6, 0.0, 0.0], [0.0, 0.0, 1.0]).is_none());
    }
}
