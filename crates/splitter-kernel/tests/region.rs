//! Bounded cut faces (cut regions): the pin on a block, hollow pins, regions that miss or
//! only partly cover a feature, tilted planes, several planes. Needs the Manifold kernel.
#![cfg(feature = "manifold")]

mod common;

use common::*;
use splitter_kernel::*;
use splitter_mesh::{analyze, Mesh};
use splitter_testkit::{assert_watertight, models};

const BLOCK: [f64; 3] = [40.0, 40.0, 10.0];
const SEG: usize = 48;

fn translated(mut m: Mesh, d: [f64; 3]) -> Mesh {
    for p in &mut m.positions {
        for k in 0..3 {
            p[k] += d[k];
        }
    }
    m
}

fn rotated_y(mut m: Mesh, deg: f64, about: [f64; 3]) -> Mesh {
    let (s, c) = deg.to_radians().sin_cos();
    for p in &mut m.positions {
        let (x, z) = (p[0] - about[0], p[2] - about[2]);
        p[0] = about[0] + c * x + s * z;
        p[2] = about[2] - s * x + c * z;
    }
    m
}

fn bool_op(a: &Mesh, b: &Mesh, op: BoolOp) -> Mesh {
    Splitter::new(KernelChoice::Manifold)
        .boolean(a, b, op)
        .expect("boolean")
        .mesh
}

/// Block `40 x 40 x 10` with a pin (radius 5, height 10) standing at (cx, 20).
fn block_with_pins(centers: &[f64]) -> Mesh {
    let mut m = models::cuboid(BLOCK);
    for &cx in centers {
        let pin = translated(models::cylinder(5.0, 10.0, SEG), [cx, 20.0, 10.0]);
        m = bool_op(&m, &pin, BoolOp::Union);
    }
    m
}

fn pin_model() -> Mesh {
    block_with_pins(&[20.0])
}

/// Area of the regular `SEG`-gon of radius `r`, and the volume of that prism of height `h`.
fn ngon(r: f64) -> f64 {
    0.5 * SEG as f64 * r * r * (std::f64::consts::TAU / SEG as f64).sin()
}

fn soup(m: &Mesh) -> Mesh {
    let mut s = Mesh::default();
    for (t, tri) in m.triangles.iter().enumerate() {
        let b = s.positions.len() as u32;
        for v in tri {
            s.positions.push(m.positions[*v as usize]);
        }
        s.triangles.push([b, b + 1, b + 2]);
        s.tri_attr.push(m.tri_attr.get(t).copied().unwrap_or(0));
    }
    s
}

fn z_plane(z: f64) -> Plane {
    Plane::from_point_normal([0.0, 0.0, z], [0.0, 0.0, 1.0]).unwrap()
}

/// Circle region (plane coordinates relative to `origin`) around the point `(x, 20)`.
/// For the normal +z the frame is `u = +y`, `v = -x` (see [`Plane::basis`]).
fn circle_at(x: f64, r: f64) -> CutRegion {
    CutRegion {
        origin: [0.0, 0.0, 10.0],
        only_enclosed: false,
        shape: RegionShape::Circle {
            radius: r,
            center: [20.0, -x],
        },
    }
}

fn cut(m: &Mesh, planes: &[Plane], regions: &[Option<CutRegion>]) -> CutTree {
    Splitter::new(KernelChoice::Auto)
        .split_multi_regions(m, planes, regions)
        .expect("cut")
}

fn volumes(t: &CutTree) -> Vec<f64> {
    t.leaves()
        .iter()
        .map(|(_, p)| assert_watertight(&p.mesh).volume)
        .collect()
}

fn assert_all_closed(t: &CutTree, orig: &Mesh) {
    let mut sum = 0.0;
    for (_, p) in t.leaves() {
        let r = assert_watertight(&p.mesh);
        assert_eq!(r.open_components, 0);
        assert_eq!(r.boundary_edges, 0);
        assert_eq!(r.singular_vertices, 0, "pinched vertex");
        sum += r.volume;
        assert!(p
            .faces
            .iter()
            .all(|f| *f == FaceTag::SURFACE || f.cap_number().is_some()));
    }
    assert!(rel_close(sum, orig.signed_volume(), 1e-9), "{sum}");
}

