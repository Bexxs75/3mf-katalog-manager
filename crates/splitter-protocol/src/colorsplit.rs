//! Colour operations use object-scoped island IDs from `analyze_colors`.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnalyzeColorsArgs {
    pub input: String,
    /// As [`ColorSplitArgs::merge_below_mm2`].
    #[serde(default, alias = "merge_below_mm2")]
    pub merge_below_mm2: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ColorSelection {
    #[default]
    All,
    Color {
        filament: u32,
    },
    Island {
        island: IslandRef,
    },
    Islands {
        islands: Vec<IslandRef>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandRef {
    pub object_id: u32,
    pub island_id: u32,
}

/// Explicit connection selection; absence preserves the legacy `pegs` switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerConnection {
    Auto,
    Pegs,
    Rebate,
    Ribs,
    None,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSplitArgs {
    pub input: String,
    #[serde(alias = "output_dir")]
    pub output_dir: String,
    #[serde(default)]
    pub selection: ColorSelection,
    #[serde(default = "patch")]
    pub method: String,
    #[serde(default = "depth", alias = "inlay_depth_mm")]
    pub inlay_depth_mm: f64,
    #[serde(default = "yes", alias = "merge_inverted")]
    pub merge_inverted: bool,
    /// `method: "interlock"`: height of the key that grows out of one part into a socket in
    /// the other, mm.
    #[serde(default = "key_depth", alias = "key_depth_mm")]
    pub key_depth_mm: f64,
    /// `method: "interlock"`: play of the key in its socket on every side and at its top, mm.
    #[serde(default = "key_clearance", alias = "key_clearance_mm")]
    pub key_clearance_mm: f64,
    /// Islands below this area (mm²) take the colour of the neighbour they share the longest
    /// border with before splitting; `0` keeps every island (also for `analyze_colors`).
    #[serde(default, alias = "merge_below_mm2")]
    pub merge_below_mm2: f64,
    /// `method: "layer"` ([`crate::cmd::COLOR_SPLIT_LAYER`]): depth of a colour under its painted
    /// surface, mm. The colour part is the material down to this depth, the rest is the base.
    #[serde(default = "layer_depth", alias = "layer_depth_mm")]
    pub layer_depth_mm: f64,
    /// `color_split.layer_clearance`: pocket expansion along the painted surface, 0..=1 mm.
    /// Zero preserves the original, gap-free partition.
    #[serde(default, alias = "lateral_clearance_mm")]
    pub lateral_clearance_mm: f64,
    /// Additional pocket depth along the inward surface normal, 0..=1 mm.
    #[serde(default, alias = "depth_clearance_mm")]
    pub depth_clearance_mm: f64,
    /// Optional inward pins; only used by `method: "layer"`.
    #[serde(default)]
    pub pegs: bool,
    #[serde(default)]
    pub connection: Option<LayerConnection>,
    #[serde(default = "depth", alias = "lip_mm")]
    pub lip_mm: f64,
    #[serde(default = "rib_count_default", alias = "rib_count")]
    pub rib_count: usize,
    #[serde(default = "rib_spacing_mm_default", alias = "rib_spacing_mm")]
    pub rib_spacing_mm: f64,
    #[serde(default = "rib_width_mm_default", alias = "rib_width_mm")]
    pub rib_width_mm: f64,
    #[serde(default = "rib_thickness_mm_default", alias = "rib_thickness_mm")]
    pub rib_thickness_mm: f64,
    #[serde(default = "rib_reach_mm_default", alias = "rib_reach_mm")]
    pub rib_reach_mm: f64,
    #[serde(default = "rib_clearance_mm_default", alias = "rib_clearance_mm")]
    pub rib_clearance_mm: f64,

    #[serde(default = "layer_depth", alias = "rebate_width_mm")]
    pub rebate_width_mm: f64,
    #[serde(default = "rebate_clearance", alias = "rebate_clearance_mm")]
    pub rebate_clearance_mm: f64,
    #[serde(default = "peg_diameter", alias = "peg_diameter_mm")]
    pub peg_diameter_mm: f64,
    #[serde(default = "key_depth", alias = "peg_length_mm")]
    pub peg_length_mm: f64,
    #[serde(default = "key_clearance", alias = "peg_clearance_mm")]
    pub peg_clearance_mm: f64,
    #[serde(default = "peg_spacing", alias = "peg_spacing_mm")]
    pub peg_spacing_mm: f64,
    /// `method: "layer"`: smallest wall worth printing, mm. A wall under the paint that would
    /// keep less than this goes to the colour as a whole; thinner spots of the parts are reported.
    #[serde(default = "min_wall", alias = "min_wall_mm")]
    pub min_wall_mm: f64,
    /// `method: "layer"`: solids below this volume (mm³) are given to their neighbour.
    #[serde(default = "min_part_volume", alias = "min_part_volume_mm3")]
    pub min_part_volume_mm3: f64,
    /// `method: "layer"`: `"color"` (one file per colour, the default) or `"island"` (every solid
    /// its own file).
    #[serde(default = "by_color")]
    pub grouping: String,
}
impl ColorSplitArgs {
    pub fn layer_connection(&self) -> LayerConnection {
        self.connection.unwrap_or(if self.pegs {
            LayerConnection::Pegs
        } else {
            LayerConnection::None
        })
    }
}
fn rib_count_default() -> usize {
    4
}
fn rib_spacing_mm_default() -> f64 {
    15.0
}
fn rib_width_mm_default() -> f64 {
    1.0
}
fn rib_thickness_mm_default() -> f64 {
    1.0
}
fn rib_reach_mm_default() -> f64 {
    10.0
}
fn rib_clearance_mm_default() -> f64 {
    0.15
}
fn rebate_clearance() -> f64 {
    0.1
}
fn peg_diameter() -> f64 {
    3.0
}
fn peg_spacing() -> f64 {
    15.0
}
fn layer_depth() -> f64 {
    1.2
}
fn min_wall() -> f64 {
    0.8
}
fn min_part_volume() -> f64 {
    50.0
}
fn by_color() -> String {
    "color".into()
}
fn patch() -> String {
    "patch".into()
}
fn key_depth() -> f64 {
    DEFAULT_KEY_DEPTH_MM
}
fn key_clearance() -> f64 {
    DEFAULT_KEY_CLEARANCE_MM
}

/// `keyDepthMm` when a colour split names none.
pub const DEFAULT_KEY_DEPTH_MM: f64 = 2.0;
/// `keyClearanceMm` when a colour split names none.
pub const DEFAULT_KEY_CLEARANCE_MM: f64 = 0.15;

/// Which value of a colour split's key the engine refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyIssue {
    /// `keyDepthMm` is not finite or outside 0.4–20 mm.
    Depth,
    /// `keyClearanceMm` is not finite, outside 0–1 mm, or not smaller than the depth (the key
    /// would have no grip in its socket).
    Clearance,
}

/// The engine's rule for the key of a colour split, on the effective values (defaults filled in).
/// The engine checks every `color_split` request with it, and the AI plan check uses the same rule
/// before a plan counts as executable, so a plan the engine would refuse is never offered.
pub fn check_key(depth_mm: f64, clearance_mm: f64) -> Result<(), KeyIssue> {
    if !depth_mm.is_finite() || !(0.4..=20.0).contains(&depth_mm) {
        return Err(KeyIssue::Depth);
    }
    if !clearance_mm.is_finite() || !(0.0..=1.0).contains(&clearance_mm) || clearance_mm >= depth_mm
    {
        return Err(KeyIssue::Clearance);
    }
    Ok(())
}
fn depth() -> f64 {
    0.8
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorIslandInfo {
    pub island_id: u32,
    pub filament: u32,
    pub triangles: usize,
    pub area_mm2: f64,
    pub z_range_mm: [f64; 2],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorFilamentInfo {
    pub filament: u32,
    pub islands: usize,
    pub area_mm2: f64,
    /// The project's colour of this filament slot (`#RRGGBB` or `#RRGGBBAA`), when it names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The project's filament name (preset without printer, else material), when it names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrintEstimateInfo {
    pub changes: usize,
    pub time_seconds: f64,
    pub filament_grams: f64,
    pub waste_grams: f64,
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSavings {
    pub before: PrintEstimateInfo,
    pub after: PrintEstimateInfo,
    pub plates: usize,
    pub saved_time_seconds: f64,
    pub saved_filament_grams: f64,
    pub saved_cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorObjectAnalysis {
    pub object_id: u32,
    pub island_count: usize,
    /// Totals per filament over ALL islands, even when `islands` was shortened to fit the line.
    #[serde(default)]
    pub filaments: Vec<ColorFilamentInfo>,
    /// The largest islands; shortened when the full list would not fit one protocol line.
    pub islands: Vec<ColorIslandInfo>,
    pub rating: String,
    pub reasons: Vec<String>,
    /// None when a printable monochrome partition cannot be established.
    pub savings: Option<ColorSavings>,
    pub warnings: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyzeColorsResult {
    pub objects: Vec<ColorObjectAnalysis>,
}

/// One shared cut, with one peeled part and all parts on its opposite side.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorCutInfo {
    pub cut_id: String,
    pub part_a: String,
    pub parts_b: Vec<String>,
    pub kind: String,
    pub planarity: f64,
    pub folded: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorPartInfo {
    pub file: String,
    pub part_id: String,
    pub object_id: u32,
    pub filament: u32,
    pub mixed: bool,
    pub island_ids: Vec<u32>,
    pub cut_ids: Vec<String>,
    pub triangles: usize,
    pub volume_mm3: f64,
    pub outer_area_mm2: f64,
    pub watertight: bool,
    /// Colour and name of `filament` in the project, as in [`ColorFilamentInfo`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Flat cut faces this part shares with exactly one other part, for connectors
    /// (`add_connectors`); `plane` numbers the cut within this answer.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub caps: Vec<crate::CapInfo>,
    /// `method: "layer"`: `"base"` (what no colour layer took) or `"color"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    /// `method: "layer"`: separate solids of this part (the islands of its colour).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solids: Option<usize>,
    /// `method: "layer"`: thinnest spot in mm (2 % of the surface have less material behind them).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_thickness_mm: Option<f64>,
    /// `method: "layer"`: surface in mm² with less than `minWallMm` of material behind it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thin_area_mm2: Option<f64>,
    /// `method: "layer"`: part of `thin_area_mm2` where the model itself is thinner than
    /// `minWallMm` (a thin edge or bar of the model, not a result of the cut).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_thin_area_mm2: Option<f64>,
    /// Name of the object the part comes from, as the project names it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub object_name: Option<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSplitResult {
    pub run_id: String,
    pub parts: Vec<ColorPartInfo>,
    pub cuts: Vec<ColorCutInfo>,
    pub warnings: Vec<String>,
    /// Optional context for warning codes; old clients can still read `warnings`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warning_details: Vec<ColorSplitWarning>,
    /// `method: "layer"`: small solids that were given to a neighbour instead of becoming parts.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub merged_small: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pegs_placed: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pegs_islands_without: Option<usize>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub peg_diagnostics: Vec<PegDiagnostic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rebates_placed: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ribs_placed: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ribs_islands_without: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub added_volume: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed_volume: Option<f64>,

    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connection_by_island: Vec<IslandConnection>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandConnection {
    pub object_id: u32,
    pub color: u32,
    pub island: usize,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Which conservative access gate failed: `a` (approach) or `b` (withdrawal).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub access_check: Option<String>,
}
/// One unpinned connected colour solid, indexed within its object and colour.
/// Counts represent rejected patches/grid sites. Measurements are explanatory centre
/// samples; absence means unavailable (not zero). Normal deviation is within the patch.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PegDiagnostic {
    pub object_id: u32,
    pub color: u32,
    pub island: usize,
    pub reason: String,
    pub rejection_counts: std::collections::BTreeMap<String, usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_thickness_mm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal_deviation_deg: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSplitWarning {
    pub code: String,
    pub object_id: u32,
    pub reason: String,
}
fn is_zero(n: &usize) -> bool {
    *n == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ribs_wire_defaults_and_aliases() {
        let parse = |extra: serde_json::Value| {
            let mut value = serde_json::json!({"input":"a", "outputDir":"b", "connection":"ribs"});
            value
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            serde_json::from_value::<ColorSplitArgs>(value).unwrap()
        };
        let args = parse(serde_json::json!({}));
        assert_eq!(args.layer_connection(), LayerConnection::Ribs);
        assert_eq!(
            (
                args.rib_count,
                args.rib_spacing_mm,
                args.rib_width_mm,
                args.rib_thickness_mm,
                args.rib_reach_mm,
                args.rib_clearance_mm
            ),
            (4, 15.0, 1.0, 1.0, 10.0, 0.15)
        );
        for value in [
            serde_json::json!({"rib_count":2,"rib_reach_mm":5.0}),
            serde_json::json!({"ribCount":2,"ribReachMm":5.0}),
        ] {
            let args = parse(value);
            assert_eq!((args.rib_count, args.rib_reach_mm), (2, 5.0));
        }
    }
    #[test]
    fn connection_defaults_aliases_and_explicit_override() {
        let parse = |extra: serde_json::Value| {
            let mut value = serde_json::json!({"input":"a.3mf", "outputDir":"out"});
            value
                .as_object_mut()
                .unwrap()
                .extend(extra.as_object().unwrap().clone());
            serde_json::from_value::<ColorSplitArgs>(value).unwrap()
        };
        let legacy = parse(serde_json::json!({}));
        assert_eq!(legacy.layer_connection(), LayerConnection::None);
        assert_eq!(
            parse(serde_json::json!({"pegs":true})).layer_connection(),
            LayerConnection::Pegs
        );
        assert_eq!(
            parse(serde_json::json!({"pegs":true,"connection":"none"})).layer_connection(),
            LayerConnection::None
        );
        let rebate = parse(
            serde_json::json!({"connection":"rebate", "lip_mm":0.6, "rebate_width_mm":1.0, "rebate_clearance_mm":0.2}),
        );
        assert_eq!(
            (
                rebate.lip_mm,
                rebate.rebate_width_mm,
                rebate.rebate_clearance_mm
            ),
            (0.6, 1.0, 0.2)
        );
        assert_eq!(
            (
                legacy.lip_mm,
                legacy.rebate_width_mm,
                legacy.rebate_clearance_mm
            ),
            (0.8, 1.2, 0.1)
        );
        assert!(serde_json::from_value::<ColorSplitArgs>(
            serde_json::json!({"input":"a","outputDir":"b","connection":"unknown"})
        )
        .is_err());
        let old: ColorSplitResult = serde_json::from_value(
            serde_json::json!({"runId":"r","parts":[],"cuts":[],"warnings":[]}),
        )
        .unwrap();
        assert_eq!(old.rebates_placed, None);
        assert!(old.connection_by_island.is_empty());
    }

    #[test]
    fn peg_diagnostics_roundtrip_and_old_results_stay_readable() {
        let old: ColorSplitResult = serde_json::from_value(serde_json::json!({
            "runId":"r", "parts":[], "cuts":[], "warnings":[]
        }))
        .unwrap();
        assert!(old.peg_diagnostics.is_empty());
        assert!(serde_json::to_value(old)
            .unwrap()
            .get("pegDiagnostics")
            .is_none());
        let value = serde_json::json!({"objectId":4,"color":3,"island":0,
            "reason":"base_too_thin", "rejectionCounts":{"base_too_thin":3},
            "position":[1.0,2.0,3.0], "baseThicknessMm":0.0,"normalDeviationDeg":0.0});
        let d: PegDiagnostic = serde_json::from_value(value.clone()).unwrap();
        assert_eq!(serde_json::to_value(d).unwrap(), value);
        let unavailable: PegDiagnostic = serde_json::from_value(serde_json::json!({
            "objectId":4,"color":3,"island":1,"reason":"no_floor","rejectionCounts":{"no_floor":1}
        }))
        .unwrap();
        assert!(unavailable.base_thickness_mm.is_none());
    }

    #[test]
    fn peg_defaults_and_both_wire_spellings() {
        let default: ColorSplitArgs =
            serde_json::from_value(serde_json::json!({"input":"in", "outputDir":"out"})).unwrap();
        assert!(!default.pegs);
        assert_eq!(
            (
                default.peg_diameter_mm,
                default.peg_length_mm,
                default.peg_clearance_mm,
                default.peg_spacing_mm
            ),
            (3.0, 2.0, 0.15, 15.0)
        );
        for fields in [
            serde_json::json!({"pegDiameterMm":4.0,"pegLengthMm":3.0,"pegClearanceMm":0.0,"pegSpacingMm":12.0}),
            serde_json::json!({"peg_diameter_mm":4.0,"peg_length_mm":3.0,"peg_clearance_mm":0.0,"peg_spacing_mm":12.0}),
        ] {
            let mut value = serde_json::json!({"input":"in", "outputDir":"out", "pegs":true});
            value
                .as_object_mut()
                .unwrap()
                .extend(fields.as_object().unwrap().clone());
            let args: ColorSplitArgs = serde_json::from_value(value).unwrap();
            assert!(args.pegs);
            assert_eq!(
                (
                    args.peg_diameter_mm,
                    args.peg_length_mm,
                    args.peg_clearance_mm,
                    args.peg_spacing_mm
                ),
                (4.0, 3.0, 0.0, 12.0)
            );
        }
    }

    #[test]
    fn defaults_and_object_scoped_selection_roundtrip() {
        let a: ColorSplitArgs =
            serde_json::from_str(r#"{"input":"/in.3mf","outputDir":"/out"}"#).unwrap();
        assert_eq!(a.method, "patch");
        assert_eq!(a.inlay_depth_mm, 0.8);
        assert_eq!(a.lateral_clearance_mm, 0.0);
        assert_eq!(a.depth_clearance_mm, 0.0);
        assert!(a.merge_inverted);
        assert!(matches!(a.selection, ColorSelection::All));
        let a: ColorSplitArgs = serde_json::from_str(r#"{"input":"/in.3mf","output_dir":"/out","inlay_depth_mm":1.2,"merge_inverted":false,"selection":{"kind":"islands","islands":[{"objectId":7,"islandId":2}]}}"#).unwrap();
        assert!(!a.merge_inverted);
        let b: ColorSplitArgs = serde_json::from_value(serde_json::to_value(&a).unwrap()).unwrap();
        assert_eq!(b.inlay_depth_mm, 1.2);
        assert!(
            matches!(b.selection, ColorSelection::Islands { islands } if islands == vec![IslandRef { object_id: 7, island_id: 2 }])
        );
    }

    #[test]
    fn layer_clearance_is_additive_and_accepts_both_spellings() {
        for fields in [
            r#""lateralClearanceMm":0.1,"depthClearanceMm":0.2"#,
            r#""lateral_clearance_mm":0.1,"depth_clearance_mm":0.2"#,
        ] {
            let a: ColorSplitArgs = serde_json::from_str(&format!(
                r#"{{"input":"/in.3mf","outputDir":"/out","method":"layer",{fields}}}"#
            ))
            .unwrap();
            let value = serde_json::to_value(&a).unwrap();
            assert_eq!(value["lateralClearanceMm"], 0.1);
            assert_eq!(value["depthClearanceMm"], 0.2);
        }
    }
}
