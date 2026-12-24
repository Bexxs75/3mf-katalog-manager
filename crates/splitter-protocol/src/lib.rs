//! Line protocol between the catalog and the model splitter engine.
//!
//! The engine runs as its own process (sidecar). Both sides exchange one JSON
//! object per line over standard input and output, UTF-8, `\n` terminated:
//!
//! * The catalog sends requests: `{"id": 7, "cmd": "checksum", "args": {...}}`.
//! * The engine answers each request with exactly one final message, either
//!   `{"type": "result", "id": 7, "data": {...}}` or
//!   `{"type": "error", "id": 7, "error": {...}}`. Long-running requests may send
//!   any number of `{"type": "progress", "id": 7, ...}` lines before that.
//! * A line that cannot be tied to a request (unparsable, too long) is answered
//!   with an error whose `id` is `null`.
//!
//! Model data never travels through the pipe: requests name input and output
//! files by absolute path, so a line stays small and the limits below stay
//! meaningful. The first request of a session must be `hello`, which agrees on a
//! protocol version; a newer catalog can then still talk to an older engine and
//! the other way round, as long as their version ranges overlap.
//!
//! The engine writes diagnostics to standard error. It never writes file paths
//! or file contents there, because the catalog may copy those lines into its log.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::io::{self, BufRead};

pub mod check_mesh;
pub mod client;
pub mod colorsplit;
pub mod paint_apply;
pub mod smooth_paint;
pub use check_mesh::*;
pub use colorsplit::*;
pub use paint_apply::*;
pub use smooth_paint::*;
pub mod repair_mesh;
pub use repair_mesh::*;
pub mod simplify_mesh;
pub use simplify_mesh::*;
pub mod add_connectors;
pub use add_connectors::*;
pub mod describe_model;
pub use describe_model::*;
pub mod objects;
pub use objects::*;
pub mod probe_surface;
pub use probe_surface::*;

/// Newest protocol version this crate speaks.
pub const PROTOCOL_VERSION: u32 = 2;
/// Oldest protocol version this crate still speaks.
pub const MIN_PROTOCOL_VERSION: u32 = 1;
/// Name the engine reports in `hello`; also the file name of its program.
pub const ENGINE_NAME: &str = "mf-splitter-engine";
/// Longest line either side accepts, newline excluded. Requests carry paths and
/// options only, so this is generous; it exists so a broken peer cannot make the
/// other side buffer without bound.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;
/// Default for the largest input file the engine opens.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Command names. Everything starting with `debug.` exists only when the engine
/// was started with [`DEBUG_ENV`] set; tests use them to provoke slow, crashing
/// or misbehaving engines.
pub mod fit_to_printer;
pub use fit_to_printer::*;

pub mod cmd {
    pub const FIT_TO_PRINTER: &str = "fit_to_printer";
    pub const PLAN_FIT: &str = "plan_fit";
    pub const CHECK_MESH: &str = "check_mesh";
    pub const REPAIR_MESH: &str = "repair_mesh";
    pub const SIMPLIFY_MESH: &str = "simplify_mesh";
    pub const ADD_CONNECTORS: &str = "add_connectors";
    /// Same arguments as [`ADD_CONNECTORS`] without `outputDir`: checks them and returns
    /// the connector positions without changing or writing any part.
    pub const PLAN_CONNECTORS: &str = "plan_connectors";

