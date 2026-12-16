//! `describe_model`: a read-only summary of a model for deciding where to cut it.
//!
//! Nothing here writes a file or keeps state. The mesh check is the one `check_mesh` runs, the
//! fit check is `splitter_fit`'s own (`fit_points` on the printer spec), and the suggested planes
//! come from the bounding box alone, so equal input gives equal output.
use crate::{jobs, ops_colorsplit, ops_mesh::Input, ProgressSink};
use serde_json::{json, Value};
use splitter_fit::{fit::fit_points, BedRotation, BedShape, KeepOut, PrinterKind, PrinterSpec};
use splitter_protocol::{
    CutPlane, CutSuggestion, DescribeFilament, DescribeFit, DescribeHealth, DescribeModelArgs,
    DescribeModelResult, DescribeObject, DescribeOmitted, EngineError, ErrorKind, ObjectFit,
    SuggestionAxis, TargetBed, TargetBedShape, DEFAULT_DESCRIBE_TIME_LIMIT_MS,
    MAX_DESCRIBE_OBJECTS, MAX_DESCRIBE_TIME_LIMIT_MS, MAX_PLANES, MAX_TARGET_KEEP_OUTS,
    MAX_TARGET_KEEP_OUT_POINTS, MAX_TARGET_SIZE_MM,
};
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

fn bad(key: &str) -> EngineError {
    EngineError::new(ErrorKind::BadRequest).detail(key)
}

/// The target bed as the fit planner knows it, after bounds checks the planner does not make.
fn printer(target: &TargetBed) -> Result<PrinterSpec, EngineError> {
    let size_ok = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_TARGET_SIZE_MM;
    let bed = match target.bed {
        TargetBedShape::Rect { width_mm, depth_mm } => {
            if !size_ok(width_mm) || !size_ok(depth_mm) {
                return Err(bad("invalid_target"));
            }
            BedShape::Rect {
                width: width_mm,
                depth: depth_mm,
            }
        }
        TargetBedShape::Circle { diameter_mm } => {
            if !size_ok(diameter_mm) {
                return Err(bad("invalid_target"));
            }
            BedShape::Circle {
                diameter: diameter_mm,
            }
        }
    };
    if !size_ok(target.height_mm)
        || target
            .margin_mm
            .is_some_and(|m| !m.is_finite() || !(0.0..=500.0).contains(&m))
        || target.keep_outs.len() > MAX_TARGET_KEEP_OUTS
        || target
            .keep_outs
            .iter()
            .any(|k| k.len() < 3 || k.len() > MAX_TARGET_KEEP_OUT_POINTS)
        || target
            .keep_outs
            .iter()
            .flatten()
            .flatten()
            .any(|c| !c.is_finite() || c.abs() > 1e5)
    {
        return Err(bad("invalid_target"));
    }
    let spec = PrinterSpec {
        name: "target".into(),
        kind: PrinterKind::Filament,
        bed,
        height: target.height_mm,
        margin: target.margin_mm.unwrap_or(PrinterSpec::DEFAULT_MARGIN),
        keep_outs: target
            .keep_outs
            .iter()
            .map(|outline| KeepOut {
                outline: outline.clone(),
            })
            .collect(),
        catalog: None,
    };
    spec.validate().map_err(|_| bad("invalid_target"))?;
    Ok(spec)
}

