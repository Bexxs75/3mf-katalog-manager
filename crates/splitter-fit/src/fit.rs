//! Does a part fit on the bed, and where? Exact on the part's convex footprint.

use crate::geom::{apply, dot, mul, rot_z, rotation_between, Mat3, V3};
use crate::printer::PrinterSpec;
use serde::{Deserialize, Serialize};
use splitter_mesh::Mesh;

/// Rotation of a part about the vertical axis when it is laid on the bed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum BedRotation {
    /// Only 0 and 90 degrees.
    AxisOnly,
    /// Any angle in 1 degree steps (diagonal placement of long parts).
    #[default]
    Free,
}

/// Where and how a part sits on the bed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Placement {
    /// Direction in the frame the part was given in that points up when printed.
    pub up: V3,
    /// Part frame -> bed frame: `bed = rotation * p + translation`.
    pub rotation: Mat3,
    pub translation: V3,
    pub bed_angle_deg: f64,
    /// Minimum corner of the axis-aligned footprint on the bed, mm.
    pub position: [f64; 2],
    /// Footprint extents (x, y) on the bed, mm.
    pub footprint: [f64; 2],
    pub height: f64,
    /// The part does not lie flat on one of its large, stable faces: it only fits the printer
    /// tilted or standing on a small face. The interface points this out.
    #[serde(default)]
    pub tilted: bool,
    /// Build plate the part was arranged on (see [`crate::arrange`]), 0-based. Every plate uses
    /// the same bed coordinates.
    #[serde(default)]
    pub plate: usize,
}

/// Lower convex hull + upper hull (Andrew's monotone chain), CCW, no collinear points.
pub fn hull2d(mut p: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    p.sort_by(|a, b| {
        a[0].partial_cmp(&b[0])
            .unwrap()
            .then(a[1].partial_cmp(&b[1]).unwrap())
    });
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut h: Vec<[f64; 2]> = Vec::with_capacity(2 * p.len());
    for pass in 0..2 {
        let start = h.len();
        let iter: Box<dyn Iterator<Item = &[f64; 2]>> = if pass == 0 {
            Box::new(p.iter())
        } else {
            Box::new(p.iter().rev())
        };
        for &q in iter {
            while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
                h.pop();
            }
            h.push(q);
        }
        h.pop();
    }
    h
}

/// Bed angles to try, in preference order: the angles that align a hull edge with the bed X
/// axis, smallest bounding rectangle first — the minimum-area bounding rectangle is always
/// edge-aligned, so parts lie "straight" however the part was turned to lie on its face —
/// then 0/90 degrees and, for [`BedRotation::Free`], every whole degree.
fn angles(rot: BedRotation, hull: &[[f64; 2]]) -> Vec<f64> {
    let mut a = Vec::new();
    let n = hull.len();
    let mut edges: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let (p, q) = (hull[i], hull[(i + 1) % n]);
            let (dx, dy) = (q[0] - p[0], q[1] - p[1]);
            // Rotating by -atan2 makes the edge parallel to X; normalise to [0, 180).
            let ang = (-dy.atan2(dx).to_degrees()).rem_euclid(180.0);
            (dx.hypot(dy), ang)
        })
        .collect();
    edges.sort_by(|x, y| y.0.total_cmp(&x.0).then(x.1.total_cmp(&y.1)));
    let mut aligned: Vec<(f64, f64)> = edges
        .into_iter()
        .take(16)
        .map(|(_, ang)| (rect_area(hull, ang), ang))
        .collect();
    // Smallest rectangle first; equal areas keep the longer edge first (stable sort).
    aligned.sort_by(|x, y| x.0.total_cmp(&y.0));
    for (_, ang) in aligned {
        a.push(ang);
        a.push((ang + 90.0).rem_euclid(180.0));
    }
    a.push(0.0);
    a.push(90.0);
    if rot == BedRotation::Free {
        for k in 1..90 {
            a.push(k as f64);
            a.push(90.0 + k as f64);
        }
    }
    let mut out: Vec<f64> = Vec::with_capacity(a.len());
    for x in a {
        if !out.iter().any(|&y: &f64| (y - x).abs() < 1e-9) {
            out.push(x);
        }
    }
    out
}

