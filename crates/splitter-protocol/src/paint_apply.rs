use serde::{Deserialize, Serialize};

/// One paint stroke, replayed in order by the engine. Coordinates are mm in world space.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "mode",
    rename_all = "snake_case",
    rename_all_fields = "camelCase"
)]
pub enum PaintStroke {
    Brush {
        color: u32,
        radius_mm: f64,
        path: Vec<[f64; 3]>,
        #[serde(default)]
        normal: Option<[f64; 3]>,
    },
    Bucket {
        color: u32,
        seed: [f64; 3],
        #[serde(default)]
        normal: Option<[f64; 3]>,
    },
    Smart {
        color: u32,
        seed: [f64; 3],
        #[serde(default)]
        normal: Option<[f64; 3]>,
        max_edge_angle_deg: f64,
    },
    HeightRange {
        color: u32,
        z_min_mm: f64,
        z_max_mm: f64,
    },
}

/// Colour of one filament slot (1-based), `#RRGGBB`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintFilament {
    pub filament: u32,
    pub color: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintApplyArgs {
    pub input: String,
    /// Absolute path to a new 3MF file. Existing files are never replaced.
    pub output: String,
    pub strokes: Vec<PaintStroke>,
    #[serde(default)]
    pub filaments: Vec<PaintFilament>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintAreaInfo {
    pub filament: u32,
    pub area_mm2: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintObjectInfo {
    pub object_id: u32,
    pub triangles: usize,
    pub filaments: Vec<PaintAreaInfo>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaintApplyResult {
    pub run_id: String,
    pub file: String,
    pub objects: Vec<PaintObjectInfo>,
    /// Filament slots of the written file.
    pub filaments: Vec<PaintFilament>,
    pub warnings: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_use_camel_case_fields_and_mode_tag() {
        let a: PaintApplyArgs = serde_json::from_str(
            r##"{"input":"/in.3mf","output":"/out.3mf","strokes":[
            {"mode":"brush","color":2,"radiusMm":1.5,"path":[[0,0,1]],"normal":[0,0,1]},
            {"mode":"bucket","color":3,"seed":[1,2,3]},
            {"mode":"smart","color":3,"seed":[1,2,3],"maxEdgeAngleDeg":10},
            {"mode":"height_range","color":4,"zMinMm":1,"zMaxMm":2}],
            "filaments":[{"filament":3,"color":"#1E88E5"}]}"##,
        )
        .unwrap();
        assert_eq!(a.strokes.len(), 4);
        assert!(matches!(
            a.strokes[0],
            PaintStroke::Brush { radius_mm, normal: Some(_), .. } if radius_mm == 1.5
        ));
        assert!(matches!(
            a.strokes[1],
            PaintStroke::Bucket { normal: None, .. }
        ));
        assert!(matches!(
            a.strokes[2],
            PaintStroke::Smart { max_edge_angle_deg, .. } if max_edge_angle_deg == 10.0
        ));
        assert!(matches!(
            a.strokes[3],
            PaintStroke::HeightRange { z_min_mm, z_max_mm, .. } if z_min_mm == 1.0 && z_max_mm == 2.0
        ));
        assert_eq!(a.filaments[0].filament, 3);
        let back = serde_json::to_value(&a.strokes[3]).unwrap();
        assert_eq!(back["mode"], "height_range");
        assert_eq!(back["zMaxMm"], 2.0);
    }

    #[test]
    fn filaments_default_to_empty_and_result_is_camel_case() {
        let a: PaintApplyArgs =
            serde_json::from_str(r#"{"input":"/i.3mf","output":"/o.3mf","strokes":[]}"#).unwrap();
        assert!(a.filaments.is_empty());
        let r = PaintApplyResult {
            run_id: "x".into(),
            file: "o.3mf".into(),
            objects: vec![PaintObjectInfo {
                object_id: 1,
                triangles: 12,
                filaments: vec![PaintAreaInfo {
                    filament: 2,
                    area_mm2: 1.5,
                }],
            }],
            filaments: vec![],
            warnings: vec!["seed_missed".into()],
        };
        let v = serde_json::to_value(&r).unwrap();
        assert_eq!(v["runId"], "x");
        assert_eq!(v["objects"][0]["objectId"], 1);
        assert_eq!(v["objects"][0]["filaments"][0]["areaMm2"], 1.5);
    }
}
