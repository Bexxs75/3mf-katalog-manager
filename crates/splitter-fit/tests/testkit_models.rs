//! Planner on the shared reference models of `splitter-testkit` (scaled up to be too large).

mod common;

use common::{bed, check};
use splitter_fit::*;
use splitter_mesh::Mesh;
use splitter_testkit::{check as tk, models};

fn scaled(mut m: Mesh, s: f64) -> Mesh {
    for p in &mut m.positions {
        *p = p.map(|c| c * s);
    }
    m
}

#[test]
fn lattice_box_with_coplanar_grid() {
    let m = models::cuboid_grid([600.0, 100.0, 100.0], 12);
    let p = check(&m, &bed(256.0, 256.0, 256.0), &FitOptions::default());
    assert_eq!(p.part_count, 3);
    for part in execute_plan(&p, &m, &ReferenceSlicer, 0).unwrap() {
        tk::assert_watertight(&part);
    }
}

#[test]
fn big_icosphere() {
    let m = models::icosphere(200.0, 4);
    let p = check(&m, &bed(256.0, 256.0, 256.0), &FitOptions::default());
    assert!(p.part_count >= 2 && p.part_count <= 8, "{}", p.part_count);
}

#[test]
fn flat_torus_falls_back_from_annulus_cuts() {
    // Horizontal sections are annuli (holes), which the reference slicer refuses; the planner
    // must use vertical cuts instead.
    let m = models::torus(200.0, 40.0, 96, 24);
    let p = check(&m, &bed(256.0, 256.0, 256.0), &FitOptions::default());
    assert!(p.cuts.iter().all(|c| c.plane.normal[2].abs() < 0.5));
}

#[test]
fn scaled_l_and_t_shapes() {
    for (name, m) in [("L", models::l_shape()), ("T", models::t_shape())] {
        let m = scaled(m, 20.0); // 600 x 600 x 200
        let p = check(&m, &bed(256.0, 256.0, 256.0), &FitOptions::default());
        assert!(p.part_count <= 6, "{name}: {} parts", p.part_count);
    }
}

#[test]
fn hollow_cube_is_reported_not_panicking() {
    // Every section of a closed shell has a hole -> reference slicer cannot cap it.
    let m = models::hollow_cube(400.0, 5.0);
    let p = plan_fit(
        &m,
        &bed(256.0, 256.0, 256.0),
        &FitOptions::default(),
        &ReferenceSlicer,
    )
    .unwrap();
    assert!(!p.all_fit);
    assert!(p
        .warnings
        .iter()
        .any(|w| matches!(w, PlanWarning::CutFailed { .. })));
}