/// Area of the axis-aligned bounding rectangle of `hull` turned by `deg` degrees, rounded to
/// 1e-6 mm² so that equal rectangles compare equal.
fn rect_area(hull: &[[f64; 2]], deg: f64) -> f64 {
    let (s, c) = deg.to_radians().sin_cos();
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for q in hull {
        let r = [c * q[0] - s * q[1], s * q[0] + c * q[1]];
        for k in 0..2 {
            lo[k] = lo[k].min(r[k]);
            hi[k] = hi[k].max(r[k]);
        }
    }
    (((hi[0] - lo[0]) * (hi[1] - lo[1])) * 1e6).round() / 1e6
}

/// Smallest total overshoot (mm, summed over axes) if the part does not fit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoFit {
    pub overshoot: f64,
}

/// Tries every up direction (with a bonus, e.g. for laying a cut face down) and, for each, the
/// bed angles in preference order; among fitting orientations the one with the lowest
/// `height / build_height - bonus` wins (ties: earlier in `ups`).
pub fn fit_points(
    points: &[V3],
    spec: &PrinterSpec,
    ups: &[(V3, f64)],
    rot: BedRotation,
) -> Result<Placement, NoFit> {
    let (ux, uy) = spec.usable_extent();
    let mut best = f64::INFINITY;
    let mut found: Option<(f64, Placement)> = None;
    for &(up, bonus) in ups {
        let r0 = rotation_between(up, [0.0, 0.0, 1.0]);
        let mut zmin = f64::INFINITY;
        let mut zmax = f64::NEG_INFINITY;
        let mut xy = Vec::with_capacity(points.len());
        for &p in points {
            let q = apply(&r0, p);
            zmin = zmin.min(q[2]);
            zmax = zmax.max(q[2]);
            xy.push([q[0], q[1]]);
        }
        let h = zmax - zmin;
        let hover = (h - spec.height).max(0.0);
        let hull = hull2d(xy);
        for a in angles(rot, &hull) {
            let (s, c) = a.to_radians().sin_cos();
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for q in &hull {
                let r = [c * q[0] - s * q[1], s * q[0] + c * q[1]];
                for k in 0..2 {
                    lo[k] = lo[k].min(r[k]);
                    hi[k] = hi[k].max(r[k]);
                }
            }
            let (w, d) = (hi[0] - lo[0], hi[1] - lo[1]);
            let over = hover + (w - ux).max(0.0) + (d - uy).max(0.0);
            best = best.min(over);
            if hover > 1e-6 {
                continue;
            }
            if let Some(pos) = spec.place(w, d) {
                let score = h / spec.height - bonus;
                if found.as_ref().is_some_and(|(s, _)| *s <= score + 1e-12) {
                    break;
                }
                let rotation = mul(&rot_z(a.to_radians()), &r0);
                found = Some((
                    score,
                    Placement {
                        up,
                        rotation,
                        translation: [pos[0] - lo[0], pos[1] - lo[1], -zmin],
                        bed_angle_deg: a,
                        position: pos,
                        footprint: [w, d],
                        height: h,
                        tilted: false,
                        plate: 0,
                    },
                ));
                break;
            }
        }
    }
    if let Some((_, p)) = found {
        return Ok(p);
    }
    Err(NoFit {
        overshoot: if best.is_finite() { best } else { 0.0 },
    })
}

/// A resting face shares at least this fraction of the best resting face's contact area to
/// count as lying flat.
pub const FLAT_CONTACT_SHARE: f64 = 0.5;