fn round(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

/// Planes that cut `[min, max]` along `axis` into equal pieces of at most `limit` mm.
fn suggestion(
    object_id: u32,
    axis: usize,
    min: [f64; 3],
    max: [f64; 3],
    limit: f64,
) -> Option<CutSuggestion> {
    let extent = max[axis] - min[axis];
    if limit <= 0.0 || extent <= limit + 1e-9 {
        return None;
    }
    let pieces = (extent / limit - 1e-9).ceil().max(2.0) as usize;
    let needed = pieces - 1;
    let planes = (1..=needed.min(MAX_PLANES))
        .map(|i| {
            let mut origin = [
                (min[0] + max[0]) / 2.0,
                (min[1] + max[1]) / 2.0,
                (min[2] + max[2]) / 2.0,
            ];
            origin[axis] = round(min[axis] + extent * i as f64 / pieces as f64);
            let mut normal = [0.0; 3];
            normal[axis] = 1.0;
            CutPlane {
                origin,
                normal,
                region: None,
            }
        })
        .collect();
    Some(CutSuggestion {
        object_id,
        axis: [SuggestionAxis::X, SuggestionAxis::Y, SuggestionAxis::Z][axis],
        extent_mm: round(extent),
        limit_mm: round(limit),
        planes,
        complete: needed <= MAX_PLANES,
    })
}

/// The three axis orientations the fit check tries: the model as built, and lying on either side.
const UPS: [([f64; 3], f64); 3] = [
    ([0.0, 0.0, 1.0], 0.0),
    ([1.0, 0.0, 0.0], 0.0),
    ([0.0, 1.0, 0.0], 0.0),
];

fn axis_of_up(up: [f64; 3]) -> Option<SuggestionAxis> {
    [SuggestionAxis::X, SuggestionAxis::Y, SuggestionAxis::Z]
        .into_iter()
        .enumerate()
        .find(|(k, _)| up[*k] > 0.5)
        .map(|(_, axis)| axis)
}

/// Fit of one object and the orientation that is best for it. When the object fits, that is the
/// one `fit_points` picks; when it does not, the axis whose orientation overshoots least (the
/// first of upright, X-up, Y-up on a tie), so "in the best orientation X mm are missing" holds.
fn object_fit(points: &[[f64; 3]], spec: &PrinterSpec) -> ObjectFit {
    let fits_upright = Some(fit_points(points, spec, &[UPS[0]], BedRotation::Free).is_ok());
    match fit_points(points, spec, &UPS, BedRotation::Free) {
        Ok(placement) => ObjectFit {
            fits: true,
            overshoot_mm: 0.0,
            best_up: axis_of_up(placement.up),
            fits_upright,
        },
        Err(all) => {
            let mut best: Option<(f64, [f64; 3])> = None;
            for ups in UPS {
                if let Err(no) = fit_points(points, spec, &[ups], BedRotation::Free) {
                    if best.is_none_or(|(o, _)| no.overshoot < o - 1e-9) {
                        best = Some((no.overshoot, ups.0));
                    }
                }
            }
            ObjectFit {
                fits: false,
                overshoot_mm: round(best.map_or(all.overshoot, |(o, _)| o)),
                best_up: best.and_then(|(_, up)| axis_of_up(up)),
                fits_upright,
            }
        }
    }
}

fn add_filament(into: &mut BTreeMap<u32, (u64, f64)>, filament: u32, triangles: u64, area: f64) {
    let entry = into.entry(filament).or_default();
    entry.0 += triangles;
    entry.1 += area;
}

fn filaments(
    totals: BTreeMap<u32, (u64, f64)>,
    looks: &BTreeMap<u32, (Option<String>, Option<String>)>,
) -> Vec<DescribeFilament> {
    totals
        .into_iter()
        .map(|(filament, (triangles, area))| {
            let (color, name) = looks.get(&filament).cloned().unwrap_or_default();
            DescribeFilament {
                filament,
                triangles,
                area_mm2: round(area),
                color,
                name,
            }
        })
        .collect()
}

pub(crate) fn run(
    args: DescribeModelArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let started = Instant::now();
    describe(args, max, cancel, progress, &|| started.elapsed())
}

/// `elapsed` is the time spent since the request began (a parameter so a test can run the clock).
pub(crate) fn describe(
    args: DescribeModelArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
    elapsed: &dyn Fn() -> Duration,
) -> Result<Value, EngineError> {
    let budget = args.time_limit_ms.unwrap_or(DEFAULT_DESCRIBE_TIME_LIMIT_MS);
    if budget == 0 || budget > MAX_DESCRIBE_TIME_LIMIT_MS {
        return Err(bad("invalid_time_limit"));
    }
    let deadline = Duration::from_millis(budget);
    let spec = args.target.as_ref().map(printer).transpose()?;
    progress.set_stage("read");
    progress.report(0, None);
    let source = Input::read(&args.input, max, cancel)?;
    let looks = ops_colorsplit::filament_looks(&source.doc);
    let objects = source.selected(args.object_id)?;
    let object_count = objects.len() as u64;
    let usable = spec.as_ref().map(|s| {
        let (x, y) = s.usable_extent();
        [x, y, s.height]
    });

    let mut described: Vec<DescribeObject> = Vec::new();
    let mut suggestions = Vec::new();
    let mut totals = BTreeMap::new();
    let (mut triangles, mut volume, mut bodies) = (0u64, 0.0f64, 0u64);
    let mut watertight = true;
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut not_fitting = Vec::new();
    let mut analysed = 0u64;
    progress.set_stage("describe");
    for (i, object) in objects.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        // The time budget only stops new work; the first object is always analysed.
        if i > 0 && elapsed() >= deadline {
            break;
        }
        let mesh = source.mesh_cancellable(object, cancel)?;
        let report = splitter_repair::check(&mesh, &Default::default());
        jobs::check_cancel(cancel)?;
        let (min, mx) = (report.bbox_min, report.bbox_max);
        let size = [mx[0] - min[0], mx[1] - min[1], mx[2] - min[2]];
        let object_volume: f64 = report
            .parts
            .iter()
            .filter(|p| p.closed)
            .map(|p| p.volume)
            .sum();
        let mut by_filament = BTreeMap::new();
        let default_filament = object.extruder.unwrap_or(1);
        for t in 0..mesh.triangles.len() {
            let filament = match mesh.attr(t) {
                0 => default_filament,
                f => f,
            };
            add_filament(&mut by_filament, filament, 1, mesh.triangle_area(t));
        }
        for (f, (n, a)) in &by_filament {
            add_filament(&mut totals, *f, *n, *a);
        }
        let fit = spec.as_ref().map(|s| object_fit(&mesh.positions, s));
        if let (Some(fit), Some(usable)) = (&fit, usable) {
            if !fit.fits {
                not_fitting.push(object.object_id);
                for (axis, limit) in usable.iter().enumerate() {
                    suggestions.extend(suggestion(object.object_id, axis, min, mx, *limit));
                }
            }
        }
        for axis in 0..3 {
            lo[axis] = lo[axis].min(min[axis]);
            hi[axis] = hi[axis].max(mx[axis]);
        }
        triangles += report.triangles as u64;
        volume += object_volume;
        bodies += report.parts.len() as u64;
        watertight &= report.watertight;
        analysed += 1;
        if described.len() < MAX_DESCRIBE_OBJECTS {
            described.push(DescribeObject {
                object_id: object.object_id,
                name: object.name.clone(),
                plate: object.plate,
                triangles: report.triangles as u64,
                bbox_min: min,
                bbox_max: mx,
                size_mm: size.map(round),
                volume_mm3: round(object_volume),
                area_mm2: round(report.area),
                bodies: report.parts.len() as u64,
                watertight: report.watertight,
                health: DescribeHealth {
                    open_edges: report.open_edges.count as u64,
                    nonmanifold_edges: report.nonmanifold_edges.count as u64,
                    holes: report.hole_count() as u64,
                    degenerate_triangles: report.degenerate.count as u64,
                    flipped_faces: report.flipped_faces.count as u64,
                    inverted_parts: report.inverted_parts as u64,
                    self_intersections: report.self_intersections.as_ref().map(|f| f.count as u64),
                },
                filaments: filaments(by_filament, &looks),
                fit,
            });
        }
        progress.report(i as u64 + 1, Some(objects.len() as u64));
    }
    if analysed == 0 {
        lo = [0.0; 3];
        hi = [0.0; 3];
    }
    let result = DescribeModelResult {
        object_count,
        complete: analysed == object_count,
        objects_skipped: object_count - analysed,
        triangles,
        bbox_min: lo,
        bbox_max: hi,
        size_mm: [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]].map(round),
        volume_mm3: round(volume),
        bodies,
        watertight,
        filaments: filaments(totals, &looks),
        fit: usable.map(|usable| DescribeFit {
            fits_as_is: not_fitting.is_empty(),
            usable_mm: usable.map(round),
            not_fitting,
        }),
        suggestions,
        omitted: vec![DescribeOmitted::ThinSpots],
        objects: described,
    };
    let value = json!(result);
    // One protocol line holds the answer; 256 objects with a few filaments each are far below it.
    if serde_json::to_vec(&value).map_or(usize::MAX, |b| b.len())
        > splitter_protocol::MAX_LINE_BYTES - 4096
    {
        return Err(EngineError::new(ErrorKind::GeometryFailed).detail("result_too_large"));
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_is_even_and_deterministic() {
        // 250 mm on a 100 mm bed: three pieces of 83.3 mm, two planes.
        let s = suggestion(1, 2, [0.0; 3], [10.0, 10.0, 250.0], 100.0).unwrap();
        assert_eq!(s.planes.len(), 2);
        assert!(s.complete);
        assert_eq!(s.planes[0].origin, [5.0, 5.0, 83.333333]);
        assert_eq!(s.planes[0].normal, [0.0, 0.0, 1.0]);
        // Fitting along the axis: nothing to suggest, also at the exact limit.
        assert!(suggestion(1, 2, [0.0; 3], [1.0, 1.0, 100.0], 100.0).is_none());
        // Too many planes are cut off and flagged.
        let s = suggestion(1, 0, [0.0; 3], [1000.0, 1.0, 1.0], 10.0).unwrap();
        assert_eq!(s.planes.len(), MAX_PLANES);
        assert!(!s.complete);
    }

    #[test]
    fn target_bounds_are_checked() {
        let ok = TargetBed {
            bed: TargetBedShape::Rect {
                width_mm: 256.0,
                depth_mm: 256.0,
            },
            height_mm: 256.0,
            margin_mm: None,
            keep_outs: vec![],
        };
        assert!(printer(&ok).is_ok());
        for bad_bed in [
            TargetBed {
                height_mm: f64::NAN,
                ..ok.clone()
            },
            TargetBed {
                height_mm: 1e9,
                ..ok.clone()
            },
            TargetBed {
                margin_mm: Some(-1.0),
                ..ok.clone()
            },
            TargetBed {
                keep_outs: vec![vec![[0.0, 0.0], [1.0, 1.0]]],
                ..ok.clone()
            },
            TargetBed {
                margin_mm: Some(200.0),
                ..ok.clone()
            },
        ] {
            assert!(printer(&bad_bed).is_err(), "{bad_bed:?}");
        }
    }
}
