mod common;
use common::*;
use splitter_repair::*;

fn quick() -> CheckOptions {
    CheckOptions::default()
}

#[test]
fn clean_reference_meshes_are_watertight() {
    for (name, m) in [
        ("sphere", icosphere(10.0, 3)),
        ("torus", torus(20.0, 5.0, 48, 24)),
        ("cube", cube(10.0, 4)),
    ] {
        let r = check(&m, &quick());
        assert!(r.watertight, "{name}: {r:?}");
        assert!(r.is_clean(), "{name}");
        assert_eq!(r.parts.len(), 1);
        assert_eq!(r.flipped_faces.count, 0, "{name}");
        assert!(r.signed_volume > 0.0);
    }
    assert!((check(&cube(10.0, 4), &quick()).signed_volume - 1000.0).abs() < 1e-9);
}

#[test]
fn check_finds_holes_flips_duplicates() {
    let s = icosphere(10.0, 3);
    let n = s.triangles.len();
    let holed = remove_tris(&s, &[0, n / 2]);
    let r = check(&holed, &quick());
    assert_eq!(r.hole_count(), 2);
    assert_eq!(r.open_edges.count, 6);
    assert!(!r.watertight);

    let flipped = flip_tris(&s, &[3, 50, 51, 200]);
    let r = check(&flipped, &quick());
    assert_eq!(r.flipped_faces.count, 4);
    assert!(r.orientation_conflicts.count > 0);

    let mut dup = s.clone();
    dup.triangles.push(dup.triangles[7]);
    dup.tri_attr.push(0);
    let r = check(&dup, &quick());
    assert_eq!(r.duplicate_faces.count, 1);
    assert_eq!(r.nonmanifold_edges.count, 3);

    let inv = inverted(&s);
    let r = check(&inv, &quick());
    assert_eq!(r.inverted_parts, 1);
    assert_eq!(r.flipped_faces.count, n);
}

#[test]
fn check_finds_unwelded_and_loose_parts_and_intersections() {
    let s = icosphere(10.0, 2);
    let r = check(&unweld(&s), &quick());
    assert!(r.duplicate_vertices > 0);
    assert!(r.watertight);

    let two = merge(&s, &translate(&icosphere(0.5, 1), [30.0, 0.0, 0.0]));
    let r = check(&two, &quick());
    assert_eq!(r.parts.len(), 2);
    assert!(r.self_intersections.as_ref().unwrap().count == 0);

    let overlap = merge(&s, &translate(&s, [5.0, 0.0, 0.0]));
    let r = check(&overlap, &quick());
    assert!(r.self_intersections.as_ref().unwrap().count > 10);
}

#[test]
fn check_nonmanifold_edge_and_vertex() {
    // Two cubes sharing exactly one edge.
    let a = cube(1.0, 1);
    let b = translate(&cube(1.0, 1), [1.0, 1.0, 0.0]);
    let r = check(&merge(&a, &b), &quick());
    assert_eq!(r.nonmanifold_edges.count, 1);
    assert!(!r.watertight);
    // Two cubes sharing one corner.
    let c = translate(&cube(1.0, 1), [1.0, 1.0, 1.0]);
    let r = check(&merge(&a, &c), &quick());
    assert_eq!(r.nonmanifold_edges.count, 0);
    assert_eq!(r.nonmanifold_vertices.count, 1);
}

#[test]
fn repair_fills_holes_and_restores_volume() {
    let s = icosphere(10.0, 4);
    let n = s.triangles.len();
    // Several separate small holes (one or two triangles each).
    let drop = [0, 1, n / 3, n / 2, 2 * n / 3, n - 1];
    let holed = remove_tris(&s, &drop);
    let res = repair(&holed, &RepairOptions::default());
    assert!(res.after.watertight, "{:?}", res.steps);
    assert!(res.assessment.holes_filled >= 4);
    let v0 = s.signed_volume();
    assert!(
        rel(res.mesh.signed_volume(), v0) < 1e-3,
        "{} vs {}",
        res.mesh.signed_volume(),
        v0
    );
    assert_eq!(res.mesh.tri_attr.len(), res.mesh.triangles.len());
    // Patch triangles get a neighbour's colour (holes are inside one colour region here
    // or on the border: both colours exist).
    assert!(res.mesh.tri_attr.iter().all(|&a| a <= 1));
}

