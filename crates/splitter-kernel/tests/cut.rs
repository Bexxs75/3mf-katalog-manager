//! Example-based tests of the plane cut, the cut tree and the fallback logic, run against every
//! kernel of the build.

mod common;

use common::*;
use splitter_kernel::*;
use splitter_mesh::Mesh;
use splitter_testkit::{assert_watertight, broken, models, painted};

fn split(k: KernelChoice, m: &Mesh, p: Plane) -> SplitOutcome {
    Splitter::new(k).split(m, &p).expect("split")
}

fn check_single(k: KernelChoice, m: &Mesh, p: Plane, cross_section: Option<f64>) -> SplitOutcome {
    let o = split(k, m, p);
    let s = &o.split;
    assert!(
        !s.below.is_empty() && !s.above.is_empty(),
        "{k:?}: one side empty"
    );
    check_clean_cut(m, &[&s.below, &s.above], &s.faces, &[p], 1e-9);
    let cap: f64 = s.faces.iter().map(|f| f.area[0]).sum();
    let from_surface = cross_section_from_surface(&s.below, &p);
    assert!(
        rel_close(cap, from_surface, 1e-9),
        "{k:?}: cap {cap} vs surface {from_surface}"
    );
    if let Some(want) = cross_section {
        assert!(
            rel_close(cap, want, 1e-9),
            "{k:?}: cap area {cap}, expected {want}"
        );
    }
    o
}

#[test]
fn cube_axis_cuts() {
    for k in kernels() {
        let m = models::cube(10.0);
        for axis in 0..3 {
            let o = check_single(k, &m, Plane::axis(axis, 3.0), Some(100.0));
            assert_eq!(o.split.faces.len(), 1);
            assert_eq!(o.split.faces[0].number, 1);
            assert!(rel_close(o.split.below.mesh.signed_volume(), 300.0, 1e-12));
        }
    }
}

#[test]
fn plane_exactly_through_vertices_and_edges() {
    for k in kernels() {
        // grid lines: many vertices exactly on the plane
        let g = models::cuboid_grid([10.0, 10.0, 10.0], 4);
        check_single(k, &g, Plane::axis(2, 5.0), Some(100.0));
        check_single(k, &g, Plane::axis(0, 2.5), Some(100.0));
        // diagonal plane through two opposite vertical edges of the cube
        let c = models::cube(10.0);
        let p = Plane::from_point_normal([5.0, 5.0, 0.0], [1.0, -1.0, 0.0]).unwrap();
        let o = check_single(k, &c, p, Some(100.0 * 2f64.sqrt()));
        assert!(rel_close(o.split.below.mesh.signed_volume(), 500.0, 1e-12));
        // the other diagonal: through edges (10,0,z) and (0,10,z)
        let p = Plane::from_point_normal([10.0, 0.0, 0.0], [1.0, 1.0, 0.0]).unwrap();
        check_single(k, &c, p, Some(100.0 * 2f64.sqrt()));
        // plane through a corner only: (0,0,0)-(10,10,10) diagonal plane x = z
        let p = Plane::from_point_normal([0.0; 3], [1.0, 0.0, -1.0]).unwrap();
        check_single(k, &c, p, Some(100.0 * 2f64.sqrt()));
    }
}

#[test]
fn oblique_cuts() {
    for k in kernels() {
        let c = models::cube(10.0);
        // tilted 45° about x through the centre: rectangle 10 x 10·√2
        let p = Plane::from_point_normal([5.0; 3], [0.0, 1.0, 1.0]).unwrap();
        check_single(k, &c, p, Some(100.0 * 2f64.sqrt()));
        let p = Plane::from_point_normal([4.1, 5.3, 4.9], [1.0, 1.1, 0.9]).unwrap();
        check_single(k, &c, p, None);
        let s = models::icosphere(10.0, 3);
        check_single(
            k,
            &s,
            Plane::from_point_normal([0.7, -0.3, 1.1], [0.3, -1.0, 0.4]).unwrap(),
            None,
        );
        let cy = models::cylinder(4.0, 9.0, 24);
        let want = 0.5 * 24.0 * 16.0 * (std::f64::consts::TAU / 24.0).sin();
        check_single(k, &cy, Plane::axis(2, 4.5), Some(want));
    }
}

