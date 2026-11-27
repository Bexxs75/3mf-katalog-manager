//! Assertion helpers for (property) tests. All panic with a descriptive message.

use std::collections::BTreeMap;

use splitter_mesh::{analyze, Mesh, MeshReport};

/// Panics unless the mesh is watertight (closed, edge-manifold, consistently oriented) and
/// outward (`flipped_triangles == 0`, positive volume). Returns the report for further checks.
#[track_caller]
pub fn assert_watertight(mesh: &Mesh) -> MeshReport {
    let r = analyze(mesh);
    assert!(
        r.is_watertight() && r.flipped_triangles == 0 && r.volume > 0.0,
        "mesh is not watertight/outward: boundary_edges={} non_manifold_edges={} inconsistent_edges={} \
         flipped_triangles={} invalid_triangles={} volume={}",
        r.boundary_edges,
        r.non_manifold_edges,
        r.inconsistent_edges,
        r.flipped_triangles,
        r.invalid_triangles,
        r.volume
    );
    r
}

/// Panics unless the report is fully clean (watertight, manifold, outward, no degenerate or
/// duplicate faces, finite coordinates).
#[track_caller]
pub fn assert_clean(mesh: &Mesh) -> MeshReport {
    let r = analyze(mesh);
    assert!(r.is_clean(), "mesh is not clean: {r:#?}");
    r
}

/// `|volume - expected| <= rel_tol * |expected|` (plus 1e-9 absolute slack).
#[track_caller]
pub fn assert_volume_close(mesh: &Mesh, expected: f64, rel_tol: f64) {
    let v = mesh.signed_volume();
    assert!(
        (v - expected).abs() <= rel_tol * expected.abs() + 1e-9,
        "volume {v} differs from expected {expected} by more than {rel_tol} (relative)"
    );
}

/// Surface areas of `a` and `b` agree within `rel_tol`.
#[track_caller]
pub fn assert_same_surface_area(a: &Mesh, b: &Mesh, rel_tol: f64) {
    let (x, y) = (a.surface_area(), b.surface_area());
    assert!(
        (x - y).abs() <= rel_tol * x.abs().max(y.abs()) + 1e-9,
        "surface areas differ: {x} vs {y} (rel_tol {rel_tol})"
    );
}

/// Triangle count per attribute value (missing `tri_attr` counts as 0).
pub fn attr_counts(mesh: &Mesh) -> BTreeMap<u32, usize> {
    let mut m = BTreeMap::new();
    for t in 0..mesh.triangles.len() {
        *m.entry(mesh.attr(t)).or_insert(0) += 1;
    }
    m
}

/// Surface area per attribute value.
pub fn attr_areas(mesh: &Mesh) -> BTreeMap<u32, f64> {
    let mut m = BTreeMap::new();
    for t in 0..mesh.triangles.len() {
        *m.entry(mesh.attr(t)).or_insert(0.0) += mesh.triangle_area(t);
    }
    m
}

/// Exact triangle counts per attribute value, e.g. `assert_attr_counts(&m, &[(1, 40), (2, 40)])`.
/// Values not listed must not occur.
#[track_caller]
pub fn assert_attr_counts(mesh: &Mesh, expected: &[(u32, usize)]) {
    let got = attr_counts(mesh);
    let want: BTreeMap<u32, usize> = expected.iter().copied().collect();
    assert_eq!(got, want, "triangle counts per attribute differ");
}

/// Same set of attribute values, and per value the same surface area within `rel_tol` (useful
/// after cutting: triangle counts change, painted areas must not).
#[track_caller]
pub fn assert_attr_areas_close(a: &Mesh, b: &Mesh, rel_tol: f64) {
    let (x, y) = (attr_areas(a), attr_areas(b));
    assert_eq!(
        x.keys().collect::<Vec<_>>(),
        y.keys().collect::<Vec<_>>(),
        "attribute sets differ"
    );
    for (k, va) in &x {
        let vb = y[k];
        assert!(
            (va - vb).abs() <= rel_tol * va.abs().max(vb.abs()) + 1e-9,
            "area of attribute {k} differs: {va} vs {vb}"
        );
    }
}

/// No triangle with a repeated index or an area at or below `min_area` (mm²).
#[track_caller]
pub fn assert_no_degenerate(mesh: &Mesh, min_area: f64) {
    for (i, t) in mesh.triangles.iter().enumerate() {
        assert!(
            t[0] != t[1] && t[1] != t[2] && t[0] != t[2],
            "triangle {i} has a repeated index: {t:?}"
        );
        let a = mesh.triangle_area(i);
        assert!(
            a > min_area,
            "triangle {i} is degenerate: area {a} <= {min_area}"
        );
    }
}
