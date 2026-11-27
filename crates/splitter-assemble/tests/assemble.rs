//! End-to-end checks: split a reference model, scatter the parts, reassemble, compare with the original.

mod common;

use common::*;
use splitter_assemble::math::{normalize, Transform};
use splitter_assemble::refslice::{models, transformed};
use splitter_assemble::topo::surface_area;
use splitter_assemble::*;

fn weld_opts() -> BuildOptions {
    BuildOptions {
        mode: BodyMode::WeldSeams,
        fallback_to_bodies: false,
        ..Default::default()
    }
}

#[test]
fn by_origin_restores_blob_slabs_exactly() {
    let model = models::blob(25.0, 4);
    let pieces = slabs(
        &model,
        [0.3, 0.2, 0.1],
        [0.2, 0.3, 0.93],
        &[-9.0, 1.5, 11.0],
    );
    assert_eq!(pieces.len(), 4);
    let sc = scatter(&pieces, &mut Rng(7), true);
    let asm = assemble_by_origin(&sc.parts, &Tolerance::default());
    assert!(asm.warnings.is_empty(), "{:?}", asm.warnings);
    assert!(asm.unplaced().is_empty());
    assert_eq!(
        asm.fit
            .pairs
            .iter()
            .filter(|p| p.contact_area > 1.0)
            .count(),
        3
    );
    assert_eq!(asm.fit.max_penetration(), 0.0);

    let bodies = build(&sc.parts, &asm.transforms, &BuildOptions::default());
    assert!(bodies.is_watertight() && bodies.bodies.len() == 4);
    assert!((bodies.volume - model.signed_volume()).abs() < 1e-6 * model.signed_volume());
    assert!(hausdorff(&bodies.mesh, &model, false) < 1e-9);
    // area balance: every seam face exists twice
    let caps: f64 = asm.fit.pairs.iter().map(|p| p.contact_area).sum();
    assert!(
        (bodies.area - surface_area(&model) - 2.0 * caps).abs() < 1e-3 * caps,
        "area balance"
    );
    for (i, b) in bodies.bodies.iter().enumerate() {
        assert!(bodies.mesh.tri_attr[b.triangles.clone()]
            .iter()
            .all(|&c| c == i as u32 + 1));
        assert!(bodies.tri_part[b.triangles.clone()]
            .iter()
            .all(|&p| p == i as u32));
    }

    let welded = build(&sc.parts, &asm.transforms, &weld_opts());
    assert!(
        welded.is_watertight(),
        "{:?} {:?}",
        welded.topology,
        welded.warnings
    );
    assert!((welded.volume - model.signed_volume()).abs() < 1e-6 * model.signed_volume());
    assert!((welded.area - surface_area(&model)).abs() < 1e-6 * surface_area(&model));
    assert!(hausdorff(&welded.mesh, &model, true) < 1e-9);
    let mut colours: Vec<u32> = welded.mesh.tri_attr.clone();
    colours.sort_unstable();
    colours.dedup();
    assert_eq!(colours, vec![1, 2, 3, 4]);
}

