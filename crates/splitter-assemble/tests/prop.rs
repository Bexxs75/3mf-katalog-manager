//! Property tests: random cuts, random scatter, reassembly must reproduce the original.

mod common;

use common::*;
use proptest::prelude::*;
use splitter_assemble::math::{dist, dot, normalize, Transform};
use splitter_assemble::refslice::models;
use splitter_assemble::topo::surface_area;
use splitter_assemble::*;

fn model(k: usize) -> (Mesh, [f64; 3], f64) {
    // (mesh, a point well inside the bounding box, spread for the cut points)
    match k {
        0 => (
            models::cuboid([0.0; 3], [30.0, 20.0, 12.0]),
            [15.0, 10.0, 6.0],
            4.0,
        ),
        1 => (models::icosphere(18.0, 3), [0.0; 3], 8.0),
        2 => (models::blob(20.0, 3), [0.0; 3], 6.0),
        3 => (models::torus(20.0, 6.0, 40, 16), [0.0; 3], 10.0),
        4 => (models::l_bracket(), [10.0, 8.0, 6.0], 4.0),
        _ => (models::hollow_box(), [15.0, 12.0, 10.0], 6.0),
    }
}

fn unit() -> impl Strategy<Value = [f64; 3]> {
    (-1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0)
        .prop_filter("not near zero", |v| {
            v.0 * v.0 + v.1 * v.1 + v.2 * v.2 > 0.05
        })
        .prop_map(|v| normalize([v.0, v.1, v.2]))
}

