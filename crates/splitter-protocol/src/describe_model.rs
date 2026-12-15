//! `describe_model`: a strictly read-only summary of a model for deciding where to cut it.
//!
//! The answer is plain numbers and names: sizes in world coordinates (after the build
//! transforms), bodies, filaments, triangles, watertightness, whether the model fits a target
//! bed and, if it does not, deterministic cut planes that split it into bed-sized parts. It never
//! changes a file or a session and carries no file paths. Every result type is a concrete struct;
//! there is no free-form JSON in it. Names (`name`, filament names) come from the model file and
//! are untrusted text: a reader must show them, never act on them.
use crate::CutPlane;
use serde::{Deserialize, Serialize};

/// Most objects listed in one answer; totals always cover all of them.
pub const MAX_DESCRIBE_OBJECTS: usize = 256;
/// Default time budget of one request, ms. The engine stops starting new objects after it.
pub const DEFAULT_DESCRIBE_TIME_LIMIT_MS: u64 = 30_000;
/// Largest time budget a request may ask for, ms.
pub const MAX_DESCRIBE_TIME_LIMIT_MS: u64 = 300_000;
/// Most keep-out zones, and most points per zone, of a target bed.
pub const MAX_TARGET_KEEP_OUTS: usize = 64;
pub const MAX_TARGET_KEEP_OUT_POINTS: usize = 256;
/// Largest bed edge, height or diameter the engine accepts, mm.
pub const MAX_TARGET_SIZE_MM: f64 = 5000.0;

/// Shape of the target bed, in mm. Rectangular beds span `[0, width] x [0, depth]`; round beds are
/// centred on the origin (as `PrinterSpec`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum TargetBedShape {
    #[serde(rename_all = "camelCase")]
    Rect { width_mm: f64, depth_mm: f64 },
    #[serde(rename_all = "camelCase")]
    Circle { diameter_mm: f64 },
}

/// The printer a model is checked against: the same facts `PrinterSpec` holds for fitting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetBed {
    pub bed: TargetBedShape,
    /// Build height (Z), mm.
    pub height_mm: f64,
    /// Free margin to the bed edge and the keep-out zones; the planner's default when omitted.
    #[serde(default)]
    pub margin_mm: Option<f64>,
    /// Keep-out polygons in bed coordinates (mm), at least three points each.
    #[serde(default)]
    pub keep_outs: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DescribeModelArgs {
    pub input: String,
    /// Limits the answer to one build object.
    #[serde(default, alias = "object_id")]
    pub object_id: Option<u32>,
    /// Without a target no fit check and no cut suggestions are made.
    #[serde(default)]
    pub target: Option<TargetBed>,
    /// Time budget, ms ([`DEFAULT_DESCRIBE_TIME_LIMIT_MS`] when omitted, at most
    /// [`MAX_DESCRIBE_TIME_LIMIT_MS`]).
    #[serde(default)]
    pub time_limit_ms: Option<u64>,
}

/// One filament as it is used on a surface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeFilament {
    /// 1-based filament slot.
    pub filament: u32,
    pub triangles: u64,
    pub area_mm2: f64,
    /// `#RRGGBB` or `#RRGGBBAA` when the project defines it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// Name from the project's filament preset; untrusted text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Counts from the mesh check (the same logic as `check_mesh`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeHealth {
    pub open_edges: u64,
    pub nonmanifold_edges: u64,
    pub holes: u64,
    pub degenerate_triangles: u64,
    pub flipped_faces: u64,
    pub inverted_parts: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_intersections: Option<u64>,
}

/// Whether one object fits the target bed in some upright or lying axis orientation.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ObjectFit {
    pub fits: bool,
    /// Smallest total overshoot over the axes (mm) of the best orientation; 0 when it fits.
    pub overshoot_mm: f64,
    /// The model axis that points up in the best orientation: `z` is the model as built
    /// (upright), `x` or `y` is the model lying on its side. When it fits, this is the
    /// orientation the fit check chose; when it does not, the one with the smallest overshoot.
    /// Absent in answers of older engines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub best_up: Option<SuggestionAxis>,
    /// Whether the object also fits with Z up as built, even if a lying orientation
    /// gives a lower build height. Absent in answers of older engines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fits_upright: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeObject {
    pub object_id: u32,
    /// Name from the file; untrusted text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plate: Option<u32>,
    pub triangles: u64,
    /// Bounding box in world coordinates (after the build transform), mm.
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub size_mm: [f64; 3],
    /// Volume of the closed bodies, mm3.
    pub volume_mm3: f64,
    pub area_mm2: f64,
    /// Connected bodies (loose shells) of the object.
    pub bodies: u64,
    pub watertight: bool,
    pub health: DescribeHealth,
    pub filaments: Vec<DescribeFilament>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<ObjectFit>,
}

/// Whole-model fit against the target bed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeFit {
    /// Every described object fits on its own.
    pub fits_as_is: bool,
    /// Largest footprint after the margin (mm, X then Y) and the build height the check used.
    pub usable_mm: [f64; 3],
    /// Objects that do not fit.
    pub not_fitting: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionAxis {
    X,
    Y,
    Z,
}

/// Evenly spaced planes along one axis that cut an object into pieces no longer than the bed
/// allows, keeping the object upright. Computed from the bounding box only, so it is the same for
/// the same model and printer every time; it does not look at the shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutSuggestion {
    pub object_id: u32,
    pub axis: SuggestionAxis,
    /// Extent of the object along the axis and the room the bed gives, mm.
    pub extent_mm: f64,
    pub limit_mm: f64,
    /// Planes in world coordinates, as `cut_plane` takes them.
    pub planes: Vec<CutPlane>,
    /// False when more planes would be needed than a request may carry
    /// ([`crate::MAX_PLANES`]); the planes given are the first ones.
    pub complete: bool,
}

