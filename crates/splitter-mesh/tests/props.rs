//! Property tests for weld, topology, validation, orientation, transforms, split/merge and I/O.

use proptest::prelude::*;
use splitter_mesh::io::{read_obj, read_stl, write_obj, write_stl, ReadOptions, StlFormat};
use splitter_mesh::math::dist;
use splitter_mesh::*;
use splitter_testkit::broken::{triangle_soup, SplitMix64};
use splitter_testkit::check::*;
use splitter_testkit::strategies::*;

fn cfg(cases: u32) -> ProptestConfig {
    ProptestConfig {
        cases,
        ..ProptestConfig::default()
    }
}

proptest! {
    #![proptest_config(cfg(96))]

    /// Welding a jittered soup restores the reference model's topology and volume.
    #[test]
    fn weld_restores_jittered_soup((model, soup, tol) in arb_jittered_soup()) {
        let r = weld(&soup, &WeldOptions::with_tolerance(tol));
        prop_assert_eq!(r.mesh.positions.len(), model.mesh.positions.len());
        prop_assert_eq!(r.mesh.triangles.len(), model.mesh.triangles.len());
        prop_assert_eq!(r.collapsed_triangles, 0);
        let rep = assert_watertight(&r.mesh);
        prop_assert_eq!(rep.genus(), Some(model.genus));
        let v0 = model.mesh.signed_volume();
        prop_assert!((rep.volume - v0).abs() <= 1e-3 * v0.abs() + 1e-6);
        // no vertex moves by more than the tolerance
        for (i, &j) in r.vertex_map.iter().enumerate() {
            prop_assert!(dist(soup.positions[i], r.mesh.positions[j as usize]) <= tol);
        }
    }

    /// Weld is deterministic and idempotent; exact weld of an exact soup is lossless.
    #[test]
    fn weld_idempotent_and_exact(rm in arb_ref_model(), tol in prop_oneof![Just(0.0), Just(1e-5), Just(1e-2)]) {
        let soup = triangle_soup(&rm.mesh);
        let a = weld_vertices(&soup, tol);
        let b = weld_vertices(&soup, tol);
        prop_assert_eq!(&a, &b);
        prop_assert_eq!(weld_vertices(&a, tol), a.clone());
        prop_assert_eq!(a.positions.len(), rm.mesh.positions.len());
        assert_same_surface_area(&a, &rm.mesh, 1e-12);
    }

    /// Representatives are pairwise farther apart than the tolerance (checked on lattice soups).
    #[test]
    fn weld_reps_are_separated(soup in arb_lattice_soup(40), tol in 0.0..1.5f64) {
        let r = weld(&soup, &WeldOptions { tolerance: tol, drop_collapsed: false, drop_unused: false });
        let p = &r.mesh.positions;
        for i in 0..p.len() {
            for j in i + 1..p.len() {
                prop_assert!(dist(p[i], p[j]) > tol);
            }
        }
        prop_assert_eq!(r.mesh.triangles.len(), soup.triangles.len());
    }

    /// Topology invariants on closed models.
    #[test]
    fn closed_model_topology(rm in arb_ref_model()) {
        let m = &rm.mesh;
        let t = Topology::build(m);
        prop_assert_eq!(2 * t.edge_count(), 3 * m.triangles.len());
        for e in 0..t.edge_count() as u32 {
            prop_assert_eq!(t.edge_kind(e), EdgeKind::Manifold);
            prop_assert!(!t.is_inconsistent(e));
        }
        for tri in 0..m.triangles.len() as u32 {
            for (k, n) in t.triangle_neighbors(tri).iter().enumerate() {
                let n = n.expect("closed mesh has all neighbours");
                // neighbour relation is symmetric
                prop_assert!(t.triangle_neighbors(n).contains(&Some(tri)), "side {}", k);
            }
        }
        prop_assert_eq!(t.components().count, 1);
        prop_assert!(t.boundary_loops().is_empty());
        prop_assert!(t.singular_vertices().is_empty());
        let r = analyze(m);
        prop_assert!(r.is_clean());
        prop_assert_eq!(r.euler_characteristic, 2 - 2 * rm.genus);
        if let Some(v) = rm.volume {
            assert_volume_close(m, v, 1e-9);
        }
    }

    /// Removing triangles opens holes; loops cover exactly the boundary edges.
    #[test]
    fn removing_triangles_gives_consistent_loops(rm in arb_ref_model(), seed in any::<u64>(), k in 1usize..6) {
        let mut m = rm.mesh.clone();
        let mut rng = SplitMix64(seed);
        for _ in 0..k.min(m.triangles.len() - 1) {
            let i = (rng.next_u64() % m.triangles.len() as u64) as usize;
            m.triangles.remove(i);
        }
        let t = Topology::build(&m);
        let boundary = t.boundary_edges().len();
        prop_assert!(boundary >= 3);
        let loops = t.boundary_loops();
        let total: usize = loops.iter().map(|l| l.half_edges.len()).sum();
        prop_assert_eq!(total, boundary);
        prop_assert!(loops.iter().all(|l| l.consistent));
        let r = analyze(&m);
        prop_assert!(!r.is_watertight());
        prop_assert_eq!(r.holes, loops.len());
    }

    /// Random flips are found by the report and repaired by orient_outward.
    #[test]
    fn orientation_repair(rm in arb_ref_model(), seed in any::<u64>(), invert in any::<bool>()) {
        let mut m = rm.mesh.clone();
        if invert {
            m.flip_orientation();
        }
        let mut rng = SplitMix64(seed);
        let mut flipped = std::collections::BTreeSet::new();
        // flip fewer than half of the triangles so the majority orientation is defined
        for _ in 0..(m.triangles.len() / 3).max(1) {
            let i = (rng.next_u64() % m.triangles.len() as u64) as usize;
            if flipped.insert(i) {
                m.triangles[i].swap(1, 2);
            }
        }
        let before = analyze(&m);
        prop_assert!(before.flipped_triangles > 0);
        let res = orient_outward(&mut m);
        prop_assert_eq!(res.flipped, before.flipped_triangles);
        prop_assert_eq!(res.conflicts, 0);
        assert_clean(&m);
        let v0 = rm.mesh.signed_volume();
        prop_assert!((m.signed_volume() - v0).abs() <= 1e-9 * v0.abs());
    }

    /// Similarity transforms scale volume by s³ and keep the mesh clean (mirrors included).
    #[test]
    fn transforms_keep_validity(rm in arb_ref_model(), (mat, vol_factor) in arb_similarity_transform()) {
        let m = rm.mesh.transformed(&mat);
        let r = assert_clean(&m);
        let v0 = rm.mesh.signed_volume();
        prop_assert!((r.volume - v0 * vol_factor).abs() <= 1e-8 * v0 * vol_factor);
        let mp = mass_properties(&m);
        let c = mat.transform_point(mass_properties(&rm.mesh).centroid);
        prop_assert!(dist(mp.centroid, c) <= 1e-7 * (1.0 + splitter_mesh::math::length(c)));
        // principal moments scale with s^5 (density 1); compare via trace
        let tr0: f64 = mass_properties(&rm.mesh).principal_moments.iter().sum();
        let tr1: f64 = mp.principal_moments.iter().sum();
        let s5 = vol_factor.powf(5.0 / 3.0);
        prop_assert!((tr1 - tr0 * s5).abs() <= 1e-6 * tr0 * s5 + 1e-9);
    }

    /// merge + split_components / split_by_attr are inverse up to vertex order.
    #[test]
    fn split_merge_roundtrip(a in arb_closed_mesh(), b in arb_closed_mesh(), attr_a in 1u32..5, attr_b in 5u32..9) {
        let mut a = a;
        let mut b = b;
        a.tri_attr = vec![attr_a; a.triangles.len()];
        b.tri_attr = vec![attr_b; b.triangles.len()];
        let (_, hi) = a.bounding_box().unwrap();
        let (lo, _) = b.bounding_box().unwrap();
        b.translate([hi[0] - lo[0] + 5.0, 0.0, 0.0]);
        let m = merge(&[a.clone(), b.clone()]);
        let parts = split_components(&m);
        prop_assert_eq!(parts.len(), 2);
        prop_assert_eq!(parts[0].triangles.len(), a.triangles.len());
        prop_assert!((parts[0].signed_volume() - a.signed_volume()).abs() < 1e-9 * a.signed_volume().abs());
        prop_assert!((parts[1].signed_volume() - b.signed_volume()).abs() < 1e-9 * b.signed_volume().abs());
        let by_attr = split_by_attr(&m);
        prop_assert_eq!(by_attr.len(), 2);
        prop_assert_eq!(by_attr[0].0, attr_a);
        prop_assert_eq!(&by_attr[1].1.tri_attr, &b.tri_attr);
        assert_watertight(&by_attr[1].1);
    }

    /// Topology / report / weld / orient never panic on arbitrary broken input and keep
    /// basic counting invariants.
    #[test]
    fn broken_input_invariants(soup in arb_lattice_soup(60)) {
        let m = weld_vertices(&soup, 0.0);
        let t = Topology::build(&m);
        let valences: usize = (0..t.edge_count() as u32).map(|e| t.edge_valence(e)).sum();
        prop_assert_eq!(valences, 3 * m.triangles.len());
        let loops = t.boundary_loops();
        let total: usize = loops.iter().map(|l| l.half_edges.len()).sum();
        prop_assert_eq!(total, t.boundary_edges().len());
        let r = analyze(&m);
        prop_assert_eq!(r.components, r.closed_components + r.open_components);
        prop_assert_eq!(r.euler_characteristic,
            (m.positions.len() - r.unreferenced_vertices) as i64 - t.edge_count() as i64 + m.triangles.len() as i64);
        let mut m2 = m.clone();
        let _ = orient_outward(&mut m2);
        let _ = mass_properties(&m2);
        let _ = split_components(&m2);
    }

    /// OBJ round trip is exact (positions, triangles, attributes).
    #[test]
    fn obj_roundtrip_exact(m in arb_painted_mesh(4), (mat, _) in arb_similarity_transform()) {
        let m = m.transformed(&mat);
        let mut buf = Vec::new();
        write_obj(&m, &mut buf).unwrap();
        let d = read_obj(&buf[..], &ReadOptions::default()).unwrap();
        prop_assert_eq!(d.mesh, m);
    }

    /// STL round trips: ASCII exact, binary within f32 precision; both give the same topology.
    #[test]
    fn stl_roundtrip(m in arb_closed_mesh(), mat in arb_rigid_transform()) {
        let m = m.transformed(&mat);
        let mut asc = Vec::new();
        write_stl(&m, &mut asc, StlFormat::Ascii).unwrap();
        let a = read_stl(&asc[..], &ReadOptions::default()).unwrap();
        prop_assert_eq!(a.triangles.len(), m.triangles.len());
        prop_assert_eq!(a.positions.len(), m.positions.len());
        prop_assert!((a.signed_volume() - m.signed_volume()).abs() <= 1e-9 * m.signed_volume().abs());
        let mut bin = Vec::new();
        write_stl(&m, &mut bin, StlFormat::Binary).unwrap();
        prop_assert_eq!(bin.len(), 84 + 50 * m.triangles.len());
        let b = read_stl(&bin[..], &ReadOptions::default()).unwrap();
        prop_assert_eq!(b.triangles.len(), m.triangles.len());
        let rb = analyze(&b);
        // f32 rounding can only merge vertices, never split them
        prop_assert!(b.positions.len() <= m.positions.len());
        if b.positions.len() == m.positions.len() {
            prop_assert!(rb.is_watertight());
        }
        prop_assert!((rb.volume - m.signed_volume()).abs() <= 1e-4 * m.signed_volume().abs() + 1e-3);
    }
}

proptest! {
    #![proptest_config(cfg(512))]

    /// Readers return errors instead of panicking on garbage.
    #[test]
    fn readers_never_panic(bytes in arb_garbage_bytes()) {
        let _ = read_stl(&bytes[..], &ReadOptions::default());
        let _ = read_obj(&bytes[..], &ReadOptions::default());
        let small = ReadOptions { max_triangles: 3, max_vertices: 9, max_bytes: 300, max_line_len: 64, merge_identical: false };
        let _ = read_stl(&bytes[..], &small);
        let _ = read_obj(&bytes[..], &small);
    }
}
