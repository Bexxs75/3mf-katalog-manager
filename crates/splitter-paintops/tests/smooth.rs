mod common;

use common::*;
use splitter_mesh::Mesh;
use splitter_paintops::models::{
    icosphere, jagged_sphere, paint_by, staircase_box, three_color_sphere,
};
use splitter_paintops::*;
use std::f64::consts::PI;

fn band(mm: f64) -> SmoothOptions {
    SmoothOptions {
        band: Band::Mm(mm),
        ..Default::default()
    }
}

#[test]
fn zigzag_equator_becomes_a_great_circle() {
    let mut mesh = jagged_sphere(20.0, 4, [0.3, 0.2, 1.0]);
    let original = mesh.clone();
    let before = checked(&mesh);
    let (edit, report) = smooth_boundaries(&mut mesh, &band(3.0)).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    // Area balance.
    for color in [1, 2] {
        assert!(
            rel(area_of(&after, color), area_of(&before, color)) < 1e-6,
            "colour {color}"
        );
    }
    // Shorter and close to the ideal 2 π r.
    assert!(after.boundary.length_mm < 0.9 * before.boundary.length_mm);
    assert!(
        rel(after.boundary.length_mm, 2.0 * PI * 20.0) < 0.005,
        "{}",
        after.boundary.length_mm
    );
    // Far less jagged.
    assert!(
        after.boundary.turning_rad < 0.05 * before.boundary.turning_rad,
        "{} -> {}",
        before.boundary.turning_rad,
        after.boundary.turning_rad
    );
    assert!(after.boundary.max_turning_rad < 0.1 * before.boundary.max_turning_rad);
    // The colour change lies on the smoothed line.
    assert!(
        report.max_deviation_mm < 0.05,
        "{}",
        report.max_deviation_mm
    );
    assert_eq!(report.chains.len(), 1);
    assert!(report.chains[0].smoothed && report.chains[0].closed);
    assert!(report.chains[0].max_displacement_mm <= 0.8 * 3.0 + 1e-12);
    // Old numbering survives; undo restores the mesh bit for bit.
    assert_eq!(
        &mesh.positions[..original.positions.len()],
        &original.positions[..]
    );
    edit.revert(&mut mesh).unwrap();
    assert_eq!(mesh, original);
}

#[test]
fn smoothing_is_deterministic() {
    let run = || {
        let mut mesh = three_color_sphere(20.0, 4);
        let (edit, report) = smooth_boundaries(&mut mesh, &band(2.5)).unwrap();
        (mesh, edit, report)
    };
    let (a, b) = (run(), run());
    assert_eq!(a.0, b.0);
    assert_eq!(a.1, b.1);
    assert_eq!(a.2, b.2);
    let bits = |m: &Mesh| {
        m.positions
            .iter()
            .flatten()
            .map(|x| x.to_bits())
            .collect::<Vec<_>>()
    };
    assert_eq!(bits(&a.0), bits(&b.0));
}

#[test]
fn three_colours_meeting_at_the_poles() {
    let mut mesh = three_color_sphere(20.0, 4);
    let before = checked(&mesh);
    let (_, report) = smooth_boundaries(&mut mesh, &band(3.0)).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert_eq!(before.boundary.junction_vertices, 2);
    assert_eq!(after.boundary.junction_vertices, 2);
    for color in [1, 2, 3] {
        assert!(
            rel(area_of(&after, color), area_of(&before, color)) < 1e-3,
            "colour {color}"
        );
    }
    assert!(after.boundary.length_mm < 0.9 * before.boundary.length_mm);
    assert!(after.boundary.turning_rad < 0.05 * before.boundary.turning_rad);
    assert_eq!(
        report
            .chains
            .iter()
            .filter(|c| c.smoothed && !c.closed)
            .count(),
        3
    );
    // Lines that share an end point cannot be cut in the same pass.
    assert!(report.rounds >= 2);
}