#[test]
fn repair_orientation_and_inversion() {
    let s = icosphere(10.0, 3);
    let bad = flip_tris(&s, &[1, 2, 3, 100, 101, 300]);
    let res = repair(&bad, &RepairOptions::default());
    assert!(res.after.watertight);
    assert!(res.after.flipped_faces.count == 0);
    assert!(rel(res.mesh.signed_volume(), s.signed_volume()) < 1e-12);

    let res = repair(&inverted(&s), &RepairOptions::default());
    assert!(res.mesh.signed_volume() > 0.0);
    assert_eq!(res.after.inverted_parts, 0);
}

#[test]
fn repair_keeps_hollow_shells_inward() {
    // Hollow ball: outer shell outward, inner shell must stay inward (negative volume).
    let outer = icosphere(10.0, 3);
    let inner = inverted(&icosphere(6.0, 3));
    let hollow = merge(&outer, &inner);
    let expect = hollow.signed_volume();
    // A positive inner shell is ambiguous (embedded solid or mis-oriented void): left alone.
    let solid_inside = merge(&outer, &icosphere(6.0, 3));
    let res = repair(&solid_inside, &RepairOptions::default());
    assert!(rel(res.mesh.signed_volume(), solid_inside.signed_volume()) < 1e-9);
    // A completely inverted hollow ball is turned right, the void follows its container.
    let res = repair(&inverted(&hollow), &RepairOptions::default());
    assert!(
        rel(res.mesh.signed_volume(), expect) < 1e-9,
        "{} vs {expect}",
        res.mesh.signed_volume()
    );
    let res = repair(&hollow, &RepairOptions::default());
    assert!(rel(res.mesh.signed_volume(), expect) < 1e-9);
}

#[test]
fn repair_welds_stl_soup_and_removes_duplicates_and_degenerates() {
    let s = icosphere(10.0, 3);
    let mut soup = unweld(&s);
    // duplicate, opposite duplicate pair and a zero-area triangle with repeated vertex
    soup.triangles.push(soup.triangles[5]);
    soup.tri_attr.push(0);
    soup.triangles.push([0, 0, 1]);
    soup.tri_attr.push(0);
    let res = repair(&soup, &RepairOptions::default());
    assert!(res.after.watertight, "{:?}", res.steps);
    assert_eq!(res.mesh.triangles.len(), s.triangles.len());
    assert_eq!(res.mesh.positions.len(), s.positions.len());
}

#[test]
fn repair_t_junction_degenerate_is_split_not_holed() {
    // Square made of two triangles where one side carries a collinear sliver.
    let cube1 = cube(10.0, 1);
    let mut m = cube1.clone();
    // Insert a midpoint on edge (0,0,0)-(0,10,0)... simpler: take triangle 0, split its
    // first edge into a degenerate triangle + two halves on one side only.
    let t = m.triangles[0];
    let (a, b, c) = (t[0], t[1], t[2]);
    let pa = m.positions[a as usize];
    let pb = m.positions[b as usize];
    m.positions.push([
        (pa[0] + pb[0]) / 2.0,
        (pa[1] + pb[1]) / 2.0,
        (pa[2] + pb[2]) / 2.0,
    ]);
    let mid = (m.positions.len() - 1) as u32;
    m.triangles[0] = [a, mid, c];
    m.triangles.push([mid, b, c]);
    m.tri_attr.push(2);
    // The neighbour across a-b still uses the long edge: add the zero-area filler.
    m.triangles.push([a, b, mid]);
    m.tri_attr.push(2);
    let before = check(&m, &quick());
    assert_eq!(before.degenerate.count, 1);
    let res = repair(&m, &RepairOptions::default());
    assert!(res.after.watertight, "{:?} {:?}", res.steps, res.after);
    assert!(rel(res.mesh.signed_volume(), 1000.0) < 1e-12);
    assert_eq!(res.after.degenerate.count, 0);
}

#[test]
fn repair_separates_nonmanifold_edges() {
    let a = cube(1.0, 1);
    let b = translate(&cube(1.0, 1), [1.0, 1.0, 0.0]);
    let res = repair(&merge(&a, &b), &RepairOptions::default());
    assert!(res.after.watertight, "{:?}", res.after.nonmanifold_edges);
    assert_eq!(res.after.parts.len(), 2);
    assert!(rel(res.mesh.signed_volume(), 2.0) < 1e-12);
}

