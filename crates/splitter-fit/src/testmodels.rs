//! Procedural reference models (closed, outward oriented, welded) for tests and benchmarks.
//! Stand-in until `splitter-testkit` from the mesh agent is available.

use crate::geom::{apply, Mat3};
use crate::triangulate::{ear_clip, signed_area};
use splitter_mesh::Mesh;
use std::f64::consts::TAU;

/// Axis-aligned box.
pub fn cuboid(min: [f64; 3], max: [f64; 3]) -> Mesh {
    let c = |x: usize, y: usize, z: usize| {
        [
            if x == 1 { max[0] } else { min[0] },
            if y == 1 { max[1] } else { min[1] },
            if z == 1 { max[2] } else { min[2] },
        ]
    };
    let p = vec![
        c(0, 0, 0),
        c(1, 0, 0),
        c(1, 1, 0),
        c(0, 1, 0),
        c(0, 0, 1),
        c(1, 0, 1),
        c(1, 1, 1),
        c(0, 1, 1),
    ];
    let t = vec![
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 1, 5],
        [0, 5, 4],
        [1, 2, 6],
        [1, 6, 5],
        [2, 3, 7],
        [2, 7, 6],
        [3, 0, 4],
        [3, 4, 7],
    ];
    Mesh::new(p, t)
}

/// Surface of revolution about +Z. `profile` = `(z, r)` from bottom to top, all `r > 0`,
/// z strictly increasing; flat discs close both ends.
pub fn revolve(profile: &[(f64, f64)], segments: usize) -> Mesh {
    let rings = profile.len();
    let mut p = Vec::with_capacity(rings * segments + 2);
    for &(z, r) in profile {
        for j in 0..segments {
            let a = TAU * j as f64 / segments as f64;
            p.push([r * a.cos(), r * a.sin(), z]);
        }
    }
    let bottom = p.len() as u32;
    p.push([0.0, 0.0, profile[0].0]);
    let top = p.len() as u32;
    p.push([0.0, 0.0, profile[rings - 1].0]);
    let id = |i: usize, j: usize| (i * segments + j % segments) as u32;
    let mut t = Vec::with_capacity(2 * segments * rings);
    for i in 0..rings - 1 {
        for j in 0..segments {
            let (a, b, c, d) = (id(i, j), id(i, j + 1), id(i + 1, j + 1), id(i + 1, j));
            t.push([a, b, c]);
            t.push([a, c, d]);
        }
    }
    for j in 0..segments {
        t.push([bottom, id(0, j + 1), id(0, j)]);
        t.push([top, id(rings - 1, j), id(rings - 1, j + 1)]);
    }
    Mesh::new(p, t)
}

pub fn revolve_cylinder(r: f64, z0: f64, z1: f64, segments: usize) -> Mesh {
    revolve(&[(z0, r), (z1, r)], segments)
}

/// Prism: simple polygon in XY (any orientation) extruded from `z0` to `z1`.
pub fn extrude(poly: &[[f64; 2]], z0: f64, z1: f64) -> Mesh {
    let mut poly = poly.to_vec();
    if signed_area(&poly) < 0.0 {
        poly.reverse();
    }
    let n = poly.len();
    let mut p: Vec<[f64; 3]> = poly.iter().map(|q| [q[0], q[1], z0]).collect();
    p.extend(poly.iter().map(|q| [q[0], q[1], z1]));
    let mut t = Vec::new();
    for i in 0..n {
        let j = (i + 1) % n;
        let (bi, bj, ti, tj) = (i as u32, j as u32, (i + n) as u32, (j + n) as u32);
        t.push([bi, bj, tj]);
        t.push([bi, tj, ti]);
    }
    let caps = ear_clip(&poly).expect("simple polygon");
    for c in caps {
        t.push([c[0], c[2], c[1]]);
        t.push([c[0] + n as u32, c[1] + n as u32, c[2] + n as u32]);
    }
    Mesh::new(p, t)
}

pub fn transformed(m: &Mesh, r: &Mat3, offset: [f64; 3]) -> Mesh {
    let mut out = m.clone();
    for q in &mut out.positions {
        let a = apply(r, *q);
        *q = [a[0] + offset[0], a[1] + offset[1], a[2] + offset[2]];
    }
    out
}