    pub const HELLO: &str = "hello";
    pub const VERSION: &str = "version";
    pub const CAPABILITIES: &str = "capabilities";
    pub const PING: &str = "ping";
    pub const SHUTDOWN: &str = "shutdown";
    pub const CANCEL: &str = "cancel";
    /// Reads a file given by path and reports its size and SHA-256. The first
    /// command with a file argument, progress and cancellation; later phases add
    /// the geometry commands next to it.
    pub const CHECKSUM: &str = "checksum";
    /// Cuts a mesh file along one or more planes and writes every resulting part
    /// as its own file into a folder the catalog provides ([`super::CutPlaneArgs`]).
    /// Offered only when the plugged-in geometry module lists the operation
    /// [`super::OP_PLANE_CUT`].
    pub const ANALYZE_COLORS: &str = "analyze_colors";
    pub const COLOR_SPLIT: &str = "color_split";
    pub const SMOOTH_PAINT: &str = "smooth_paint";
    /// Replays paint strokes (brush, bucket, smart fill, height range) on a 3MF and writes a new
    /// 3MF ([`super::PaintApplyArgs`]); optionally sets filament colours.
    pub const PAINT_APPLY: &str = "paint_apply";
    /// Not a command but an ability of [`COLOR_SPLIT`], listed with the commands: the method
    /// `interlock` (a key on one part, a socket in the other) with `keyDepthMm`/`keyClearanceMm`.
    pub const COLOR_SPLIT_INTERLOCK: &str = "color_split.interlock";
    /// Ability of [`COLOR_SPLIT`] and [`ANALYZE_COLORS`]: `mergeBelowMm2` (small islands take
    /// their neighbour's colour), filament colours and names, and `caps` on the parts for
    /// [`ADD_CONNECTORS`].
    pub const COLOR_SPLIT_PARTS: &str = "color_split.parts";
    /// Ability of [`COLOR_SPLIT`]: the method `layer` (every colour a solid with depth, one file
    /// per colour) with `layerDepthMm`, `minWallMm`, `minPartVolumeMm3`, `grouping`.
    pub const COLOR_SPLIT_LAYER: &str = "color_split.layer";
    pub const COLOR_SPLIT_LAYER_RIBS: &str = "color_split.layer_ribs";
    pub const COLOR_SPLIT_LAYER_REBATE: &str = "color_split.layer_rebate";
    pub const COLOR_SPLIT_LAYER_PEGS: &str = "color_split.layer_pegs";
    pub const COLOR_SPLIT_LAYER_CLEARANCE: &str = "color_split.layer_clearance";
    pub const CUT_PLANE: &str = "cut_plane";
    /// The build objects (figures) of a file ([`super::ListObjectsArgs`]).
    pub const LIST_OBJECTS: &str = "list_objects";
    /// Writes a 3MF with only some of its build objects ([`super::SelectObjectsArgs`]), so an
    /// operation can work on single figures. Together with [`LIST_OBJECTS`] it tells the catalog
    /// that it may offer the choice of figures.
    pub const SELECT_OBJECTS: &str = "select_objects";
    /// Read-only: where a ray meets the surface of a model ([`super::ProbeSurfaceArgs`]).
    pub const PROBE_SURFACE: &str = "probe_surface";
    /// Read-only summary of a model for deciding where to cut ([`super::DescribeModelArgs`]):
    /// sizes in world coordinates, bodies, filaments, health, fit to a target bed and
    /// deterministic cut plane suggestions. Writes nothing; has a size and time limit.
    pub const DESCRIBE_MODEL: &str = "describe_model";
    pub const DEBUG_WAIT: &str = "debug.wait";
    pub const DEBUG_CRASH: &str = "debug.crash";
    pub const DEBUG_GARBAGE: &str = "debug.garbage";
}

/// Set to `1` to enable the `debug.*` commands.
pub const DEBUG_ENV: &str = "MF_SPLITTER_ENGINE_DEBUG";
/// Overrides [`DEFAULT_MAX_FILE_BYTES`] (tests).
pub const MAX_FILE_BYTES_ENV: &str = "MF_SPLITTER_ENGINE_MAX_FILE_BYTES";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub id: u64,
    pub cmd: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Message {
    Result {
        id: u64,
        data: Value,
    },
    Progress {
        id: u64,
        #[serde(flatten)]
        progress: Progress,
    },
    Error {
        id: Option<u64>,
        error: EngineError,
    },
}