#[test]
fn repair_removes_tiny_parts() {
    let main = icosphere(10.0, 3);
    let crumbs = merge(
        &translate(&icosphere(0.2, 1), [20.0, 0.0, 0.0]),
        &translate(&icosphere(0.3, 1), [0.0, 20.0, 0.0]),
    );
    let m = merge(&main, &crumbs);
    let opt = RepairOptions {
        min_part_volume: Some(1.0),
        ..Default::default()
    };
    let res = repair(&m, &opt);
    assert_eq!(res.assessment.parts_removed, 2);
    assert_eq!(res.after.parts.len(), 1);
    assert_eq!(res.mesh.triangles.len(), main.triangles.len());
    let opt = RepairOptions {
        min_part_percent: Some(0.01),
        ..Default::default()
    };
    assert_eq!(repair(&m, &opt).assessment.parts_removed, 2);
}

#[test]
fn repair_large_hole_needs_option() {
    // Cut the whole top cap off the sphere: one big hole.
    let s = icosphere(10.0, 4);
    let drop: Vec<usize> = (0..s.triangles.len())
        .filter(|&t| s.corners(t).iter().all(|p| p[2] > 7.0))
        .collect();
    let open = remove_tris(&s, &drop);
    let small = repair(
        &open,
        &RepairOptions {
            fill_holes: HoleFill::Small {
                max_edges: 20,
                max_length: None,
            },
            ..Default::default()
        },
    );
    assert_eq!(small.assessment.holes_skipped, 1);
    assert!(!small.after.watertight);
    let all = repair(
        &open,
        &RepairOptions {
            fill_holes: HoleFill::All,
            ..Default::default()
        },
    );
    assert!(all.after.watertight, "{:?}", all.steps);
    assert_eq!(all.assessment.holes_filled, 1);
}

#[test]
fn simplify_sphere_keeps_shape_and_watertightness() {
    let s = icosphere(10.0, 5); // 20480 triangles
    let res = simplify(
        &s,
        &SimplifyOptions {
            keep_ratio: 0.25,
            ..Default::default()
        },
    );
    let r = &res.report;
    assert!(r.triangles_after <= s.triangles.len() / 4 + 2, "{r:?}");
    assert!(r.triangles_after >= s.triangles.len() / 5, "{r:?}");
    let c = check(
        &res.mesh,
        &CheckOptions {
            weld_tolerance: -1.0,
            ..quick()
        },
    );
    assert!(c.watertight, "{c:?}");
    assert!(rel(r.volume_after, r.volume_before) < 0.01, "{r:?}");
    assert!(r.hausdorff.unwrap() < 0.1, "{r:?}");
    // Colour border (z = 0) stays: both colours present, border vertices stay near z = 0.
    let a = &res.mesh.tri_attr;
    assert!(a.contains(&0) && a.contains(&1));
}

#[test]
fn simplify_preserves_colour_border_position() {
    let s = icosphere(10.0, 5);
    let res = simplify(
        &s,
        &SimplifyOptions {
            keep_ratio: 0.1,
            ..Default::default()
        },
    );
    // Every vertex shared by both colours must stay close to the z = 0 plane.
    let m = &res.mesh;
    let mut colours: Vec<u8> = vec![0; m.positions.len()];
    for (t, tri) in m.triangles.iter().enumerate() {
        for &v in tri {
            colours[v as usize] |= 1 << m.tri_attr[t];
        }
    }
    let worst = (0..m.positions.len())
        .filter(|&v| colours[v] == 3)
        .map(|v| m.positions[v][2].abs())
        .fold(0.0, f64::max);
    // Original border is a polyline slightly off z=0 (icosphere), allow its own wiggle.
    assert!(worst < 1.0, "border moved by {worst}");
}

#[test]
fn simplify_is_deterministic() {
    let t = torus(20.0, 5.0, 96, 48);
    let a = simplify(
        &t,
        &SimplifyOptions {
            keep_ratio: 0.3,
            ..Default::default()
        },
    );
    let b = simplify(
        &t,
        &SimplifyOptions {
            keep_ratio: 0.3,
            ..Default::default()
        },
    );
    assert_eq!(a.mesh, b.mesh);
    let c = check(
        &a.mesh,
        &CheckOptions {
            weld_tolerance: -1.0,
            ..quick()
        },
    );
    assert!(c.watertight);
    assert_eq!(c.parts.len(), 1);
}

