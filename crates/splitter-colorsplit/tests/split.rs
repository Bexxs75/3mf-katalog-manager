//! Colour separation of painted reference models.

mod common;

use common::{keep_all, paint, split_exact};
use splitter_colorsplit::{
    check_partition, find_islands, sample_winding, split_by_color, CapKind, CapStyle, CutMethod,
    Grouping, InterlockConfig, IslandConfig, SplitConfig, SplitWarning,
};
use splitter_mesh::Mesh;
use splitter_testkit::{assert_watertight, broken, models, painted};

fn assert_solid(mesh: &Mesh, result: &splitter_colorsplit::SplitResult) {
    let w = sample_winding(mesh, result, 400, 7);
    assert_eq!(w.bad, 0, "{w:?}");
    assert!(w.inside_ok > 20 && w.outside_ok > 20, "{w:?}");
}

#[test]
fn hemispheres_give_two_halves() {
    let mesh = painted::hemispheres(3);
    let (_, r) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(r.parts.len(), 2);
    assert_eq!(r.parts.iter().map(|p| p.color).collect::<Vec<_>>(), [1, 2]);
    assert_eq!(r.cuts.len(), 1);
    assert_eq!(r.cuts[0].kind, CapKind::Planar);
    for p in &r.parts {
        assert_watertight(&p.mesh);
        assert_eq!(p.boundary_loops.len(), 1);
        assert!(!p.mixed);
        assert!(p.volume > 0.3 * mesh.signed_volume());
    }
    assert_eq!(r.parts[0].neighbors, [1]);
    assert_eq!(r.parts[1].neighbors, [0]);
    // Both parts have the same border curve.
    let l0 = r.parts[0].boundary_loops[0].length;
    let l1 = r.parts[1].boundary_loops[0].length;
    assert!((l0 - l1).abs() < 1e-9 && (l0 - r.cuts[0].length).abs() < 1e-9);
    let total: f64 = r.parts.iter().map(|p| p.volume).sum();
    assert!((total - mesh.signed_volume()).abs() < 1e-9);
    assert_solid(&mesh, &r);
}

#[test]
fn stripes_give_one_slab_per_colour() {
    for axis in 0..3 {
        let mesh = painted::stripes(3, 5, axis);
        let (islands, r) = split_exact(&mesh, &SplitConfig::default());
        assert_eq!(islands.islands.len(), 5);
        assert_eq!(r.parts.len(), 5);
        assert_eq!(r.cuts.len(), 4);
        for p in &r.parts {
            assert!(p.volume > 0.0);
            assert_eq!(p.island_ids.len(), 1);
        }
        // Inner slabs touch two neighbours, the ends one.
        let mut n: Vec<usize> = r.parts.iter().map(|p| p.neighbors.len()).collect();
        n.sort_unstable();
        assert_eq!(n, [1, 1, 2, 2, 2]);
        assert_solid(&mesh, &r);
    }
}

#[test]
fn zigzag_border_is_closed_without_gap() {
    let mesh = painted::zigzag(4, 6, 3.0);
    let (_, r) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(r.parts.len(), 2);
    assert!(r.cuts[0].planarity > 0.02, "{:?}", r.cuts[0]);
    assert_solid(&mesh, &r);
    // The fan style closes the same loop as well.
    let fan = SplitConfig {
        cap_style: CapStyle::Fan,
        ..Default::default()
    };
    let (_, r) = split_exact(&mesh, &fan);
    assert_eq!(r.cuts[0].kind, CapKind::Fan);
    assert_solid(&mesh, &r);
}