#[test]
fn by_origin_handles_all_reference_models_with_crossing_cuts() {
    let planes = [
        ([3.1, 2.2, 1.3], normalize([0.9, 0.2, 0.3])),
        ([1.7, 4.9, 3.2], normalize([-0.2, 0.3, 0.9])),
    ];
    let boxy = [
        ([14.1, 9.2, 5.3], normalize([0.9, 0.2, 0.3])),
        ([11.7, 10.9, 6.2], normalize([-0.2, 0.3, 0.9])),
    ];
    let cases: Vec<(&str, Mesh, &[_])> = vec![
        (
            "cuboid",
            models::cuboid([0.0; 3], [30.0, 20.0, 12.0]),
            &boxy,
        ),
        ("icosphere", models::icosphere(18.0, 3), &planes),
        ("blob", models::blob(20.0, 3), &planes),
        ("torus", models::torus(20.0, 6.0, 48, 20), &planes),
        ("l_bracket", models::l_bracket(), &boxy),
        ("hollow_box", models::hollow_box(), &boxy),
    ];
    for (k, (name, model, planes)) in cases.iter().enumerate() {
        let pieces = split(model, planes);
        assert!(pieces.len() >= 3, "{name}: {} pieces", pieces.len());
        for p in &pieces {
            assert!(watertight(p), "{name}: piece not watertight");
        }
        let vol: f64 = pieces.iter().map(|p| p.signed_volume()).sum();
        assert!(
            (vol - model.signed_volume()).abs() < 1e-9 * model.signed_volume().abs().max(1.0),
            "{name}: volume balance"
        );
        let sc = scatter(&pieces, &mut Rng(100 + k as u64), true);
        let asm = assemble_by_origin(&sc.parts, &Tolerance::default());
        assert!(asm.warnings.is_empty(), "{name}: {:?}", asm.warnings);
        let bodies = build(&sc.parts, &asm.transforms, &BuildOptions::default());
        assert!(bodies.is_watertight(), "{name}");
        assert!(hausdorff(&bodies.mesh, model, false) < 1e-9, "{name}");
        assert!(
            (bodies.volume - model.signed_volume()).abs() < 1e-6 * model.signed_volume(),
            "{name}"
        );
        // Grid cuts weld completely (every seam is 1:1 after both cuts).
        let welded = build(&sc.parts, &asm.transforms, &weld_opts());
        assert!(welded.is_watertight(), "{name}: weld {:?}", welded.topology);
        assert!(
            (welded.area - surface_area(model)).abs() < 1e-6 * surface_area(model),
            "{name}: welded area"
        );
        assert!(
            hausdorff(&welded.mesh, model, true) < 1e-9,
            "{name}: {}",
            hausdorff(&welded.mesh, model, true)
        );
    }
}

#[test]
fn by_origin_reports_missing_shifted_and_foreign_parts() {
    let model = models::blob(25.0, 3);
    let pieces = slabs(&model, [0.0; 3], [0.1, 0.2, 0.97], &[-8.0, 2.0, 12.0]);
    let sc = scatter(&pieces, &mut Rng(3), true);
    let tol = Tolerance::default();

    // one piece lost
    let mut parts = sc.parts.clone();
    parts.remove(1);
    let asm = assemble_by_origin(&parts, &tol);
    assert!(
        asm.warnings.contains(&Warning::MissingPieces {
            model: "job-test".into(),
            missing: vec![1]
        }),
        "{:?}",
        asm.warnings
    );
    assert!(asm.warnings.contains(&Warning::Isolated { part: 0 }));

    // one piece's transform is off by 0.3 mm along the cut normal (gap) / into the neighbour (overlap)
    for (shift, gap) in [(0.3, true), (-0.3, false)] {
        let mut parts = sc.parts.clone();
        let n = normalize([0.1, 0.2, 0.97]);
        let t = parts[3].original_transform.unwrap();
        parts[3].original_transform =
            Some(Transform::translation([n[0] * shift, n[1] * shift, n[2] * shift]).after(&t));
        let asm = assemble_by_origin(&parts, &tol);
        if gap {
            assert!(asm.warnings.iter().any(|w| matches!(w, Warning::Gap { a: 2, b: 3, gap, .. } if (gap - 0.3).abs() < 0.01)), "{:?}", asm.warnings);
        } else {
            assert!(asm.warnings.iter().any(|w| matches!(w, Warning::Overlap { a: 2, b: 3, depth } if (depth - 0.3).abs() < 0.02)), "{:?}", asm.warnings);
        }
    }

    // duplicate piece, part without metadata, part of another job, stale record
    let mut parts = sc.parts.clone();
    parts.push(parts[0].clone());
    parts.push(Part::new(
        "foreign",
        models::cuboid([0.0; 3], [5.0, 5.0, 5.0]),
    ));
    let mut other = parts[2].clone();
    other.source_object = Some("job-other".into());
    parts.push(other);
    let asm = assemble_by_origin(&parts, &tol);
    assert!(asm
        .warnings
        .contains(&Warning::DuplicatePiece { part: 4, other: 0 }));
    assert!(asm.warnings.contains(&Warning::MissingOrigin { part: 5 }));
    assert!(asm
        .warnings
        .iter()
        .any(|w| matches!(w, Warning::MixedModels { models } if models.len() == 2)));
    assert!(asm.warnings.contains(&Warning::Unplaced { part: 6 }));
    assert_eq!(asm.unplaced(), vec![4, 5, 6]);

    let o = Origin::for_part("job", "p", 0, 1, &Transform::IDENTITY, &pieces[0]);
    let baked = transformed(&pieces[0], &Transform::translation([10.0, 0.0, 0.0]));
    let (stale, fresh) = Part::with_origin("baked", baked, &o);
    assert!(!fresh && stale.original_transform.is_none());
}

