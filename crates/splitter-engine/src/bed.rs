//! Laying parts on the print bed again after connectors changed them. Pegs and ridges must not
//! point into the bed, and a part that grew must still fit the printer.
use splitter_3mf::transform::Transform;
use splitter_fit::{BedShape, PrinterSpec};

type V3 = [f64; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The bed transform of a fit placement (`bed = rotation * p + translation`) as a row-vector 3MF
/// transform.
pub(crate) fn transform_of(p: &splitter_fit::Placement) -> Transform {
    let r = p.rotation;
    let t = p.translation;
    Transform([
        r[0][0], r[1][0], r[2][0], r[0][1], r[1][1], r[2][1], r[0][2], r[1][2], r[2][2], t[0],
        t[1], t[2],
    ])
}

/// The direction in model coordinates that points up once the part lies on the bed.
pub(crate) fn up_of(t: &Transform) -> V3 {
    [t.0[2], t.0[5], t.0[8]]
}

/// Whether a face with this outward normal may carry pegs or a ridge on a part laid with `up`.
/// A feature pointing below the horizon would hang into the bed or print without support.
pub(crate) fn may_protrude(normal: V3, up: V3) -> bool {
    dot(normal, up) >= -1e-6
}

/// A rigid transform (orthonormal, not mirroring) with finite values.
pub(crate) fn is_rigid(t: &Transform) -> bool {
    if t.0.iter().any(|v| !v.is_finite()) {
        return false;
    }
    let row = |i: usize| [t.0[i * 3], t.0[i * 3 + 1], t.0[i * 3 + 2]];
    (0..3).all(|i| {
        (0..3).all(|j| {
            let expected = if i == j { 1.0 } else { 0.0 };
            (dot(row(i), row(j)) - expected).abs() < 1e-6
        })
    }) && t.determinant() > 0.0
}

/// Whether the box `lo..hi` (bed coordinates) lies inside the printer's usable volume.
pub(crate) fn fits_box(lo: V3, hi: V3, printer: &PrinterSpec) -> bool {
    let eps = 1e-6;
    if lo[2].abs() > eps || hi[2] > printer.height + eps {
        return false;
    }
    let lo = [lo[0] - printer.margin, lo[1] - printer.margin];
    let hi = [hi[0] + printer.margin, hi[1] + printer.margin];
    let inside = match printer.bed {
        BedShape::Rect { width, depth } => {
            lo[0] >= -eps && lo[1] >= -eps && hi[0] <= width + eps && hi[1] <= depth + eps
        }
        BedShape::Circle { diameter } => [lo[0], hi[0]].iter().all(|x| {
            [lo[1], hi[1]]
                .iter()
                .all(|y| x * x + y * y <= diameter * diameter / 4.0 + eps)
        }),
    };
    inside
        && printer
            .keep_outs
            .iter()
            .all(|k| splitter_fit::printer::overlap_area(&k.outline, [lo, hi]) <= eps)
}

fn bounds(points: &[V3], t: &Transform) -> (V3, V3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &p in points {
        let q = t.apply(p);
        for k in 0..3 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    (lo, hi)
}

/// What a part carries after the connectors, for laying it on the bed.
pub(crate) struct Features<'a> {
    /// All points of the part in model coordinates (or its hull plus the feature tips).
    pub points: &'a [V3],
    /// Outward normals of the faces with pegs or a ridge.
    pub protruding: &'a [V3],
    /// Outward normals and areas of flat cut faces without such features: good faces to lie on.
    pub flat: &'a [(V3, f64)],
}

/// The bed transform for a part. `old` (its placement before the connectors) stays when it is
/// still allowed and the part still fits, if need be moved over the bed; otherwise the part is laid on a flat cut face (largest
/// first) or one of the six axis directions, as the fit planner does. `upright` keeps model Z up.
/// `None`: no allowed way fits the printer.
pub(crate) fn place(
    part: &Features<'_>,
    old: Option<&Transform>,
    printer: &PrinterSpec,
    upright: bool,
) -> Option<Transform> {
    if part.points.is_empty() {
        return None;
    }
    let allowed = |up: V3| part.protruding.iter().all(|&n| may_protrude(n, up));
    if let Some(old) = old {
        if allowed(up_of(old)) {
            let (lo, hi) = bounds(part.points, old);
            if fits_box(lo, hi, printer) {
                return Some(*old);
            }
            // Same orientation, only moved over the bed: grown parts (pegs sticking out
            // sideways) may no longer fit where they lay, but still fit elsewhere.
            if lo[2].abs() <= 1e-6 {
                if let Some(pos) = printer.place(hi[0] - lo[0], hi[1] - lo[1]) {
                    let mut moved = *old;
                    moved.0[9] += pos[0] - lo[0];
                    moved.0[10] += pos[1] - lo[1];
                    let (lo, hi) = bounds(part.points, &moved);
                    if fits_box(lo, hi, printer) {
                        return Some(moved);
                    }
                }
            }
        }
    }
    let mut ups: Vec<(V3, f64)> = Vec::new();
    if upright {
        ups.push((old.map_or([0.0, 0.0, 1.0], up_of), 0.0));
    } else {
        let mut flat = part.flat.to_vec();
        flat.sort_by(|a, b| b.1.total_cmp(&a.1));
        ups.extend(flat.iter().map(|(n, _)| ([-n[0], -n[1], -n[2]], 0.25)));
        if let Some(old) = old {
            ups.push((up_of(old), 0.0));
        }
        for k in 0..3 {
            for s in [1.0, -1.0] {
                let mut a = [0.0; 3];
                a[k] = s;
                ups.push((a, 0.0));
            }
        }
    }
    let mut candidates: Vec<(V3, f64)> = Vec::new();
    for (up, bonus) in ups {
        if allowed(up) && !candidates.iter().any(|c| dot(c.0, up) > 0.9999) {
            candidates.push((up, bonus));
        }
    }
    let placement = splitter_fit::fit::fit_points(
        part.points,
        printer,
        &candidates,
        splitter_fit::BedRotation::Free,
    )
    .ok()?;
    let t = transform_of(&placement);
    let (lo, hi) = bounds(part.points, &t);
    fits_box(lo, hi, printer).then_some(t)
}

/// Moves every placed part (points in model coordinates, transform onto the bed) in X/Y so
/// that their footprints on a plate keep `gap` (at least 1 mm) apart, on as few plates as
/// needed. Orientation and height stay. Returns each item's plate.
pub(crate) fn arrange(
    items: &mut [(&[V3], Transform)],
    printer: &PrinterSpec,
    gap: f64,
) -> Vec<usize> {
    let mut placements: Vec<splitter_fit::Placement> = items
        .iter()
        .map(|(points, t)| {
            let (lo, hi) = bounds(points, t);
            splitter_fit::Placement {
                up: up_of(t),
                rotation: [[0.0; 3]; 3],
                translation: [t.0[9], t.0[10], t.0[11]],
                bed_angle_deg: 0.0,
                position: [lo[0], lo[1]],
                footprint: [hi[0] - lo[0], hi[1] - lo[1]],
                height: hi[2] - lo[2],
                tilted: false,
                plate: 0,
            }
        })
        .collect();
    splitter_fit::arrange::arrange(&mut placements.iter_mut().collect::<Vec<_>>(), printer, gap);
    for ((_, t), p) in items.iter_mut().zip(&placements) {
        t.0[9] = p.translation[0];
        t.0[10] = p.translation[1];
    }
    placements.iter().map(|p| p.plate).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn printer() -> PrinterSpec {
        let mut p = PrinterSpec::rect("test", 100.0, 100.0, 100.0);
        p.margin = 0.0;
        p
    }

    fn cube(size: f64) -> Vec<V3> {
        let mut points = Vec::new();
        for x in [0.0, size] {
            for y in [0.0, size] {
                for z in [0.0, size] {
                    points.push([x, y, z]);
                }
            }
        }
        points
    }

    #[test]
    fn keeps_a_placement_that_still_fits_and_points_no_feature_down() {
        let points = cube(20.0);
        let old = Transform::translation([10.0, 10.0, 0.0]);
        let part = Features {
            points: &points,
            protruding: &[[0.0, 0.0, 1.0]],
            flat: &[],
        };
        assert_eq!(place(&part, Some(&old), &printer(), false), Some(old));
    }

    #[test]
    fn turns_a_part_whose_pegs_would_point_into_the_bed() {
        let mut points = cube(20.0);
        // A peg on the bottom face, sticking 5 mm out.
        points.push([10.0, 10.0, -5.0]);
        let old = Transform::translation([10.0, 10.0, 0.0]);
        let part = Features {
            points: &points,
            protruding: &[[0.0, 0.0, -1.0]],
            flat: &[([1.0, 0.0, 0.0], 400.0)],
        };
        let t = place(&part, Some(&old), &printer(), false).unwrap();
        assert!(is_rigid(&t));
        // Laid on the flat +X face, so model -X points up.
        let up = up_of(&t);
        assert!(up[0] < -0.999, "{up:?}");
        let (lo, hi) = bounds(&points, &t);
        assert!(lo[2].abs() < 1e-9 && fits_box(lo, hi, &printer()));
        // Upright parts may not turn: the peg points down whatever happens.
        assert!(place(&part, Some(&old), &printer(), true).is_none());
    }

    #[test]
    fn arranged_parts_and_dowels_keep_the_gap() {
        let a = cube(45.0);
        let b = cube(45.0);
        let dowel = cube(8.0);
        // All three at the same spot, as each was laid on its own.
        let mut items: Vec<(&[V3], Transform)> = vec![
            (&a, Transform::translation([0.0, 0.0, 0.0])),
            (&b, Transform::translation([0.0, 0.0, 0.0])),
            (&dowel, Transform::translation([0.0, 0.0, 0.0])),
        ];
        let plates = arrange(&mut items, &printer(), 0.0);
        assert_eq!(plates, vec![0, 0, 0]);
        let boxes: Vec<(V3, V3)> = items.iter().map(|(p, t)| bounds(p, t)).collect();
        for i in 0..boxes.len() {
            assert!(fits_box(boxes[i].0, boxes[i].1, &printer()));
            for j in i + 1..boxes.len() {
                let (a, b) = (boxes[i], boxes[j]);
                let apart =
                    (0..2).any(|k| a.0[k] >= b.1[k] + 1.0 - 1e-6 || b.0[k] >= a.1[k] + 1.0 - 1e-6);
                assert!(apart, "{i} {j}: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn moves_a_grown_part_over_the_bed_before_turning_it() {
        // A peg sticking out sideways past the bed edge where the part lay.
        let mut points = cube(20.0);
        points.push([26.0, 10.0, 10.0]);
        let old = Transform::translation([75.0, 10.0, 0.0]);
        let part = Features {
            points: &points,
            protruding: &[[1.0, 0.0, 0.0]],
            flat: &[([0.0, 0.0, -1.0], 400.0)],
        };
        let t = place(&part, Some(&old), &printer(), false).unwrap();
        assert_eq!(up_of(&t), up_of(&old));
        let (lo, hi) = bounds(&points, &t);
        assert!(fits_box(lo, hi, &printer()));
    }

    #[test]
    fn refuses_a_part_that_no_longer_fits() {
        let points = cube(99.0);
        let mut grown = points.clone();
        grown.push([50.0, 50.0, 104.0]);
        let part = Features {
            points: &grown,
            protruding: &[[0.0, 0.0, 1.0]],
            flat: &[],
        };
        // The peg on top makes it too tall; lying on a side the peg points sideways and the
        // part is too wide, so nothing fits.
        assert!(place(&part, Some(&Transform::default()), &printer(), false).is_none());
    }
}
