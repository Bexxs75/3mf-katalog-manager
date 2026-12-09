//! Islands, suitability rating, savings estimate and the handling of painted recesses.

mod common;

use common::{keep_all, paint, split_exact};
use splitter_colorsplit::{
    assess, check_partition, color_layer_profile, estimate_savings, find_islands,
    resolve_unpainted, split_by_color, IslandConfig, Rating, Reason, SavingsParams, SplitConfig,
    SplitWarning, SuitabilityConfig,
};
use splitter_mesh::Mesh;
use splitter_testkit::{broken, models, painted};

// ---------------------------------------------------------------- islands

#[test]
fn unpainted_becomes_the_part_filament() {
    // Painted cap (1) on an unpainted sphere (0); the part prints in filament 1 as well.
    let mut mesh = paint(models::icosphere(10.0, 3), |c| u32::from(c[2] > 5.0));
    resolve_unpainted(&mut mesh, 1);
    let islands = find_islands(&mesh, &keep_all());
    assert_eq!(islands.islands.len(), 1, "same filament, one area");
    // With another filament the cap is an island of its own.
    let mut mesh = paint(models::icosphere(10.0, 3), |c| u32::from(c[2] > 5.0));
    resolve_unpainted(&mut mesh, 2);
    let islands = find_islands(&mesh, &keep_all());
    assert_eq!(islands.islands.len(), 2);
    assert!(islands.colors.iter().all(|&c| c == 1 || c == 2));
}

#[test]
fn click_selects_the_whole_connected_area() {
    let mesh = painted::hemispheres(3);
    let islands = find_islands(&mesh, &keep_all());
    for t in [0u32, 17, 300, (mesh.triangles.len() - 1) as u32] {
        let (id, tris) = islands.select(t).unwrap();
        let color = mesh.tri_attr[t as usize];
        assert_eq!(islands.islands[id as usize].color, color);
        let all: Vec<u32> = (0..mesh.triangles.len() as u32)
            .filter(|&u| mesh.tri_attr[u as usize] == color)
            .collect();
        assert_eq!(tris, all, "a hemisphere is one connected area");
    }
    assert_eq!(islands.select(u32::MAX), None);
}

#[test]
fn islands_touching_in_a_vertex_stay_apart() {
    // Checkerboard of the octahedron: opposite faces share only vertices.
    let mesh = paint(models::icosphere(10.0, 0), |c| {
        u32::from((c[0] > 0.0) ^ (c[1] > 0.0) ^ (c[2] > 0.0)) + 1
    });
    let islands = find_islands(&mesh, &keep_all());
    let summary = islands.color_summary();
    assert_eq!(summary.len(), 2);
    let total: usize = summary.iter().map(|s| s.2).sum();
    assert_eq!(total, islands.islands.len());
    assert!(islands.islands.iter().all(|i| i.border_length > 0.0));
}

#[test]
fn crumbs_are_merged_into_their_neighbour() {
    // Single painted triangle on a cube: below the minimum area it is a crumb.
    let mut mesh = painted::single_island();
    resolve_unpainted(&mut mesh, 2);
    let area0 = mesh.triangle_area(0);
    let keep = find_islands(&mesh, &keep_all());
    assert_eq!(keep.islands.len(), 2);
    let merged = find_islands(
        &mesh,
        &IslandConfig {
            min_island_area: area0 * 1.01,
            ..Default::default()
        },
    );
    assert_eq!(merged.islands.len(), 1);
    assert_eq!(merged.merged_crumbs, 1);
    assert!((merged.merged_area - area0).abs() < 1e-9);
    assert_eq!(merged.raw_crumb_count, 1);
    assert!(merged.colors.iter().all(|&c| c == 2));
    // Only counted, not merged.
    let counted = find_islands(
        &mesh,
        &IslandConfig {
            min_island_area: area0 * 1.01,
            merge_crumbs: false,
            ..Default::default()
        },
    );
    assert_eq!(counted.islands.len(), 2);
    assert_eq!(counted.raw_crumb_count, 1);
}

#[test]
fn speckle_noise_is_cleaned_up() {
    // Two halves, with every 37th triangle of the upper half in a third colour.
    let mut mesh = painted::hemispheres(4);
    for t in (0..mesh.triangles.len()).step_by(37) {
        if mesh.tri_attr[t] == 1 {
            mesh.tri_attr[t] = 3;
        }
    }
    let raw = find_islands(&mesh, &keep_all());
    assert!(raw.islands.len() > 20);
    let clean = find_islands(&mesh, &IslandConfig::default());
    assert_eq!(clean.islands.len(), 2, "{}", clean.merged_crumbs);
    // The merged colours split like the plain halves.
    let r = split_by_color(&mesh, &clean, &SplitConfig::default()).unwrap();
    assert_eq!(r.parts.len(), 2);
    assert!(check_partition(&mesh, &clean, &r).is_exact());
}

// ---------------------------------------------------------------- suitability

fn rate(mesh: &Mesh) -> splitter_colorsplit::Suitability {
    let islands = find_islands(mesh, &IslandConfig::default());
    assess(mesh, &islands, &SuitabilityConfig::default())
}