#[test]
fn by_faces_restores_scattered_blob_slabs() {
    let model = models::blob(25.0, 4);
    let pieces = slabs(
        &model,
        [0.3, 0.2, 0.1],
        [0.2, 0.3, 0.93],
        &[-9.0, 1.5, 11.0],
    );
    let sc = scatter(&pieces, &mut Rng(11), false);
    let prop = propose_arrangement(&sc.parts, None, &MatchOptions::default());
    assert!(
        prop.unplaced.is_empty(),
        "{:?} {:?}",
        prop.conflicts,
        prop.warnings
    );
    assert_eq!(prop.steps.len(), 3);
    assert!(prop.quality > 0.999, "quality {}", prop.quality);
    assert!(prop.warnings.is_empty(), "{:?}", prop.warnings);
    let err = placement_error(&pieces, &sc, &prop.transforms, 0);
    assert!(err < 1e-6, "placement error {err}");

    // result lies in the frame of the anchor part: map back and compare with the original
    let welded = build(&sc.parts, &prop.transforms, &weld_opts());
    assert!(welded.is_watertight(), "{:?}", welded.topology);
    let anchor = prop
        .transforms
        .iter()
        .position(|t| *t == Some(Transform::IDENTITY))
        .expect("anchor has identity");
    let back = transformed(&welded.mesh, &sc.scatter[anchor].inverse().unwrap());
    assert!(hausdorff(&back, &model, true) < 1e-6);
    assert!((welded.volume - model.signed_volume()).abs() < 1e-6 * model.signed_volume());
    assert!((welded.area - surface_area(&model)).abs() < 1e-6 * surface_area(&model));
    assert!(
        welded.fit.as_ref().unwrap().is_clean(),
        "{:?}",
        welded.fit.unwrap().warnings
    );
}

#[test]
fn by_faces_grid_cut_l_bracket_and_hollow_box() {
    for (name, model, planes) in [
        (
            "l_bracket",
            models::l_bracket(),
            [
                ([21.3, 9.2, 5.3], normalize([1.0, 0.15, 0.1])),
                ([9.7, 14.9, 6.2], normalize([-0.1, 0.2, 1.0])),
            ],
        ),
        (
            "hollow_box",
            models::hollow_box(),
            [
                ([14.1, 9.2, 5.3], normalize([0.9, 0.2, 0.3])),
                ([11.7, 10.9, 8.2], normalize([-0.2, 0.3, 0.9])),
            ],
        ),
    ] {
        let pieces = split(&model, &planes);
        let sc = scatter(&pieces, &mut Rng(21), false);
        let prop = propose_arrangement(&sc.parts, None, &MatchOptions::default());
        assert!(prop.unplaced.is_empty(), "{name}: {:?}", prop.conflicts);
        let bodies = build(&sc.parts, &prop.transforms, &BuildOptions::default());
        let anchor = prop
            .transforms
            .iter()
            .position(|t| *t == Some(Transform::IDENTITY))
            .unwrap();
        let back = transformed(&bodies.mesh, &sc.scatter[anchor].inverse().unwrap());
        // Box-like models have congruent faces, so several arrangements are geometrically valid;
        // the proposal must at least be free of overlap and reproduce the volume.
        assert_eq!(
            bodies.fit.as_ref().unwrap().max_penetration(),
            0.0,
            "{name}"
        );
        assert!(
            (bodies.volume - model.signed_volume()).abs() < 1e-6 * model.signed_volume(),
            "{name}"
        );
        if name == "hollow_box" {
            assert!(
                hausdorff(&back, &model, false) < 1e-6,
                "{name}: {}",
                hausdorff(&back, &model, false)
            );
            assert!(prop.confirmations >= 1, "{name}: loop closure expected");
        }
    }
}

