//! Cross-crate proof: shared models cut by the fit crate, not our own reference slicer.
mod common;

use common::*;
use proptest::prelude::*;
use splitter_assemble::refslice::transformed;
use splitter_assemble::*;
use splitter_fit::{Plane, ReferenceSlicer, Slicer};
use splitter_testkit::{check::assert_watertight, models};

fn halves(mesh: &Mesh, z: f64) -> Vec<Mesh> {
    let (a, b) = ReferenceSlicer
        .cut(mesh, &Plane::new([0.0, 0.0, z], [0.0, 0.0, 1.0]), 99)
        .unwrap();
    for m in [&a, &b] {
        assert!(!m.triangles.is_empty());
        assert_watertight(m);
    }
    vec![a, b]
}

fn asymmetric_prism() -> Mesh {
    let mut mesh = models::extrude_polygon(
        &[
            [0.0, 0.0],
            [23.0, 0.0],
            [28.0, 7.0],
            [16.0, 21.0],
            [0.0, 13.0],
        ],
        12.0,
    );
    // A taper distinguishes cut contours from the external end faces. A straight extrusion
    // has congruent end faces, so its original arrangement is not identifiable from geometry.
    for p in &mut mesh.positions {
        let scale = 1.0 + 0.04 * p[2];
        p[0] *= scale;
        p[1] *= scale;
    }
    mesh
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 24, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn testkit_origin_roundtrip(z in 3.1f64..6.9, seed in 1u64..u64::MAX, mirrored in any::<bool>()) {
        // Every case exercises every model; no assumptions discard failed cuts.
        for mesh in [models::cuboid_grid([30.0, 20.0, 12.0], 3), models::icosphere(18.0, 2), models::l_shape()] {
            let pieces = halves(&mesh, z);
            let mut sc = scatter(&pieces, &mut Rng(seed), true);
            if mirrored {
                let mirror = Transform::mirror([0.0; 3], [1.0, 0.0, 0.0]);
                sc.parts[1].mesh = transformed(&sc.parts[1].mesh, &mirror);
                let restore = sc.scatter[1].inverse().unwrap().after(&mirror);
                let mut origin = Origin::for_part("job-test", "piece-1", 1, 2, &restore, &sc.parts[1].mesh);
                origin.filament = Some(2);
                sc.parts[1] = Part::with_origin("mirrored", sc.parts[1].mesh.clone(), &Origin::parse(&origin.to_json()).unwrap()).0;
            }
            let asm = assemble_by_origin(&sc.parts, &Tolerance::default());
            prop_assert!(asm.unplaced().is_empty());
            prop_assert_eq!(asm.warnings.contains(&Warning::Mirrored { part: 1 }), mirrored);
            for mode in [BodyMode::SeparateBodies, BodyMode::WeldSeams] {
                let out = build(&sc.parts, &asm.transforms, &BuildOptions { mode, fallback_to_bodies: false, ..Default::default() });
                prop_assert_eq!(out.mode, mode);
                prop_assert!(out.is_watertight(), "{:?}", out.topology);
                prop_assert!((out.volume - mesh.signed_volume()).abs() < 1e-7 * mesh.signed_volume());
                prop_assert!(hausdorff(&out.mesh, &mesh, mode == BodyMode::WeldSeams) < 1e-7);
                for (&attr, &part) in out.mesh.tri_attr.iter().zip(&out.tri_part) {
                    prop_assert_eq!(attr, part + 1);
                }
            }
            sc.parts.remove(1);
            let partial = assemble_by_origin(&sc.parts, &Tolerance::default());
            prop_assert!(partial.warnings.contains(&Warning::MissingPieces { model: "job-test".into(), missing: vec![1] }), "missing piece warning");
            let out = build(&sc.parts, &partial.transforms, &BuildOptions::default());
            prop_assert!(out.is_watertight());
            prop_assert!((out.volume - pieces[0].signed_volume()).abs() < 1e-7);
        }
    }

    #[test]
    fn testkit_foreign_contours(z in 3.1f64..6.9, seed in 1u64..u64::MAX, noise in 0.0f64..0.002) {
        let pieces = halves(&asymmetric_prism(), z);
        let mut sc = scatter(&pieces, &mut Rng(seed), false);
        let options = MatchOptions::default();
        let exact = propose_arrangement(&sc.parts, None, &options);
        prop_assert!(exact.unplaced.is_empty());
        prop_assert!(exact.quality > 0.99);
        prop_assert!(placement_error(&pieces, &sc, &exact.transforms, 0) < 1e-6);
        // Repeat with newly allocated hash tables: output ordering and geometry must be stable.
        let repeat = propose_arrangement(&sc.parts, None, &options);
        prop_assert_eq!(&exact, &repeat);
        prop_assert_eq!(exact.steps.len(), 1);
        let mut rng = Rng(seed);
        for part in &mut sc.parts {
            for p in &mut part.mesh.positions {
                for x in p { *x += rng.range(-noise, noise); }
            }
        }
        let noisy = propose_arrangement(&sc.parts, None, &MatchOptions {
            faces: FaceOptions { dist_tol: 0.05, angle_tol_deg: 10.0, ..Default::default() },
            ..options
        });
        prop_assert!(noisy.unplaced.is_empty());
        prop_assert!(placement_error(&pieces, &sc, &noisy.transforms, 0) < 0.05);
    }

    #[test]
    fn testkit_mirrored_foreign_contour(z in 3.1f64..5.9, seed in 1u64..u64::MAX) {
        let pieces = halves(&asymmetric_prism(), z);
        let mut sc = scatter(&pieces, &mut Rng(seed), false);
        let mirror = Transform::mirror([0.0; 3], [1.0, 0.0, 0.0]);
        sc.parts[0].mesh = transformed(&sc.parts[0].mesh, &mirror);
        sc.scatter[0] = mirror.after(&sc.scatter[0]);
        let strict = MatchOptions { min_quality: 0.99, ..Default::default() };
        let rejected = propose_arrangement(&sc.parts, None, &strict);
        prop_assert_eq!(rejected.unplaced.len(), 1);
        prop_assert!(rejected.conflicts.iter().any(|c| matches!(c, Conflict::MirroredPart { .. })), "mirror conflict");
        let allowed = propose_arrangement(&sc.parts, None, &MatchOptions { allow_mirror: true, ..strict });
        prop_assert!(allowed.unplaced.is_empty());
        prop_assert!(placement_error(&pieces, &sc, &allowed.transforms, 1) < 1e-6);
        let out = build(&sc.parts, &allowed.transforms, &BuildOptions { mode: BodyMode::WeldSeams, fallback_to_bodies: false, ..Default::default() });
        prop_assert!(out.is_watertight());
        prop_assert!((out.volume - asymmetric_prism().signed_volume()).abs() < 1e-6);
    }
}

