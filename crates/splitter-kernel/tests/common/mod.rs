//! Shared checks for the engine tests.
#![allow(dead_code)]

use std::collections::BTreeMap;

use splitter_kernel::{CutFace, FaceTag, KernelChoice, Piece, Plane};
use splitter_mesh::math::{cross, dot, sub};
use splitter_mesh::Mesh;
use splitter_testkit::{assert_watertight, attr_areas};

/// All kernel choices available in this build.
pub fn kernels() -> Vec<KernelChoice> {
    #[allow(unused_mut)]
    let mut v = vec![KernelChoice::Own, KernelChoice::Auto];
    #[cfg(feature = "manifold")]
    v.push(KernelChoice::Manifold);
    v
}

fn area_vec(m: &Mesh, t: usize) -> [f64; 3] {
    let [a, b, c] = m.corners(t);
    let x = cross(sub(b, a), sub(c, a));
    [x[0] / 2.0, x[1] / 2.0, x[2] / 2.0]
}

pub fn rel_close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol * a.abs().max(b.abs()) + 1e-9
}

/// Per-attribute area of the non-cap (original surface) triangles over all pieces.
pub fn surface_attr_areas(pieces: &[&Piece]) -> BTreeMap<u32, f64> {
    let mut m = BTreeMap::new();
    for p in pieces {
        for t in 0..p.faces.len() {
            if p.faces[t].is_surface() {
                *m.entry(p.mesh.tri_attr[t]).or_insert(0.0) += p.mesh.triangle_area(t);
            }
        }
    }
    m
}

/// Checks that hold for every cut of a clean closed input:
/// pieces watertight and outward, volume sum, attribute area balance, caps flat in their plane
/// with outward normal, cap area equal to the cross-section derived from the surface (closed
/// surface: sum of area vectors is zero), matching faces with equal area.
pub fn check_clean_cut(
    orig: &Mesh,
    pieces: &[&Piece],
    faces: &[CutFace],
    planes: &[Plane],
    tol: f64,
) {
    check_cut(orig, pieces, faces, planes, tol, true)
}

/// As [`check_clean_cut`]; `attrs = false` skips the attribute balance (Manifold with faces in
/// the cutting plane would need this; kept for phase 3 checks).
pub fn check_cut(
    orig: &Mesh,
    pieces: &[&Piece],
    faces: &[CutFace],
    planes: &[Plane],
    tol: f64,
    attrs: bool,
) {
    let mut vsum = 0.0;
    for p in pieces {
        assert!(p.is_consistent());
        let r = assert_watertight(&p.mesh);
        vsum += r.volume;
        // per plane: sum of cap area vectors must cancel the rest of the surface
        let (lo, hi) = orig.bounding_box().unwrap();
        let diag = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
        let mut total = [0.0; 3];
        for t in 0..p.faces.len() {
            let a = area_vec(&p.mesh, t);
            for k in 0..3 {
                total[k] += a[k];
            }
            let tag = p.faces[t];
            assert_ne!(tag, FaceTag::NEW_CAP, "un-numbered cap");
            if let Some(n) = tag.cap_number() {
                let f = faces.iter().find(|f| f.number == n).expect("face record");
                let pl = planes[f.cut];
                for c in p.mesh.corners(t) {
                    assert!(
                        pl.distance(c).abs() <= 1e-7 * diag.max(1.0),
                        "cap vertex off plane"
                    );
                }
                let s = if tag.side() == Some(splitter_kernel::Side::Below) {
                    1.0
                } else {
                    -1.0
                };
                let d = dot(a, pl.normal) * s;
                let al = p.mesh.triangle_area(t);
                assert!(
                    d >= al * (1.0 - 1e-6) - 1e-12,
                    "cap triangle not facing out of its piece: {d} vs {al}"
                );
            }
        }
        let tl = dot(total, total).sqrt();
        assert!(
            tl <= tol * r.area.max(1.0) + 1e-9,
            "area vectors do not cancel: {tl}"
        );
    }
    let v0 = orig.signed_volume();
    assert!(
        rel_close(vsum, v0, tol),
        "volume sum {vsum} vs original {v0}"
    );
    // attribute balance of the original surface
    if !attrs {
        return check_pairs(faces, tol);
    }
    let want = attr_areas(orig);
    let got = surface_attr_areas(pieces);
    assert_eq!(
        want.keys().collect::<Vec<_>>(),
        got.keys().collect::<Vec<_>>(),
        "attribute sets"
    );
    for (k, a) in &want {
        assert!(
            rel_close(*a, got[k], tol),
            "attribute {k}: area {a} vs {}",
            got[k]
        );
    }
    check_pairs(faces, tol);
}

fn check_pairs(faces: &[CutFace], tol: f64) {
    for f in faces {
        assert!(f.paired, "face {} not paired: {f:?}", f.number);
        assert!(
            rel_close(f.area[0], f.area[1], tol.max(1e-9)),
            "face {}: {:?}",
            f.number,
            f.area
        );
    }
}

/// Cap area of a single cut computed from the surface triangles of the piece below:
/// `-n · Σ area vectors of the non-cap triangles`.
pub fn cross_section_from_surface(below: &Piece, plane: &Plane) -> f64 {
    let mut s = [0.0; 3];
    for t in 0..below.faces.len() {
        if !below.faces[t].is_cap() {
            let a = area_vec(&below.mesh, t);
            for k in 0..3 {
                s[k] += a[k];
            }
        }
    }
    -dot(s, plane.normal)
}
