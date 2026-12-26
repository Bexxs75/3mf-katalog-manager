//! End-to-end tests: plan -> execute with the reference slicer -> check properties.

mod common;

use common::{bed, check};
use proptest::prelude::*;
use splitter_fit::geom::{rot_z, rotation_between, Mat3};
use splitter_fit::testmodels::*;
use splitter_fit::*;
use splitter_mesh::Mesh;

#[test]
fn fitting_model_needs_no_cut() {
    let m = cuboid([0.0; 3], [100.0, 50.0, 20.0]);
    let p = check(&m, &bed(256.0, 256.0, 256.0), &FitOptions::default());
    assert_eq!(p.part_count, 1);
    assert!(p.cuts.is_empty() && p.faces.is_empty());
}

#[test]
fn beam_600_into_three() {
    let m = cuboid([0.0; 3], [600.0, 100.0, 100.0]);
    for orientation in [OrientationMode::Free, OrientationMode::Fixed] {
        for bed_rotation in [BedRotation::AxisOnly, BedRotation::Free] {
            let opts = FitOptions {
                orientation,
                bed_rotation,
                ..Default::default()
            };
            let p = check(&m, &bed(256.0, 256.0, 256.0), &opts);
            assert_eq!(p.part_count, 3, "{orientation:?} {bed_rotation:?}");
            for c in &p.cuts {
                assert!(c.plane.normal[0].abs() > 0.999, "cut across the beam");
                assert!((c.area_mm2 - 10_000.0).abs() < 1e-6);
            }
            assert_eq!(p.faces.len(), 2);
        }
    }
}

#[test]
fn one_metre_beam_part_count_is_minimal() {
    let m = cuboid([0.0; 3], [1000.0, 60.0, 40.0]);
    let spec = bed(220.0, 220.0, 250.0);
    let opts = FitOptions {
        orientation: OrientationMode::Fixed,
        bed_rotation: BedRotation::AxisOnly,
        ..Default::default()
    };
    let p = check(&m, &spec, &opts);
    // usable 216 mm -> ceil(1000 / 216) = 5
    assert_eq!(p.part_count, 5);
    // Diagonal placement: a 60 mm wide strip fits ~245 mm diagonally -> still 5, but
    // free orientation can stand pieces up (Z = 250 mm): ceil(1000 / 250) = 4.
    let p = check(&m, &spec, &FitOptions::default());
    assert_eq!(p.part_count, 4);
}

#[test]
fn dumbbell_is_cut_at_the_neck() {
    let m = dumbbell(300.0, 40.0, 10.0, 64);
    let p = check(&m, &bed(200.0, 200.0, 200.0), &FitOptions::default());
    assert_eq!(p.part_count, 2);
    let c = &p.cuts[0];
    let neck = std::f64::consts::PI * 100.0;
    assert!(
        (c.area_mm2 - neck).abs() / neck < 0.01,
        "cut area {} (neck {neck})",
        c.area_mm2
    );
}

#[test]
fn thin_plate_is_avoided() {
    let m = blocks_with_thin_plate(400.0, 150.0, 80.0, 80.0, 20.0, 1.0, 10.0);
    let spec = bed(256.0, 256.0, 256.0);
    let opts = FitOptions {
        orientation: OrientationMode::Fixed,
        ..Default::default()
    };
    let p = check(&m, &spec, &opts);
    assert_eq!(p.part_count, 2);
    assert_eq!(p.cuts[0].thin_regions, 0, "{:?}", p.cuts[0]);
    // The cut goes through the gap behind the plate: only the 80 x 20 neck is cut.
    assert!(
        (p.cuts[0].area_mm2 - 1600.0).abs() < 1e-6,
        "{:?}",
        p.cuts[0]
    );
    assert!(!p
        .warnings
        .iter()
        .any(|w| matches!(w, PlanWarning::ThinCut { .. })));
    // Without the penalty the balanced middle cut through neck and plate wins.
    let mut o2 = opts.clone();
    o2.weights.thin = 0.0;
    let p2 = check(&m, &spec, &o2);
    assert_eq!(p2.cuts[0].thin_regions, 1, "{:?}", p2.cuts[0]);
    // Two section regions -> two numbered faces from one cut.
    assert_eq!(p2.faces.len(), 2);
}

#[test]
fn keep_out_and_margin_respected() {
    let mut spec = bed(250.0, 250.0, 250.0);
    spec.margin = 5.0;
    spec.keep_outs
        .push(KeepOut::rect([0.0, 0.0], [250.0, 100.0]));
    let m = cuboid([0.0; 3], [300.0, 40.0, 40.0]);
    let opts = FitOptions {
        bed_rotation: BedRotation::AxisOnly,
        orientation: OrientationMode::Fixed,
        ..Default::default()
    };
    let p = check(&m, &spec, &opts);
    assert_eq!(p.part_count, 2);
    for part in &p.parts {
        assert!(part.placement.as_ref().unwrap().position[1] >= 105.0 - 1e-9);
    }
}