/// Disjoint union (no boolean; inputs must not overlap).
pub fn merged(parts: &[Mesh]) -> Mesh {
    let mut out = Mesh::default();
    for m in parts {
        let base = out.positions.len() as u32;
        out.positions.extend_from_slice(&m.positions);
        out.triangles
            .extend(m.triangles.iter().map(|t| t.map(|v| v + base)));
    }
    out
}

/// Rotation that lays a Z-axis model along +X: (x, y, z) -> (z, y, -x).
pub const Z_TO_X: Mat3 = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];
/// Rotation turning an XY extrusion so the profile lies in XZ: (x, y, z) -> (x, -z, y).
pub const XY_TO_XZ: Mat3 = [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]];

/// Dumbbell along +X: two bulbs of radius `r_ball` joined by a neck of radius `r_neck`,
/// total length `len`, lying on z = 0 after the shift.
pub fn dumbbell(len: f64, r_ball: f64, r_neck: f64, segments: usize) -> Mesh {
    let mut prof = Vec::new();
    let k = 24;
    // first bulb: half circle profile, then neck, then second bulb
    for i in 1..k {
        let a = std::f64::consts::PI * i as f64 / k as f64;
        prof.push((r_ball - r_ball * a.cos(), (r_ball * a.sin()).max(r_neck)));
    }
    let neck0 = 2.0 * r_ball;
    let neck1 = len - 2.0 * r_ball;
    let steps = 8;
    for s in 0..=steps {
        prof.push((neck0 + (neck1 - neck0) * s as f64 / steps as f64, r_neck));
    }
    for i in 1..k {
        let a = std::f64::consts::PI * i as f64 / k as f64;
        prof.push((
            neck1 + r_ball - r_ball * a.cos(),
            (r_ball * a.sin()).max(r_neck),
        ));
    }
    prof.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9);
    let m = revolve(&prof, segments);
    transformed(&m, &Z_TO_X, [0.0, 0.0, r_ball])
}

/// Bar of length `len` (X) and `w` x `h` cross-section from two blocks joined by a thick
/// bottom neck and a thin (thickness `t`) cantilever plate at the top that ends `gap`
/// before the second block. Profile lies in XZ, extruded over `w` in Y.
pub fn blocks_with_thin_plate(
    len: f64,
    block: f64,
    w: f64,
    h: f64,
    neck_h: f64,
    t: f64,
    gap: f64,
) -> Mesh {
    let (b0, b1) = (block, len - block);
    let poly = [
        [0.0, 0.0],
        [len, 0.0],
        [len, h],
        [b1, h],
        [b1, neck_h],
        [b0, neck_h],
        [b0, h - t],
        [b1 - gap, h - t],
        [b1 - gap, h],
        [0.0, h],
    ];
    let m = extrude(&poly, 0.0, w);
    transformed(&m, &XY_TO_XZ, [0.0, w, 0.0])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_ops::{is_closed, volume_centroid};

    #[test]
    fn models_are_closed_and_positive() {
        let models = [
            (cuboid([0.0; 3], [2.0, 3.0, 4.0]), 24.0),
            (revolve_cylinder(1.0, 0.0, 1.0, 512), std::f64::consts::PI),
            (
                extrude(&[[0.0, 0.0], [0.0, 2.0], [3.0, 2.0], [3.0, 0.0]], 0.0, 1.0),
                6.0,
            ),
            (
                blocks_with_thin_plate(400.0, 150.0, 80.0, 80.0, 20.0, 1.0, 10.0),
                0.0,
            ),
            (dumbbell(300.0, 40.0, 10.0, 48), 0.0),
        ];
        for (i, (m, v)) in models.iter().enumerate() {
            assert!(m.is_valid_indexing() && is_closed(m), "model {i}");
            let (vol, _) = volume_centroid(m);
            assert!(vol > 0.0, "model {i} volume {vol}");
            if *v > 0.0 {
                assert!((vol - v).abs() / v < 1e-3, "model {i}: {vol} vs {v}");
            }
        }
        let bb = blocks_with_thin_plate(400.0, 150.0, 80.0, 80.0, 20.0, 1.0, 10.0)
            .bounding_box()
            .unwrap();
        assert_eq!(bb, ([0.0, 0.0, 0.0], [400.0, 80.0, 80.0]));
        let (lo, hi) = dumbbell(300.0, 40.0, 10.0, 48).bounding_box().unwrap();
        assert!(
            (hi[0] - lo[0] - 300.0).abs() < 1.0 && lo[2].abs() < 1e-9,
            "{lo:?} {hi:?}"
        );
    }
}
