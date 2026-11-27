use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CheckMeshArgs {
    pub input: String,
    #[serde(default, alias = "object_id")]
    pub object_id: Option<u32>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectCheck {
    pub object_id: u32,
    /// splitter-repair CheckReport, with its native snake_case field names.
    pub report: Value,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckMeshResult {
    pub objects: Vec<ObjectCheck>,
}
