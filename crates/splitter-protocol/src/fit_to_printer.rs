//! Fit commands keep geometry types out of the catalog's protocol dependency.
use crate::{CapInfo, ConnectorCount, ConnectorSpec, PlannedPair, RimSpec};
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
    /// `plan_fit` only: also plan connectors on every cut face, as `add_connectors` would set
    /// them on the parts this plan gives, and report whether that works.
    #[serde(default)]
    pub connectors: Option<FitConnectors>,
    /// Write 3MF parts even for an STL source (connectors need them).
    #[serde(default)]
    pub project_parts: bool,
}

/// The connector settings of `add_connectors` without the parts and faces.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FitConnectors {
    pub spec: ConnectorSpec,
    #[serde(default)]
    pub count: ConnectorCount,
    #[serde(default = "crate::add_connectors::wall")]
    pub min_wall_mm: f64,
    #[serde(default = "crate::add_connectors::spacing")]
    pub min_spacing_mm: f64,
    #[serde(default)]
    pub rim: Option<RimSpec>,
}

/// Connectors planned on the parts of a fit plan, in model coordinates.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FitConnectorPlan {
    pub pairs: Vec<PlannedPair>,
    /// Detail key of the reason the connectors cannot be set this way; the plan itself stays valid.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The part (index in the plan's part order over all objects) the reason concerns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_part: Option<usize>,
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
    /// Build plate the part lies on, 0-based; every plate uses the same bed coordinates and
    /// parts on one plate keep the part gap apart. Older engines did not send it (all 0).
    #[serde(default)]
    pub plate: usize,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connectors: Option<FitConnectorPlan>,
    /// Build plates the parts were arranged on (at least 1 once anything was planned).
    #[serde(default)]
    pub plates: usize,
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
        assert!(args.connectors.is_none() && !args.project_parts);
        let result = FitToPrinterResult {
            run_id: "run".into(),
            already_fits: true,
            parts: 0,
            plans: vec![],
            files: vec![],
            connectors: None,
            plates: 1,
        };
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(wire["alreadyFits"], true);
        assert_eq!(wire["plates"], 1);
        // A result without plates (older engine) still reads.
        let mut old = wire.clone();
        old.as_object_mut().unwrap().remove("plates");
        assert_eq!(
            serde_json::from_value::<FitToPrinterResult>(old)
                .unwrap()
                .plates,
            0
        );
        assert_eq!(wire["parts"], 0);
        assert!(
            serde_json::from_value::<FitToPrinterResult>(wire)
                .unwrap()
                .already_fits
        );
    }
}
