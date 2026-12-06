//! Property tests against splitter-testkit: random reference models, random similarity
//! transforms and random planes (general position, axis planes through vertices, planes through
//! vertices with random normals). For every kernel of the build:
//! pieces watertight, volume sum = original, cap area = cross-section from the surface, matching
//! faces of equal area, attribute area balance, determinism.

mod common;

use common::*;
use proptest::prelude::*;
use splitter_kernel::*;
use splitter_mesh::Mesh;
use splitter_testkit::strategies::{arb_painted_mesh, arb_ref_model, arb_similarity_transform};

#[derive(Debug, Clone)]
enum PlaneSpec {
    /// point = bbox lerp, random direction
    General([f64; 3], [f64; 3]),
    /// axis plane through vertex `i % n`
    AxisThroughVertex(usize, usize),
    /// random direction through vertex `i % n`
    ThroughVertex(usize, [f64; 3]),
}

fn arb_dir() -> impl Strategy<Value = [f64; 3]> {
    (-1.0..1.0f64, -1.0..1.0f64, -1.0..1.0f64)
        .prop_filter("non-zero", |(x, y, z)| x * x + y * y + z * z > 1e-3)
        .prop_map(|(x, y, z)| [x, y, z])
}

fn arb_plane_spec() -> impl Strategy<Value = PlaneSpec> {
    prop_oneof![
        3 => ((0.05..0.95f64, 0.05..0.95f64, 0.05..0.95f64), arb_dir())
            .prop_map(|((a, b, c), d)| PlaneSpec::General([a, b, c], d)),
        1 => (0usize..10_000, 0usize..3).prop_map(|(i, k)| PlaneSpec::AxisThroughVertex(i, k)),
        1 => (0usize..10_000, arb_dir()).prop_map(|(i, d)| PlaneSpec::ThroughVertex(i, d)),
    ]
}

fn plane_for(m: &Mesh, s: &PlaneSpec) -> Plane {
    let (lo, hi) = m.bounding_box().unwrap();
    match s {
        PlaneSpec::General(t, d) => {
            let p = [
                lo[0] + t[0] * (hi[0] - lo[0]),
                lo[1] + t[1] * (hi[1] - lo[1]),
                lo[2] + t[2] * (hi[2] - lo[2]),
            ];
            Plane::from_point_normal(p, *d).unwrap()
        }
        PlaneSpec::AxisThroughVertex(i, k) => {
            Plane::axis(*k, m.positions[i % m.positions.len()][*k])
        }
        PlaneSpec::ThroughVertex(i, d) => {
            Plane::from_point_normal(m.positions[i % m.positions.len()], *d).unwrap()
        }
    }
}

/// Manifold moves points near the plane slightly, the own cut keeps all input points and is held
/// to `tol`. Measured on thousands of random multi-cuts: the two cap areas of one cut face differ
/// by up to ~2.4e-6 relative (absolute ~1e-5..4e-4 on faces of 10..170 mm^2) because both sides
/// snap the boundary vertices separately, while volume sum, area-vector balance and "cap vertices
/// on the plane" (all checked with the same tolerance) hold. 1e-5 leaves headroom for that.
fn kernel_tol(k: KernelChoice, tol: f64) -> f64 {
    if k == KernelChoice::Own || k == KernelChoice::Auto {
        tol
    } else {
        tol.max(1e-5)
    }
}

fn check(m: &Mesh, plane: Plane, tol: f64) -> Result<(), TestCaseError> {
    for k in kernels() {
        eprintln!("kernel {k:?}, plane {plane:?}");
        let s = Splitter::new(k);
        let o = match s.split(m, &plane) {
            Ok(o) => o,
            // Manifold refuses planes containing input faces (documented); Auto/Own must not
            Err(EngineError::Kernel(KernelError::Rejected(_)))
                if k != KernelChoice::Own && k != KernelChoice::Auto =>
            {
                continue
            }
            Err(e) => return Err(TestCaseError::fail(format!("{k:?}: {e}"))),
        };
        let sp = &o.split;
        let pieces: Vec<&Piece> = [&sp.below, &sp.above]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect();
        prop_assert!(!pieces.is_empty());
        check_clean_cut(m, &pieces, &sp.faces, &[plane], kernel_tol(k, tol));
        if !sp.below.is_empty() && !sp.above.is_empty() {
            let cap: f64 = sp.faces.iter().map(|f| f.area[0]).sum();
            let xs = cross_section_from_surface(&sp.below, &plane);
            prop_assert!(
                rel_close(cap, xs, kernel_tol(k, tol)),
                "{:?}: cap {} vs cross-section {}",
                k,
                cap,
                xs
            );
        }
        let o2 = s.split(m, &plane).unwrap();
        prop_assert_eq!(&o.split.below, &o2.split.below, "{:?} not deterministic", k);
        prop_assert_eq!(&o.split.above, &o2.split.above);
        prop_assert_eq!(&o.split.faces, &o2.split.faces);
    }
    Ok(())
}

/// `PROPTEST_CASES` overrides the default of 96 cases per property.
fn cases() -> u32 {
    std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(96)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: cases(), ..ProptestConfig::default() })]

    #[test]
    fn reference_models_any_plane(model in arb_ref_model(), (tf, _) in arb_similarity_transform(), spec in arb_plane_spec()) {
        let m = model.mesh.transformed(&tf);
        let plane = plane_for(&m, &spec);
        check(&m, plane, 1e-8)?;
    }

    #[test]
    fn painted_meshes_keep_attribute_areas(m in arb_painted_mesh(4), spec in arb_plane_spec()) {
        let plane = plane_for(&m, &spec);
        check(&m, plane, 1e-8)?;
    }

    #[test]
    fn multi_cut_volume_and_watertight(model in arb_ref_model(), specs in proptest::collection::vec(arb_plane_spec(), 1..4)) {
        let m = &model.mesh;
        let planes: Vec<Plane> = specs.iter().map(|s| plane_for(m, s)).collect();
        for k in kernels() {
            eprintln!("kernel {k:?}, planes {planes:?}");
            let t = match Splitter::new(k).split_multi(m, &planes) {
                Ok(t) => t,
                Err(EngineError::Kernel(KernelError::Rejected(_))) if k != KernelChoice::Own && k != KernelChoice::Auto => continue,
                Err(e) => return Err(TestCaseError::fail(format!("{k:?}: {e}"))),
            };
            let pieces: Vec<&Piece> = t.leaves().iter().map(|(_, p)| *p).collect();
            check_clean_cut(m, &pieces, &t.faces, &planes, kernel_tol(k, 1e-8));
            // every face number appears on both sides somewhere
            for f in &t.faces {
                prop_assert!(!f.pieces[0].is_empty() && !f.pieces[1].is_empty(), "face {} lost a side", f.number);
            }
        }
    }
}
