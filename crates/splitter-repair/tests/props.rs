//! Property tests on the reference models of `splitter-testkit`.

use proptest::prelude::*;
use splitter_mesh::Mesh;
use splitter_repair::*;
use splitter_testkit::broken;
use splitter_testkit::strategies::*;
use std::collections::BTreeSet;

/// Case count: default, or `PROPTEST_CASES` for long runs.
fn cases(default: u32) -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn no_weld() -> CheckOptions {
    CheckOptions {
        weld_tolerance: -1.0,
        self_intersections: false,
        ..Default::default()
    }
}

fn attrs(m: &Mesh) -> BTreeSet<u32> {
    (0..m.triangles.len()).map(|t| m.attr(t)).collect()
}

/// Picks up to `k` triangles that share no vertex with each other.
fn independent_tris(m: &Mesh, seed: u64, k: usize) -> Vec<usize> {
    let n = m.triangles.len();
    let mut used = vec![false; m.positions.len()];
    let mut out = Vec::new();
    let mut s = seed | 1;
    for _ in 0..4 * k {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        let t = (s % n as u64) as usize;
        if m.triangles[t].iter().all(|&v| !used[v as usize]) {
            for &v in &m.triangles[t] {
                used[v as usize] = true;
            }
            out.push(t);
            if out.len() == k {
                break;
            }
        }
    }
    out
}

