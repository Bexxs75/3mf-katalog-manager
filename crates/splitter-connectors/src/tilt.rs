//! Tilted connectors: which way a thin, slanted part runs through its cut face, and the tilts
//! worth trying, best first.
//!
//! A tilt is the in-plane vector `t` of [`crate::ConnectorSpec::tilt`]: the axis runs along
//! `n + t.u * u + t.v * v`, `|t|` is the tangent of its angle to the face normal.

use crate::consts::MAX_TILT_DEG;
use crate::frame::Frame;
use crate::geom2::{Region2, P2};
use splitter_mesh::Mesh;

/// Steps of the search: every 5 degrees of tilt, every 15 degrees around the normal.
const TILT_STEP_DEG: f64 = 5.0;
const AZIMUTH_STEPS: usize = 24;

/// Largest tilt as the length of a tilt vector.
pub fn max_tilt() -> f64 {
    MAX_TILT_DEG.to_radians().tan()
}

/// The tilt vector for `deg` degrees towards the in-plane direction `azimuth` (radians from `u`).
pub fn tilt_vector(deg: f64, azimuth: f64) -> P2 {
    let t = deg.to_radians().tan();
    [t * azimuth.cos(), t * azimuth.sin()]
}

/// `tilt` shortened to [`max_tilt`].
pub fn clamp_tilt(tilt: P2) -> P2 {
    let len = tilt[0].hypot(tilt[1]);
    let max = max_tilt();
    if len > max && len.is_finite() {
        [tilt[0] * max / len, tilt[1] * max / len]
    } else if len.is_finite() {
        tilt
    } else {
        [0.0, 0.0]
    }
}

/// Unit axis direction in world coordinates of a connector on `frame` with `tilt`.
pub fn axis(frame: &Frame, tilt: P2) -> [f64; 3] {
    let a = frame.to_world(tilt, 1.0);
    let d = [
        a[0] - frame.origin[0],
        a[1] - frame.origin[1],
        a[2] - frame.origin[2],
    ];
    let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    [d[0] / len, d[1] / len, d[2] / len]
}

/// Centre of the cross-section of `mesh` at height `z` above the face (along `frame.n`), in face
/// coordinates: the length-weighted mean of the section outline. Only outline within `reach` of
/// `near` counts, so other limbs or a wide base further away do not pull it aside.
fn section_centre(mesh: &Mesh, frame: &Frame, z: f64, near: P2, reach: f64) -> Option<P2> {
    let (mut sum, mut weight) = ([0.0, 0.0], 0.0);
    for t in 0..mesh.triangles.len() {
        let c = mesh.corners(t).map(|p| frame.to_local(p));
        let mut hits: Vec<P2> = Vec::with_capacity(2);
        for k in 0..3 {
            let (a, b) = (c[k], c[(k + 1) % 3]);
            let (ha, hb) = (a.1 - z, b.1 - z);
            if (ha < 0.0) != (hb < 0.0) {
                let s = ha / (ha - hb);
                hits.push([
                    a.0[0] + (b.0[0] - a.0[0]) * s,
                    a.0[1] + (b.0[1] - a.0[1]) * s,
                ]);
            }
        }
        if let [p, q] = hits[..] {
            let m = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
            if (m[0] - near[0]).hypot(m[1] - near[1]) > reach {
                continue;
            }
            let w = (p[0] - q[0]).hypot(p[1] - q[1]);
            sum[0] += m[0] * w;
            sum[1] += m[1] * w;
            weight += w;
        }
    }
    (weight > 0.0).then(|| [sum[0] / weight, sum[1] / weight])
}