#[test]
fn holes_and_genus() {
    for k in kernels() {
        // torus cut through its axis: two cap regions per side
        let t = models::torus(20.0, 5.0, 32, 16);
        let o = check_single(k, &t, Plane::axis(0, 0.0), None);
        assert_eq!(o.split.faces.len(), 2, "{k:?}");
        // torus cut perpendicular to its axis: one ring-shaped cap with a hole
        let o = check_single(k, &t, Plane::axis(2, 0.3), None);
        assert_eq!(o.split.faces.len(), 1, "{k:?}");
        // coarse tube tangent to the plane along a ring edge: the pieces touch along that edge
        // (pinch), which must not leave open or non-manifold edges
        let c = models::torus(10.0, 1.0, 5, 3);
        let y = c.positions[4][1];
        assert!((y - 9.5 * (0.4 * std::f64::consts::PI).sin()).abs() < 1e-12);
        let o = split(k, &c, Plane::axis(1, y));
        check_clean_cut(
            &c,
            &[&o.split.below, &o.split.above],
            &o.split.faces,
            &[Plane::axis(1, y)],
            1e-9,
        );
        // hollow body: the cap is a frame (outer loop minus inner loop)
        let h = models::hollow_cube(10.0, 1.0);
        let o = check_single(k, &h, Plane::axis(2, 5.0), Some(100.0 - 64.0));
        assert_eq!(o.split.faces.len(), 1);
        // two separate bodies: one face each
        let b = models::two_bodies();
        let (lo, hi) = b.bounding_box().unwrap();
        let o = check_single(k, &b, Plane::axis(2, 0.5 * (lo[2] + hi[2])), None);
        assert_eq!(o.split.faces.len(), 2);
        // L shape: non-convex caps
        let l = models::l_shape();
        let (lo, hi) = l.bounding_box().unwrap();
        for z in [0.37, 0.5, 0.71] {
            check_single(k, &l, Plane::axis(2, lo[2] + z * (hi[2] - lo[2])), None);
        }
    }
}

#[test]
fn cap_numbers_are_stable_and_paired() {
    for k in kernels() {
        let b = models::two_bodies();
        let (lo, hi) = b.bounding_box().unwrap();
        let p = Plane::axis(2, 0.5 * (lo[2] + hi[2]));
        let o = split(k, &b, p);
        for f in &o.split.faces {
            assert!(f.paired);
            let tb = o
                .split
                .below
                .triangles_with(FaceTag::cap(f.number, Side::Below));
            let ta = o
                .split
                .above
                .triangles_with(FaceTag::cap(f.number, Side::Above));
            assert_eq!((tb.len(), ta.len()), (f.triangles[0], f.triangles[1]));
            assert!(rel_close(
                o.split.below.area_of(FaceTag::cap(f.number, Side::Below)),
                f.area[0],
                1e-12
            ));
            // the centroid lies in the plane and the caps of the pair are at the same place
            assert!(p.distance(f.centroid).abs() < 1e-9);
        }
        // numbering by decreasing area, ties by position
        let o2 = split(k, &b, p);
        assert_eq!(o.split.faces, o2.split.faces, "deterministic numbering");
        assert!(o
            .split
            .faces
            .windows(2)
            .all(|w| w[0].area[0] >= w[1].area[0] - 1e-12));
    }
}

#[test]
fn attributes_on_painted_models() {
    for k in kernels() {
        let h = painted::hemispheres(3);
        let p = Plane::from_point_normal([0.2, 0.1, 0.3], [1.0, 0.4, 0.2]).unwrap();
        let o = check_single(k, &h, p, None);
        for f in &o.split.faces {
            for a in f.attr.iter().flatten() {
                assert!([1, 2].contains(a), "cap attribute {a}");
            }
        }
        let s = painted::stripes(3, 5, 0);
        check_single(k, &s, Plane::axis(2, 0.1), None);
        let z = painted::zigzag(4, 6, 3.0);
        check_single(
            k,
            &z,
            Plane::from_point_normal([0.0; 3], [0.2, 0.3, 1.0]).unwrap(),
            None,
        );
        let c = painted::cube_faces();
        let o = check_single(
            k,
            &c,
            Plane::from_point_normal([5.0; 3], [1.0, 1.0, 1.0]).unwrap(),
            None,
        );
        // fixed cap attribute
        let o2 = Splitter::new(k)
            .with_options(SplitOptions {
                cap_attr: CapAttr::Fixed(9),
                ..Default::default()
            })
            .split(
                &c,
                &Plane::from_point_normal([5.0; 3], [1.0, 1.0, 1.0]).unwrap(),
            )
            .unwrap();
        assert!(o2.split.faces.iter().all(|f| f.attr == [Some(9), Some(9)]));
        assert_eq!(o.split.faces.len(), o2.split.faces.len());
    }
}

