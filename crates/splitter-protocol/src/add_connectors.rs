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
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectorShape {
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
pub struct AddConnectorsArgs {
    pub parts: [ConnectorInput; 2],
    #[serde(alias = "output_dir")]
    pub output_dir: String,
    pub pairs: Vec<ConnectorPair>,
    pub spec: ConnectorSpec,
    #[serde(default)]
    pub count: ConnectorCount,
    #[serde(default = "wall")]
    pub min_wall_mm: f64,
    #[serde(default = "spacing")]
    pub min_spacing_mm: f64,
}
fn wall() -> f64 {
    1.2
}
fn spacing() -> f64 {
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
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AddConnectorsResult {
    pub parts: Vec<ConnectorPartResult>,
}