#[test]
fn torus_halves_get_a_ring_shaped_cut() {
    let mesh = paint(models::torus(20.0, 5.0, 48, 24), |c| {
        if c[2] >= 0.0 {
            1
        } else {
            2
        }
    });
    let (_, r) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(r.parts.len(), 2);
    assert_eq!(r.cuts.len(), 1, "outline and hole are one cut");
    assert_eq!(r.report.planar_cuts, 1);
    assert_eq!(r.parts[0].boundary_loops.len(), 2);
    let half = mesh.signed_volume() / 2.0;
    for p in &r.parts {
        assert!((p.volume - half).abs() < 1e-6 * half);
    }
    assert_solid(&mesh, &r);
}

#[test]
fn hollow_sphere_halves_stay_hollow() {
    let mesh = paint(models::hollow_sphere(10.0, 6.0, 3), |c| {
        if c[2] >= 0.0 {
            1
        } else {
            2
        }
    });
    let (islands, r) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(islands.islands.len(), 4, "outer and inner shell per colour");
    assert_eq!(r.parts.len(), 2);
    assert_eq!(r.cuts.len(), 1);
    for p in &r.parts {
        assert_eq!(p.island_ids.len(), 2);
        assert_eq!(assert_watertight(&p.mesh).components, 1);
    }
    assert_solid(&mesh, &r);
}

#[test]
fn hollow_body_of_one_colour_keeps_its_void() {
    let mut mesh = models::hollow_cube(10.0, 1.0);
    mesh.tri_attr = vec![3; mesh.triangles.len()];
    let (_, r) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(r.parts.len(), 1);
    assert!(r.cuts.is_empty());
    assert!((r.parts[0].volume - (1000.0 - 512.0)).abs() < 1e-9);
}

#[test]
fn separate_bodies_need_no_cut() {
    let mesh = paint(models::two_bodies(), |c| if c[0] < 10.0 { 1 } else { 2 });
    let (islands, r) = split_exact(&mesh, &SplitConfig::default());
    if islands.islands.len() == 2 {
        assert_eq!(r.parts.len(), 2);
        assert!(r.cuts.is_empty());
    }
    assert!(r
        .parts
        .iter()
        .all(|p| p.boundary_loops.is_empty() || !r.cuts.is_empty()));
}

#[test]
fn flat_faces_need_the_inlay_depth() {
    let mesh = painted::cube_faces();
    let (_, r) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(r.parts.len(), 6);
    // Without depth some faces become flat shells (how many depends on which neighbour gets
    // the patch triangles of earlier cuts), and they are reported.
    let flat = r.parts.iter().filter(|p| p.volume.abs() < 1e-9).count();
    assert!(flat >= 1, "faces without depth are flat shells");
    assert!(r
        .report
        .warnings
        .contains(&SplitWarning::FlatParts { count: flat }));

    let cfg = SplitConfig {
        inlay_depth: 1.0,
        ..Default::default()
    };
    let (_, r) = split_exact(&mesh, &cfg);
    assert_eq!(r.parts.len(), 6);
    assert!(r.report.inlay_cuts >= 1, "{:?}", r.report);
    assert!(r.parts.iter().all(|p| p.volume > 1.0), "{:?}", r.report);
    // The first face that is cut out becomes a 1 mm plate.
    assert!(r.parts.iter().any(|p| (p.volume - 100.0).abs() < 1e-9));
}

#[test]
fn painted_spot_becomes_an_inlay() {
    // A round spot on the flat top of a finely meshed block.
    let block = models::cuboid_grid([20.0, 20.0, 10.0], 20);
    let top = block.bounding_box().unwrap().1[2];
    let mid = block
        .bounding_box()
        .map(|(lo, hi)| [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0])
        .unwrap();
    let mesh = paint(block, |c| {
        let r = ((c[0] - mid[0]).powi(2) + (c[1] - mid[1]).powi(2)).sqrt();
        if c[2] > top - 1e-9 && r < 5.0 {
            2
        } else {
            1
        }
    });
    let cfg = SplitConfig {
        inlay_depth: 1.5,
        ..Default::default()
    };
    let (islands, r) = split_exact(&mesh, &cfg);
    assert_eq!(r.parts.len(), 2);
    assert_eq!(r.cuts[0].kind, CapKind::Inlay);
    let spot = r.parts.iter().find(|p| p.color == 2).unwrap();
    let spot_area = islands.islands.iter().find(|i| i.color == 2).unwrap().area;
    assert!(
        (spot.volume - spot_area * 1.5).abs() < 1e-9,
        "a prism under the spot"
    );
    assert_solid(&mesh, &r);

    // Deeper than the block is thick: no inlay, the spot stays a flat shell.
    let too_deep = SplitConfig {
        inlay_depth: 50.0,
        ..Default::default()
    };
    let (_, r) = split_exact(&mesh, &too_deep);
    assert_eq!(r.report.inlay_refused, 1);
    assert_eq!(r.cuts[0].kind, CapKind::Planar);
}

