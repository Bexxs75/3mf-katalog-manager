use crate::CapInfo;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectorInput {
    pub input: String,
    #[serde(default, alias = "object_id")]
    pub object_id: Option<u32>,
    pub part_id: String,
    pub caps: Vec<CapInfo>,
    /// Row-vector 3MF transform from model coordinates to the bed, for a part that lies on the
    /// print bed (after fit to printer). Its caps stay in model coordinates: the part is moved
    /// back for the connectors and laid on the bed again afterwards.
    #[serde(default)]
    pub placement: Option<[f64; 12]>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorShape {
    /// No connectors; only meaningful together with a rim.
    None,
    TriangularPrism,
    Cylinder,
    Cuboid,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PegKind {
    Partial,
    Body,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectorSpec {
    pub shape: ConnectorShape,
    pub peg: PegKind,
    pub size_mm: f64,
    pub length_mm: f64,
    /// Gap on each side of a peg within the cut plane.
    pub clearance_mm: f64,
    /// Gap at the bottom of the socket; the lateral value when omitted.
    #[serde(default)]
    pub axial_clearance_mm: Option<f64>,
    #[serde(default = "one")]
    pub aspect: f64,
    #[serde(default)]
    pub chamfer_mm: f64,
    #[serde(default = "segments")]
    pub segments: usize,
}
fn one() -> f64 {
    1.0
}
fn segments() -> usize {
    32
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConnectorCount {
    Fixed { count: usize },
    Area { cm2: f64 },
    Coverage { percent: f64 },
}
impl Default for ConnectorCount {
    fn default() -> Self {
        Self::Area { cm2: 4.0 }
    }
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConnectorPosition {
    pub pos: [f64; 2],
    #[serde(default)]
    pub rotation: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectorPair {
    pub cap_a: String,
    pub cap_b: String,
    /// None selects automatic placement; Some must contain at least one position.
    #[serde(default)]
    pub positions: Option<Vec<ConnectorPosition>>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RimSpec {
    pub width_mm: f64,
    pub height_mm: f64,
    /// Wall that stays in part B between the face edge and the groove.
    pub edge_distance_mm: f64,
    pub clearance_mm: f64,
    /// Gap between ridge top and groove bottom; the lateral value when omitted.
    #[serde(default)]
    pub axial_clearance_mm: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AddConnectorsArgs {
    /// Every part of the result, at least two. A pair takes its side A from the part that
    /// holds `capA`; parts without a selected face are passed through unchanged, so the
    /// result always holds the whole model.
    pub parts: Vec<ConnectorInput>,
    /// Required by `add_connectors`; `plan_connectors` writes nothing and leaves it out.
    #[serde(default, alias = "output_dir")]
    pub output_dir: String,
    pub pairs: Vec<ConnectorPair>,
    pub spec: ConnectorSpec,
    #[serde(default)]
    pub count: ConnectorCount,
    #[serde(default = "wall")]
    pub min_wall_mm: f64,
    #[serde(default = "spacing")]
    pub min_spacing_mm: f64,
    /// Ridge and groove along the cut face outline, with or without connectors.
    #[serde(default)]
    pub rim: Option<RimSpec>,
    /// JSON in splitter_fit::PrinterSpec format; required when a part has a `placement`, so the
    /// parts can be laid on the bed again with their pegs and ridges.
    #[serde(default)]
    pub printer: Option<serde_json::Value>,
    /// Parts placed on the bed keep their up direction (fit to printer with fixed orientation).
    #[serde(default)]
    pub upright: bool,
    /// Gap between two parts (and dowels) on a build plate, mm; never less than 1 mm.
    #[serde(default = "part_gap")]
    pub part_gap_mm: f64,
    /// Direction of the connector axes. Only engines that list [`crate::FEATURE_CONNECTOR_TILT`]
    /// know this field (older ones refuse unknown fields), so callers leave it out otherwise.
    #[serde(default, skip_serializing_if = "ConnectorAxis::is_normal")]
    pub axis: ConnectorAxis,
    /// Tilted axes only: angle to the face normal in degrees, 0 to 45. Omitted: the angle that
    /// follows the part through the face.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tilt_deg: Option<f64>,
}
/// How the connectors of a face stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorAxis {
    /// Perpendicular to the cut face (the behaviour of every engine).
    #[default]
    Normal,
    /// Leaning along the part, for thin slanted parts like a branch or a leg: the engine picks
    /// the direction (and the angle unless `tiltDeg` is given) so that the sockets stay inside
    /// both parts. Pegs and dowels only, not the rim.
    Tilted,
}
impl ConnectorAxis {
    pub fn is_normal(&self) -> bool {
        *self == Self::Normal
    }
}
pub(crate) fn wall() -> f64 {
    1.2
}
pub(crate) fn spacing() -> f64 {
    2.0
}
pub(crate) fn part_gap() -> f64 {
    2.0
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ConnectorPartResult {
    pub file: String,
    pub object_id: Option<u32>,
    pub dowel: bool,
    pub watertight: bool,
    pub volume_mm3: f64,
    /// Where the file lies on the bed (row-vector 3MF transform from model coordinates), for
    /// parts that came with a placement and for their dowels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement: Option<[f64; 12]>,
    /// Build plate of a placed part or dowel, 0-based (all plates share the bed coordinates).
    #[serde(default)]
    pub plate: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddConnectorsResult {
    pub parts: Vec<ConnectorPartResult>,
}

/// Where `add_connectors` with the same arguments would put the connectors of one face pair.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPair {
    pub cap_a: String,
    pub cap_b: String,
    /// Connector centres on the cut face, in model coordinates (empty for a rim alone).
    pub points: Vec<[f64; 3]>,
    /// Face normal of side A, so a preview can draw each connector as a disc on the face.
    pub normal: [f64; 3],
    /// Tilted connectors only: unit direction of their axes (model coordinates, from side A into
    /// side B). Absent for perpendicular connectors and from older engines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<[f64; 3]>,
    /// Angle between the axes and the face normal in degrees (0 for perpendicular connectors).
    #[serde(default)]
    pub tilt_deg: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanConnectorsResult {
    pub pairs: Vec<PlannedPair>,
}
