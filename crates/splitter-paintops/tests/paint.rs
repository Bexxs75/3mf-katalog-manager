mod common;

use common::*;
use splitter_paintops::models::{grid_box, icosphere, jagged_sphere};
use splitter_paintops::*;
use std::f64::consts::PI;

#[test]
fn fill_takes_all_connected_triangles_of_the_seed_colour() {
    let mut mesh = jagged_sphere(20.0, 3, [0.3, 0.2, 1.0]);
    let original = mesh.clone();
    let before = checked(&mesh);
    let topo = Topology::build(&mesh);
    let seed = nearest_triangle(&mesh, [0.0, 0.0, 20.0]);
    assert_eq!(mesh.attr(seed as usize), 1);
    let edit = fill(&mut mesh, &topo, seed, 7, &FillOptions::same_color());
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert_eq!(area_of(&after, 1), 0.0);
    assert!(rel(area_of(&after, 7), area_of(&before, 1)) < 1e-12);
    assert!(rel(area_of(&after, 2), area_of(&before, 2)) < 1e-12);
    assert_eq!(
        edit.changed_triangles(),
        original.tri_attr.iter().filter(|c| **c == 1).count()
    );
    edit.revert(&mut mesh).unwrap();
    assert_eq!(mesh, original);
}

#[test]
fn fill_plane_region_is_one_face_of_a_box() {
    let mut mesh = grid_box([30.0, 20.0, 10.0], [6, 4, 2]);
    let topo = Topology::build(&mesh);
    let seed = nearest_triangle(&mesh, [15.0, 10.0, 10.0]);
    fill(&mut mesh, &topo, seed, 3, &FillOptions::plane(1.0, 0.01));
    let m = checked(&mesh);
    assert!(rel(area_of(&m, 3), 600.0) < 1e-12);
    // Smooth patch up to 30° edges: the same face. Up to 100°: everything.
    let region = select_region(&mesh, &topo, seed, &FillOptions::smooth_patch(30.0));
    assert_eq!(region.len(), 6 * 4 * 2);
    let region = select_region(&mesh, &topo, seed, &FillOptions::smooth_patch(100.0));
    assert_eq!(region.len(), mesh.triangles.len());
    // Limited to the seed colour, the smooth patch stops at the paint.
    let region = select_region(
        &mesh,
        &topo,
        seed,
        &FillOptions::smooth_patch(100.0).within_seed_color(),
    );
    assert_eq!(region.len(), 6 * 4 * 2);
}

#[test]
fn fill_over_a_set_of_colours() {
    let mut mesh = jagged_sphere(20.0, 2, [0.0, 0.1, 1.0]);
    let topo = Topology::build(&mesh);
    let opts = FillOptions {
        colors: ColorRule::OneOf(vec![1, 2]),
        ..Default::default()
    };
    fill(&mut mesh, &topo, 0, 9, &opts);
    assert!(mesh.tri_attr.iter().all(|c| *c == 9));
    assert!(select_region(&mesh, &topo, u32::MAX, &opts).is_empty());
}

#[test]
fn coarse_and_fine_brush_on_a_sphere() {
    // A ball of radius r around a point of a sphere cuts out a cap of area π r².
    let r = 5.0;
    let center = [0.0, 0.0, 20.0];
    for (fine, tolerance) in [(false, 0.25), (true, 0.02)] {
        let mut mesh = icosphere(20.0, 4);
        let before = checked(&mesh);
        let topo = Topology::build(&mesh);
        let mut b = Brush::dab(center, r, 4);
        if fine {
            b = b.fine();
        }
        let original = mesh.clone();
        let edit = brush(&mut mesh, &topo, &b);
        let after = checked(&mesh);
        assert_shape_kept(&before, &after);
        let painted = area_of(&after, 4);
        assert!(
            rel(painted, PI * r * r) < tolerance,
            "fine {fine}: painted {painted}, expected {}",
            PI * r * r
        );
        assert_eq!(fine, mesh.triangles.len() > original.triangles.len());
        let redo = edit.revert(&mut mesh).unwrap();
        assert_eq!(mesh.triangles, original.triangles);
        assert_eq!(mesh.positions, original.positions);
        assert!(mesh.tri_attr.iter().all(|c| *c == 0));
        redo.revert(&mut mesh).unwrap();
        assert!(rel(area_of(&checked(&mesh), 4), painted) < 1e-12);
    }
}