#[test]
fn nested_spots_get_deeper_inlays() {
    let block = models::cuboid_grid([20.0, 20.0, 10.0], 20);
    let (lo, hi) = block.bounding_box().unwrap();
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let mesh = paint(block, |c| {
        let r = ((c[0] - mid[0]).powi(2) + (c[1] - mid[1]).powi(2)).sqrt();
        if c[2] < hi[2] - 1e-9 {
            1
        } else if r < 3.0 {
            3
        } else if r < 7.0 {
            2
        } else {
            1
        }
    });
    let cfg = SplitConfig {
        inlay_depth: 1.0,
        ..Default::default()
    };
    let (_, r) = split_exact(&mesh, &cfg);
    assert_eq!(r.parts.len(), 3);
    assert_eq!(r.report.inlay_cuts, 2);
    assert!(r.parts.iter().all(|p| p.volume > 1.0));
    assert_solid(&mesh, &r);
}

#[test]
fn selected_island_is_cut_out_alone() {
    let mesh = painted::stripes(3, 5, 2);
    let islands = find_islands(&mesh, &keep_all());
    // Click on a triangle of the middle stripe.
    let tri = (0..mesh.triangles.len() as u32)
        .find(|&t| mesh.tri_attr[t as usize] == 3)
        .unwrap();
    let (id, tris) = islands.select(tri).unwrap();
    assert!(tris.iter().all(|&t| mesh.tri_attr[t as usize] == 3));
    assert_eq!(
        tris.len(),
        mesh.tri_attr.iter().filter(|&&c| c == 3).count()
    );
    let cfg = SplitConfig {
        grouping: Grouping::Selected(vec![id]),
        ..Default::default()
    };
    let r = split_by_color(&mesh, &islands, &cfg).unwrap();
    assert!(check_partition(&mesh, &islands, &r).is_exact());
    // The slab, and the two ends that fall apart.
    assert_eq!(r.parts.len(), 3);
    assert_eq!(r.parts.iter().filter(|p| p.mixed).count(), 2);
    let slab = r.parts.iter().find(|p| p.color == 3 && !p.mixed).unwrap();
    assert_eq!(slab.island_ids, [id]);
    assert_eq!(slab.boundary_loops.len(), 2);
    assert_solid(&mesh, &r);
    assert_eq!(
        split_by_color(
            &mesh,
            &islands,
            &SplitConfig {
                grouping: Grouping::Selected(vec![999]),
                ..Default::default()
            }
        ),
        Err(splitter_colorsplit::SplitError::UnknownIsland(999))
    );
}

#[test]
fn by_island_separates_areas_of_the_same_colour() {
    // Two caps of colour 2 on a sphere of colour 1.
    let mesh = paint(models::icosphere(10.0, 3), |c| {
        if c[2].abs() > 7.0 {
            2
        } else {
            1
        }
    });
    let by_island = SplitConfig {
        grouping: Grouping::ByIsland,
        ..Default::default()
    };
    let (islands, r) = split_exact(&mesh, &by_island);
    assert_eq!(islands.islands.len(), 3);
    assert_eq!(r.parts.len(), 3);
    // By colour the two caps are one group but still two solids.
    let (_, r2) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(r2.parts.len(), 3);
    assert_eq!(r2.parts.iter().filter(|p| p.color == 2).count(), 2);
    assert_solid(&mesh, &r2);
}