fn rigid() -> impl Strategy<Value = Transform> {
    (
        unit(),
        -3.1f64..3.1,
        -200.0f64..200.0,
        -200.0f64..200.0,
        -200.0f64..200.0,
    )
        .prop_map(|(axis, angle, x, y, z)| {
            Transform::translation([x, y, z]).after(&Transform::rotation(axis, angle))
        })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, max_shrink_iters: 0, failure_persistence: None, ..ProptestConfig::default() })]

    /// Any reference model, 1-3 arbitrary cuts, arbitrary scatter: the metadata puts every part
    /// back exactly; volume and surface balance hold; the result is closed.
    #[test]
    fn origin_reassembly_is_exact(k in 0usize..6, cuts in prop::collection::vec((unit(), -1.0f64..1.0, -1.0f64..1.0, -1.0f64..1.0), 1..4), seed in 1u64..u64::MAX) {
        let (mesh, centre, spread) = model(k);
        let planes: Vec<_> = cuts.iter().map(|(n, a, b, c)| ([centre[0] + a * spread, centre[1] + b * spread, centre[2] + c * spread], *n)).collect();
        let pieces = split(&mesh, &planes);
        // The reference slicer is only defined for generic plane positions.
        prop_assume!(pieces.iter().all(watertight));
        let volume = mesh.signed_volume();
        let sum: f64 = pieces.iter().map(|p| p.signed_volume()).sum();
        prop_assert!((sum - volume).abs() < 1e-9 * volume, "volume balance of the cut");

        let sc = scatter(&pieces, &mut Rng(seed), true);
        let asm = assemble_by_origin(&sc.parts, &Tolerance::default());
        prop_assert!(asm.unplaced().is_empty());
        prop_assert!(!asm.warnings.iter().any(|w| matches!(w, Warning::Overlap { .. } | Warning::Gap { .. } | Warning::MissingPieces { .. } | Warning::Mirrored { .. } | Warning::NonRigid { .. })), "{:?}", asm.warnings);
        prop_assert!(asm.fit.max_penetration() == 0.0);

        let bodies = build(&sc.parts, &asm.transforms, &BuildOptions::default());
        prop_assert!(bodies.is_watertight());
        prop_assert!((bodies.volume - volume).abs() < 1e-9 * volume);
        prop_assert!(hausdorff(&bodies.mesh, &mesh, false) < 1e-8);
        prop_assert!(bodies.area > surface_area(&mesh) || pieces.len() == 1);
        prop_assert_eq!(bodies.bodies.len(), pieces.len());

        let welded = build(&sc.parts, &asm.transforms, &BuildOptions { mode: BodyMode::WeldSeams, ..Default::default() });
        prop_assert!(welded.is_watertight(), "weld or fallback must be closed: {:?}", welded.topology);
        prop_assert!((welded.volume - volume).abs() < 1e-6 * volume);
        if welded.mode == BodyMode::WeldSeams {
            let area = surface_area(&mesh);
            prop_assert!((welded.area - area).abs() < 1e-6 * area, "welded area {} vs {}", welded.area, area);
            prop_assert!(hausdorff(&welded.mesh, &mesh, true) < 1e-8);
        }
    }

    /// Parts without metadata: slabs of the asymmetric blob are found again by their cut faces.
    #[test]
    fn face_matching_restores_blob_slabs(n in unit(), o1 in -9.0f64..-3.0, gap1 in 4.0f64..7.0, gap2 in 4.0f64..7.0, three in any::<bool>(), seed in 1u64..u64::MAX) {
        let mesh = models::blob(25.0, 3);
        let mut offsets = vec![o1, o1 + gap1];
        if three {
            offsets.push(o1 + gap1 + gap2);
        }
        let pieces = slabs(&mesh, [0.2, -0.1, 0.3], n, &offsets);
        prop_assume!(pieces.len() == offsets.len() + 1 && pieces.iter().all(watertight));
        let sc = scatter(&pieces, &mut Rng(seed), false);
        let prop = propose_arrangement(&sc.parts, None, &MatchOptions::default());
        prop_assert!(prop.unplaced.is_empty(), "{:?}", prop.conflicts);
        prop_assert!(prop.quality > 0.99, "quality {}", prop.quality);
        let err = placement_error(&pieces, &sc, &prop.transforms, 0);
        prop_assert!(err < 1e-5, "placement error {}", err);
        let welded = build(&sc.parts, &prop.transforms, &BuildOptions { mode: BodyMode::WeldSeams, fallback_to_bodies: false, ..Default::default() });
        prop_assert!(welded.is_watertight());
        prop_assert!((welded.volume - mesh.signed_volume()).abs() < 1e-6 * mesh.signed_volume());
        prop_assert!((welded.area - surface_area(&mesh)).abs() < 1e-6 * surface_area(&mesh));
    }

    /// Vertex noise (independent per part) still gives the right arrangement within tolerance.
    #[test]
    fn face_matching_survives_noise(n in unit(), o1 in -8.0f64..-2.0, gap in 5.0f64..9.0, amp in 0.0005f64..0.01, seed in 1u64..u64::MAX) {
        let mesh = models::blob(25.0, 3);
        let pieces = slabs(&mesh, [0.2, -0.1, 0.3], n, &[o1, o1 + gap]);
        prop_assume!(pieces.len() == 3 && pieces.iter().all(watertight));
        let mut rng = Rng(seed);
        let mut sc = scatter(&pieces, &mut rng, false);
        for p in &mut sc.parts {
            for v in &mut p.mesh.positions {
                for x in v.iter_mut() {
                    *x += rng.range(-amp, amp);
                }
            }
        }
        let opts = MatchOptions { faces: FaceOptions { dist_tol: 0.05, angle_tol_deg: 10.0, ..Default::default() }, ..Default::default() };
        let prop = propose_arrangement(&sc.parts, None, &opts);
        prop_assert!(prop.unplaced.is_empty(), "{:?}", prop.conflicts);
        let err = placement_error(&pieces, &sc, &prop.transforms, 0);
        prop_assert!(err < 0.02 + 15.0 * amp, "placement error {} at noise {}", err, amp);
    }

    /// Losing any one part never panics; what is left is reported consistently.
    #[test]
    fn losing_a_part_is_reported(n in unit(), lost in 0usize..4, seed in 1u64..u64::MAX, meta in any::<bool>()) {
        let mesh = models::blob(25.0, 3);
        let pieces = slabs(&mesh, [0.2, -0.1, 0.3], n, &[-7.0, 0.0, 7.0]);
        prop_assume!(pieces.len() == 4 && pieces.iter().all(watertight));
        let mut sc = scatter(&pieces, &mut Rng(seed), meta);
        sc.parts.remove(lost);
        if meta {
            let asm = assemble_by_origin(&sc.parts, &Tolerance::default());
            let expected = Warning::MissingPieces { model: "job-test".into(), missing: vec![lost as u32] };
            prop_assert!(asm.warnings.contains(&expected));
            prop_assert!(asm.unplaced().is_empty());
            let r = build(&sc.parts, &asm.transforms, &BuildOptions::default());
            prop_assert!(r.is_watertight() && r.bodies.len() == 3);
        } else {
            let prop = propose_arrangement(&sc.parts, None, &MatchOptions::default());
            let placed = 3 - prop.unplaced.len();
            // end piece lost: the other three still chain up; middle piece lost: one pair remains
            prop_assert_eq!(placed, if lost == 0 || lost == 3 { 3 } else { 2 }, "{:?}", prop.conflicts);
            prop_assert_eq!(prop.steps.len(), placed - 1);
            let r = build(&sc.parts, &prop.transforms, &BuildOptions::default());
            prop_assert_eq!(r.bodies.len(), placed);
            prop_assert!(r.fit.unwrap().max_penetration() == 0.0);
        }
    }

    #[test]
    fn transforms_invert_and_compose(a in rigid(), b in rigid(), p in (-100.0f64..100.0, -100.0f64..100.0, -100.0f64..100.0)) {
        let p = [p.0, p.1, p.2];
        let ab = a.after(&b);
        prop_assert!(dist(ab.apply(p), a.apply(b.apply(p))) < 1e-9);
        prop_assert!(dist(ab.inverse().unwrap().apply(ab.apply(p)), p) < 1e-9);
        prop_assert!(ab.orthonormal_error() < 1e-12 && !ab.mirrors());
    }

    /// The origin record survives JSON bit-exactly.
    #[test]
    fn origin_json_is_lossless(t in rigid(), index in 0u32..50, extra in 1u32..50, filament in proptest::option::of(1u32..17)) {
        let mesh = models::cuboid([0.0; 3], [3.0, 2.0, 1.0]);
        let mut o = Origin::for_part("m", "p", index, index + extra, &t, &mesh);
        o.filament = filament;
        let back = Origin::parse(&o.to_json()).unwrap();
        prop_assert_eq!(&back, &o);
        prop_assert_eq!(back.transform(), t);
    }

    /// A mate always is a rigid motion that puts the faces back to back.
    #[test]
    fn mate_is_rigid_and_antiparallel(move_b in rigid(), angle in -3.1f64..3.1, sx in -5.0f64..5.0, sy in -5.0f64..5.0, gap in 0.0f64..2.0) {
        let a = models::cuboid([0.0; 3], [10.0, 20.0, 30.0]);
        let b = splitter_assemble::refslice::transformed(&models::cuboid([0.0; 3], [7.0, 9.0, 11.0]), &move_b);
        let fa = &extract_planar_faces(&a, &FaceOptions::default())[0];
        let fb = &extract_planar_faces(&b, &FaceOptions::default())[0];
        let t = mate_transform(fa, fb, angle, [sx, sy], gap, false);
        prop_assert!(t.orthonormal_error() < 1e-9 && (t.det() - 1.0).abs() < 1e-9);
        let moved = fb.transformed(&t);
        prop_assert!(dot(moved.normal, fa.normal) < -1.0 + 1e-9);
        let d = [moved.centroid[0] - fa.centroid[0], moved.centroid[1] - fa.centroid[1], moved.centroid[2] - fa.centroid[2]];
        prop_assert!((dot(d, fa.normal) - gap).abs() < 1e-9);
        let (u, v) = fa.basis();
        prop_assert!((dot(d, u) - sx).abs() < 1e-9 && (dot(d, v) - sy).abs() < 1e-9);
    }
}