impl Message {
    pub fn id(&self) -> Option<u64> {
        match self {
            Self::Result { id, .. } | Self::Progress { id, .. } => Some(*id),
            Self::Error { id, .. } => *id,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    /// Units done so far (bytes, triangles, ... depending on `stage`).
    pub done: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
    /// Stable name of the current step, e.g. `read`. The interface translates it.
    pub stage: String,
}

/// Stable error codes. The interface translates `message_key`; `params` hold
/// data only (numbers, names), never wording, and never file paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    BadRequest,
    UnknownCommand,
    ProtocolUnsupported,
    NotReady,
    LineTooLong,
    PathNotAbsolute,
    FileNotFound,
    NotAFile,
    FileTooLarge,
    PermissionDenied,
    Io,
    Cancelled,
    Busy,
    /// The engine has no geometry module for the requested operation.
    Unsupported,
    Internal,
    /// The input file is not a mesh the engine can read (damaged, wrong format, empty).
    MeshUnreadable,
    /// A cut plane has a zero or non-finite normal or a non-finite origin.
    InvalidPlane,
    /// More planes than [`MAX_PLANES`], or none at all.
    TooManyPlanes,
    /// No plane crosses the model: cutting would give back the model unchanged.
    NothingToCut,
    /// The cut would give more parts than [`MAX_PARTS`].
    TooManyParts,
    /// The output folder is missing, not a folder, or not empty.
    OutputUnusable,
    /// The geometry module gave up on this model (self-intersecting, open, ...).
    GeometryFailed,
    /// A code from a newer engine this side does not know yet.
    #[serde(other)]
    Unknown,
}

impl ErrorKind {
    pub const ALL: &'static [ErrorKind] = &[
        Self::BadRequest,
        Self::UnknownCommand,
        Self::ProtocolUnsupported,
        Self::NotReady,
        Self::LineTooLong,
        Self::PathNotAbsolute,
        Self::FileNotFound,
        Self::NotAFile,
        Self::FileTooLarge,
        Self::PermissionDenied,
        Self::Io,
        Self::Cancelled,
        Self::Busy,
        Self::Unsupported,
        Self::Internal,
        Self::MeshUnreadable,
        Self::InvalidPlane,
        Self::TooManyPlanes,
        Self::NothingToCut,
        Self::TooManyParts,
        Self::OutputUnusable,
        Self::GeometryFailed,
        Self::Unknown,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::BadRequest => "bad_request",
            Self::UnknownCommand => "unknown_command",
            Self::ProtocolUnsupported => "protocol_unsupported",
            Self::NotReady => "not_ready",
            Self::LineTooLong => "line_too_long",
            Self::PathNotAbsolute => "path_not_absolute",
            Self::FileNotFound => "file_not_found",
            Self::NotAFile => "not_a_file",
            Self::FileTooLarge => "file_too_large",
            Self::PermissionDenied => "permission_denied",
            Self::Io => "io",
            Self::Cancelled => "cancelled",
            Self::Busy => "busy",
            Self::Unsupported => "unsupported",
            Self::Internal => "internal",
            Self::MeshUnreadable => "mesh_unreadable",
            Self::InvalidPlane => "invalid_plane",
            Self::TooManyPlanes => "too_many_planes",
            Self::NothingToCut => "nothing_to_cut",
            Self::TooManyParts => "too_many_parts",
            Self::OutputUnusable => "output_unusable",
            Self::GeometryFailed => "geometry_failed",
            Self::Unknown => "unknown",
        }
    }

    /// Key of the translated text in the catalog's dictionaries.
    pub const fn message_key(self) -> &'static str {
        match self {
            Self::BadRequest => "splitterErrBadRequest",
            Self::UnknownCommand => "splitterErrUnknownCommand",
            Self::ProtocolUnsupported => "splitterErrProtocolUnsupported",
            Self::NotReady => "splitterErrNotReady",
            Self::LineTooLong => "splitterErrLineTooLong",
            Self::PathNotAbsolute => "splitterErrPathNotAbsolute",
            Self::FileNotFound => "splitterErrFileNotFound",
            Self::NotAFile => "splitterErrNotAFile",
            Self::FileTooLarge => "splitterErrFileTooLarge",
            Self::PermissionDenied => "splitterErrPermissionDenied",
            Self::Io => "splitterErrIo",
            Self::Cancelled => "splitterErrCancelled",
            Self::Busy => "splitterErrBusy",
            Self::Unsupported => "splitterErrUnsupported",
            Self::Internal => "splitterErrInternal",
            Self::MeshUnreadable => "splitterErrMeshUnreadable",
            Self::InvalidPlane => "splitterErrInvalidPlane",
            Self::TooManyPlanes => "splitterErrTooManyPlanes",
            Self::NothingToCut => "splitterErrNothingToCut",
            Self::TooManyParts => "splitterErrTooManyParts",
            Self::OutputUnusable => "splitterErrOutputUnusable",
            Self::GeometryFailed => "splitterErrGeometryFailed",
            Self::Unknown => "splitterErrUnknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineError {
    pub code: ErrorKind,
    pub message_key: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, String>,
    /// Short technical hint for the log (an OS error kind, a serde message).
    /// Never a path and never meant for the user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl EngineError {
    pub fn new(code: ErrorKind) -> Self {
        Self {
            code,
            message_key: code.message_key().to_string(),
            params: BTreeMap::new(),
            detail: None,
        }
    }

    pub fn param(mut self, key: &str, value: impl ToString) -> Self {
        let value = value.to_string();
        // Only a failed cut with the enclosed-only filter supplies this count.
        // Keep the wire code stable. Older engines send the original message key.
        if self.code == ErrorKind::NothingToCut && key == "skipped" {
            self.message_key = if value.parse::<u32>().unwrap_or_default() > 0 {
                "splitterErrNoEnclosedSection"
            } else {
                self.code.message_key()
            }
            .to_string();
        }
        self.params.insert(key.to_string(), value);
        self
    }

    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        let mut detail: String = detail.into();
        truncate_utf8(&mut detail, 200);
        self.detail = Some(detail);
        self
    }
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code.as_str())?;
        if let Some(detail) = &self.detail {
            write!(f, " ({detail})")?;
        }
        Ok(())
    }
}

