//! The typed plan an AI (or any outside helper) may propose for the model splitter.
//!
//! An AI never runs anything. It hands in an [`AiPlan`]; the catalog checks it ([`validate`]),
//! shows it as a preview and, only after the user approves it in the interface, maps it to the
//! engine's own requests ([`map_plan`]). Three rules shape the types:
//!
//! * **No open ends.** Every field is a number with a range, an enum, a handle or a bounded text;
//!   there is no `serde_json::Value` anywhere. Unknown fields are refused (`deny_unknown_fields`).
//! * **No paths, no names that act.** A plan names things only by opaque [`Handle`]s that the
//!   catalog handed out; a handle that is not in the list of allowed handles is refused. The only
//!   free texts are [`UntrustedText`]s (title, rationale): they are shown, never interpreted, and
//!   never reach an engine request.
//! * **One source of limits.** The ranges in [`limits`] drive the semantic check and the JSON
//!   schema ([`schema::plan_schema`]) alike; a test keeps the schema and the types in step.
#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use splitter_protocol::MAX_PLANES;

pub mod map;
pub mod schema;
pub mod validate;

pub use map::{map_plan, ConnectorRun, EngineOp, HandleResolver, MapError, PlannedOp};
pub use schema::{chain_schema, plan_schema, single_step_schema};
pub use validate::{
    validate, validate_chain, ChainStep, ModelLimits, PlanContext, PlanIssue, PlanIssueKind,
    ValidChain, ValidPlan,
};

/// Version of the plan format; a plan with another version is refused.
pub const PLAN_SCHEMA_VERSION: u32 = 1;

/// Every bound a plan value has to keep. Ranges are inclusive.
pub mod limits {
    use super::MAX_PLANES;
    /// Steps in one plan.
    pub const MAX_STEPS: usize = 8;
    /// Planes in one `cut` step (the engine's own limit).
    pub const MAX_PLANES_PER_CUT: usize = MAX_PLANES;
    /// Planes over all `cut` steps of a plan.
    pub const MAX_PLANES_TOTAL: usize = 32;
    pub const MAX_HANDLE_CHARS: usize = 64;
    pub const MAX_TITLE_CHARS: usize = 80;
    pub const MAX_RATIONALE_CHARS: usize = 500;
    /// Coordinates and plane origins, mm.
    pub const COORD_MM: (f64, f64) = (-100_000.0, 100_000.0);
    /// A plane must cross the model by at least this much, mm, to cut anything.
    pub const MIN_CROSSING_MM: f64 = 0.01;
    pub const MIN_NORMAL_LENGTH: f64 = 1e-6;
    pub const MIN_WALL_MM: (f64, f64) = (0.1, 50.0);
    pub const MIN_PART_MM: (f64, f64) = (1.0, 1000.0);
    pub const MAX_PARTS: (u32, u32) = (2, 256);
    pub const PART_GAP_MM: (f64, f64) = (1.0, 100.0);
    pub const CONNECTOR_SIZE_MM: (f64, f64) = (1.0, 50.0);
    pub const CONNECTOR_LENGTH_MM: (f64, f64) = (1.0, 100.0);
    pub const CONNECTOR_CLEARANCE_MM: (f64, f64) = (0.0, 2.0);
    pub const CONNECTOR_COUNT: (u32, u32) = (1, 32);
    pub const CONNECTOR_AREA_CM2: (f64, f64) = (0.5, 100.0);
    pub const CONNECTOR_COVERAGE_PERCENT: (f64, f64) = (1.0, 90.0);
    pub const CONNECTOR_MIN_WALL_MM: (f64, f64) = (0.4, 20.0);
    pub const CONNECTOR_MIN_SPACING_MM: (f64, f64) = (0.5, 50.0);
    pub const REPAIR_MIN_PART_VOLUME_MM3: (f64, f64) = (0.0, 1_000_000.0);
    pub const FILAMENT: (u32, u32) = (1, 64);
    pub const INLAY_DEPTH_MM: (f64, f64) = (0.1, 10.0);
    pub const KEY_DEPTH_MM: (f64, f64) = (0.5, 10.0);
    pub const KEY_CLEARANCE_MM: (f64, f64) = (0.0, 1.0);
    pub const LAYER_DEPTH_MM: (f64, f64) = (0.2, 10.0);
    pub const LAYER_MIN_WALL_MM: (f64, f64) = (0.2, 10.0);
    pub const MERGE_BELOW_MM2: (f64, f64) = (0.0, 10_000.0);
    /// Strokes in one `paint` step.
    pub const MAX_PAINT_STROKES: usize = 32;
    /// Filament colours named in one `paint` step.
    pub const MAX_PAINT_FILAMENTS: usize = 16;
    /// Smart fill: largest angle between neighbouring faces that still joins them, degrees.
    pub const PAINT_EDGE_ANGLE_DEG: (f64, f64) = (0.1, 90.0);
    /// A bucket or smart seed may lie this far outside the model's bounding box, mm (float
    /// noise of a point read from the surface); beyond it the seed cannot hit the model.
    pub const SEED_TOLERANCE_MM: f64 = 0.5;
    /// Share of the triangles `simplify` keeps; 0 and 100 are not simplifying and are refused.
    pub const KEEP_PERCENT: (f64, f64) = (1.0, 99.0);
    /// Largest surface error `simplify` may accept, mm.
    pub const SIMPLIFY_MAX_ERROR_MM: (f64, f64) = (0.0, 10.0);
    /// Steps in one chain (see [`crate::validate_chain`]).
    pub const MAX_CHAIN_STEPS: usize = 4;
    pub const MAX_STEP_ID_CHARS: usize = 32;
}