#[test]
fn by_faces_tolerates_vertex_noise() {
    let model = models::blob(25.0, 4);
    let pieces = slabs(
        &model,
        [0.3, 0.2, 0.1],
        [0.2, 0.3, 0.93],
        &[-9.0, 1.5, 11.0],
    );
    let mut rng = Rng(5);
    let mut sc = scatter(&pieces, &mut rng, false);
    let amp = 0.01;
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
    assert!(prop.unplaced.is_empty(), "{:?}", prop.conflicts);
    let err = placement_error(&pieces, &sc, &prop.transforms, 0);
    assert!(err < 0.1, "placement error {err} mm with {amp} mm noise");
    assert!(prop.quality > 0.9, "quality {}", prop.quality);
}

#[test]
fn by_faces_with_a_lost_part_leaves_the_rest_unplaced_but_reports_it() {
    let model = models::blob(25.0, 3);
    let pieces = slabs(&model, [0.0; 3], [0.1, 0.2, 0.97], &[-8.0, 2.0, 12.0]);
    let sc = scatter(&pieces, &mut Rng(13), false);
    let mut parts = sc.parts.clone();
    parts.remove(2); // pieces 0-1 still fit, piece 3 has no partner
    let prop = propose_arrangement(&parts, None, &MatchOptions::default());
    assert_eq!(prop.steps.len(), 1);
    assert_eq!(prop.unplaced, vec![2]);
    assert!(prop.warnings.contains(&Warning::Unplaced { part: 2 }));
    assert!(prop.quality < 0.7);
    let r = build(&parts, &prop.transforms, &BuildOptions::default());
    assert_eq!(r.bodies.len(), 2);
}

#[test]
fn by_faces_detects_a_mirrored_part() {
    let model = models::blob(25.0, 4);
    let pieces = slabs(&model, [0.3, 0.2, 0.1], [0.9, 0.3, 0.2], &[-7.0, 6.0]);
    let mut sc = scatter(&pieces, &mut Rng(17), false);
    let mirror = Transform::mirror([3.0, 1.0, 2.0], [0.2, 1.0, 0.1]);
    sc.parts[2].mesh = transformed(&sc.parts[2].mesh, &mirror);
    let strict = MatchOptions {
        min_quality: 0.99,
        ..Default::default()
    };
    let prop = propose_arrangement(&sc.parts, None, &strict);
    assert_eq!(prop.unplaced, vec![2], "{:?}", prop.conflicts);
    assert!(
        prop.conflicts
            .iter()
            .any(|c| matches!(c, Conflict::MirroredPart { b, .. } if b.part == 2)),
        "{:?}",
        prop.conflicts
    );

    let allow = MatchOptions {
        allow_mirror: true,
        ..strict
    };
    let prop = propose_arrangement(&sc.parts, None, &allow);
    assert!(prop.unplaced.is_empty());
    assert!(prop.warnings.contains(&Warning::Mirrored { part: 2 }));
    assert!(prop.transforms[2].unwrap().mirrors());
    let r = build(&sc.parts, &prop.transforms, &weld_opts());
    assert!(
        r.is_watertight()
            && (r.volume - model.signed_volume()).abs() < 1e-6 * model.signed_volume()
    );
}

#[test]
fn hybrid_origin_plus_face_matching() {
    let model = models::blob(25.0, 4);
    let pieces = slabs(
        &model,
        [0.3, 0.2, 0.1],
        [0.2, 0.3, 0.93],
        &[-9.0, 1.5, 11.0],
    );
    let mut sc = scatter(&pieces, &mut Rng(23), true);
    sc.parts[1].original_transform = None; // metadata lost for one part
    let asm = assemble_by_origin(&sc.parts, &Tolerance::default());
    assert_eq!(asm.unplaced(), vec![1]);
    let prop = propose_arrangement(&sc.parts, Some(&asm.transforms), &MatchOptions::default());
    assert!(prop.unplaced.is_empty(), "{:?}", prop.conflicts);
    // fixed parts did not move, the lost one is back in the original frame
    for i in [0, 2, 3] {
        assert_eq!(prop.transforms[i], asm.transforms[i]);
    }
    let r = build(&sc.parts, &prop.transforms, &weld_opts());
    assert!(r.is_watertight());
    assert!(hausdorff(&r.mesh, &model, true) < 1e-6);
    assert!(prop.confirmations >= 1);
}

