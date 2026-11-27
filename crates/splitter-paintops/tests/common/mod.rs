#![allow(dead_code)]

use splitter_mesh::Mesh;
use splitter_paintops::{measure, Measures};

pub fn rel(a: f64, b: f64) -> f64 {
    (a - b).abs() / b.abs().max(1e-300)
}

pub fn area_of(m: &Measures, color: u32) -> f64 {
    m.area_by_color.get(&color).copied().unwrap_or(0.0)
}

/// What no operation may change: closedness, surface, volume.
pub fn assert_shape_kept(before: &Measures, after: &Measures) {
    assert!(after.watertight, "mesh must stay watertight: {after:?}");
    assert_eq!(after.boundary_edges, before.boundary_edges);
    assert_eq!(after.nonmanifold_edges, 0);
    assert_eq!(after.inconsistent_edges, 0);
    assert_eq!(after.degenerate_triangles, 0);
    assert!(
        rel(after.total_area, before.total_area) < 1e-9,
        "surface area {} -> {}",
        before.total_area,
        after.total_area
    );
    assert!(
        rel(after.signed_volume, before.signed_volume) < 1e-9,
        "volume {} -> {}",
        before.signed_volume,
        after.signed_volume
    );
}

pub fn checked(mesh: &Mesh) -> Measures {
    assert!(mesh.is_valid_indexing());
    let m = measure(mesh);
    // Second opinion from the mesh crate.
    let report = splitter_mesh::analyze(mesh);
    assert_eq!(report.is_watertight(), m.watertight, "{report:?}");
    assert_eq!(report.boundary_edges, m.boundary_edges);
    assert_eq!(report.non_manifold_edges, m.nonmanifold_edges);
    m
}

/// Triangle of the mesh closest to a point (by centre).
pub fn nearest_triangle(mesh: &Mesh, p: [f64; 3]) -> u32 {
    let mut best = (f64::INFINITY, 0);
    for t in 0..mesh.triangles.len() {
        let c = mesh.corners(t);
        let d: f64 = (0..3)
            .map(|k| ((c[0][k] + c[1][k] + c[2][k]) / 3.0 - p[k]).powi(2))
            .sum();
        if d < best.0 {
            best = (d, t as u32);
        }
    }
    best.1
}