#[test]
fn round_bed() {
    let mut spec = bed(1.0, 1.0, 300.0);
    spec.bed = BedShape::Circle { diameter: 200.0 };
    let m = cuboid([0.0; 3], [300.0, 30.0, 30.0]);
    // Free orientation stands the 300 mm beam upright (Z = 300) -> one part.
    assert_eq!(check(&m, &spec, &FitOptions::default()).part_count, 1);
    let opts = FitOptions {
        orientation: OrientationMode::Fixed,
        ..Default::default()
    };
    assert_eq!(check(&m, &spec, &opts).part_count, 2);
}

#[test]
fn tall_cylinder_fixed_gets_horizontal_cuts() {
    let m = revolve_cylinder(40.0, 0.0, 500.0, 96);
    let opts = FitOptions {
        orientation: OrientationMode::Fixed,
        ..Default::default()
    };
    let p = check(&m, &bed(200.0, 200.0, 200.0), &opts);
    assert_eq!(p.part_count, 3);
    assert!(p.cuts.iter().all(|c| c.plane.normal[2].abs() > 0.999));
}

#[test]
fn u_shape_component_split_and_numbering() {
    // U lying flat: arms along +Y; a cut across both arms gives two pieces on one side.
    let u = [
        [0.0, 0.0],
        [300.0, 0.0],
        [300.0, 400.0],
        [220.0, 400.0],
        [220.0, 80.0],
        [80.0, 80.0],
        [80.0, 400.0],
        [0.0, 400.0],
    ];
    let m = extrude(&u, 0.0, 20.0);
    let opts = FitOptions {
        orientation: OrientationMode::Fixed,
        bed_rotation: BedRotation::AxisOnly,
        ..Default::default()
    };
    let p = check(&m, &bed(320.0, 256.0, 100.0), &opts);
    assert!(
        p.faces.len() > p.cuts.len(),
        "a cut through both arms creates two faces"
    );
    assert_eq!(p.part_count, 3);
}

fn rotated_beam(r: &Mat3) -> Mesh {
    transformed(
        &cuboid([-300.0, -20.0, -15.0], [300.0, 20.0, 15.0]),
        r,
        [0.0, 0.0, 200.0],
    )
}

#[test]
fn arbitrary_planes_cut_oblique_beam_square() {
    // Beam turned 30 degrees about Z; axis-aligned cuts would be oblique and larger.
    let m = rotated_beam(&rot_z(30f64.to_radians()));
    let spec = bed(256.0, 256.0, 256.0);
    let base = FitOptions {
        orientation: OrientationMode::Fixed,
        search_orientation: false,
        ..Default::default()
    };
    let axis = check(&m, &spec, &base);
    let arb = check(
        &m,
        &spec,
        &FitOptions {
            cut_mode: CutMode::Arbitrary,
            ..base.clone()
        },
    );
    let section = 40.0 * 30.0;
    assert!(
        arb.cuts.iter().all(|c| (c.area_mm2 - section).abs() < 1.0),
        "{:?}",
        arb.cuts
    );
    assert!(axis.total_cut_area_mm2 > arb.total_cut_area_mm2);
    // Orientation search (fixed mode turns about Z) reaches the same with axis cuts.
    let searched = check(
        &m,
        &spec,
        &FitOptions {
            search_orientation: true,
            ..base
        },
    );
    assert!((searched.total_cut_area_mm2 - arb.total_cut_area_mm2).abs() < 1.0);
}

#[test]
fn free_orientation_aligns_tilted_beam() {
    let r = rotation_between(
        [1.0, 0.0, 0.0],
        splitter_fit::geom::normalize([1.0, 0.7, 0.9]),
    );
    let m = rotated_beam(&r);
    let p = check(&m, &bed(256.0, 256.0, 256.0), &FitOptions::default());
    assert!(
        p.cuts.iter().all(|c| (c.area_mm2 - 1200.0).abs() < 1.0),
        "{:?}",
        p.cuts
    );
    // 600 mm: two 300 mm pieces lie diagonally on the 256 mm bed.
    assert_eq!(p.part_count, 2);
}

#[test]
fn l_shape_large() {
    let l = [
        [0.0, 0.0],
        [500.0, 0.0],
        [500.0, 80.0],
        [80.0, 80.0],
        [80.0, 500.0],
        [0.0, 500.0],
    ];
    let m = extrude(&l, 0.0, 30.0);
    let p = check(&m, &bed(256.0, 256.0, 256.0), &FitOptions::default());
    assert!(p.part_count <= 4, "{}", p.part_count);
}

