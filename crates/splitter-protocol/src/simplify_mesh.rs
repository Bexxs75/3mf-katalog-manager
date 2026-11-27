pub use crate::repair_mesh::MeshEditResult as SimplifyMeshResult;
use serde::{Deserialize, Serialize};
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SimplifyMeshArgs {
    pub input: String,
    #[serde(alias = "output_dir")]
    pub output_dir: String,
    #[serde(default, alias = "object_id")]
    pub object_id: Option<u32>,
    #[serde(alias = "keep_percent")]
    pub keep_percent: f64,
    #[serde(default, alias = "max_error")]
    pub max_error: Option<f64>,
}