#[test]
fn multi_cut_tree() {
    for k in kernels() {
        let c = models::cube(10.0);
        let planes = [
            Plane::axis(0, 5.0),
            Plane::axis(1, 5.0),
            Plane::axis(2, 5.0),
        ];
        let t = Splitter::new(k).split_multi(&c, &planes).unwrap();
        let leaves = t.leaves();
        assert_eq!(leaves.len(), 8);
        let pieces: Vec<&Piece> = leaves.iter().map(|(_, p)| *p).collect();
        check_clean_cut(&c, &pieces, &t.faces, &planes, 1e-9);
        for (_, p) in &leaves {
            assert!(rel_close(p.mesh.signed_volume(), 125.0, 1e-12));
        }
        // 1 + 2 + 4 faces, each 100 / 50 / 25 mm² per side after all cuts
        assert_eq!(t.faces.len(), 7);
        assert_eq!(
            t.faces.iter().map(|f| f.number).collect::<Vec<_>>(),
            (1..=7).collect::<Vec<_>>()
        );
        assert!(rel_close(t.faces[0].area[0], 100.0, 1e-12));
        assert_eq!(
            t.faces[0].pieces[0].len(),
            4,
            "first cap is divided by the later cuts"
        );
        assert!(t.faces[1..3]
            .iter()
            .all(|f| rel_close(f.area[1], 50.0, 1e-12)));
        assert!(t.faces[3..]
            .iter()
            .all(|f| rel_close(f.area[1], 25.0, 1e-12) && f.cut == 2));
        // plane missing some leaves: only the pieces it passes through are cut
        let planes = [
            Plane::axis(0, 5.0),
            Plane::from_point_normal([7.5, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap(),
        ];
        let t = Splitter::new(k).split_multi(&c, &planes).unwrap();
        assert_eq!(t.leaves().len(), 3);
        assert_eq!(t.faces.len(), 2);
        // oblique planes, deterministic
        let planes = [
            Plane::from_point_normal([5.0; 3], [1.0, 0.2, 0.1]).unwrap(),
            Plane::from_point_normal([4.0, 6.0, 5.0], [0.1, 1.0, 0.3]).unwrap(),
            Plane::from_point_normal([5.0, 5.0, 3.0], [0.2, -0.1, 1.0]).unwrap(),
        ];
        let s = models::icosphere(8.0, 3);
        let t = Splitter::new(k).split_multi(&s, &planes).unwrap();
        let pieces: Vec<&Piece> = t.leaves().iter().map(|(_, p)| *p).collect();
        assert!(pieces.len() >= 6);
        check_clean_cut(&s, &pieces, &t.faces, &planes, 1e-9);
        let t2 = Splitter::new(k).split_multi(&s, &planes).unwrap();
        assert_eq!(t.into_leaves(), t2.into_leaves());
    }
}

#[test]
fn open_mesh_fallback() {
    let m = broken::with_hole();
    let p = Plane::axis(2, 4.0);
    // own kernel without repair: cuts, keeps the hole, does not panic
    let o = Splitter::new(KernelChoice::Own).split(&m, &p).unwrap();
    assert!(!splitter_mesh::analyze(&o.split.below.mesh).is_watertight());
    // auto: holes are closed first, then the pieces are watertight
    let o = Splitter::new(KernelChoice::Auto).split(&m, &p).unwrap();
    assert_eq!(o.holes.filled(), 1);
    assert!(!o.warnings.is_empty());
    assert_watertight(&o.split.below.mesh);
    assert_watertight(&o.split.above.mesh);
    assert!(rel_close(
        o.split.below.mesh.signed_volume() + o.split.above.mesh.signed_volume(),
        1000.0,
        1e-12
    ));
}

#[test]
fn degenerate_inputs_are_errors_not_panics() {
    let s = Splitter::default();
    let p = Plane::axis(2, 0.0);
    assert!(s.split(&Mesh::default(), &p).is_err());
    let mut m = models::cube(1.0);
    m.triangles[0][0] = 999;
    assert!(s.split(&m, &p).is_err());
    let mut m = models::cube(1.0);
    m.positions[0][0] = f64::NAN;
    assert!(s.split(&m, &p).is_err());
    let mut m = models::cube(1.0);
    m.tri_attr = vec![1, 2];
    assert!(s.split(&m, &p).is_err());
    // soup input is welded first
    let soup = broken::triangle_soup(&models::cube(10.0));
    for k in kernels() {
        check_single(k, &soup, Plane::axis(1, 2.0), Some(100.0));
    }
}

#[test]
fn own_kernel_has_no_booleans() {
    let s = Splitter::new(KernelChoice::Own);
    let e = s
        .boolean(&models::cube(1.0), &models::cube(1.0), BoolOp::Union)
        .unwrap_err();
    assert!(matches!(
        e,
        EngineError::Kernel(KernelError::Unsupported(_))
    ));
}

#[cfg(feature = "manifold")]
#[test]
fn manifold_booleans_keep_attributes() {
    let s = Splitter::new(KernelChoice::Manifold);
    let mut a = models::cube(10.0);
    a.tri_attr = vec![3; a.triangles.len()];
    let mut b = models::cylinder(2.0, 20.0, 32);
    b.translate([5.0, 5.0, -5.0]);
    b.tri_attr = vec![7; b.triangles.len()];
    let d = s.boolean(&a, &b, BoolOp::Difference).unwrap();
    let r = assert_watertight(&d.mesh);
    let want = 1000.0 - models::cylinder_volume(2.0, 10.0, 32);
    assert!(rel_close(r.volume, want, 1e-9), "{} vs {want}", r.volume);
    let mut attrs: Vec<u32> = d.mesh.tri_attr.clone();
    attrs.sort_unstable();
    attrs.dedup();
    assert_eq!(attrs, vec![3, 7]);
    assert!(d.faces.iter().all(|f| f.is_surface()));
    let u = s.boolean(&a, &b, BoolOp::Union).unwrap();
    let r = assert_watertight(&u.mesh);
    assert!(rel_close(
        r.volume,
        1000.0 + 2.0 * models::cylinder_volume(2.0, 5.0, 32),
        1e-9
    ));
    let i = s.boolean(&a, &b, BoolOp::Intersection).unwrap();
    assert!(rel_close(
        assert_watertight(&i.mesh).volume,
        models::cylinder_volume(2.0, 10.0, 32),
        1e-9
    ));
    // tags survive: cut first, then drill through the cap
    let o = s.split(&a, &Plane::axis(2, 5.0)).unwrap();
    let mut b2 = models::cylinder(1.0, 4.0, 16);
    b2.translate([5.0, 5.0, 3.0]);
    let holed = s
        .boolean(&o.split.below.mesh, &b2, BoolOp::Difference)
        .unwrap();
    assert_watertight(&holed.mesh);
}

#[cfg(feature = "manifold")]
#[test]
fn manifold_tags_survive_boolean_on_pieces() {
    let k = ManifoldKernel;
    let o = Splitter::new(KernelChoice::Manifold)
        .split(&models::cube(10.0), &Plane::axis(2, 5.0))
        .unwrap();
    let below = &o.split.below;
    let mut cyl = models::cylinder(1.0, 4.0, 16);
    cyl.translate([5.0, 5.0, 3.0]);
    let holed = k
        .boolean(below, &Piece::from_mesh(cyl), BoolOp::Difference)
        .unwrap();
    let cap = FaceTag::cap(1, Side::Below);
    let a = holed.area_of(cap);
    let want = 100.0 - 0.5 * 16.0 * (std::f64::consts::TAU / 16.0).sin();
    assert!(
        rel_close(a, want, 1e-9),
        "cap area after drilling {a} vs {want}"
    );
}