#[test]
fn only_the_chosen_colour_pair() {
    let mut mesh = three_color_sphere(20.0, 4);
    let before = checked(&mesh);
    let opts = SmoothOptions {
        pairs: Some(vec![(2, 1)]),
        ..band(3.0)
    };
    let (_, report) = smooth_boundaries(&mut mesh, &opts).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert_eq!(report.chains.iter().filter(|c| c.smoothed).count(), 1);
    assert_eq!(area_of(&after, 3), area_of(&before, 3));
    assert!(after.boundary.length_mm < before.boundary.length_mm);
}

#[test]
fn staircase_on_a_box_across_its_edges() {
    let mut mesh = staircase_box([40.0, 30.0, 20.0], [40, 30, 20]);
    let before = checked(&mesh);
    let (_, report) = smooth_boundaries(&mut mesh, &band(3.0)).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    for color in [1, 2] {
        assert!(rel(area_of(&after, color), area_of(&before, color)) < 1e-6);
    }
    assert!(after.boundary.length_mm < 0.7 * before.boundary.length_mm);
    assert!(after.boundary.turning_rad < 0.1 * before.boundary.turning_rad);
    assert!(report.max_deviation_mm < 0.2);
}

#[test]
fn stroke_selection_changes_only_the_neighbourhood() {
    let normal = [0.0, 0.05, 1.0];
    let mut mesh = jagged_sphere(20.0, 4, normal);
    let original = mesh.clone();
    let before = checked(&mesh);
    // Retrace the boundary near +X only.
    let radius = 6.0;
    let opts = SmoothOptions {
        selection: Selection::Stroke {
            points: vec![[20.0, 0.0, 0.0]],
            radius_mm: radius,
        },
        ..band(2.0)
    };
    let (edit, _) = smooth_boundaries(&mut mesh, &opts).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert!(after.boundary.length_mm < before.boundary.length_mm);
    assert!(after.boundary.turning_rad < before.boundary.turning_rad);
    assert!(edit.changed_triangles() > 0);
    let reach = 1.5 * radius + 2.0 + 3.0;
    let far = |p: [f64; 3]| ((p[0] - 20.0).powi(2) + p[1].powi(2) + p[2].powi(2)).sqrt() > reach;
    for r in &edit.overwritten {
        assert!(!r
            .triangle
            .iter()
            .any(|v| far(original.positions[*v as usize])));
    }
    for p in &mesh.positions[original.positions.len()..] {
        assert!(!far(*p));
    }
    for color in [1, 2] {
        assert!(rel(area_of(&after, color), area_of(&before, color)) < 1e-4);
    }
}

#[test]
fn two_boundaries_close_to_each_other() {
    // A stripe of colour 2 only 3 mm wide: both of its jagged rims lie within
    // each other's band.
    let mut mesh = icosphere(20.0, 5);
    paint_by(&mut mesh, |c| {
        if c[2].abs() < 1.5 + 0.02 * c[0] {
            2
        } else {
            1
        }
    });
    let before = checked(&mesh);
    let (_, report) = smooth_boundaries(&mut mesh, &band(3.0)).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert_eq!(report.chains.iter().filter(|c| c.smoothed).count(), 2);
    for color in [1, 2] {
        assert!(
            rel(area_of(&after, color), area_of(&before, color)) < 1e-3,
            "colour {color}"
        );
    }
    assert!(after.boundary.length_mm < before.boundary.length_mm);
    assert!(after.boundary.turning_rad < 0.2 * before.boundary.turning_rad);
}

#[test]
fn open_mesh_keeps_its_border() {
    // One face of a grid, painted along a slanted line that ends at the border.
    let n = 24u32;
    let mut positions = Vec::new();
    for j in 0..=n {
        for i in 0..=n {
            positions.push([f64::from(i), f64::from(j), 0.0]);
        }
    }
    let mut triangles = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let a = j * (n + 1) + i;
            triangles.push([a, a + 1, a + n + 2]);
            triangles.push([a, a + n + 2, a + n + 1]);
        }
    }
    let mut mesh = Mesh::new(positions, triangles);
    paint_by(&mut mesh, |c| if c[1] > 0.37 * c[0] + 7.3 { 1 } else { 2 });
    let before = checked(&mesh);
    smooth_boundaries(&mut mesh, &band(2.0)).unwrap();
    let after = checked(&mesh);
    assert_eq!(after.nonmanifold_edges, 0);
    assert_eq!(after.inconsistent_edges, 0);
    assert_eq!(after.boundary_edges, before.boundary_edges);
    assert!(rel(after.total_area, before.total_area) < 1e-12);
    for color in [1, 2] {
        assert!(rel(area_of(&after, color), area_of(&before, color)) < 2e-3);
    }
    assert!(after.boundary.length_mm < 0.85 * before.boundary.length_mm);
    assert!(after.boundary.turning_rad < 0.2 * before.boundary.turning_rad);
}