#[test]
fn connector_holes_act_as_markers_on_a_round_seam() {
    // Cylinder-like body (icosphere cut twice gives discs; use a round prism) with two bores of
    // different distance from the centre: the outline alone leaves the rotation open.
    let n = 64;
    let circle: Vec<[f64; 2]> = (0..n)
        .map(|i| {
            let a = std::f64::consts::TAU * i as f64 / n as f64;
            [15.0 * a.cos(), 15.0 * a.sin()]
        })
        .collect();
    let rod = models::extrude(&circle, 0.0, 30.0);
    let square = |cx: f64, cy: f64, h: f64, z0: f64, z1: f64| {
        let mut m = models::cuboid([cx - h, cy - h, z0], [cx + h, cy + h, z1]);
        for t in &mut m.triangles {
            t.swap(1, 2); // cavity: inward-oriented
        }
        m
    };
    // Blind holes crossing the seam plane z = 14.3 (closed pockets inside the rod).
    let model = models::merge(&[
        rod,
        square(7.0, 0.0, 1.5, 9.0, 20.0),
        square(-2.0, 9.0, 1.0, 10.0, 19.0),
    ]);
    let pieces = slabs(&model, [0.0, 0.0, 14.3], [0.0, 0.0, 1.0], &[0.0]);
    assert_eq!(pieces.len(), 2);
    let sc = scatter(&pieces, &mut Rng(29), false);
    let prop = propose_arrangement(&sc.parts, None, &MatchOptions::default());
    assert!(prop.unplaced.is_empty());
    let step = &prop.steps[0];
    assert!(!step.ambiguous_rotation, "markers must fix the rotation");
    let m = prop
        .candidates
        .iter()
        .find(|c| c.fit.markers_matched == 2)
        .expect("both markers matched");
    assert!(m.fit.marker_rms.unwrap() < 1e-6);
    assert!(placement_error(&pieces, &sc, &prop.transforms, 0) < 1e-6);

    // Without the bores the same seam is reported as ambiguous.
    let plain = slabs(
        &models::extrude(&circle, 0.0, 30.0),
        [0.0, 0.0, 14.3],
        [0.0, 0.0, 1.0],
        &[0.0],
    );
    let sc = scatter(&plain, &mut Rng(29), false);
    let prop = propose_arrangement(&sc.parts, None, &MatchOptions::default());
    assert!(prop.steps[0].ambiguous_rotation);
    assert!(prop
        .warnings
        .iter()
        .any(|w| matches!(w, Warning::AmbiguousRotation { .. })));
}