#[test]
fn fine_brush_rim_gets_rounder_with_smaller_edges() {
    let r = 3.0;
    let mut errors = Vec::new();
    for max_edge in [1.5, 0.5, 0.15] {
        let mut mesh = grid_box([20.0, 20.0, 5.0], [4, 4, 1]);
        let before = checked(&mesh);
        let topo = Topology::build(&mesh);
        let mut b = Brush::dab([10.0, 10.0, 5.0], r, 1);
        b.edge = BrushEdge::Fine {
            max_edge_mm: Some(max_edge),
        };
        brush(&mut mesh, &topo, &b);
        let after = checked(&mesh);
        assert_shape_kept(&before, &after);
        errors.push(rel(area_of(&after, 1), PI * r * r));
    }
    assert!(errors[0] > errors[1] && errors[1] > errors[2], "{errors:?}");
    assert!(errors[2] < 0.002, "{errors:?}");
}

#[test]
fn ball_brush_goes_through_a_thin_wall_surface_brush_does_not() {
    let r = 3.0;
    let center = [10.0, 10.0, 1.0];
    let top = PI * r * r;
    let bottom = PI * (r * r - 1.0);
    let mut mesh = grid_box([20.0, 20.0, 1.0], [10, 10, 1]);
    let topo = Topology::build(&mesh);
    let mut b = Brush::dab(center, r, 1);
    b.edge = BrushEdge::Fine {
        max_edge_mm: Some(0.2),
    };
    brush(&mut mesh, &topo, &b);
    assert!(rel(area_of(&checked(&mesh), 1), top + bottom) < 0.005);

    let mut mesh = grid_box([20.0, 20.0, 1.0], [10, 10, 1]);
    let topo = Topology::build(&mesh);
    let seed = nearest_triangle(&mesh, center);
    brush(&mut mesh, &topo, &b.clone().on_surface(vec![seed]));
    let m = checked(&mesh);
    assert!(m.watertight);
    assert!(rel(area_of(&m, 1), top) < 0.005, "{}", area_of(&m, 1));
}

#[test]
fn brush_stroke_paints_a_capsule() {
    let r = 2.0;
    let mut mesh = grid_box([30.0, 20.0, 5.0], [15, 10, 2]);
    let before = checked(&mesh);
    let topo = Topology::build(&mesh);
    let mut b = Brush::stroke(vec![[8.0, 10.0, 5.0], [22.0, 10.0, 5.0]], r, 2);
    b.edge = BrushEdge::Fine {
        max_edge_mm: Some(0.2),
    };
    brush(&mut mesh, &topo, &b);
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert!(rel(area_of(&after, 2), 2.0 * r * 14.0 + PI * r * r) < 0.005);
}

#[test]
fn eraser_and_colour_mask() {
    let mut mesh = jagged_sphere(20.0, 3, [0.0, 0.0, 1.0]);
    let topo = Topology::build(&mesh);
    let before = checked(&mesh);
    // Erase only colour 1 with a big brush around the north pole.
    let mut b = Brush::dab([0.0, 0.0, 20.0], 45.0, 99).eraser();
    b.only_colors = Some(vec![1]);
    brush(&mut mesh, &topo, &b);
    let after = checked(&mesh);
    assert_eq!(area_of(&after, 1), 0.0);
    assert!(rel(area_of(&after, UNPAINTED), area_of(&before, 1)) < 1e-12);
    assert!(rel(area_of(&after, 2), area_of(&before, 2)) < 1e-12);
}

#[test]
fn height_band_on_a_box_is_exact() {
    let mut mesh = grid_box([30.0, 20.0, 10.0], [3, 2, 3]);
    let before = checked(&mesh);
    let original = mesh.clone();
    let edit = height_band(&mut mesh, &HeightBand::mm(2.5, 6.0, 5));
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert!(
        rel(area_of(&after, 5), 100.0 * 3.5) < 1e-9,
        "{}",
        area_of(&after, 5)
    );
    edit.revert(&mut mesh).unwrap();
    assert_eq!(mesh.triangles, original.triangles);

    // Relative: the upper half, including the lid.
    let mut mesh = grid_box([30.0, 20.0, 10.0], [3, 2, 3]);
    height_band(&mut mesh, &HeightBand::relative(0.5, 1.0, 5));
    assert!(rel(area_of(&checked(&mesh), 5), 100.0 * 5.0 + 600.0) < 1e-9);

    // Coarse: whole triangles, no new ones.
    let mut mesh = grid_box([30.0, 20.0, 10.0], [3, 2, 3]);
    let n = mesh.triangles.len();
    height_band(&mut mesh, &HeightBand::mm(2.5, 6.0, 5).coarse());
    assert_eq!(mesh.triangles.len(), n);
    assert!(area_of(&checked(&mesh), 5) > 0.0);
}