fn euler(p: &Piece) -> i64 {
    analyze(&p.mesh).euler_characteristic
}

fn part_and_rest(t: &CutTree) -> (&Piece, &Piece) {
    let leaves = t.leaves();
    assert_eq!(leaves.len(), 2, "{:?}", t.warnings);
    // tree order: below (rest) first, above (part) second
    (leaves[1].1, leaves[0].1)
}

#[test]
fn pin_is_separated_at_its_base_circle_and_rect() {
    // two pins; the region picks the one at x = 28 (a plain plane would take both)
    let m = block_with_pins(&[8.0, 28.0]);
    let pin_vol = ngon(5.0) * 10.0;
    let regions = [
        circle_at(28.0, 8.0),
        // axis-aligned rectangle 14 x 14 around the pin, then the same turned by 45 degrees
        CutRegion {
            origin: [0.0, 0.0, 10.0],
            only_enclosed: false,
            shape: RegionShape::Rect {
                width: 14.0,
                height: 14.0,
                center: [20.0, -28.0],
                rotation_deg: 0.0,
            },
        },
        CutRegion {
            origin: [28.0, 20.0, 10.0],
            only_enclosed: false,
            shape: RegionShape::Rect {
                width: 14.0,
                height: 14.0,
                center: [0.0, 0.0],
                rotation_deg: 45.0,
            },
        },
    ];
    for (i, region) in regions.iter().enumerate() {
        for input in [m.clone(), soup(&m)] {
            let t = cut(&input, &[z_plane(10.0)], &[Some(*region)]);
            let (part, rest) = part_and_rest(&t);
            assert_all_closed(&t, &m);
            assert_eq!(euler(part), 2, "region {i}");
            assert_eq!(euler(rest), 2, "region {i}");
            assert_eq!(analyze(&part.mesh).components, 1);
            let (vp, vr) = (part.mesh.signed_volume(), rest.mesh.signed_volume());
            assert!(
                rel_close(vp, pin_vol, 1e-9),
                "region {i}: {vp} vs {pin_vol}"
            );
            assert!(rel_close(vr, 16000.0 + pin_vol, 1e-9), "region {i}: {vr}");
            // exactly one numbered cut face, paired, with the pin's cross section
            assert_eq!(t.faces.len(), 1, "region {i}");
            let f = &t.faces[0];
            assert!(f.paired);
            assert!(rel_close(f.area[0], ngon(5.0), 1e-9), "{:?}", f.area);
            assert!(rel_close(f.area[1], ngon(5.0), 1e-9), "{:?}", f.area);
            // the part touches the plane only through the cap; no wall was cut
            assert!(part.mesh.bounding_box().unwrap().0[2] >= 10.0 - 1e-9);
            assert!(t.warnings.is_empty(), "{:?}", t.warnings);
        }
    }
}

/// The region decides which feature is taken: a plain plane at the pin base would also separate
/// the second pin (three parts); with a region around one pin there are two.
#[test]
fn region_picks_one_of_two_pins() {
    let m = block_with_pins(&[10.0, 30.0]);
    let plain = Splitter::new(KernelChoice::Auto)
        .split_multi(&m, &[z_plane(10.0)])
        .unwrap();
    // plain cut: block below, both pins above as one piece (the pieces of one side stay together)
    assert_eq!(analyze(&plain.leaves()[1].1.mesh).components, 2);
    let t = cut(&m, &[z_plane(10.0)], &[Some(circle_at(30.0, 8.0))]);
    let (part, rest) = part_and_rest(&t);
    assert_all_closed(&t, &m);
    assert_eq!(analyze(&part.mesh).components, 1);
    assert!(rel_close(part.mesh.signed_volume(), ngon(5.0) * 10.0, 1e-9));
    // the other pin stays on the block
    assert!(rel_close(
        rest.mesh.signed_volume(),
        16000.0 + ngon(5.0) * 10.0,
        1e-9
    ));
    assert_eq!(euler(rest), 2);
    assert_eq!(t.faces.len(), 1);
}