fn torus_halves() -> Mesh {
    // The border runs along the ring of vertices at z = 0: smooth, no staircase.
    paint(models::torus(20.0, 5.0, 48, 24), |c| {
        1 + u32::from(c[2] >= 0.0)
    })
}

#[test]
fn two_halves_are_green() {
    let s = rate(&torus_halves());
    assert_eq!(s.rating, Rating::Green, "{s:?}");
    assert_eq!(s.metrics.colors, 2);
    assert!(
        s.metrics.border_ratio > 1.0 && s.metrics.border_ratio < 5.0,
        "{:?}",
        s.metrics
    );
    // The same on a sphere, whose border follows the triangle staircase: only that is said.
    let s = rate(&painted::hemispheres(4));
    assert_eq!(s.rating, Rating::Yellow);
    assert!(
        matches!(s.reasons[..], [Reason::JaggedBorders { .. }]),
        "{s:?}"
    );
}

#[test]
fn one_colour_is_red() {
    let mut mesh = models::icosphere(10.0, 2);
    resolve_unpainted(&mut mesh, 1);
    let s = rate(&mesh);
    assert_eq!(s.rating, Rating::Red);
    assert_eq!(s.reasons, [Reason::SingleColor]);
}

#[test]
fn fine_detail_is_red() {
    // Random colour per triangle of a fine sphere: thousands of tiny areas.
    let mut rng = common::Rng(99);
    let mut mesh = models::icosphere(10.0, 4);
    mesh.tri_attr = (0..mesh.triangles.len())
        .map(|_| 1 + (rng.next() * 4.0) as u32)
        .collect();
    let islands = find_islands(&mesh, &keep_all());
    let s = assess(&mesh, &islands, &SuitabilityConfig::default());
    assert_eq!(s.rating, Rating::Red, "{s:?}");
    assert!(s.reasons.iter().any(|r| matches!(
        r,
        Reason::ManyIslands {
            rating: Rating::Red,
            ..
        }
    )));
    // Worst reason first.
    assert_eq!(s.reasons[0].rating(), Rating::Red);
}

#[test]
fn staircase_borders_are_reported() {
    let s = rate(&painted::zigzag(4, 6, 3.0));
    assert!(s.metrics.jaggedness > 0.0);
    let smooth = rate(&torus_halves());
    assert!(smooth.metrics.jaggedness < 0.01, "{:?}", smooth.metrics);
    assert!(!smooth
        .reasons
        .iter()
        .any(|r| matches!(r, Reason::JaggedBorders { .. })));
}

#[test]
fn open_meshes_are_yellow() {
    let mesh = paint(broken::with_hole(), |c| 1 + u32::from(c[2] > 0.3));
    let s = rate(&mesh);
    assert!(s.rating >= Rating::Yellow);
    assert!(s
        .reasons
        .iter()
        .any(|r| matches!(r, Reason::NotClosed { open_edges, .. } if *open_edges > 0)));
}

// ---------------------------------------------------------------- savings

#[test]
fn layer_profile_and_filament_changes() {
    // Horizontal stripes of a sphere: two colours per layer only at the borders.
    let mesh = painted::stripes(4, 3, 2);
    let p = color_layer_profile(&mesh, &mesh.tri_attr, 0.2);
    assert_eq!(p.layers.len(), 100);
    assert!(p.multicolor_layers() > 0 && p.multicolor_layers() < 20);
    // Vertical stripes: every layer has all colours, two changes per layer.
    let mesh = painted::stripes(4, 3, 0);
    let p = color_layer_profile(&mesh, &mesh.tri_attr, 0.2);
    let full = p.layers.iter().filter(|l| l.len() == 3).count();
    assert!(full > 80, "{full}");
    assert!(p.filament_changes() >= 2 * full);
}

#[test]
fn savings_add_up() {
    let mesh = painted::stripes(4, 3, 0);
    let (islands, r) = split_exact(&mesh, &SplitConfig::default());
    let params = SavingsParams::default();
    let s = estimate_savings(&mesh, &islands.colors, &r.parts, &params);
    assert_eq!(s.plates, 3);
    assert_eq!(s.after.filament_changes, 0);
    assert_eq!(s.saved_changes, s.before.filament_changes);
    assert!(s.before.filament_changes > 100);
    assert!(s.saved_time > 0.0 && s.saved_filament > 0.0 && s.saved_cost > 0.0);
    let parts: usize = s.per_color.iter().map(|u| u.parts).sum();
    assert_eq!(parts, r.parts.len());
    let volume: f64 = s.per_color.iter().map(|u| u.volume).sum();
    assert!((volume - mesh.signed_volume()).abs() < 1e-6);
    // The plain numbers: waste = changes * purge + multi-colour layers * tower.
    let waste = s.before.filament_changes as f64 * params.purge_volume
        + s.multicolor_layers as f64 * params.tower_volume_per_layer;
    assert!((s.before.waste_filament - waste * params.density / 1000.0).abs() < 1e-9);
    assert!(
        (s.before.print_time
            - s.after.print_time
            - s.before.filament_changes as f64 * params.change_time)
            .abs()
            < s.before.print_time
    );

    // Without parts the "after" side is shared out by area; same model filament as before.
    let s0 = estimate_savings(&mesh, &islands.colors, &[], &params);
    assert!((s0.after.model_filament - s0.before.model_filament).abs() < 1e-9);
    assert_eq!(s0.plates, 3);
}