#[test]
fn simplify_keeps_open_border() {
    // Open hemisphere-like patch: the border must not shrink.
    let s = icosphere(10.0, 4);
    let drop: Vec<usize> = (0..s.triangles.len())
        .filter(|&t| s.corners(t).iter().any(|p| p[2] < 0.0))
        .collect();
    let half = remove_tris(&s, &drop);
    let r0 = check(&half, &quick());
    let res = simplify(
        &half,
        &SimplifyOptions {
            keep_ratio: 0.2,
            ..Default::default()
        },
    );
    let r1 = check(
        &res.mesh,
        &CheckOptions {
            weld_tolerance: -1.0,
            ..quick()
        },
    );
    assert_eq!(r1.hole_count(), 1);
    assert!((r0.holes[0].length - r1.holes[0].length).abs() < 0.05 * r0.holes[0].length);
    let (p0, p1) = (&r0.parts[0], &r1.parts[0]);
    for k in 0..3 {
        assert!(
            (p0.bbox_min[k] - p1.bbox_min[k]).abs() < 0.2,
            "{:?} {:?}",
            p0.bbox_min,
            p1.bbox_min
        );
        assert!((p0.bbox_max[k] - p1.bbox_max[k]).abs() < 0.2);
    }
}

#[test]
fn simplify_respects_max_error() {
    let s = icosphere(10.0, 5);
    let res = simplify(
        &s,
        &SimplifyOptions {
            keep_ratio: 0.01,
            max_error: Some(0.01),
            ..Default::default()
        },
    );
    assert!(res.report.stopped_early);
    assert!(res.report.hausdorff.unwrap() < 0.05, "{:?}", res.report);
}

#[test]
fn voxel_rebuild_of_broken_mesh() {
    // Cube with holes, flipped faces and an inner junk triangle.
    let c = cube(20.0, 8);
    let n = c.triangles.len();
    let mut broken = flip_tris(&remove_tris(&c, &[5, 6, n / 2]), &[10, 11, 12, 40]);
    broken
        .positions
        .extend([[5.0, 5.0, 5.0], [15.0, 5.0, 5.0], [5.0, 15.0, 15.0]]);
    let k = broken.positions.len() as u32;
    broken.triangles.push([k - 3, k - 2, k - 1]);
    broken.tri_attr.push(7);
    // Holes are 2.5 mm wide: close them explicitly (close_gaps), voxels are ~0.35 mm.
    let res = voxel_remesh(
        &broken,
        &VoxelOptions {
            resolution: 64,
            close_gaps: 2.0,
            ..Default::default()
        },
    )
    .unwrap();
    let r = check(
        &res.mesh,
        &CheckOptions {
            weld_tolerance: -1.0,
            self_intersections: false,
            ..quick()
        },
    );
    assert!(r.watertight, "{r:?}");
    assert_eq!(r.parts.len(), 1);
    assert!(
        rel(res.mesh.signed_volume(), 8000.0) < 0.03,
        "{}",
        res.mesh.signed_volume()
    );
    assert!(
        res.mesh.tri_attr.iter().all(|&a| a == 2),
        "colour taken from the surface, not the junk"
    );
}