#[test]
fn manual_mate_rotate_slide_snap_undo() {
    let model = models::blob(25.0, 4);
    let pieces = slabs(&model, [0.3, 0.2, 0.1], [0.2, 0.3, 0.93], &[1.5]);
    let sc = scatter(&pieces, &mut Rng(31), false);
    let mut s = ManualSession::new(&sc.parts, FaceOptions::default());
    assert!(!s.faces(0).is_empty() && !s.faces(1).is_empty());
    // pick by triangle, as a viewer would
    let tri0 = s.faces(0)[0].triangles[0] as usize;
    let fixed = s.pick_face(0, tri0).unwrap();
    let tri1 = s.faces(1)[0].triangles[3] as usize;
    let moving = s.pick_face(1, tri1).unwrap();
    assert!(s.pick_face(1, 0).is_some(), "any triangle yields a face");

    // free mate without snapping: faces touch, rotation as given
    let r = s
        .mate(&MateRequest {
            rotation_deg: 20.0,
            snap: Snap::None,
            ..MateRequest::new(moving, fixed)
        })
        .unwrap();
    assert!(!r.snapped && r.moved == vec![1] && r.rotation_deg == 20.0);
    let fit = s.check(&Tolerance::default());
    assert!(fit.pairs[0].contact_area > 100.0, "faces lie on each other");
    let free = s.transform(1).unwrap();

    // angle snapping
    let r = s
        .mate(&MateRequest {
            rotation_deg: 52.0,
            snap: Snap::Angle(15.0),
            ..MateRequest::new(moving, fixed)
        })
        .unwrap();
    assert_eq!(r.rotation_deg, 45.0);

    // contour snapping finds the true pose
    let r = s.mate(&MateRequest::new(moving, fixed)).unwrap();
    assert!(r.snapped && r.fit.unwrap().rms < 1e-6);
    let snapped = s.transform(1).unwrap();
    assert!(placement_error(&pieces, &sc, &s.transforms(), 0) < 1e-6);
    assert!(s.check(&Tolerance::default()).is_clean());

    // rotate about the normal and back, slide, gap
    let before = r.rotation_deg;
    let r = s.rotate(1, 30.0).unwrap();
    assert!((r.rotation_deg - before - 30.0).abs() < 1e-9);
    assert!(placement_error(&pieces, &sc, &s.transforms(), 0) > 1.0);
    s.rotate(1, -30.0).unwrap();
    assert!(placement_error(&pieces, &sc, &s.transforms(), 0) < 1e-6);
    s.slide(1, [2.0, -1.0]).unwrap();
    let e = placement_error(&pieces, &sc, &s.transforms(), 0);
    assert!(
        (e - 5.0f64.sqrt()).abs() < 1e-6,
        "slide moves by its length: {e}"
    );
    s.slide(1, [-2.0, 1.0]).unwrap();
    s.set_gap(1, 0.4).unwrap();
    assert!(s
        .check(&Tolerance::default())
        .warnings
        .iter()
        .any(|w| matches!(w, Warning::Gap { gap, .. } if (gap - 0.4).abs() < 1e-6)));

    // undo walks back through every change; redo forward again
    assert!(s.undo() && s.undo() && s.undo() && s.undo() && s.undo());
    assert_eq!(s.transform(1).unwrap(), snapped);
    assert!(s.undo() && s.undo());
    assert_eq!(s.transform(1).unwrap(), free);
    assert!(s.undo());
    assert_eq!(s.transform(1).unwrap(), Transform::IDENTITY);
    assert!(!s.undo() && s.can_redo());
    while s.redo() {}
    assert!(s
        .check(&Tolerance::default())
        .warnings
        .iter()
        .any(|w| matches!(w, Warning::Gap { .. })));
    s.undo();

    // errors
    assert_eq!(
        s.mate(&MateRequest::new(moving, moving)).unwrap_err(),
        ManualError::SamePart
    );
    assert_eq!(
        s.mate(&MateRequest::new(fixed, moving)).unwrap_err(),
        ManualError::Cycle
    );
    assert_eq!(s.rotate(0, 5.0).unwrap_err(), ManualError::NotMated);
    assert_eq!(
        s.mate(&MateRequest::new(FaceRef { part: 1, face: 99 }, fixed))
            .unwrap_err(),
        ManualError::UnknownFace
    );

    let r = s.build(&weld_opts());
    assert!(r.is_watertight());
}

#[test]
fn manual_attached_parts_follow() {
    let model = models::blob(25.0, 3);
    let pieces = slabs(&model, [0.0; 3], [0.1, 0.2, 0.97], &[-6.0, 7.0]);
    let sc = scatter(&pieces, &mut Rng(37), false);
    let mut s = ManualSession::new(&sc.parts, FaceOptions::default());
    // middle piece (1) has two faces; find the partners by registration quality
    let best = |s: &ManualSession, a: usize, b: usize| -> (FaceRef, FaceRef) {
        let mut best = (
            0.0,
            FaceRef { part: a, face: 0 },
            FaceRef { part: b, face: 0 },
        );
        for (i, fa) in s.faces(a).iter().enumerate() {
            for (j, fb) in s.faces(b).iter().enumerate() {
                if let Some(f) = register_faces(fa, fb, &RegisterOptions::default()) {
                    let q = f.quality * (fa.area.min(fb.area) / fa.area.max(fb.area));
                    if q > best.0 {
                        best = (
                            q,
                            FaceRef { part: a, face: i },
                            FaceRef { part: b, face: j },
                        );
                    }
                }
            }
        }
        (best.1, best.2)
    };
    let (f1, f2) = best(&s, 1, 2);
    s.mate(&MateRequest::new(f2, f1)).unwrap(); // 2 onto 1
    let (f0, f1b) = best(&s, 0, 1);
    let r = s.mate(&MateRequest::new(f1b, f0)).unwrap(); // 1 onto 0, 2 follows
    assert_eq!(r.moved, vec![1, 2]);
    assert!(placement_error(&pieces, &sc, &s.transforms(), 0) < 1e-6);
    // moving the root freely drags everything
    let moved = s
        .set_transform(0, Transform::translation([5.0, 0.0, 0.0]))
        .unwrap();
    assert_eq!(moved, vec![0, 1, 2]);
    assert!(placement_error(&pieces, &sc, &s.transforms(), 0) < 1e-6);
}
