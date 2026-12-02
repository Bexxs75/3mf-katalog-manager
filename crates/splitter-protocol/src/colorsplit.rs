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
    2.0
}
fn key_clearance() -> f64 {
    0.15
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