#[test]
fn part_limit_reports_unfit_parts() {
    let m = cuboid([0.0; 3], [2000.0, 50.0, 50.0]);
    let opts = FitOptions {
        max_parts: 4,
        ..Default::default()
    };
    let p = plan_fit(&m, &bed(200.0, 200.0, 200.0), &opts, &ReferenceSlicer).unwrap();
    assert!(!p.all_fit);
    assert!(p.parts.len() <= 4);
    assert!(p
        .warnings
        .iter()
        .any(|w| matches!(w, PlanWarning::PartLimitReached { .. })));
}

#[test]
fn invalid_printer_is_rejected() {
    let m = cuboid([0.0; 3], [10.0, 10.0, 10.0]);
    let mut s = bed(100.0, 100.0, 100.0);
    s.margin = 60.0;
    assert!(matches!(
        plan_fit(&m, &s, &FitOptions::default(), &ReferenceSlicer),
        Err(PlanError::Printer(_))
    ));
}

/// Regression (proptest, 26.11.): free orientation + arbitrary planes + 0/90 degree bed gave
/// 18 parts for a plate that needs 6 with axis cuts.
#[test]
fn arbitrary_never_worse_than_axis_aligned() {
    let m = cuboid(
        [0.0; 3],
        [569.9383479719563, 294.22851464338413, 32.90737334234119],
    );
    let mut spec = bed(282.5419101937239, 218.96226362092062, 251.5218866345936);
    spec.margin = 0.0;
    let axis = FitOptions {
        bed_rotation: BedRotation::AxisOnly,
        ..Default::default()
    };
    let arb = FitOptions {
        cut_mode: CutMode::Arbitrary,
        ..axis.clone()
    };
    let pa = check(&m, &spec, &axis);
    let pb = check(&m, &spec, &arb);
    assert!(
        pb.score <= pa.score + 1e-9,
        "arbitrary {} vs axis {}",
        pb.score,
        pa.score
    );
    assert!(pb.part_count <= 6, "{}", pb.part_count);
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 48, ..ProptestConfig::default() })]

    #[test]
    fn random_boxes(
        ex in 20.0f64..700.0, ey in 20.0f64..400.0, ez in 20.0f64..400.0,
        bx in 120.0f64..320.0, by in 120.0f64..320.0, bz in 120.0f64..320.0,
        margin in 0.0f64..5.0, fixed in any::<bool>(), axis_only in any::<bool>(), arbitrary in any::<bool>(),
        turn in 0.0f64..90.0,
    ) {
        let m = transformed(&cuboid([0.0; 3], [ex, ey, ez]), &rot_z(turn.to_radians()), [10.0, 20.0, 0.0]);
        let mut spec = bed(bx, by, bz);
        spec.margin = margin;
        let opts = FitOptions {
            orientation: if fixed { OrientationMode::Fixed } else { OrientationMode::Free },
            bed_rotation: if axis_only { BedRotation::AxisOnly } else { BedRotation::Free },
            cut_mode: if arbitrary { CutMode::Arbitrary } else { CutMode::AxisAligned },
            max_parts: 200,
            ..Default::default()
        };
        let p = check(&m, &spec, &opts);
        // Upper bound: axis-aligned grid of the bounding box (turned box -> its AABB).
        let (lo, hi) = m.bounding_box().unwrap();
        let (ux, uy) = spec.usable_extent();
        let grid = ((hi[0]-lo[0]) / ux).ceil().max(1.0) * ((hi[1]-lo[1]) / uy).ceil().max(1.0) * ((hi[2]-lo[2]) / bz).ceil().max(1.0);
        prop_assert!(p.part_count as f64 <= grid * 2.0 + 1.0, "parts {} grid {}", p.part_count, grid);
    }

    #[test]
    fn random_dumbbells(len in 150.0f64..1000.0, rb in 15.0f64..60.0, neck in 4.0f64..14.0, b in 120.0f64..260.0) {
        prop_assume!(len > 4.0 * rb + 10.0);
        let m = dumbbell(len, rb, neck.min(rb * 0.8), 32);
        check(&m, &bed(b, b, b), &FitOptions::default());
    }
}

#[test]
fn rotated_box_cut_15() {
    let m = transformed(
        &cuboid(
            [0.; 3],
            [451.4450064467131, 399.51790789571356, 280.9947199998963],
        ),
        &rot_z(34.46633917803067_f64.to_radians()),
        [10., 20., 0.],
    );
    let mut spec = bed(120., 120., 120.);
    spec.margin = 0.;
    check(
        &m,
        &spec,
        &FitOptions {
            orientation: OrientationMode::Free,
            bed_rotation: BedRotation::Free,
            cut_mode: CutMode::AxisAligned,
            max_parts: 200,
            ..Default::default()
        },
    );
}