#[test]
fn hollow_pin_gives_a_ring_cap() {
    let pin_outer = translated(models::cylinder(5.0, 10.0, SEG), [28.0, 20.0, 10.0]);
    let bore = translated(models::cylinder(3.0, 11.0, SEG), [28.0, 20.0, 10.0]);
    let m = bool_op(
        &block_with_pins(&[8.0]),
        &bool_op(&pin_outer, &bore, BoolOp::Difference),
        BoolOp::Union,
    );
    let t = cut(&m, &[z_plane(10.0)], &[Some(circle_at(28.0, 9.0))]);
    let (part, rest) = part_and_rest(&t);
    assert_all_closed(&t, &m);
    // tube: genus 1
    assert_eq!(euler(part), 0);
    assert_eq!(analyze(&part.mesh).components, 1);
    assert_eq!(euler(rest), 2);
    let ring = ngon(5.0) - ngon(3.0);
    assert!(rel_close(part.mesh.signed_volume(), ring * 10.0, 1e-9));
    assert_eq!(t.faces.len(), 1);
    assert!(
        rel_close(t.faces[0].area[0], ring, 1e-9),
        "{:?}",
        t.faces[0].area
    );
    assert!(rel_close(t.faces[0].area[1], ring, 1e-9));
}

#[test]
fn region_without_material_leaves_the_model_alone() {
    let m = pin_model();
    // beside the pin, over empty plane; and far outside the model
    for (x, r) in [(5.0, 3.0), (200.0, 5.0)] {
        let t = cut(&m, &[z_plane(10.0)], &[Some(circle_at(x, r))]);
        assert_eq!(t.leaf_ids().len(), 1, "x={x}");
        assert!(t.faces.is_empty());
        assert!(
            t.warnings.iter().any(|w| w.contains("separated nothing")),
            "{:?}",
            t.warnings
        );
        let leaf = t.leaves()[0].1;
        assert!(rel_close(
            leaf.mesh.signed_volume(),
            m.signed_volume(),
            1e-12
        ));
    }
    // the plane itself misses the model
    let t = cut(&m, &[z_plane(50.0)], &[Some(circle_at(20.0, 5.0))]);
    assert_eq!(t.leaf_ids().len(), 1);
}

#[test]
fn region_covering_the_whole_cross_section_cuts_off_everything_above() {
    // a region larger than the model equals the plain plane cut
    let m = pin_model();
    let big = CutRegion {
        origin: [0.0, 0.0, 10.0],
        only_enclosed: false,
        shape: RegionShape::Circle {
            radius: 500.0,
            center: [0.0, 0.0],
        },
    };
    let t = cut(&m, &[z_plane(10.0)], &[Some(big)]);
    let (part, rest) = part_and_rest(&t);
    assert!(rel_close(part.mesh.signed_volume(), ngon(5.0) * 10.0, 1e-9));
    assert!(rel_close(rest.mesh.signed_volume(), 16000.0, 1e-9));
    // and a plane in the pin with a huge region: same as without region
    let mid = z_plane(15.0);
    let with = cut(&m, &[mid], &[Some(big)]);
    let without = cut(&m, &[mid], &[]);
    let (a, b) = (volumes(&with), volumes(&without));
    assert_eq!(a.len(), 2);
    for (x, y) in a.iter().zip(&b) {
        assert!(rel_close(*x, *y, 1e-9), "{a:?} vs {b:?}");
    }
}