#[test]
fn refining_the_strip_follows_the_smoothed_line_more_closely() {
    let deviation = |max_edge: Option<f64>| {
        let mut mesh = jagged_sphere(20.0, 3, [0.3, 0.2, 1.0]);
        let before = checked(&mesh);
        let opts = SmoothOptions {
            max_edge_mm: max_edge,
            ..band(4.0)
        };
        let (_, report) = smooth_boundaries(&mut mesh, &opts).unwrap();
        let after = checked(&mesh);
        assert_shape_kept(&before, &after);
        for color in [1, 2] {
            assert!(rel(area_of(&after, color), area_of(&before, color)) < 1e-6);
        }
        (report.max_deviation_mm, mesh.triangles.len())
    };
    let (coarse, n_coarse) = deviation(Some(f64::INFINITY));
    let (fine, n_fine) = deviation(Some(0.5));
    assert!(fine < 0.8 * coarse, "{coarse} -> {fine}");
    assert!(n_fine > n_coarse);
}

#[test]
fn laplace_with_area_balance() {
    let mut mesh = icosphere(20.0, 4);
    // A small circle (cap), where plain averaging would shrink the cap.
    paint_by(&mut mesh, |c| if c[2] > 14.0 + 0.1 * c[0] { 1 } else { 2 });
    let before = checked(&mesh);
    let opts = SmoothOptions {
        method: SmoothMethod::Laplace,
        iterations: Some(10),
        ..band(3.0)
    };
    let (_, report) = smooth_boundaries(&mut mesh, &opts).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert!(rel(area_of(&after, 1), area_of(&before, 1)) < 1e-6);
    assert!(after.boundary.turning_rad < 0.2 * before.boundary.turning_rad);
    assert!(report.chains[0].area_offset_mm != 0.0);
}

#[test]
fn nothing_to_do_and_bad_options() {
    let mut mesh = icosphere(10.0, 2);
    let original = mesh.clone();
    let (edit, report) = smooth_boundaries(&mut mesh, &SmoothOptions::default()).unwrap();
    assert!(edit.is_empty() && report.chains.is_empty());
    assert_eq!(mesh.triangles, original.triangles);
    for bad in [
        SmoothOptions {
            band: Band::Mm(0.0),
            ..Default::default()
        },
        SmoothOptions {
            band: Band::Mm(f64::NAN),
            ..Default::default()
        },
        SmoothOptions {
            lambda: 1.5,
            ..Default::default()
        },
        SmoothOptions {
            snap: 0.6,
            ..Default::default()
        },
        SmoothOptions {
            max_edge_mm: Some(0.0),
            ..Default::default()
        },
        SmoothOptions {
            selection: Selection::Stroke {
                points: vec![],
                radius_mm: 1.0,
            },
            ..Default::default()
        },
        SmoothOptions {
            crease_angle_deg: Some(f64::NAN),
            ..Default::default()
        },
        SmoothOptions {
            crease_angle_deg: Some(181.0),
            ..Default::default()
        },
        SmoothOptions {
            min_zigzag_deg: Some(-1.0),
            ..Default::default()
        },
        SmoothOptions {
            selection: Selection::Stroke {
                points: vec![[f64::NAN, 0.0, 0.0]],
                radius_mm: 1.0,
            },
            ..Default::default()
        },
    ] {
        assert_eq!(
            smooth_boundaries(&mut mesh, &bad),
            Err(SmoothError::InvalidOptions)
        );
    }
    // A mesh without attributes or without triangles is fine.
    let mut empty = Mesh::default();
    assert!(smooth_boundaries(&mut empty, &SmoothOptions::default())
        .unwrap()
        .0
        .is_empty());
}