/// Seed that failed on the Windows runner (CI 27.11.2026): vertex noise, same input everywhere.
#[test]
fn face_matching_noise_windows_regression() {
    let (n, o1, gap, amp, seed) = (
        [0.692641442261808, 0.5853368026403194, 0.4214601522520132],
        -6.20332310674301,
        6.061129322547691,
        0.00628001267502512,
        2115720307670285930u64,
    );
    let mesh = models::blob(25.0, 3);
    let pieces = slabs(&mesh, [0.2, -0.1, 0.3], n, &[o1, o1 + gap]);
    assert!(pieces.len() == 3 && pieces.iter().all(watertight));
    let mut rng = Rng(seed);
    let mut sc = scatter(&pieces, &mut rng, false);
    for p in &mut sc.parts {
        for v in &mut p.mesh.positions {
            for x in v.iter_mut() {
                *x += rng.range(-amp, amp);
            }
        }
    }
    let opts = MatchOptions {
        faces: FaceOptions {
            dist_tol: 0.05,
            angle_tol_deg: 10.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let prop = propose_arrangement(&sc.parts, None, &opts);
    assert!(
        prop.unplaced.is_empty(),
        "unplaced {:?} conflicts {:?}",
        prop.unplaced,
        prop.conflicts
    );
    let err = placement_error(&pieces, &sc, &prop.transforms, 0);
    assert!(
        err < 0.02 + 15.0 * amp,
        "placement error {} at noise {}",
        err,
        amp
    );
}

/// Found by a 4000-case noise sweep: a seed on large triangles (5-triangle core) got a slab
/// thinner than the noise and split the cut face of part 0 into four pieces.
#[test]
fn face_matching_noise_split_face_regression() {
    let (n, o1, gap, amp, seed) = (
        [
            -0.9557312921134544,
            -0.1482920456820693,
            -0.25414005284994723,
        ],
        -3.240248153455875,
        5.651016346541934,
        0.009076032785673406,
        940094704603582u64,
    );
    let mesh = models::blob(25.0, 3);
    let pieces = slabs(&mesh, [0.2, -0.1, 0.3], n, &[o1, o1 + gap]);
    assert!(pieces.len() == 3 && pieces.iter().all(watertight));
    let mut rng = Rng(seed);
    let mut sc = scatter(&pieces, &mut rng, false);
    for p in &mut sc.parts {
        for v in &mut p.mesh.positions {
            for x in v.iter_mut() {
                *x += rng.range(-amp, amp);
            }
        }
    }
    let opts = MatchOptions {
        faces: FaceOptions {
            dist_tol: 0.05,
            angle_tol_deg: 10.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let prop = propose_arrangement(&sc.parts, None, &opts);
    assert!(
        prop.unplaced.is_empty(),
        "unplaced {:?} conflicts {:?}",
        prop.unplaced,
        prop.conflicts
    );
    let err = placement_error(&pieces, &sc, &prop.transforms, 0);
    assert!(
        err < 0.02 + 15.0 * amp,
        "placement error {} at noise {}",
        err,
        amp
    );
}

#[test]
fn origin_reassembly_three_cut_bracket() {
    let (mesh, centre, spread) = model(4);
    let cuts: [([f64; 3], f64, f64, f64); 3] = [
        (
            [0.7094757579007946, 0.6587606056901161, -0.2503569718259991],
            -0.7412066240073294,
            -0.4939047818565569,
            -0.7786733451026502,
        ),
        (
            [0.531843682825504, -0.7594748727661084, -0.37462009379571237],
            -0.773120539046803,
            0.24968681158780107,
            0.22268931229073183,
        ),
        (
            [
                -0.9506710655917827,
                -0.30397813090430625,
                0.061820878176458025,
            ],
            0.5759140201723105,
            0.9777741799051998,
            -0.4685585401772113,
        ),
    ];

    let planes: Vec<_> = cuts
        .iter()
        .map(|(n, a, b, c)| {
            (
                [
                    centre[0] + a * spread,
                    centre[1] + b * spread,
                    centre[2] + c * spread,
                ],
                *n,
            )
        })
        .collect();
    let pieces = split(&mesh, &planes);
    assert!(pieces.iter().all(watertight));
    let sc = scatter(&pieces, &mut Rng(18276601897440826102), true);
    let asm = assemble_by_origin(&sc.parts, &Tolerance::default());
    let welded = build(
        &sc.parts,
        &asm.transforms,
        &BuildOptions {
            mode: BodyMode::WeldSeams,
            ..Default::default()
        },
    );

    assert_eq!(welded.mode, BodyMode::WeldSeams);
    assert!(welded.is_watertight());
    assert!(hausdorff(&welded.mesh, &mesh, true) < 1e-8);
}
