use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaintSmoothMethod {
    #[default]
    Laplace,
    Taubin,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmoothPaintArgs {
    pub input: String,
    /// Absolute path to a new 3MF file. Existing files are never replaced.
    pub output: String,
    #[serde(default = "strength")]
    pub strength: f64,
    #[serde(default = "movement", alias = "max_move_mm")]
    pub max_move_mm: f64,
    #[serde(default)]
    pub method: PaintSmoothMethod,
}
fn strength() -> f64 {
    0.5
}
fn movement() -> f64 {
    0.8
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmoothObjectInfo {
    pub object_id: u32,
    pub triangles: usize,
    pub volume_mm3: f64,
    pub area_mm2: f64,
    pub boundary_before_mm: f64,
    pub boundary_after_mm: f64,
    pub max_color_area_error: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmoothPaintResult {
    pub run_id: String,
    pub file: String,
    pub objects: Vec<SmoothObjectInfo>,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn defaults_and_snake_case_control() {
        let a: SmoothPaintArgs =
            serde_json::from_str(r#"{"input":"/in.3mf","output":"/out.3mf"}"#).unwrap();
        assert_eq!(a.strength, 0.5);
        assert_eq!(a.max_move_mm, 0.8);
        assert!(matches!(a.method, PaintSmoothMethod::Laplace));
        let a: SmoothPaintArgs = serde_json::from_str(
            r#"{"input":"/in.3mf","output":"/out.3mf","max_move_mm":2,"method":"taubin"}"#,
        )
        .unwrap();
        assert_eq!(a.max_move_mm, 2.0);
        assert!(matches!(a.method, PaintSmoothMethod::Taubin));
    }
}