/// How a part is laid on the bed when it may turn freely.
///
/// 1. Its resting faces (the flat faces on its convex outline, from
///    [`splitter_layout::rest_candidates`]: contact area, overhang, height, stability) that are
///    stable and touch the bed with at least [`FLAT_CONTACT_SHARE`] of the best face's contact,
///    best first (a cut face gets `cut_bonus`); the first one that fits the printer wins.
/// 2. Only when none fits: every other direction (`fallback`, e.g. cut faces and the axes, and
///    the remaining resting faces) as [`fit_points`] ranks them; the placement is marked
///    `tilted` (unless the part has no stable flat face at all).
pub fn fit_part(
    mesh: &Mesh,
    spec: &PrinterSpec,
    cut_normals: &[V3],
    cut_bonus: f64,
    fallback: &[(V3, f64)],
    rot: BedRotation,
) -> Result<Placement, NoFit> {
    let opts = splitter_layout::RestOptions {
        max_candidates: 24,
        ..Default::default()
    };
    let rests = splitter_layout::rest_candidates(mesh, &opts).unwrap_or_default();
    let best_contact = rests.iter().map(|r| r.contact_area).fold(0.0, f64::max);
    let cos_tol = 1f64.to_radians().cos();
    let mut flat: Vec<(f64, V3)> = rests
        .iter()
        .filter(|r| r.stable && r.contact_area >= FLAT_CONTACT_SHARE * best_contact)
        .map(|r| {
            let on_cut = cut_normals.iter().any(|&n| dot(n, r.normal) >= cos_tol);
            let up = [-r.normal[0], -r.normal[1], -r.normal[2]];
            (r.score + if on_cut { cut_bonus } else { 0.0 }, up)
        })
        .collect();
    // Stable sort: equal scores keep the rest order (larger contact first).
    flat.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, up) in &flat {
        if let Ok(p) = fit_points(&mesh.positions, spec, &[(*up, 0.0)], rot) {
            return Ok(p);
        }
    }
    let mut ups: Vec<(V3, f64)> = fallback.to_vec();
    ups.extend(
        rests
            .iter()
            .map(|r| ([-r.normal[0], -r.normal[1], -r.normal[2]], 0.0)),
    );
    let mut p = fit_points(&mesh.positions, spec, &ups, rot)?;
    // Every flat way was tried above, so this is not one of them. Without any flat face (no
    // stable resting face at all) there is nothing better to point out.
    p.tilted = !flat.is_empty();
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testmodels::cuboid;

    #[test]
    fn diagonal_fit_of_long_thin_part() {
        let spec = PrinterSpec {
            margin: 0.0,
            ..PrinterSpec::rect("p", 200.0, 200.0, 200.0)
        };
        let m = cuboid([0.0; 3], [260.0, 10.0, 10.0]);
        let up = [([0.0, 0.0, 1.0], 0.0)];
        assert!(fit_points(&m.positions, &spec, &up, BedRotation::AxisOnly).is_err());
        let p = fit_points(&m.positions, &spec, &up, BedRotation::Free).unwrap();
        assert!(
            p.bed_angle_deg > 30.0 && p.bed_angle_deg < 60.0 || p.bed_angle_deg > 120.0,
            "{}",
            p.bed_angle_deg
        );
        // Every transformed vertex is on the bed.
        for &v in &m.positions {
            let b = apply(&p.rotation, v);
            let b = [
                b[0] + p.translation[0],
                b[1] + p.translation[1],
                b[2] + p.translation[2],
            ];
            assert!(
                b[0] >= -1e-6 && b[0] <= 200.0 + 1e-6 && b[1] >= -1e-6 && b[1] <= 200.0 + 1e-6,
                "{b:?}"
            );
            assert!(b[2] >= -1e-9 && b[2] <= 10.0 + 1e-9);
        }
    }

    #[test]
    fn lying_down_fits_tall_part() {
        let spec = PrinterSpec::rect("p", 250.0, 250.0, 100.0);
        let m = cuboid([0.0; 3], [50.0, 50.0, 200.0]);
        assert!(fit_points(
            &m.positions,
            &spec,
            &[([0.0, 0.0, 1.0], 0.0)],
            BedRotation::Free
        )
        .is_err());
        let p = fit_points(
            &m.positions,
            &spec,
            &[([0.0, 0.0, 1.0], 0.0), ([1.0, 0.0, 0.0], 0.0)],
            BedRotation::Free,
        )
        .unwrap();
        assert_eq!(p.up, [1.0, 0.0, 0.0]);
        assert!((p.height - 50.0).abs() < 1e-9);
    }
}