impl std::error::Error for EngineError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolRange {
    pub min: u32,
    pub max: u32,
}

impl ProtocolRange {
    pub const SUPPORTED: Self = Self {
        min: MIN_PROTOCOL_VERSION,
        max: PROTOCOL_VERSION,
    };
}

/// Highest version both ranges contain, if any.
pub fn negotiate(ours: ProtocolRange, theirs: ProtocolRange) -> Option<u32> {
    let high = ours.max.min(theirs.max);
    let low = ours.min.max(theirs.min);
    (high >= low).then_some(high)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelloArgs {
    pub protocol: ProtocolRange,
    pub client: String,
    pub client_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limits {
    pub max_line_bytes: u64,
    pub max_file_bytes: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HelloResult {
    /// The agreed protocol version.
    pub protocol: u32,
    pub engine: String,
    pub version: String,
    pub limits: Limits,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionResult {
    pub engine: String,
    pub version: String,
    pub protocol: ProtocolRange,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GeometryInfo {
    pub name: String,
    pub version: String,
    pub operations: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Capabilities {
    #[serde(default)]
    pub formats: Vec<String>,
    pub commands: Vec<String>,
    /// The plugged-in geometry module; `None` while the engine is only the frame.
    pub geometry: Option<GeometryInfo>,
    /// Optional abilities of commands, such as [`FEATURE_CONNECTOR_TILT`]. Older engines send none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
}

/// Feature an engine lists in [`Capabilities::features`] when `add_connectors` and
/// `plan_connectors` take `axis` and `tiltDeg` and report the axes of the planned connectors.
pub const FEATURE_CONNECTOR_TILT: &str = "connector_tilt";

/// Feature an engine lists in [`Capabilities::features`] when [`CutPlane::region`] is honoured.
/// An engine without it ignores (or refuses) the field, so callers must not send a `region`
/// to it; this engine answers a request with `region` that its geometry module cannot serve
/// with [`ErrorKind::Unsupported`], never with a silent full cut.
pub const FEATURE_CUT_REGION: &str = "cut_region";
/// Largest extent (width, height, diameter, offset) of a [`CutRegion`], mm.
pub const MAX_REGION_MM: f64 = 100_000.0;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathArgs {
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CancelArgs {
    pub target: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumResult {
    pub size: u64,
    pub sha256: String,
}

/// Operation name a geometry module lists in [`GeometryInfo::operations`] when it
/// can serve [`cmd::CUT_PLANE`].
pub const OP_PLANE_CUT: &str = "plane_cut";
/// Most planes one `cut_plane` request may carry.
pub const MAX_PLANES: usize = 16;
/// Most parts one `cut_plane` request may produce (every plane can at most double
/// the count; disconnected pieces add more).
pub const MAX_PARTS: usize = 256;

/// A cut plane in model coordinates (mm, Z up). The `normal` points from the
/// "back" side (`-1`) to the "front" side (`+1`) and need not be unit length.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutPlane {
    pub origin: [f64; 3],
    pub normal: [f64; 3],
    /// Limits the cut to a part of the plane. `None` (the default, also for requests of older
    /// callers) cuts the whole model. Only engines that list [`FEATURE_CUT_REGION`] know it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<CutRegion>,
}

/// Bounded cut face of a [`CutPlane`], in plane coordinates (mm): the origin is the plane's
/// `origin`, `u` and `v` are the two in-plane axes derived from the unit normal `n`:
/// `u = normalize(n x a)` with `a = (1,0,0)` (or `(0,1,0)` when `|n.x| >= 0.9`) and
/// `v = n x u`, so `u x v = n`. Flipping the normal therefore mirrors the frame.
///
/// `onlyEnclosed` (default false) switches to "whole sections only": a cross section that the
/// region does not cover completely is left uncut (no wall cut) and counted in
/// [`CutPlaneResult::skipped_sections`].
///
/// The region is extruded along the normal into a prism; the part that is cut off is the
/// material in front of the plane (`n . x > d`) inside that prism. A cross section that the
/// region covers only partly is cut along the prism wall as well (a straight, normal-parallel
/// wall); material outside the prism stays with the rest.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "shape")]
pub enum CutRegion {
    /// Rectangle `width` (along `u`) x `height` (along `v`), centred at `(centerU, centerV)`
    /// and turned by `rotationDeg` counter-clockwise (seen against the normal) about its centre.
    #[serde(rename_all = "camelCase")]
    Rect {
        width: f64,
        height: f64,
        #[serde(default)]
        center_u: f64,
        #[serde(default)]
        center_v: f64,
        #[serde(default)]
        rotation_deg: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        only_enclosed: bool,
    },
    /// Circle of `radius`, centred at `(centerU, centerV)`.
    #[serde(rename_all = "camelCase")]
    Circle {
        radius: f64,
        #[serde(default)]
        center_u: f64,
        #[serde(default)]
        center_v: f64,
        #[serde(default, skip_serializing_if = "is_false")]
        only_enclosed: bool,
    },
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl CutRegion {
    /// Variant A: cut only sections that lie completely inside the region; sections crossing
    /// its edge stay uncut and are counted in [`CutPlaneResult::skipped_sections`].
    pub fn only_enclosed(&self) -> bool {
        match *self {
            CutRegion::Rect { only_enclosed, .. } | CutRegion::Circle { only_enclosed, .. } => {
                only_enclosed
            }
        }
    }

    /// All values finite, sizes above zero, everything within [`MAX_REGION_MM`].
    pub fn is_valid(&self) -> bool {
        let ok = |v: f64, positive: bool| {
            v.is_finite() && v.abs() <= MAX_REGION_MM && (!positive || v > 0.0)
        };
        match *self {
            CutRegion::Rect {
                width,
                height,
                center_u,
                center_v,
                rotation_deg,
                ..
            } => {
                ok(width, true)
                    && ok(height, true)
                    && ok(center_u, false)
                    && ok(center_v, false)
                    && rotation_deg.is_finite()
                    && rotation_deg.abs() <= 36_000.0
            }
            CutRegion::Circle {
                radius,
                center_u,
                center_v,
                ..
            } => ok(radius, true) && ok(center_u, false) && ok(center_v, false),
        }
    }
}

impl CutPlane {
    /// The plane with a unit normal, or `None` when it cannot describe a plane (or its region is
    /// invalid).
    pub fn normalized(&self) -> Option<CutPlane> {
        let [x, y, z] = self.normal;
        let length = (x * x + y * y + z * z).sqrt();
        let finite = self
            .origin
            .iter()
            .chain(&self.normal)
            .all(|v| v.is_finite());
        (finite && length > 1e-12 && self.region.is_none_or(|r| r.is_valid())).then_some(CutPlane {
            origin: self.origin,
            normal: [x / length, y / length, z / length],
            region: self.region,
        })
    }

    /// Signed distance of `point` from the plane, in units of the normal's length.
    pub fn distance(&self, point: [f64; 3]) -> f64 {
        (0..3)
            .map(|i| (point[i] - self.origin[i]) * self.normal[i])
            .sum()
    }
}

/// Arguments of [`cmd::CUT_PLANE`]. Both paths are absolute and chosen by the
/// catalog; the engine reads `input` and only ever creates new files directly in
/// `output_dir`, which must exist and be empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutPlaneArgs {
    /// Defaults to 3mf for project input and stl for STL/OBJ.
    #[serde(default, alias = "output_format")]
    pub output_format: Option<OutputFormat>,
    /// Project or mesh file to cut (3MF, binary/ASCII STL, or OBJ).
    pub input: String,
    pub output_dir: String,
    /// 1 to [`MAX_PLANES`] planes; all of them cut the whole model.
    pub planes: Vec<CutPlane>,
    /// Close every cut opening with a flat cap so each part is a closed solid.
    #[serde(default = "default_true")]
    pub cap: bool,
    /// Split each side further into its disconnected pieces.
    #[serde(default)]
    pub separate_pieces: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Stl,
    #[serde(rename = "3mf")]
    ThreeMf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapPair {
    pub part_id: String,
    pub cap_id: String,
}

/// One connected cap region, measured in world coordinates (mm).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapInfo {
    pub cap_id: String,
    /// Zero-based index into the request planes.
    pub plane: usize,
    pub area_mm2: f64,
    pub centroid: [f64; 3],
    /// Outward unit normal.
    pub normal: [f64; 3],
    #[serde(default)]
    pub pair: Option<CapPair>,
}

/// One object part; several records may share a 3MF file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutPartInfo {
    #[serde(default)]
    pub part_id: Option<String>,
    #[serde(default)]
    pub object_id: Option<u32>,
    #[serde(default)]
    pub caps: Vec<CapInfo>,
    /// File name inside `output_dir` (never a path).
    pub file: String,
    pub triangles: u64,
    /// Enclosed volume in mm³; only meaningful when `watertight` is true.
    pub volume_mm3: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    /// Side of every plane, in request order: `1` in front of it, `-1` behind it.
    pub sides: Vec<i8>,
    /// Every edge is shared by exactly two triangles.
    pub watertight: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutPlaneResult {
    #[serde(default)]
    pub run_id: Option<String>,
    pub parts: Vec<CutPartInfo>,
    /// `name version` of the geometry module that did the work.
    pub backend: String,
    /// False for a module that only approximates (the stub sorts whole triangles
    /// instead of cutting them); the interface then says the result is a preview.
    pub exact: bool,
    /// Whether the openings were capped.
    pub capped: bool,
    /// Sections that crossed the edge of an `onlyEnclosed` region and stayed uncut. Absent
    /// (0) from older engines and when nothing was skipped.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub skipped_sections: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

/// Serialises a message as one protocol line, newline included.
pub fn encode_line<T: Serialize>(value: &T) -> String {
    // Our own types always serialise; a failure would be a programming error.
    let mut line = serde_json::to_string(value).expect("protocol values serialise");
    line.push('\n');
    line
}

#[derive(Debug, PartialEq, Eq)]
pub enum Line {
    /// One line without its terminator (`\n` or `\r\n`).
    Complete(Vec<u8>),
    /// The line was longer than allowed. It has been read up to its end and
    /// dropped, so the stream is in step again.
    TooLong,
    Eof,
}

/// Reads one line of at most `max` bytes without ever buffering more than that.
/// A last line without terminator still counts as a line.
pub fn read_line_limited<R: BufRead + ?Sized>(reader: &mut R, max: usize) -> io::Result<Line> {
    let mut line = Vec::new();
    let mut too_long = false;
    loop {
        let available = match reader.fill_buf() {
            Ok(buf) => buf,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if available.is_empty() {
            return Ok(if too_long {
                Line::TooLong
            } else if line.is_empty() {
                Line::Eof
            } else {
                Line::Complete(line)
            });
        }
        let (chunk, found_end) = match available.iter().position(|&b| b == b'\n') {
            Some(pos) => (&available[..pos], Some(pos + 1)),
            None => (available, None),
        };
        if !too_long {
            if line.len() + chunk.len() > max {
                too_long = true;
                line = Vec::new();
            } else {
                line.extend_from_slice(chunk);
            }
        }
        let consumed = found_end.unwrap_or(available.len());
        reader.consume(consumed);
        if found_end.is_some() {
            if too_long {
                return Ok(Line::TooLong);
            }
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            return Ok(Line::Complete(line));
        }
    }
}

/// Cuts `text` to at most `max` bytes on a character boundary.
pub fn truncate_utf8(text: &mut String, max: usize) {
    if text.len() <= max {
        return;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
}

/// Replaces everything that looks like a file path before a line goes into a
/// log. The engine is not supposed to print paths at all; this is the second
/// line of defence, because logs end up in bug reports.
pub fn redact_paths(text: &str) -> String {
    text.split(' ')
        .map(|word| {
            let drive_letter = word.as_bytes().get(1) == Some(&b':')
                && word.as_bytes().first().is_some_and(u8::is_ascii_alphabetic);
            let looks_like_path = word.contains('/') || word.contains('\\') || drive_letter;
            if looks_like_path {
                "<path>"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests;