/// Which way the parts run through the face: the tilt from the centre of part A's section
/// `depth` below the face to the centre of part B's section `depth` above it (or from the face
/// itself when one side is thinner than `depth`). Clamped to [`max_tilt`]; zero when the parts
/// have no section there at all.
pub fn centerline_tilt(
    part_a: &Mesh,
    part_b: &Mesh,
    frame: &Frame,
    region: &Region2,
    depth: f64,
) -> P2 {
    let depth = depth.max(1.0);
    let centre = region.centroid();
    let radius = region
        .outer()
        .iter()
        .map(|p| (p[0] - centre[0]).hypot(p[1] - centre[1]))
        .fold(0.0, f64::max);
    // A section of a part tilted by the largest angle still lies within this reach.
    let reach = radius + depth * max_tilt() + 1.0;
    let below = section_centre(part_a, frame, -depth, centre, reach);
    let above = section_centre(part_b, frame, depth, centre, reach);
    let tilt = match (below, above) {
        (Some(a), Some(b)) => [(b[0] - a[0]) / (2.0 * depth), (b[1] - a[1]) / (2.0 * depth)],
        (None, Some(b)) => [(b[0] - centre[0]) / depth, (b[1] - centre[1]) / depth],
        (Some(a), None) => [(centre[0] - a[0]) / depth, (centre[1] - a[1]) / depth],
        (None, None) => [0.0, 0.0],
    };
    clamp_tilt(tilt)
}

/// Tilts to try, the most likely first: `preferred` itself, then the grid of every 5 degrees up to
/// [`MAX_TILT_DEG`] and every 15 degrees around the normal, ordered by the angle between their axis
/// and the preferred axis. With `fixed_deg` only that tilt angle is tried, in every direction,
/// nearest to the preferred direction first.
pub fn tilt_candidates(preferred: P2, fixed_deg: Option<f64>) -> Vec<P2> {
    let dir = |t: P2| {
        let l = (1.0 + t[0] * t[0] + t[1] * t[1]).sqrt();
        [t[0] / l, t[1] / l, 1.0 / l]
    };
    let azimuth = preferred[1].atan2(preferred[0]);
    let mut list: Vec<P2> = Vec::new();
    match fixed_deg {
        Some(deg) => {
            let deg = deg.clamp(0.0, MAX_TILT_DEG);
            list.push(tilt_vector(deg, azimuth));
            if deg > 0.0 {
                for k in 1..AZIMUTH_STEPS {
                    let a = azimuth + std::f64::consts::TAU * k as f64 / AZIMUTH_STEPS as f64;
                    list.push(tilt_vector(deg, a));
                }
            }
        }
        None => {
            list.push(clamp_tilt(preferred));
            list.push([0.0, 0.0]);
            let steps = (MAX_TILT_DEG / TILT_STEP_DEG).round() as usize;
            for s in 1..=steps {
                for k in 0..AZIMUTH_STEPS {
                    let a = std::f64::consts::TAU * k as f64 / AZIMUTH_STEPS as f64;
                    list.push(tilt_vector(s as f64 * TILT_STEP_DEG, a));
                }
            }
        }
    }
    let p = dir(list[0]);
    let first = list[0];
    let mut rest: Vec<(f64, P2)> = list[1..]
        .iter()
        .map(|&t| {
            let d = dir(t);
            (-(d[0] * p[0] + d[1] * p[1] + d[2] * p[2]), t)
        })
        .collect();
    // Stable, so equally good tilts keep the order above (smaller tilts first).
    rest.sort_by(|a, b| a.0.total_cmp(&b.0));
    std::iter::once(first)
        .chain(rest.into_iter().map(|(_, t)| t))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn candidates_start_with_the_preferred_tilt_and_stay_within_the_limit() {
        let pref = tilt_vector(30.0, 1.0);
        let c = tilt_candidates(pref, None);
        assert_eq!(c[0], pref);
        assert!(c.contains(&[0.0, 0.0]));
        assert!(c
            .iter()
            .all(|t| t[0].hypot(t[1]).atan().to_degrees() <= MAX_TILT_DEG + 1e-9));
        // The next candidate leans the same way, about 5 degrees off at most.
        let a = c[1][1].atan2(c[1][0]);
        assert!((a - 1.0).abs() < 0.3, "azimuth {a}");
        let fixed = tilt_candidates(pref, Some(20.0));
        assert_eq!(fixed.len(), AZIMUTH_STEPS);
        assert!(fixed
            .iter()
            .all(|t| (t[0].hypot(t[1]).atan().to_degrees() - 20.0).abs() < 1e-9));
        assert!((clamp_tilt([10.0, 0.0])[0] - max_tilt()).abs() < 1e-12);
    }

    #[test]
    fn axis_follows_the_tilt() {
        let f = Frame::xy(0.0);
        let a = axis(&f, tilt_vector(45.0, 0.0));
        assert!((a[0] - a[2]).abs() < 1e-12 && a[1].abs() < 1e-12 && a[0] > 0.0);
    }
}