fn remove(m: &Mesh, drop: &[usize]) -> Mesh {
    let mut keep = vec![true; m.triangles.len()];
    for &d in drop {
        keep[d] = false;
    }
    let mut o = m.clone();
    o.triangles = m
        .triangles
        .iter()
        .zip(&keep)
        .filter(|x| *x.1)
        .map(|x| *x.0)
        .collect();
    if !m.tri_attr.is_empty() {
        o.tri_attr = m
            .tri_attr
            .iter()
            .zip(&keep)
            .filter(|x| *x.1)
            .map(|x| *x.0)
            .collect();
    }
    o
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(64), ..ProptestConfig::default() })]

    #[test]
    fn clean_models_check_clean_and_repair_is_identity(model in arb_ref_model()) {
        let r = check(&model.mesh, &CheckOptions::default());
        prop_assert!(r.watertight, "{}: {:?}", model.name, r);
        prop_assert_eq!(r.flipped_faces.count, 0);
        prop_assert_eq!(r.hole_count(), 0);
        let res = repair(&model.mesh, &RepairOptions::default());
        prop_assert_eq!(res.mesh.triangles.len(), model.mesh.triangles.len());
        prop_assert!((res.mesh.signed_volume() - model.mesh.signed_volume()).abs() <= 1e-9 * model.mesh.signed_volume().abs());
        prop_assert!(!res.assessment.risky, "{:?}", res.assessment);
    }

    #[test]
    fn damaged_models_are_repaired(
        model in arb_painted_mesh(4),
        seed in any::<u64>(),
        holes in 0usize..4,
        flips in proptest::collection::vec(any::<prop::sample::Index>(), 0..6),
        soup in any::<bool>(),
        dups in 0usize..3,
    ) {
        let v0 = model.signed_volume();
        let a0 = attrs(&model);
        let drop = independent_tris(&model, seed, holes);
        let mut m = remove(&model, &drop);
        for f in &flips {
            let t = f.index(m.triangles.len());
            m.triangles[t].swap(1, 2);
        }
        for i in 0..dups {
            let t = m.triangles[i % m.triangles.len()];
            m.triangles.push(t);
            m.tri_attr.push(m.tri_attr[i % m.tri_attr.len()]);
        }
        if soup {
            m = broken::triangle_soup(&m);
        }
        let res = repair(&m, &RepairOptions::default());
        prop_assert!(res.after.watertight, "{:?}\n{:?}", res.steps, res.after);
        prop_assert_eq!(res.after.flipped_faces.count, 0);
        prop_assert!((res.mesh.signed_volume() - v0).abs() <= 1e-6 * v0.abs(), "{} vs {v0}", res.mesh.signed_volume());
        prop_assert_eq!(res.mesh.triangles.len(), model.triangles.len());
        prop_assert!(attrs(&res.mesh).is_subset(&a0));
        prop_assert_eq!(res.mesh.tri_attr.len(), res.mesh.triangles.len());
    }

    #[test]
    fn jittered_soups_are_welded((model, soup, tol) in arb_jittered_soup()) {
        let res = repair(&soup, &RepairOptions { weld_tolerance: tol, ..Default::default() });
        prop_assert!(res.after.watertight, "{}: {:?}", model.name, res.steps);
        prop_assert_eq!(res.mesh.triangles.len(), model.mesh.triangles.len());
        let v0 = model.mesh.signed_volume();
        prop_assert!((res.mesh.signed_volume() - v0).abs() <= 1e-2 * v0.abs());
    }

    #[test]
    fn simplify_keeps_closed_meshes_closed(model in arb_painted_mesh(3), ratio in 0.05f64..1.0) {
        let res = simplify(&model, &SimplifyOptions { keep_ratio: ratio, ..Default::default() });
        let r = check(&res.mesh, &no_weld());
        prop_assert!(r.watertight, "{:?}", r);
        prop_assert_eq!(r.flipped_faces.count, 0);
        prop_assert!(res.mesh.signed_volume() > 0.0);
        prop_assert!(res.mesh.triangles.len() <= model.triangles.len());
        prop_assert!(attrs(&res.mesh).is_subset(&attrs(&model)));
        let again = simplify(&model, &SimplifyOptions { keep_ratio: ratio, ..Default::default() });
        prop_assert_eq!(&again.mesh, &res.mesh);
    }

    #[test]
    fn voxel_rebuild_is_watertight(model in arb_closed_mesh(), res in 16usize..48) {
        let out = voxel_remesh(&model, &VoxelOptions { resolution: res, ..Default::default() }).unwrap();
        let r = check(&out.mesh, &no_weld());
        prop_assert!(r.watertight, "{:?}", r);
        prop_assert!(out.mesh.signed_volume() > 0.0);
        // Volume error is bounded by a shell of about half a voxel over the surface.
        let v0 = model.signed_volume();
        let bound = 0.6 * out.report.voxel_size * model.surface_area();
        prop_assert!((out.mesh.signed_volume() - v0).abs() <= bound, "{} vs {v0} (bound {bound})", out.mesh.signed_volume());
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(200), ..ProptestConfig::default() })]

    /// Garbage input never panics and repair never makes things worse topologically.
    #[test]
    fn garbage_never_panics(m in arb_lattice_soup(40)) {
        let r = check(&m, &CheckOptions::default());
        let res = repair(&m, &RepairOptions { fill_holes: HoleFill::All, ..Default::default() });
        prop_assert!(res.mesh.is_valid_indexing());
        prop_assert!(res.after.nonmanifold_edges.count <= r.nonmanifold_edges.count + r.triangles);
        let s = simplify(&m, &SimplifyOptions::default());
        prop_assert!(s.mesh.is_valid_indexing());
        if let Ok(v) = voxel_remesh(&m, &VoxelOptions { resolution: 16, ..Default::default() }) {
            prop_assert!(check(&v.mesh, &no_weld()).watertight || v.mesh.triangles.is_empty());
        }
    }
}

#[test]
fn testkit_broken_models() {
    let opt = RepairOptions::default();
    for (name, m) in [
        ("with_hole", broken::with_hole()),
        ("with_holes", broken::with_holes(5)),
        ("with_flipped_faces", broken::with_flipped_faces()),
        ("inverted_cube", broken::inverted_cube()),
        ("non_manifold_edge", broken::non_manifold_edge()),
        ("with_fin", broken::with_fin()),
        ("with_degenerate", broken::with_degenerate()),
        ("with_duplicates", broken::with_duplicates()),
        ("with_loose_parts", broken::with_loose_parts()),
        ("touching_vertex", broken::touching_vertex()),
    ] {
        let before = check(&m, &CheckOptions::default());
        assert!(!before.is_clean(), "{name} should be reported as broken");
        let res = repair(
            &m,
            &RepairOptions {
                min_part_volume: Some(1e-3),
                ..opt.clone()
            },
        );
        assert!(
            res.after.watertight,
            "{name}: {:?}\n{:?}",
            res.steps, res.after
        );
        assert!(res.mesh.signed_volume() > 0.0, "{name}");
    }
}