#[test]
fn interlock_gives_key_and_socket() {
    let mesh = painted::hemispheres(3);
    let cfg = SplitConfig {
        method: CutMethod::Interlock(InterlockConfig::default()),
        ..Default::default()
    };
    let (_, r) = split_exact(&mesh, &cfg);
    assert_eq!(r.report.interlock_cuts, 1, "{:?}", r.report);
    assert_eq!(r.cuts[0].kind, CapKind::Interlock);
    assert_solid(&mesh, &r);
    // The key moves volume from one half to the other.
    let plain = split_exact(&mesh, &SplitConfig::default()).1;
    let moved = (r.parts[0].volume - plain.parts[0].volume).abs();
    assert!(moved > 10.0, "key volume {moved}");

    // With play the faces differ; the volume that is given up is reported.
    let play = SplitConfig {
        method: CutMethod::Interlock(InterlockConfig {
            clearance: 0.2,
            ..Default::default()
        }),
        ..Default::default()
    };
    let islands = find_islands(&mesh, &keep_all());
    let r = split_by_color(&mesh, &islands, &play).unwrap();
    let check = check_partition(&mesh, &islands, &r);
    assert_eq!(check.open_parts, 0);
    assert_eq!(
        (
            check.missing_outer,
            check.duplicate_outer,
            check.altered_outer
        ),
        (0, 0, 0)
    );
    assert!(check.unmatched_cut_triangles > 0);
    assert!(check.volume_error < 1e-9, "{check:?}");
    assert!(r.report.clearance_volume > 1.0);
    let total: f64 = r.parts.iter().map(|p| p.volume).sum();
    assert!((mesh.signed_volume() - total - r.report.clearance_volume).abs() < 1e-9);
    let w = sample_winding(&mesh, &r, 400, 3);
    // Points in the play gap are in no part.
    assert!(w.bad <= 1, "{w:?}");
}

#[test]
fn key_that_does_not_fit_falls_back_to_a_patch() {
    let mesh = painted::hemispheres(2);
    let cfg = SplitConfig {
        method: CutMethod::Interlock(InterlockConfig {
            min_key_radius: 50.0,
            max_key_radius: 60.0,
            ..Default::default()
        }),
        ..Default::default()
    };
    let (_, r) = split_exact(&mesh, &cfg);
    assert_eq!(r.report.interlock_refused, 1);
    assert_eq!(r.cuts[0].kind, CapKind::Planar);
}

#[test]
fn single_colour_is_one_part() {
    let mut mesh = models::icosphere(5.0, 2);
    splitter_colorsplit::resolve_unpainted(&mut mesh, 4);
    let (islands, r) = split_exact(&mesh, &SplitConfig::default());
    assert_eq!(islands.islands.len(), 1);
    assert_eq!(r.parts.len(), 1);
    assert_eq!(r.parts[0].color, 4);
    // Same triangles in the same order; the part's vertices are numbered by first use.
    let p = &r.parts[0];
    assert_eq!(p.mesh.triangles.len(), mesh.triangles.len());
    for t in 0..mesh.triangles.len() {
        assert_eq!(p.mesh.corners(t), mesh.corners(t));
    }
    assert_eq!(
        p.source_triangles,
        (0..mesh.triangles.len() as u32).collect::<Vec<_>>()
    );
}

#[test]
fn result_is_deterministic() {
    let mesh = painted::zigzag(4, 9, 2.0);
    for cfg in [
        SplitConfig::default(),
        SplitConfig {
            method: CutMethod::Interlock(InterlockConfig::default()),
            inlay_depth: 0.5,
            ..Default::default()
        },
    ] {
        let a = split_exact(&mesh, &cfg);
        let b = split_exact(&mesh, &cfg);
        assert_eq!(a.0, b.0);
        assert_eq!(a.1, b.1);
    }
}