/// Semantics for a region that covers a cross section only partly: variant B (prism, default)
/// cuts through the pin along the prism wall; variant A (whole loops) leaves it alone.
#[test]
fn partial_coverage_prism_cuts_the_wall_whole_loops_do_not() {
    let m = pin_model();
    // radius 3 circle inside the pin (radius 5)
    let region = circle_at(20.0, 3.0);
    let t = cut(&m, &[z_plane(10.0)], &[Some(region)]);
    let (part, rest) = part_and_rest(&t);
    assert_all_closed(&t, &m);
    assert_eq!(euler(part), 2);
    assert_eq!(euler(rest), 2);
    let column = ngon(3.0) * 10.0; // the circle region is a 96-gon: see below
    let col96 = 0.5
        * splitter_kernel::region::CIRCLE_SEGMENTS as f64
        * 9.0
        * (std::f64::consts::TAU / splitter_kernel::region::CIRCLE_SEGMENTS as f64).sin()
        * 10.0;
    let vp = part.mesh.signed_volume();
    assert!(rel_close(vp, col96, 1e-9), "{vp} vs {col96} ({column})");
    assert!(rel_close(
        rest.mesh.signed_volume(),
        m.signed_volume() - vp,
        1e-9
    ));
    // exactly one numbered face: the bottom of the column; the walls are plain surface
    assert_eq!(t.faces.len(), 1);
    assert!(rel_close(t.faces[0].area[0], col96 / 10.0, 1e-9));
    let numbered = part
        .faces
        .iter()
        .filter(|f| f.cap_number().is_some())
        .count();
    assert_eq!(numbered, t.faces[0].triangles[1]);
    assert!(part.faces.iter().any(|f| f.is_surface()), "wall triangles");

    let t = cut(
        &m,
        &[z_plane(10.0)],
        &[Some(CutRegion {
            only_enclosed: true,
            ..region
        })],
    );
    assert_eq!(t.leaf_ids().len(), 1, "nothing lies completely inside");
    assert_eq!(t.skipped_sections, 1);
    assert!(t.faces.is_empty());
    assert!(
        t.warnings.iter().any(|w| w.contains("completely")),
        "{:?}",
        t.warnings
    );
}

#[test]
fn two_pins_one_covered_one_half_covered() {
    let m = block_with_pins(&[15.0, 30.0]);
    // region over x in [0, 30]: pin 1 (x 10..20) completely, pin 2 (x 25..35) half
    let region = CutRegion {
        origin: [0.0, 20.0, 10.0],
        only_enclosed: false,
        shape: RegionShape::Rect {
            width: 30.0,  // along u = +y
            height: 30.0, // along v = -x: x from 0 to 30
            center: [0.0, -15.0],
            rotation_deg: 0.0,
        },
    };
    let pin = ngon(5.0) * 10.0;
    // prism: both pins' material inside the prism is cut off (pin 2 only its half)
    let t = cut(&m, &[z_plane(10.0)], &[Some(region)]);
    assert_all_closed(&t, &m);
    let (part, _) = part_and_rest(&t);
    let vp = part.mesh.signed_volume();
    assert!(vp > 1.4 * pin && vp < 1.6 * pin, "{vp} vs {pin}");
    assert_eq!(analyze(&part.mesh).components, 2);
    // whole loops: only pin 1
    let t = cut(
        &m,
        &[z_plane(10.0)],
        &[Some(CutRegion {
            only_enclosed: true,
            ..region
        })],
    );
    assert_all_closed(&t, &m);
    let (part, rest) = part_and_rest(&t);
    assert_eq!(t.skipped_sections, 1, "pin 2 crosses the edge");
    assert!(rel_close(part.mesh.signed_volume(), pin, 1e-9));
    assert_eq!(euler(part), 2);
    assert!(rel_close(
        rest.mesh.signed_volume(),
        m.signed_volume() - pin,
        1e-9
    ));
}

#[test]
fn tilted_plane_with_region() {
    // pin leaning 30 degrees about y, standing on the block top
    let base = [20.0, 20.0, 10.0];
    let pin = rotated_y(
        translated(models::cylinder(5.0, 12.0, SEG), base),
        30.0,
        base,
    );
    let m = bool_op(&models::cuboid(BLOCK), &pin, BoolOp::Union);
    // axis direction of the leaning pin (z rotated by 30 degrees about y)
    let (s, c) = 30f64.to_radians().sin_cos();
    let axis = [s, 0.0, c];
    let at = [base[0] + 6.0 * axis[0], base[1], base[2] + 6.0 * axis[2]];
    let plane = Plane::from_point_normal(at, axis).unwrap();
    let region = CutRegion {
        origin: at,
        only_enclosed: false,
        shape: RegionShape::Circle {
            radius: 8.0,
            center: [0.0, 0.0],
        },
    };
    let t = cut(&m, &[plane], &[Some(region)]);
    let (part, rest) = part_and_rest(&t);
    assert_all_closed(&t, &m);
    assert_eq!(euler(part), 2);
    assert_eq!(euler(rest), 2);
    // upper half of the leaning pin: cross section area x remaining length
    assert!(rel_close(part.mesh.signed_volume(), ngon(5.0) * 6.0, 1e-9));
    assert_eq!(t.faces.len(), 1);
    assert!(rel_close(t.faces[0].area[0], ngon(5.0), 1e-9));
    assert!(rel_close(t.faces[0].area[1], ngon(5.0), 1e-9));
    // off-axis centre through the plane frame: the same region, shifted by (u, v) = (0, 0)
    // against a region whose centre was moved out of the pin cuts nothing
    let away = CutRegion {
        shape: RegionShape::Circle {
            radius: 2.0,
            center: [30.0, 30.0],
        },
        ..region
    };
    let t = cut(&m, &[plane], &[Some(away)]);
    assert_eq!(t.leaf_ids().len(), 1);
}

