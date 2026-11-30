use splitter_adapters::{AdapterError, ManifoldAdapter};
use splitter_connectors::BooleanOps;
use splitter_mesh::Mesh;
use splitter_repair::UnionKernel;

#[cfg(not(feature = "manifold"))]
#[test]
fn unavailable_without_feature() {
    let m = Mesh::default();
    assert_eq!(
        ManifoldAdapter.union(&m, &m),
        Err(AdapterError::Unavailable)
    );
    assert_eq!(
        ManifoldAdapter.difference(&m, &m),
        Err(AdapterError::Unavailable)
    );
    assert_eq!(
        ManifoldAdapter.try_union_all(&[]),
        Err(AdapterError::Unavailable)
    );
    assert!(ManifoldAdapter
        .union_all(&[])
        .unwrap_err()
        .contains("Unavailable"));
}

#[cfg(feature = "manifold")]
mod enabled {
    use super::*;
    use splitter_connectors::*;
    use splitter_testkit::models;

    fn clean(m: &Mesh) {
        let r = splitter_mesh::analyze(m);
        assert!(r.is_clean(), "{r:?}");
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-7 * b.abs().max(1.0), "{a} != {b}");
    }

    fn area(m: &Mesh, attr: u32) -> f64 {
        (0..m.triangles.len())
            .filter(|&t| m.attr(t) == attr)
            .map(|t| m.triangle_area(t))
            .sum()
    }

    /// A closed cube whose first triangle is split at the middle of an edge, with a zero-area
    /// triangle closing the edge again: watertight and manifold, but with a sliver.
    fn cube_with_sliver() -> Mesh {
        let mut m = models::cube(10.0);
        let [a, b, c] = m.triangles[0];
        let (pa, pb) = (m.positions[a as usize], m.positions[b as usize]);
        m.positions.push([
            0.5 * (pa[0] + pb[0]),
            0.5 * (pa[1] + pb[1]),
            0.5 * (pa[2] + pb[2]),
        ]);
        let mid = (m.positions.len() - 1) as u32;
        m.triangles[0] = [a, mid, c];
        m.triangles.push([mid, b, c]);
        m.triangles.push([a, b, mid]);
        m
    }

    #[test]
    fn a_difference_can_allow_slivers_of_real_files() {
        let a = cube_with_sliver();
        let report = splitter_mesh::analyze(&a);
        assert!(report.is_watertight() && report.is_manifold() && report.degenerate_triangles == 1);
        let mut b = models::cube(4.0);
        b.translate([8.0, 8.0, 8.0]);
        assert!(matches!(
            ManifoldAdapter.difference(&a, &b),
            Err(AdapterError::InvalidMesh(_))
        ));
        let out = ManifoldAdapter.difference_allowing_slivers(&a, &b).unwrap();
        close(out.signed_volume(), 1000.0 - 8.0);
    }

    #[test]
    fn connectors_on_testkit_models() {
        for mut a in [
            models::cuboid_grid([40.0, 40.0, 20.0], 4),
            models::cylinder(30.0, 20.0, 48),
        ] {
            // Distinct colours on every source triangle also test split-triangle provenance.
            a.tri_attr = (1..=a.triangles.len() as u32).collect();
            let mut b = a.clone();
            b.translate([0.0, 0.0, 20.0]);
            let center = if a.positions.iter().any(|p| p[0] < 0.0) {
                [0.0, 0.0]
            } else {
                [20.0, 20.0]
            };
            for shape in [
                ConnectorShape::Cuboid,
                ConnectorShape::Cylinder,
                ConnectorShape::TriangularPrism,
            ] {
                for peg in [PegKind::Partial, PegKind::Body] {
                    let spec = ConnectorSpec {
                        shape,
                        peg,
                        chamfer_mm: 0.0,
                        clearance: Clearance::uniform(0.0),
                        ..Default::default()
                    };
                    let placements = [Placement {
                        pos: center,
                        rotation: 0.0,
                    }];
                    let opts = ApplyOptions {
                        attr_a: 10000,
                        attr_b: 10000,
                        ..Default::default()
                    };
                    let run = || {
                        apply_connectors(
                            &ManifoldAdapter,
                            &a,
                            &b,
                            &Frame::xy(20.0),
                            &spec,
                            &placements,
                            &opts,
                        )
                        .unwrap()
                    };
                    let out = run();
                    assert_eq!(out, run());
                    clean(&out.part_a);
                    clean(&out.part_b);
                    out.dowels.iter().for_each(clean);
                    let peg_mesh = shape::peg_local(&spec, 0.0, 0.0).unwrap();
                    let v = peg_mesh.signed_volume();
                    close(
                        out.part_a.signed_volume(),
                        a.signed_volume() + if peg == PegKind::Partial { v } else { -v },
                    );
                    close(out.part_b.signed_volume(), b.signed_volume() - v);
                    close(
                        out.part_a.signed_volume()
                            + out.part_b.signed_volume()
                            + out.dowels.iter().map(Mesh::signed_volume).sum::<f64>(),
                        2.0 * a.signed_volume(),
                    );
                    // Source area is removed only at the cut face; the two sides lose the
                    // footprint area even where a connector splits a coloured triangle.
                    let footprint = v / spec.length_mm;
                    for (input, output, cut_z) in [(&a, &out.part_a, 20.0), (&b, &out.part_b, 20.0)]
                    {
                        let mut removed = 0.0;
                        for t in 0..input.triangles.len() {
                            let before = input.triangle_area(t);
                            let after = area(output, input.attr(t));
                            if input.corners(t).iter().all(|p| p[2] == cut_z) {
                                assert!(after <= before + 1e-7);
                                removed += before - after;
                            } else {
                                close(after, before);
                                // Geometric triangles far from the tool survive verbatim.
                                let corners = input.corners(t);
                                assert!((0..output.triangles.len()).any(|j| {
                                    let c = output.corners(j);
                                    output.attr(j) == input.attr(t)
                                        && (0..3).any(|k| {
                                            c == [
                                                corners[k],
                                                corners[(k + 1) % 3],
                                                corners[(k + 2) % 3],
                                            ]
                                        })
                                }));
                            }
                        }
                        close(removed, footprint);
                        close(area(output, 10000), peg_mesh.surface_area() - footprint);
                    }
                }
            }
        }
    }

    #[test]
    fn split_triangle_colours_have_analytic_areas() {
        let mut a = models::cube(10.0);
        a.tri_attr = (1..=a.triangles.len() as u32).collect();
        let mut tool = models::cuboid([6.0, 12.0, 12.0]);
        tool.translate([5.0, -1.0, -1.0]);
        tool.tri_attr = vec![99; tool.triangles.len()];
        let out = ManifoldAdapter.difference(&a, &tool).unwrap();
        clean(&out);
        close(out.signed_volume(), 500.0);
        close(area(&out, 99), 100.0);
        for t in 0..a.triangles.len() {
            // Clip this source triangle against x <= 5, independent of the kernel.
            let corners = a.corners(t);
            let mut polygon = Vec::new();
            for i in 0..3 {
                let (p, q) = (corners[i], corners[(i + 1) % 3]);
                if p[0] <= 5.0 {
                    polygon.push(p);
                }
                if (p[0] <= 5.0) != (q[0] <= 5.0) {
                    let f = (5.0 - p[0]) / (q[0] - p[0]);
                    polygon.push(std::array::from_fn(|k| p[k] + f * (q[k] - p[k])));
                }
            }
            let mut expected = 0.0;
            for i in 1..polygon.len().saturating_sub(1) {
                expected += 0.5
                    * splitter_mesh::math::length(splitter_mesh::math::triangle_cross(
                        polygon[0],
                        polygon[i],
                        polygon[i + 1],
                    ));
            }
            close(area(&out, a.attr(t)), expected);
        }
    }

    #[test]
    fn repairs_intersecting_cubes_with_union() {
        let mut a = models::cube(10.0);
        a.tri_attr = vec![3; a.triangles.len()];
        let mut b = a.clone();
        b.tri_attr.fill(7);
        b.translate([5.0, 4.0, 3.0]);
        let input = splitter_mesh::merge(&[a.clone(), b.clone()]);
        let opts = splitter_repair::RepairOptions {
            self_intersections: splitter_repair::Intersections::Union,
            ..Default::default()
        };
        let out = splitter_repair::repair_with(&input, &opts, Some(&ManifoldAdapter));
        assert!(out.steps.iter().any(|s| s.name == "union"));
        clean(&out.mesh);
        close(out.mesh.signed_volume(), 2000.0 - 5.0 * 6.0 * 7.0);
        close(
            area(&out.mesh, 3),
            600.0 - (5.0 * 6.0 + 5.0 * 7.0 + 6.0 * 7.0),
        );
        close(area(&out.mesh, 7), area(&out.mesh, 3));
        assert_eq!(
            out.mesh,
            splitter_repair::repair_with(&input, &opts, Some(&ManifoldAdapter)).mesh
        );
        assert_eq!(
            ManifoldAdapter.union_all(&[a, b]).unwrap(),
            ManifoldAdapter.try_union_all(&[input]).unwrap()
        );
    }

    #[test]
    fn empty_unpainted_and_invalid_inputs() {
        let a = models::cube(10.0);
        let empty = Mesh::default();
        assert_eq!(ManifoldAdapter.union(&a, &empty).unwrap(), a);
        assert_eq!(ManifoldAdapter.difference(&a, &a).unwrap(), empty);
        assert_eq!(ManifoldAdapter.try_union_all(&[]).unwrap(), empty);
        let mut b = a.clone();
        b.translate([5.0, 4.0, 3.0]);
        assert!(ManifoldAdapter.union(&a, &b).unwrap().tri_attr.is_empty());
        let mut bad = vec![a.clone(); 5];
        bad[0].triangles[0][0] = u32::MAX;
        bad[1].tri_attr = vec![1];
        bad[2].positions[0][0] = f64::NAN;
        bad[3].triangles.pop();
        bad[4].triangles[0].swap(0, 1);
        for m in bad {
            assert!(matches!(
                ManifoldAdapter.union(&m, &a),
                Err(AdapterError::InvalidMesh(_))
            ));
            assert!(matches!(
                ManifoldAdapter.difference(&a, &m),
                Err(AdapterError::InvalidMesh(_))
            ));
            assert!(ManifoldAdapter.try_union_all(&[m]).is_err());
        }
    }
}