#[test]
fn height_band_on_a_sphere_matches_the_zone_area() {
    let mut mesh = icosphere(20.0, 5);
    let before = checked(&mesh);
    height_band(&mut mesh, &HeightBand::mm(-4.0, 9.0, 3));
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    // Archimedes: zone area = 2 π R Δz.
    assert!(rel(area_of(&after, 3), 2.0 * PI * 20.0 * 13.0) < 0.005);
    // Erase the lower part of the band again.
    height_band(&mut mesh, &HeightBand::mm(-4.0, 0.0, 0).eraser());
    assert!(rel(area_of(&checked(&mesh), 3), 2.0 * PI * 20.0 * 9.0) < 0.005);
}

#[test]
fn session_undo_and_redo_restore_every_state() {
    let start = jagged_sphere(20.0, 3, [0.3, 0.2, 1.0]);
    let mut session = Session::new(start.clone());
    let mut states = vec![session.mesh().clone()];
    let seed = nearest_triangle(session.mesh(), [0.0, 0.0, -20.0]);
    assert!(session.fill(seed, 5, &FillOptions::same_color()) > 0);
    states.push(session.mesh().clone());
    assert!(session.brush(&Brush::dab([20.0, 0.0, 0.0], 6.0, 6).fine()) > 0);
    states.push(session.mesh().clone());
    assert!(session.height_band(&HeightBand::relative(0.8, 1.0, 7)) > 0);
    states.push(session.mesh().clone());
    let wide = SmoothOptions {
        band: Band::Mm(4.0),
        ..Default::default()
    };
    assert!(session.smooth_boundaries(&wide).unwrap().cut_vertices > 0);
    states.push(session.mesh().clone());
    assert!(checked(session.mesh()).watertight);
    for expected in states.iter().rev().skip(1) {
        assert!(session.undo().unwrap());
        assert_eq!(session.mesh(), expected);
    }
    assert!(!session.undo().unwrap());
    for expected in states.iter().skip(1) {
        assert!(session.redo().unwrap());
        assert_eq!(session.mesh(), expected);
    }
    assert!(!session.redo().unwrap());
    // An edit does not fit a mesh in another state.
    let mut other = start.clone();
    let edit = height_band(&mut other, &HeightBand::mm(0.0, 5.0, 1));
    let mut wrong = start;
    assert_eq!(edit.revert(&mut wrong), Err(EditError::MeshMismatch));
}

#[test]
fn smart_fill_closes_the_crumbs_it_encloses() {
    // Top face of a box in colour 1 with one triangle (0.78 mm²) left in colour 2.
    let mut mesh = grid_box([10.0, 10.0, 10.0], [8, 8, 8]);
    let topo = Topology::build(&mesh);
    let seed = nearest_triangle(&mesh, [5.1, 5.3, 10.0]);
    let crumb = nearest_triangle(&mesh, [2.1, 2.3, 10.0]);
    fill(&mut mesh, &topo, seed, 1, &FillOptions::plane(1.0, 0.01));
    paint_triangles(&mut mesh, &[crumb], 2);
    let top = 8 * 8 * 2;
    let within = |limit: Option<f64>| {
        select_region(
            &mesh,
            &topo,
            seed,
            &FillOptions {
                fill_enclosed_mm2: limit,
                ..FillOptions::same_color()
            },
        )
        .len()
    };
    assert_eq!(within(None), top - 1);
    assert_eq!(within(Some(0.5)), top - 1, "larger than the limit: stays");
    // Enclosed and small: joins. The rest of the box borders the face too, but is far larger.
    assert_eq!(within(Some(1.0)), top);
    // The smart fill of the paint tool does this up to 2 mm².
    assert_eq!(FillOptions::smart(10.0).fill_enclosed_mm2, Some(SMART_ENCLOSED_MM2));
    let region = select_region(&mesh, &topo, seed, &FillOptions::smart(10.0));
    assert_eq!(region.len(), top);
}