#[test]
fn one_change_does_not_pay_off() {
    // Two halves along Z: one change in one piece, the split only adds cut faces.
    let mesh = torus_halves();
    let (islands, r) = split_exact(&mesh, &SplitConfig::default());
    let s = estimate_savings(&mesh, &islands.colors, &r.parts, &SavingsParams::default());
    assert!(s.before.filament_changes <= 2, "{s:?}");
    assert!(s.saved_filament < 0.0, "the cut faces cost skin: {s:?}");
}

// ---------------------------------------------------------------- painted recesses

/// A 20 x 20 x 10 block with a round recess 2 mm deep in the top whose floor and walls are
/// painted in colour 2 (like engraved lettering painted in).
fn painted_recess() -> Mesh {
    let mut block = models::cuboid_grid([20.0, 20.0, 10.0], 20);
    let (lo, hi) = block.bounding_box().unwrap();
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    for p in &mut block.positions {
        let r = ((p[0] - mid[0]).powi(2) + (p[1] - mid[1]).powi(2)).sqrt();
        if p[2] > hi[2] - 1e-9 && r < 5.0 {
            p[2] -= 2.0;
        }
    }
    paint(block, |c| {
        let r = ((c[0] - mid[0]).powi(2) + (c[1] - mid[1]).powi(2)).sqrt();
        if r < 5.5 && c[2] < hi[2] - 1e-9 && c[2] > hi[2] - 2.5 {
            2
        } else {
            1
        }
    })
}

#[test]
fn recess_cut_over_its_opening_is_inverted() {
    let mesh = painted_recess();
    let islands = find_islands(&mesh, &keep_all());
    let cfg = SplitConfig {
        merge_inverted: false,
        ..Default::default()
    };
    let r = split_by_color(&mesh, &islands, &cfg).unwrap();
    let inv: Vec<usize> = (0..r.parts.len())
        .filter(|&i| r.parts[i].inverted)
        .collect();
    assert_eq!(inv.len(), 1, "{:?}", r.report);
    assert!(r
        .report
        .warnings
        .contains(&SplitWarning::InvertedParts { parts: inv }));
    let check = check_partition(&mesh, &islands, &r);
    assert_eq!(check.negative_parts, 1);
    assert_eq!(check.unmatched_cut_triangles, 0);
    assert!(check.volume_error < 1e-9);
}

#[test]
fn inverted_recess_is_kept_with_its_neighbour() {
    let mesh = painted_recess();
    let islands = find_islands(&mesh, &keep_all());
    let r = split_by_color(&mesh, &islands, &SplitConfig::default()).unwrap();
    assert!(check_partition(&mesh, &islands, &r).is_exact());
    assert_eq!(r.report.merge_rounds, 1);
    assert!(!r.report.merged_islands.is_empty());
    assert!(r.parts.iter().all(|p| !p.inverted));
    assert_eq!(r.parts.len(), 1);
    assert!(
        r.parts[0].mixed,
        "the recess keeps its colour on the outer surface"
    );
}

#[test]
fn inlay_gives_the_recess_a_body() {
    let mesh = painted_recess();
    let cfg = SplitConfig {
        inlay_depth: 1.0,
        ..Default::default()
    };
    let (_, r) = split_exact(&mesh, &cfg);
    assert_eq!(r.parts.len(), 2);
    assert_eq!(r.report.inlay_cuts, 1);
    assert!(r.report.merged_islands.is_empty());
    let recess = r.parts.iter().find(|p| p.color == 2).unwrap();
    assert!(recess.volume > 1.0 && !recess.inverted);
}

#[test]
fn run4_savings_refuses_extreme_height_and_color_layer_product() {
    let mut mesh = Mesh::new(vec![[0.,0.,0.], [1.,0.,0.], [0.,1.,0.], [0.,0.,1.]], vec![[0,2,1], [0,1,3], [1,2,3], [2,0,3]]);
    let mut other = mesh.clone();
    for p in &mut other.positions { p[2] += 2_000_000.; }
    mesh.positions.extend(other.positions);
    mesh.triangles.extend(other.triangles.iter().map(|t| t.map(|v| v + 4)));
    let s = estimate_savings(&mesh, &[1,1,1,1,2,2,2,2], &[], &SavingsParams::default());
    assert_eq!(s.layers, 0);
    mesh.positions[7][2] = 20_000.;
    for p in &mut mesh.positions[4..7] { p[2] = 0.; }
    let colors: Vec<u32> = (0..201).collect();
    assert!(color_layer_profile(&mesh, &colors, 0.2).layers.is_empty());
}