#[test]
fn two_planes_only_one_with_region() {
    let m = block_with_pins(&[10.0, 30.0]);
    let pin = ngon(5.0) * 10.0;
    let x = Plane::from_point_normal([20.0, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
    for order in [0, 1] {
        let (planes, regions) = if order == 0 {
            ([z_plane(10.0), x], [Some(circle_at(30.0, 8.0)), None])
        } else {
            ([x, z_plane(10.0)], [None, Some(circle_at(30.0, 8.0))])
        };
        let t = cut(&m, &planes, &regions);
        assert_all_closed(&t, &m);
        // pin at x = 30 alone; the block with the other pin is halved by the x plane
        // (order 1: the region misses the left half, which has no material there)
        assert_eq!(t.leaf_ids().len(), 3, "order {order}: {:?}", t.warnings);
        let mut v = volumes(&t);
        v.sort_by(f64::total_cmp);
        assert!(rel_close(v[0], pin, 1e-9), "{v:?}");
        assert!(v[1] > 3000.0 && v[2] > 3000.0, "{v:?}");
        // A miss on the left is silent because the right pin separated.
        assert!(t.warnings.is_empty(), "{:?}", t.warnings);
        assert_eq!(t.faces.len(), 2);
    }
}

#[test]
fn no_region_is_the_old_cut() {
    let m = pin_model();
    let p = z_plane(12.5);
    let a = Splitter::new(KernelChoice::Auto)
        .split_multi(&m, &[p])
        .unwrap();
    let b = cut(&m, &[p], &[None]);
    let c = cut(&m, &[p], &[]);
    let leaves =
        |t: &CutTree| -> Vec<Piece> { t.leaves().into_iter().map(|(_, p)| p.clone()).collect() };
    assert_eq!(leaves(&a), leaves(&b));
    assert_eq!(leaves(&a), leaves(&c));
}

#[test]
fn own_kernel_refuses_a_region() {
    let m = pin_model();
    let r = Splitter::new(KernelChoice::Own).split_multi_regions(
        &m,
        &[z_plane(10.0)],
        &[Some(circle_at(20.0, 8.0))],
    );
    assert!(matches!(
        r,
        Err(EngineError::Kernel(KernelError::Unsupported(_)))
    ));
}

/// `only_enclosed` with sections that lie completely inside behaves like the prism cut, for
/// circle, rectangle, hollow pin and a tilted plane, and skips nothing.
#[test]
fn only_enclosed_cuts_whole_sections_like_the_prism() {
    let enclosed = |r: CutRegion| CutRegion {
        only_enclosed: true,
        ..r
    };
    let same = |m: &Mesh, plane: Plane, r: CutRegion| {
        let a = cut(m, &[plane], &[Some(r)]);
        let b = cut(m, &[plane], &[Some(enclosed(r))]);
        assert_eq!(b.skipped_sections, 0, "{:?}", b.warnings);
        assert_eq!(a.leaf_ids().len(), 2);
        assert_eq!(b.leaf_ids().len(), 2, "{:?}", b.warnings);
        assert_all_closed(&b, m);
        let (va, vb) = (volumes(&a), volumes(&b));
        for (x, y) in va.iter().zip(&vb) {
            assert!(rel_close(*x, *y, 1e-9), "{va:?} vs {vb:?}");
        }
        b
    };
    // circle and rectangle around one of two pins
    let m = block_with_pins(&[8.0, 28.0]);
    let t = same(&m, z_plane(10.0), circle_at(28.0, 8.0));
    assert_eq!(t.faces.len(), 1);
    let rect = CutRegion {
        origin: [0.0, 0.0, 10.0],
        only_enclosed: false,
        shape: RegionShape::Rect {
            width: 14.0,
            height: 14.0,
            center: [20.0, -28.0],
            rotation_deg: 30.0,
        },
    };
    same(&m, z_plane(10.0), rect);
    // hollow pin: ring cap, tube with genus 1
    let outer = translated(models::cylinder(5.0, 10.0, SEG), [28.0, 20.0, 10.0]);
    let bore = translated(models::cylinder(3.0, 11.0, SEG), [28.0, 20.0, 10.0]);
    let h = bool_op(
        &block_with_pins(&[8.0]),
        &bool_op(&outer, &bore, BoolOp::Difference),
        BoolOp::Union,
    );
    let t = same(&h, z_plane(10.0), circle_at(28.0, 9.0));
    let (part, _) = part_and_rest(&t);
    assert_eq!(euler(part), 0);
    // a region that covers only the pin wall's outer half leaves the tube alone
    let t = cut(
        &h,
        &[z_plane(10.0)],
        &[Some(enclosed(circle_at(28.0, 4.0)))],
    );
    assert_eq!(t.leaf_ids().len(), 1);
    assert_eq!(t.skipped_sections, 1);
    // leaning pin, plane perpendicular to its axis
    let base = [20.0, 20.0, 10.0];
    let pin = rotated_y(
        translated(models::cylinder(5.0, 12.0, SEG), base),
        30.0,
        base,
    );
    let lean = bool_op(&models::cuboid(BLOCK), &pin, BoolOp::Union);
    let (s, c) = 30f64.to_radians().sin_cos();
    let at = [base[0] + 6.0 * s, base[1], base[2] + 6.0 * c];
    let plane = Plane::from_point_normal(at, [s, 0.0, c]).unwrap();
    let r = CutRegion {
        origin: at,
        only_enclosed: false,
        shape: RegionShape::Circle {
            radius: 8.0,
            center: [0.0, 0.0],
        },
    };
    let t = same(&lean, plane, r);
    let (part, _) = part_and_rest(&t);
    assert!(rel_close(part.mesh.signed_volume(), ngon(5.0) * 6.0, 1e-9));
    // too small a region on the tilted plane: crossing, skipped
    let small = CutRegion {
        shape: RegionShape::Circle {
            radius: 3.0,
            center: [0.0, 0.0],
        },
        ..enclosed(r)
    };
    let t = cut(&lean, &[plane], &[Some(small)]);
    assert_eq!(t.leaf_ids().len(), 1);
    assert_eq!(t.skipped_sections, 1);
}

/// The same region, a wall crossing its edge: prism takes a slice, onlyEnclosed leaves it.
#[test]
fn crossing_wall_prism_slices_enclosed_skips() {
    let m = block_with_pins(&[8.0, 28.0]);
    // circle of radius 4 on the axis of the pin at x = 28 (pin radius 5)
    let r = circle_at(28.0, 4.0);
    let b = cut(&m, &[z_plane(10.0)], &[Some(r)]);
    assert_eq!(b.leaf_ids().len(), 2);
    assert_eq!(b.skipped_sections, 0);
    let a = cut(
        &m,
        &[z_plane(10.0)],
        &[Some(CutRegion {
            only_enclosed: true,
            ..r
        })],
    );
    assert_eq!(a.leaf_ids().len(), 1);
    assert_eq!(a.skipped_sections, 1);
    assert!(rel_close(
        a.leaves()[0].1.mesh.signed_volume(),
        m.signed_volume(),
        1e-12
    ));
}

#[test]
fn rectangle_crossing_cylinder_wall_keeps_both_pieces_closed() {
    let mut cylinder = models::cylinder(6.0, 14.0, 24);
    for p in &mut cylinder.positions {
        *p = p.map(|x| x as f32 as f64);
    }
    let region = CutRegion {
        origin: [0.0, 0.0, 6.0],
        only_enclosed: false,
        shape: RegionShape::Rect {
            width: 7.0,
            height: 8.0,
            center: [0.0, -2.0],
            rotation_deg: 30.0,
        },
    };
    let tree = cut(&cylinder, &[z_plane(6.0)], &[Some(region)]);
    let (_, rest) = part_and_rest(&tree);
    assert_all_closed(&tree, &cylinder);

    // Check that the rest has no slivers that collapse at file precision.
    let mut mesh = rest.mesh.clone();
    for p in &mut mesh.positions {
        *p = p.map(|x| x as f32 as f64);
    }
    let welded = splitter_mesh::weld_vertices(&mesh, 0.0);
    assert_eq!(welded.triangles.len(), mesh.triangles.len());
    assert_watertight(&welded);
}

#[test]
fn enclosed_tower_leaves_no_flaps_at_file_precision() {
    let mut m = block_with_pins(&[8.0, 28.0]);
    for p in &mut m.positions {
        *p = p.map(|x| x as f32 as f64);
    }
    let z = 10.1;
    for shape in [
        RegionShape::Rect {
            width: 14.0,
            height: 14.0,
            center: [0.0; 2],
            rotation_deg: 0.0,
        },
        RegionShape::Circle {
            radius: 7.0,
            center: [0.0; 2],
        },
    ] {
        let region = CutRegion {
            origin: [28.0, 20.0, z],
            shape,
            only_enclosed: false,
        };
        let t = cut(&m, &[z_plane(z)], &[Some(region)]);
        assert_all_closed(&t, &m);
        let mut rest = part_and_rest(&t).1.mesh.clone();
        for p in &mut rest.positions {
            *p = p.map(|x| x as f32 as f64);
        }
        let welded = splitter_mesh::weld_vertices(&rest, 0.0);
        assert_eq!(welded.triangles.len(), rest.triangles.len());
        assert_watertight(&welded);
    }
}

#[test]
fn existing_face_does_not_create_an_unpaired_cap() {
    let m = splitter_mesh::merge(&[
        block_with_pins(&[8.0]),
        translated(models::cuboid([10.0; 3]), [23.0, 15.0, 12.0]),
    ]);
    let t = cut(&m, &[z_plane(10.0)], &[Some(circle_at(28.0, 8.0))]);
    let (part, rest) = part_and_rest(&t);
    assert_all_closed(&t, &m);
    assert!(part.faces.iter().all(|f| *f == FaceTag::SURFACE));
    assert!(rest.faces.iter().all(|f| *f == FaceTag::SURFACE));
}

#[test]
fn a_second_face_at_the_same_height_keeps_the_first_cut_face() {
    // Two pins and a floating box: the second face cuts off only the box, but overlaps the first cut.
    let m = splitter_mesh::merge(&[
        block_with_pins(&[8.0, 32.0]),
        translated(models::cuboid([10.0; 3]), [13.0, 15.0, 14.0]),
    ]);
    let beside = CutRegion {
        origin: [0.0, 0.0, 10.0],
        only_enclosed: false,
        shape: RegionShape::Rect {
            width: 14.0,
            height: 14.0,
            center: [20.0, -18.0],
            rotation_deg: 0.0,
        },
    };
    let z = z_plane(12.0);
    let t = cut(&m, &[z, z], &[Some(circle_at(8.0, 8.0)), Some(beside)]);
    assert_all_closed(&t, &m);
    let mut cap_area = 0.0;
    for (_, p) in t.leaves() {
        for (tri, face) in p.mesh.triangles.iter().zip(&p.faces) {
            if face.cap_number().is_some() {
                let [a, b, c] = tri.map(|v| p.mesh.positions[v as usize]);
                let n = splitter_mesh::math::cross(
                    splitter_mesh::math::sub(b, a),
                    splitter_mesh::math::sub(c, a),
                );
                cap_area += 0.5 * splitter_mesh::math::dot(n, n).sqrt();
            }
        }
    }
    // both sides of the first pin's cut, nothing else
    assert!(rel_close(cap_area, 2.0 * ngon(5.0), 1e-6), "{cap_area}");
}
