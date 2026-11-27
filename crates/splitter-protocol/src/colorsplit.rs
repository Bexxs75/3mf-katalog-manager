//! Colour operations use object-scoped island IDs from `analyze_colors`.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AnalyzeColorsArgs {
    pub input: String,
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
}
fn patch() -> String {
    "patch".into()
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
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ColorSplitResult {
    pub run_id: String,
    pub parts: Vec<ColorPartInfo>,
    pub cuts: Vec<ColorCutInfo>,
    pub warnings: Vec<String>,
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
}