#[test]
fn duplicate_identity_does_not_place_a_second_copy() {
    let pieces = halves(&asymmetric_prism(), 4.3);
    let mut sc = scatter(&pieces, &mut Rng(5), true);
    sc.parts[1].part_id = sc.parts[0].part_id.clone();
    let out = assemble_by_origin(&sc.parts, &Tolerance::default());
    assert_eq!(out.unplaced(), vec![1]);
    assert!(out
        .warnings
        .contains(&Warning::DuplicatePiece { part: 1, other: 0 }));
    assert!(out.warnings.contains(&Warning::MissingPieces {
        model: "job-test".into(),
        missing: vec![1]
    }));
}

#[test]
fn metadata_tolerance_and_validation_at_part_boundary() {
    let mesh = models::cube(10.0);
    let origin = Origin::for_part("m", "p", 0, 1, &Transform::IDENTITY, &mesh);
    for (shift, fresh) in [(0.0005, true), (0.002, false)] {
        let moved = transformed(&mesh, &Transform::translation([shift, 0.0, 0.0]));
        assert_eq!(Part::with_origin("p", moved, &origin).1, fresh);
    }
    for kind in 0..6 {
        let mut bad = origin.clone();
        match kind {
            0 => bad.v = 0,
            1 => bad.v = 2,
            2 => bad.filament = Some(0),
            3 => bad.check.as_mut().unwrap().bbox[0] = 20.0,
            4 => bad.transform[0] = f64::NAN,
            _ => bad.transform[0] = 0.0,
        }
        assert!(bad.validate().is_err());
        let (part, fresh) = Part::with_origin("p", mesh.clone(), &bad);
        assert!(!fresh);
        assert!(part.original_transform.is_none());
    }
}

#[test]
fn assembly_order_excludes_disconnected_groups() {
    let model = asymmetric_prism();
    let mut large = model.clone();
    for p in &mut large.positions {
        *p = p.map(|x| x * 3.0);
    }
    let mut pieces = halves(&model, 4.3);
    pieces.extend(halves(&large, 12.9));
    let sc = scatter(&pieces, &mut Rng(57), false);
    let proposal = propose_arrangement(&sc.parts, None, &MatchOptions::default());
    assert_eq!(proposal.unplaced, vec![0, 1]);
    assert_eq!(proposal.steps.len(), 1);
    for step in &proposal.steps {
        assert!(proposal.transforms[step.part].is_some());
        assert!(proposal.transforms[step.onto].is_some());
        assert!(step.moved.iter().all(|&i| proposal.transforms[i].is_some()));
    }
    assert!((proposal.quality - 0.5).abs() < 1e-6);
}