#[test]
fn broken_meshes_are_passed_through_not_refused() {
    let cases: Vec<(&str, Mesh)> = vec![
        ("hole", broken::with_hole()),
        ("holes", broken::with_holes(3)),
        ("flipped", broken::with_flipped_faces()),
        ("non-manifold", broken::non_manifold_edge()),
        ("fin", broken::with_fin()),
        ("degenerate", broken::with_degenerate()),
        ("duplicates", broken::with_duplicates()),
        ("loose", broken::with_loose_parts()),
        ("touching", broken::touching_vertex()),
        ("soup", broken::triangle_soup(&models::cube(1.0))),
        ("inverted", broken::inverted_cube()),
    ];
    for (name, mesh) in cases {
        let n = mesh.triangles.len();
        let mesh = paint(mesh, |c| if c[2] > 0.3 { 1 } else { 2 });
        let islands = find_islands(&mesh, &keep_all());
        let r = split_by_color(&mesh, &islands, &SplitConfig::default())
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let outer: usize = r.parts.iter().map(|p| p.outer_triangles).sum();
        assert_eq!(outer, n, "{name}: every triangle is in a part");
        let check = check_partition(&mesh, &islands, &r);
        assert_eq!(
            (
                check.open_parts,
                check.missing_outer,
                check.duplicate_outer,
                check.altered_outer
            ),
            (0, 0, 0, 0),
            "{name}: {check:?}"
        );
    }
    // An open mesh is reported.
    let mesh = paint(broken::with_hole(), |c| if c[2] > 0.3 { 1 } else { 2 });
    let islands = find_islands(&mesh, &keep_all());
    let r = split_by_color(&mesh, &islands, &SplitConfig::default()).unwrap();
    assert!(r.parts.iter().all(|p| p.unsplit && !p.watertight));
    assert!(matches!(
        r.report.warnings[0],
        SplitWarning::UnsplitComponent { .. }
    ));
}

#[test]
fn invalid_input_is_an_error() {
    let mut mesh = models::cube(1.0);
    let islands = find_islands(&mesh, &IslandConfig::default());
    mesh.triangles[0][0] = 99;
    assert!(split_by_color(&mesh, &islands, &SplitConfig::default()).is_err());
    let other = models::icosphere(1.0, 1);
    assert_eq!(
        split_by_color(&other, &islands, &SplitConfig::default()),
        Err(splitter_colorsplit::SplitError::IslandsMismatch)
    );
}

#[test]
fn tilted_doubled_patch_is_flat_but_a_thin_plate_survives() {
    let block = models::cuboid_grid([10.0, 10.0, 5.0], 4);
    let top = block.bounding_box().unwrap().1[2];
    let mut mesh = paint(block, |c| if c[2] == top { 2 } else { 1 });
    for p in &mut mesh.positions {
        let [x, y, z] = *p;
        *p = [300.0 + x, 240.0 + y, 180.0 + z + 0.317 * x + 0.123 * y];
    }
    let islands = find_islands(&mesh, &keep_all());
    for depth in [0.0, 0.05] {
        let cfg = SplitConfig {
            inlay_depth: depth,
            ..Default::default()
        };
        let result = split_by_color(&mesh, &islands, &cfg).unwrap();
        let patch = result.parts.iter().find(|p| p.color == 2).unwrap();
        assert!(patch.watertight && !patch.unsplit);
        if depth == 0.0 {
            // The gridded top and the cap triangulated from its perimeter differ.
            assert!(patch.outer_triangles > patch.cut_ids.len());
            assert!(patch.mesh.triangles.len() >= 4);
            assert_eq!(patch.volume, 0.0);
        } else {
            assert!((patch.volume - depth * patch.outer_area).abs() < 1e-8);
        }
    }
}