#[test]
fn testkit_painted_models() {
    use splitter_testkit::painted;
    // Staircase equator, stripes with four boundaries, long zigzag teeth.
    for (name, mut mesh, band_mm) in [
        ("hemispheres", painted::hemispheres(4), 1.5),
        ("stripes", painted::stripes(4, 5, 0), 1.0),
        ("zigzag", painted::zigzag(5, 6, 3.0), 1.0),
    ] {
        let before = checked(&mesh);
        let (edit, report) = smooth_boundaries(&mut mesh, &band(band_mm)).unwrap();
        let after = checked(&mesh);
        assert_shape_kept(&before, &after);
        assert!(splitter_mesh::analyze(&mesh).is_clean(), "{name}");
        for (color, area) in &before.area_by_color {
            assert!(
                rel(area_of(&after, *color), *area) < 1e-3,
                "{name} colour {color}"
            );
        }
        assert!(
            after.boundary.length_mm < before.boundary.length_mm,
            "{name}"
        );
        assert!(
            after.boundary.turning_rad < 0.5 * before.boundary.turning_rad,
            "{name}: {} -> {}",
            before.boundary.turning_rad,
            after.boundary.turning_rad
        );
        assert!(
            report.max_deviation_mm < 0.1 * band_mm,
            "{name}: {}",
            report.max_deviation_mm
        );
        assert!(!edit.is_empty());
    }
    // Boundaries along the edges of a cube and a one-triangle island: nothing to smooth.
    for mut mesh in [painted::cube_faces(), painted::single_island()] {
        let original = mesh.clone();
        let (edit, _) = smooth_boundaries(&mut mesh, &SmoothOptions::default()).unwrap();
        assert!(edit.is_empty());
        assert_eq!(mesh, original);
    }
}

#[test]
fn a_boundary_that_is_already_smooth_stays() {
    // Torus painted above/below its mid plane: the boundary runs along two
    // rings of mesh edges.
    let mut mesh = splitter_testkit::models::torus(50.0, 15.0, 200, 100);
    paint_by(&mut mesh, |c| if c[2] >= 0.0 { 1 } else { 2 });
    let original = mesh.clone();
    let before = checked(&mesh);
    let (edit, report) = smooth_boundaries(&mut mesh, &band(2.0)).unwrap();
    let after = checked(&mesh);
    assert_shape_kept(&before, &after);
    assert_eq!(report.chains.len(), 2);
    assert!(
        edit.is_empty(),
        "{} triangles changed, {} added",
        edit.changed_triangles(),
        mesh.triangles.len() - original.triangles.len()
    );
    assert_eq!(mesh, original);
}

#[test]
fn straight_lines_and_single_corners_are_left_alone() {
    // A rectangle painted along the grid lines of a box face: straight
    // boundaries with right-angled corners, partly on the edges of the box.
    let mut mesh = splitter_paintops::models::grid_box([40.0, 30.0, 10.0], [40, 30, 10]);
    paint_by(&mut mesh, |c| {
        if c[2] > 9.99 && c[0] < 20.0 && c[1] < 12.0 {
            1
        } else {
            2
        }
    });
    let original = mesh.clone();
    let (edit, report) = smooth_boundaries(&mut mesh, &band(3.0)).unwrap();
    assert!(edit.is_empty(), "{report:?}");
    assert_eq!(mesh, original);
    // Asked to smooth everything, the free corner gets rounded; the parts on
    // the edges of the box still stay.
    let everything = SmoothOptions {
        min_zigzag_deg: None,
        ..band(3.0)
    };
    let before = checked(&mesh);
    let (edit, _) = smooth_boundaries(&mut mesh, &everything).unwrap();
    let after = checked(&mesh);
    assert!(!edit.is_empty());
    assert_shape_kept(&before, &after);
    assert!(after.boundary.length_mm < before.boundary.length_mm);
    assert!(rel(area_of(&after, 1), area_of(&before, 1)) < 1e-3);
}
