use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum HoleFill {
    None,
    Small,
    #[default]
    All,
}
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Intersections {
    Keep,
    Union,
    Voxel,
    #[default]
    UnionThenVoxel,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RepairMeshArgs {
    pub input: String,
    #[serde(alias = "output_dir")]
    pub output_dir: String,
    #[serde(default, alias = "object_id")]
    pub object_id: Option<u32>,
    #[serde(default, alias = "hole_fill")]
    pub hole_fill: HoleFill,
    #[serde(default, alias = "min_part_volume")]
    pub min_part_volume: Option<f64>,
    #[serde(default)]
    pub intersections: Intersections,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MeshEditObject {
    pub object_id: u32,
    /// splitter-repair Assessment (native snake_case keys).
    pub assessment: Value,
    pub report: Value,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeshEditResult {
    pub files: Vec<String>,
    pub objects: Vec<MeshEditObject>,
}