/// An opaque name the catalog gave out for a model, printer or earlier run. It is `[A-Za-z0-9_-]`
/// and at most [`limits::MAX_HANDLE_CHARS`] long, so it can never carry a path or a sentence; the
/// catalog still decides which handles a plan may use ([`PlanContext`]).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Handle(String);

impl Handle {
    pub fn new(text: impl Into<String>) -> Result<Self, String> {
        let text = text.into();
        let ok = !text.is_empty()
            && text.chars().count() <= limits::MAX_HANDLE_CHARS
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
        if ok {
            Ok(Self(text))
        } else {
            Err("invalid handle".into())
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for Handle {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        Self::new(text)
    }
}
impl From<Handle> for String {
    fn from(handle: Handle) -> String {
        handle.0
    }
}

/// The name of a step inside a chain, so a later step can say `after` it. `[a-z0-9_]`, 1 to
/// [`limits::MAX_STEP_ID_CHARS`] characters; like a [`Handle`] it cannot carry a path or a sentence.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct StepId(String);

impl StepId {
    pub fn new(text: impl Into<String>) -> Result<Self, String> {
        let text = text.into();
        let ok = !text.is_empty()
            && text.chars().count() <= limits::MAX_STEP_ID_CHARS
            && text
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if ok {
            Ok(Self(text))
        } else {
            Err("invalid step id".into())
        }
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}
impl TryFrom<String> for StepId {
    type Error = String;
    fn try_from(text: String) -> Result<Self, String> {
        Self::new(text)
    }
}
impl From<StepId> for String {
    fn from(id: StepId) -> String {
        id.0
    }
}

/// Text written by someone else (an AI, a file name): shown to the user as plain text only. It is
/// never an instruction for the app, never part of an engine request and never fed back to an AI
/// as if it were the app's own words. Control characters other than line breaks are refused when
/// the plan is checked, which also bounds the length (the whole plan text is bounded when read).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct UntrustedText(String);

impl UntrustedText {
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
    /// The text, for display as text.
    pub fn as_untrusted_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AiPlan {
    /// Must be [`PLAN_SCHEMA_VERSION`].
    pub schema_version: u32,
    /// The model every step works on.
    pub model: Handle,
    /// The printer the plan is for; required by `fit` steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printer: Option<Handle>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<UntrustedText>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rationale: Option<UntrustedText>,
    /// 1 to [`limits::MAX_STEPS`] steps, shown and approved as a whole.
    pub steps: Vec<PlanStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    X,
    Y,
    Z,
}

/// One cut plane in model world coordinates (mm, Z up).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanePlacement {
    /// Perpendicular to an axis at a position along it.
    #[serde(rename_all = "camelCase")]
    Axis { axis: Axis, offset_mm: f64 },
    /// Any plane through `origin` with the given (non-zero) `normal`.
    Free { origin: [f64; 3], normal: [f64; 3] },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Orientation {
    Fixed,
    Free,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutDirections {
    AxisAligned,
    Arbitrary,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BedRotation {
    AxisOnly,
    Free,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorShape {
    TriangularPrism,
    Cylinder,
    Cuboid,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PegKind {
    Partial,
    Body,
}

/// How many connectors a cut face gets.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConnectorCount {
    Fixed {
        count: u32,
    },
    /// One connector per this much cut face area.
    Area {
        cm2: f64,
    },
    /// Share of the cut face the connectors cover.
    Coverage {
        percent: f64,
    },
}

/// Connector settings (pegs, dowels) shared by the `connectors` step and the `fit` step.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectorChoice {
    pub shape: ConnectorShape,
    pub peg: PegKind,
    pub size_mm: f64,
    pub length_mm: f64,
    pub clearance_mm: f64,
    pub count: ConnectorCount,
    /// Engine default when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_wall_mm: Option<f64>,
    /// Engine default when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_spacing_mm: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoleFill {
    None,
    Small,
    All,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Intersections {
    Keep,
    Union,
    Voxel,
    UnionThenVoxel,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorMethod {
    Patch,
    Interlock,
    Layer,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerConnection {
    Auto,
    Pegs,
    Rebate,
    Ribs,
    None,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ColorSelection {
    All,
    Color { filament: u32 },
}

/// One thing the plan does. Every step reads the plan's model; the catalog chains results.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum PlanStep {
    /// Cut along planes (`cut_plane`).
    #[serde(rename_all = "camelCase")]
    Cut {
        /// Name of this step in a chain (see [`validate_chain`]); a single plan has no use for it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<StepId>,
        /// The earlier step of the chain this one waits for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<StepId>,
        /// 1 to [`limits::MAX_PLANES_PER_CUT`] planes.
        planes: Vec<PlanePlacement>,
        /// Close every cut opening with a cap.
        cap: bool,
        /// Split each side into its disconnected pieces.
        separate_pieces: bool,
    },
    /// Cut so every part fits the plan's printer (`fit_to_printer`).
    #[serde(rename_all = "camelCase")]
    Fit {
        /// Name of this step in a chain (see [`validate_chain`]); a single plan has no use for it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<StepId>,
        /// The earlier step of the chain this one waits for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<StepId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        orientation: Option<Orientation>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cut_directions: Option<CutDirections>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bed_rotation: Option<BedRotation>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_wall_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_part_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_parts: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part_gap_mm: Option<f64>,
        /// Also plan connectors on every cut face.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connectors: Option<ConnectorChoice>,
    },
    /// Add connectors to the cut faces of an earlier run (`add_connectors`).
    Connectors {
        /// The earlier run whose parts get connectors. Left out only in a chain, where the step
        /// works on the result of the step it comes `after`; exactly one of the two is given.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        run: Option<Handle>,
        connectors: ConnectorChoice,
        /// Name of this step in a chain (see [`validate_chain`]); a single plan has no use for it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<StepId>,
        /// The earlier step of the chain this one waits for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<StepId>,
    },
    /// Repair the mesh (`repair_mesh`).
    #[serde(rename_all = "camelCase")]
    Repair {
        /// Name of this step in a chain (see [`validate_chain`]); a single plan has no use for it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<StepId>,
        /// The earlier step of the chain this one waits for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<StepId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object_id: Option<u32>,
        hole_fill: HoleFill,
        intersections: Intersections,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_part_volume_mm3: Option<f64>,
    },
    /// Split the model by paint colour (`color_split`).
    #[serde(rename_all = "camelCase")]
    ColorSplit {
        /// Name of this step in a chain (see [`validate_chain`]); a single plan has no use for it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<StepId>,
        /// The earlier step of the chain this one waits for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<StepId>,
        method: ColorMethod,
        selection: ColorSelection,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        inlay_depth_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key_depth_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        key_clearance_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        layer_depth_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_wall_mm: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        merge_below_mm2: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        connection: Option<LayerConnection>,
    },
    /// Paint the model (`paint_apply`): a replay of strokes. Only the modes that need no brush
    /// path are offered; an AI finds seeds with the surface probe.
    Paint {
        /// Name of this step in a chain (see [`validate_chain`]); a single plan has no use for it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<StepId>,
        /// The earlier step of the chain this one waits for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<StepId>,
        /// 1 to [`limits::MAX_PAINT_STROKES`] strokes, replayed in order.
        strokes: Vec<PaintStrokePlan>,
        /// Colours of the filament slots the strokes use; slots not named keep the model's.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        filaments: Vec<PaintFilamentPlan>,
    },
    /// Reduce the triangle count (`simplify_mesh`).
    #[serde(rename_all = "camelCase")]
    Simplify {
        /// Name of this step in a chain (see [`validate_chain`]); a single plan has no use for it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<StepId>,
        /// The earlier step of the chain this one waits for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<StepId>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        object_id: Option<u32>,
        /// Share of the triangles kept, [`limits::KEEP_PERCENT`].
        keep_percent: f64,
        /// Largest surface error accepted, mm; the engine decides alone when omitted.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        max_error: Option<f64>,
    },
}

/// One paint stroke. This mirrors `splitter_protocol::PaintStroke` without its `Brush` mode: a
/// stroke path is free-form input an AI has no use for, and the three modes below are bounded.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "snake_case",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum PaintStrokePlan {
    /// Every face whose height lies in the range.
    HeightRange {
        color: u32,
        z_min_mm: f64,
        z_max_mm: f64,
    },
    /// The connected surface of equal orientation around the seed.
    Bucket {
        color: u32,
        seed: [f64; 3],
        normal: [f64; 3],
    },
    /// The connected surface around the seed up to an angle between neighbouring faces.
    Smart {
        color: u32,
        seed: [f64; 3],
        normal: [f64; 3],
        max_edge_angle_deg: f64,
    },
}

/// The colour of one filament slot (1-based), `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaintFilamentPlan {
    pub filament: u32,
    pub color: String,
}

impl PlanStep {
    pub fn name(&self) -> &'static str {
        match self {
            Self::Cut { .. } => "cut",
            Self::Fit { .. } => "fit",
            Self::Connectors { .. } => "connectors",
            Self::Repair { .. } => "repair",
            Self::ColorSplit { .. } => "color_split",
            Self::Paint { .. } => "paint",
            Self::Simplify { .. } => "simplify",
        }
    }
    /// The name of this step in a chain, if it has one.
    pub fn id(&self) -> Option<&StepId> {
        match self {
            Self::Cut { id, .. }
            | Self::Fit { id, .. }
            | Self::Connectors { id, .. }
            | Self::Repair { id, .. }
            | Self::ColorSplit { id, .. }
            | Self::Paint { id, .. }
            | Self::Simplify { id, .. } => id.as_ref(),
        }
    }
    /// Takes this step out of its chain: it no longer waits for another (the catalog does that
    /// once the step it waited for is done, and completes what that step left open).
    pub fn clear_after(&mut self) {
        match self {
            Self::Cut { after, .. }
            | Self::Fit { after, .. }
            | Self::Connectors { after, .. }
            | Self::Repair { after, .. }
            | Self::ColorSplit { after, .. }
            | Self::Paint { after, .. }
            | Self::Simplify { after, .. } => *after = None,
        }
    }
    /// The step of the chain this one waits for, if any.
    pub fn after(&self) -> Option<&StepId> {
        match self {
            Self::Cut { after, .. }
            | Self::Fit { after, .. }
            | Self::Connectors { after, .. }
            | Self::Repair { after, .. }
            | Self::ColorSplit { after, .. }
            | Self::Paint { after, .. }
            | Self::Simplify { after, .. } => after.as_ref(),
        }
    }
}

/// Reads a plan from the text an AI sent. Refuses unknown fields, wrong types, malformed handles
/// and texts over their limit; it does not yet check values against the model (see [`validate`]).
pub fn parse_plan(text: &str) -> Result<AiPlan, PlanParseError> {
    // A plan is a few kilobytes; refuse anything larger before parsing it.
    if text.len() > MAX_PLAN_BYTES {
        return Err(PlanParseError::TooLarge);
    }
    serde_json::from_str(text).map_err(|e| PlanParseError::Invalid(e.classify()))
}

/// Largest plan text read, bytes.
pub const MAX_PLAN_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanParseError {
    TooLarge,
    /// Not JSON, or not a plan; the kind says which, no content is echoed.
    Invalid(serde_json::error::Category),
}

#[cfg(test)]
mod tests;
