//! Fit commands keep geometry types out of the catalog's protocol dependency.
use crate::CapInfo;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitToPrinterArgs {
    pub input: String,
    #[serde(default, alias = "output_dir")]
    pub output_dir: Option<String>,
    /// JSON in splitter_fit::PrinterSpec format, validated by the engine.
    pub printer: Value,
    /// JSON in splitter_fit::FitOptions format; omitted fields use its defaults.
    #[serde(default = "empty_options")]
    pub options: Value,
}
fn empty_options() -> Value {
    serde_json::json!({})
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitObjectPlan {
    pub object_id: u32,
    /// Serialized splitter_fit::CutPlan, including placements and numbered faces.
    pub plan: Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitCapInfo {
    #[serde(flatten)]
    pub cap: CapInfo,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitPartInfo {
    /// The regular part fields except caps (numbered caps are below).
    #[serde(flatten)]
    pub part: FitPartGeometry,
    pub caps: Vec<FitCapInfo>,
    /// Row-vector 3MF transform from source world coordinates to bed coordinates.
    pub placement: [f64; 12],
}

/// Flattening CutPartInfo directly would serialize two `caps` keys.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitPartGeometry {
    pub file: String,
    pub part_id: Option<String>,
    pub object_id: Option<u32>,
    pub triangles: u64,
    pub volume_mm3: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub watertight: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitToPrinterResult {
    pub run_id: String,
    pub already_fits: bool,
    /// Number of output parts; zero for preview and alreadyFits.
    pub parts: usize,
    pub plans: Vec<FitObjectPlan>,
    pub files: Vec<FitPartInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_args_default_options_and_result_wire_shape() {
        let args: FitToPrinterArgs = serde_json::from_value(serde_json::json!({
            "input":"/tmp/model.stl", "printer":{}
        }))
        .unwrap();
        assert_eq!(args.options, serde_json::json!({}));
        assert!(args.output_dir.is_none());
        let result = FitToPrinterResult {
            run_id: "run".into(),
            already_fits: true,
            parts: 0,
            plans: vec![],
            files: vec![],
        };
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(wire["alreadyFits"], true);
        assert_eq!(wire["parts"], 0);
        assert!(
            serde_json::from_value::<FitToPrinterResult>(wire)
                .unwrap()
                .already_fits
        );
    }
}