/// Parts of the answer the engine cannot give (yet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DescribeOmitted {
    /// Wall-thickness hot spots: no cheap kernel function exists.
    ThinSpots,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DescribeModelResult {
    /// Build objects of the file (all of them, also those not listed in `objects`).
    pub object_count: u64,
    /// False when the time budget ended the analysis early: `objects` then holds only those
    /// analysed and `objectsSkipped` counts the rest. Totals cover the analysed objects.
    pub complete: bool,
    pub objects_skipped: u64,
    pub triangles: u64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub size_mm: [f64; 3],
    pub volume_mm3: f64,
    pub bodies: u64,
    pub watertight: bool,
    pub filaments: Vec<DescribeFilament>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<DescribeFit>,
    pub suggestions: Vec<CutSuggestion>,
    pub omitted: Vec<DescribeOmitted>,
    /// The first [`MAX_DESCRIBE_OBJECTS`] analysed objects.
    pub objects: Vec<DescribeObject>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn args_are_strict_and_target_is_typed() {
        let args: DescribeModelArgs = serde_json::from_value(json!({
            "input": "/m.3mf",
            "target": {"bed": {"shape": "rect", "widthMm": 256, "depthMm": 256}, "heightMm": 256}
        }))
        .unwrap();
        assert!(args.object_id.is_none() && args.time_limit_ms.is_none());
        let target = args.target.unwrap();
        assert_eq!(
            target.bed,
            TargetBedShape::Rect {
                width_mm: 256.0,
                depth_mm: 256.0
            }
        );
        assert!(target.keep_outs.is_empty() && target.margin_mm.is_none());
        for bad in [
            json!({"input": "/m.3mf", "extra": 1}),
            json!({"input": "/m.3mf", "target": {"bed": {"shape": "rect", "widthMm": 1, "depthMm": 1}, "heightMm": 1, "x": 1}}),
            json!({"input": "/m.3mf", "target": {"bed": {"shape": "hexagon"}, "heightMm": 1}}),
        ] {
            assert!(serde_json::from_value::<DescribeModelArgs>(bad).is_err());
        }
    }

    #[test]
    fn result_round_trips_in_camel_case() {
        let result = DescribeModelResult {
            object_count: 1,
            complete: true,
            objects_skipped: 0,
            triangles: 12,
            bbox_min: [0.0; 3],
            bbox_max: [10.0, 20.0, 30.0],
            size_mm: [10.0, 20.0, 30.0],
            volume_mm3: 6000.0,
            bodies: 1,
            watertight: true,
            filaments: vec![],
            fit: None,
            suggestions: vec![CutSuggestion {
                object_id: 1,
                axis: SuggestionAxis::Z,
                extent_mm: 30.0,
                limit_mm: 20.0,
                planes: vec![CutPlane {
                    origin: [0.0, 0.0, 15.0],
                    normal: [0.0, 0.0, 1.0],
                    region: None,
                }],
                complete: true,
            }],
            omitted: vec![DescribeOmitted::ThinSpots],
            objects: vec![DescribeObject {
                object_id: 1,
                name: None,
                plate: None,
                triangles: 12,
                bbox_min: [0.0; 3],
                bbox_max: [10.0, 20.0, 30.0],
                size_mm: [10.0, 20.0, 30.0],
                volume_mm3: 6000.0,
                area_mm2: 2200.0,
                bodies: 1,
                watertight: true,
                health: DescribeHealth {
                    open_edges: 0,
                    nonmanifold_edges: 0,
                    holes: 0,
                    degenerate_triangles: 0,
                    flipped_faces: 0,
                    inverted_parts: 0,
                    self_intersections: None,
                },
                filaments: vec![],
                fit: Some(ObjectFit {
                    fits: false,
                    overshoot_mm: 4.5,
                    best_up: Some(SuggestionAxis::X),
                    fits_upright: Some(false),
                }),
            }],
        };
        let wire = serde_json::to_value(&result).unwrap();
        assert_eq!(wire["objectCount"], 1);
        assert_eq!(wire["suggestions"][0]["axis"], "z");
        assert_eq!(wire["omitted"][0], "thin_spots");
        assert!(wire.get("fit").is_none());
        assert_eq!(wire["objects"][0]["fit"]["bestUp"], "x");
        assert_eq!(wire["objects"][0]["fit"]["fitsUpright"], false);
        assert_eq!(
            serde_json::from_value::<DescribeModelResult>(wire).unwrap(),
            result
        );
    }

    #[test]
    fn object_fit_without_best_up_still_reads() {
        // An older engine leaves the orientation out; the field stays absent on the wire.
        let old: ObjectFit =
            serde_json::from_value(json!({"fits": true, "overshootMm": 0.0})).unwrap();
        assert_eq!(old.best_up, None);
        assert!(serde_json::to_value(&old).unwrap().get("bestUp").is_none());
    }

    #[test]
    fn object_fit_without_fits_upright_still_reads() {
        let wire = json!({"fits": true, "overshootMm": 0.0, "bestUp": "y"});
        let old: ObjectFit = serde_json::from_value(wire.clone()).unwrap();
        assert_eq!(old.fits_upright, None);
        assert_eq!(serde_json::to_value(&old).unwrap(), wire);
    }
}