#[test]
fn voxel_transfers_colours_and_respects_memory() {
    let s = icosphere(10.0, 4);
    let res = voxel_remesh(
        &s,
        &VoxelOptions {
            resolution: 80,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(rel(res.mesh.signed_volume(), s.signed_volume()) < 0.02);
    // Colour by hemisphere.
    let mut wrong = 0;
    for t in 0..res.mesh.triangles.len() {
        let c = res.mesh.corners(t);
        let z = (c[0][2] + c[1][2] + c[2][2]) / 3.0;
        if z.abs() > 0.5 && (res.mesh.tri_attr[t] == 1) != (z > 0.0) {
            wrong += 1;
        }
    }
    assert_eq!(wrong, 0);
    let small = voxel_remesh(
        &s,
        &VoxelOptions {
            voxel_size: Some(0.01),
            max_memory_mb: 16,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(small.report.coarsened);
    assert!(small.report.memory_mb <= 16.0);
    let r = check(
        &small.mesh,
        &CheckOptions {
            weld_tolerance: -1.0,
            self_intersections: false,
            ..quick()
        },
    );
    assert!(r.watertight);
}

#[test]
fn voxel_closes_gaps_with_option() {
    let s = icosphere(10.0, 3);
    // Remove the top cap (hole radius ~6 mm): only closing with radius > 6 mm bridges it.
    let drop: Vec<usize> = (0..s.triangles.len())
        .filter(|&t| s.corners(t).iter().all(|p| p[2] > 8.0))
        .collect();
    let open = remove_tris(&s, &drop);
    let plain = voxel_remesh(
        &open,
        &VoxelOptions {
            resolution: 60,
            ..Default::default()
        },
    )
    .unwrap();
    // Without closing the shell is hollow-thin (both sides), volume tiny.
    assert!(plain.mesh.signed_volume().abs() < 0.3 * s.signed_volume());
    let closed = voxel_remesh(
        &open,
        &VoxelOptions {
            resolution: 60,
            close_gaps: 7.0,
            ..Default::default()
        },
    )
    .unwrap();
    assert!(
        rel(closed.mesh.signed_volume(), s.signed_volume()) < 0.1,
        "{}",
        closed.mesh.signed_volume()
    );
}

#[test]
fn repair_separates_interpenetrating_bodies_on_shared_edge() {
    // Two wedges sharing the z axis whose faces interleave around it (0..100° and 50..150°):
    // a purely angular pairing would join faces of different bodies.
    let wedge = |a0: f64, a1: f64| {
        let (a0, a1) = (a0.to_radians(), a1.to_radians());
        splitter_testkit::models::extrude_polygon(
            &[
                [0.0, 0.0],
                [10.0 * a0.cos(), 10.0 * a0.sin()],
                [10.0 * a1.cos(), 10.0 * a1.sin()],
            ],
            5.0,
        )
    };
    let a = wedge(0.0, 100.0);
    let b = wedge(50.0, 150.0);
    let expect = a.signed_volume() + b.signed_volume();
    let m = merge(&a, &b);
    let before = check(&m, &quick());
    assert_eq!(before.nonmanifold_edges.count, 1, "{before:?}");
    let res = repair(&m, &RepairOptions::default());
    assert!(res.after.watertight, "{:?}", res.after);
    assert_eq!(res.after.parts.len(), 2);
    assert!(rel(res.mesh.signed_volume(), expect) < 1e-12);
}

#[test]
fn repair_resolves_self_intersections_with_voxels() {
    let s = icosphere(10.0, 4);
    let two = merge(&s, &translate(&s, [8.0, 0.3, 0.2]));
    let opt = RepairOptions {
        self_intersections: Intersections::Voxel(VoxelOptions {
            resolution: 96,
            ..Default::default()
        }),
        ..Default::default()
    };
    let res = repair(&two, &opt);
    assert!(res.after.watertight);
    assert_eq!(
        res.after.self_intersections.as_ref().unwrap().count,
        0,
        "{:?}",
        res.steps
    );
    assert_eq!(res.after.parts.len(), 1);
    // Union of two r=10 balls 8 mm apart: 2·V − lens, lens = π(4r+d)(2r−d)²/12.
    let r = 10.0f64;
    let d = (8.0f64 * 8.0 + 0.09 + 0.04).sqrt();
    let union = 2.0 * 4.0 / 3.0 * std::f64::consts::PI * r.powi(3)
        - std::f64::consts::PI * (4.0 * r + d) * (2.0 * r - d).powi(2) / 12.0;
    assert!(
        rel(res.mesh.signed_volume(), union) < 0.03,
        "{} vs {union}",
        res.mesh.signed_volume()
    );
    assert!(res.mesh.tri_attr.iter().all(|&a| a <= 1) && res.mesh.tri_attr.contains(&1));
}

#[test]
fn repair_union_kernel_gets_the_parts_and_voxel_is_fallback() {
    struct Mock(std::cell::Cell<usize>);
    impl UnionKernel for Mock {
        fn union_all(&self, parts: &[Mesh]) -> Result<Mesh, String> {
            self.0.set(parts.len());
            // A kernel that does nothing useful: concatenation keeps the intersection.
            let mut out = parts[0].clone();
            for p in &parts[1..] {
                out = merge(&out, p);
            }
            Ok(out)
        }
    }
    let s = icosphere(10.0, 3);
    let two = merge(&s, &translate(&s, [8.0, 0.3, 0.2]));
    let mock = Mock(std::cell::Cell::new(0));
    let opt = RepairOptions {
        self_intersections: Intersections::UnionThenVoxel(VoxelOptions {
            resolution: 64,
            ..Default::default()
        }),
        ..Default::default()
    };
    let res = repair_with(&two, &opt, Some(&mock));
    assert_eq!(mock.0.get(), 2);
    assert!(
        res.steps.iter().any(|s| s.name == "union") && res.steps.iter().any(|s| s.name == "voxel")
    );
    assert!(res.after.watertight);
    // Without kernel, Union only leaves a note.
    let res = repair(
        &two,
        &RepairOptions {
            self_intersections: Intersections::Union,
            ..Default::default()
        },
    );
    assert!(res.assessment.notes.iter().any(|n| n.contains("no kernel")));
}

#[test]
fn separate_shells_splits_touching_bodies_without_moving_them() {
    // Two cubes that share one edge, plus a back-to-back face pair on top of an outer face.
    let a = cube(10.0, 1);
    let mut m = a.clone();
    let base = m.positions.len() as u32;
    m.positions
        .extend(a.positions.iter().map(|p| [p[0] + 10.0, p[1] + 10.0, p[2]]));
    m.triangles
        .extend(a.triangles.iter().map(|t| t.map(|v| v + base)));
    let mut welded = splitter_mesh::weld_vertices(&m, 0.0);
    welded.tri_attr = (0..welded.triangles.len() as u32).collect();
    let t = welded.triangles[0];
    welded.triangles.extend([t, [t[0], t[2], t[1]]]);
    welded.tri_attr.extend([900, 901]);
    let positions_before = welded.positions.clone();
    let volume = welded.signed_volume();
    let report = separate_shells(&mut welded);
    assert_eq!(report.duplicate_faces, 2);
    assert!(report.nonmanifold_edges >= 1, "{report:?}");
    assert!(report.vertices_added >= 2, "{report:?}");
    // Nothing moved: old vertices keep their place, new ones are copies.
    assert_eq!(
        &welded.positions[..positions_before.len()],
        &positions_before[..]
    );
    assert!(welded.positions[positions_before.len()..]
        .iter()
        .all(|p| positions_before.contains(p)));
    assert!((welded.signed_volume() - volume).abs() < 1e-9);
    // Paint follows its triangle; one face of the wall pair cancels the reversed copy.
    assert_eq!(welded.tri_attr.len(), welded.triangles.len());
    assert_eq!(welded.triangles.len(), 2 * a.triangles.len());
    assert!(!welded.tri_attr.contains(&901));
    // Every edge now has two faces running opposite ways (the shells only share positions).
    let topo = splitter_mesh::Topology::build(&welded);
    assert!((0..topo.edge_count() as u32)
        .all(|e| topo.edge_valence(e) == 2 && !topo.is_inconsistent(e)));
}

#[test]
fn split_double_edges_makes_a_shared_edge_two_manifold_without_moving_anything() {
    // Two tetrahedra on either side of the edge 0-1; no vertex copies, so only the edge
    // split can make the indexing 2-manifold.
    let mut m = Mesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 5.0],
            [8.0, 6.0, 5.0],
            [-10.0, 0.0, 5.0],
            [-8.0, -6.0, 5.0],
        ],
        triangles: vec![
            [0, 2, 1],
            [0, 1, 3],
            [0, 3, 2],
            [1, 2, 3],
            [0, 4, 1],
            [0, 1, 5],
            [0, 5, 4],
            [1, 4, 5],
        ],
        tri_attr: vec![1, 1, 1, 1, 2, 2, 2, 2],
    };
    let volume = m.signed_volume();
    assert!(volume.abs() > 1.0);
    let positions = m.positions.clone();
    assert_eq!(split_double_edges(&mut m), 1);
    assert_eq!(m.triangles.len(), 10);
    assert_eq!(m.tri_attr.len(), 10);
    assert_eq!(&m.positions[..6], &positions[..]);
    assert_eq!(m.positions[6], [0.0, 0.0, 5.0]);
    assert!((m.signed_volume() - volume).abs() < 1e-9);
    let topo = splitter_mesh::Topology::build(&m);
    assert!((0..topo.edge_count() as u32)
        .all(|e| topo.edge_valence(e) == 2 && !topo.is_inconsistent(e)));
    // Each tetrahedron keeps its colour, also on the triangles that were cut.
    assert_eq!(m.tri_attr.iter().filter(|&&a| a == 1).count() % 2, 0);
    assert_eq!(split_double_edges(&mut m), 0);
}
