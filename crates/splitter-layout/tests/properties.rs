use proptest::prelude::*;
use splitter_layout::testshapes::{cuboid, cylinder, l_prism, pyramid};
use splitter_layout::transform::{apply, mirror, rotate, scale};
use splitter_layout::verify::verify_packing;
use splitter_layout::*;
use splitter_mesh::Mesh;

fn shape(kind: u8, a: f64, b: f64, c: f64) -> Mesh {
    match kind % 4 {
        0 => cuboid([3.0, -7.0, 2.0], [a, b, c]),
        1 => l_prism(a.max(6.0), b.max(6.0), 3.0, c),
        2 => cylinder(a / 2.0, c, 24),
        _ => pyramid(a, c),
    }
}

fn total_requested(items: &[PackItem<'_>]) -> usize {
    items
        .iter()
        .map(|i| if let Count::Exact(n) = i.count { n } else { 0 })
        .sum()
}

fn arb_bed() -> impl Strategy<Value = Bed> {
    prop_oneof![
        (120.0..320.0f64, 120.0..320.0f64, 50.0..300.0f64).prop_map(|(w, d, h)| Bed::rect(w, d, h)),
        (60.0..160.0f64, 50.0..300.0f64).prop_map(|(r, h)| Bed::circle(r, h)),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// No overlaps, spacing kept, inside bed/margin, exclusions free, every copy accounted for.
    #[test]
    fn packing_is_valid(
        shapes in prop::collection::vec((0u8..4, 5.0..60.0f64, 5.0..60.0f64, 2.0..80.0f64, 0usize..12), 1..4),
        bed in arb_bed(),
        spacing in prop_oneof![Just(0.0), 0.3..6.0f64],
        margin in prop_oneof![Just(0.0), 0.3..6.0f64],
        rot in prop_oneof![Just(None), Just(Some(90.0)), Just(Some(45.0)), Just(Some(30.0))],
        res in prop_oneof![Just(0.5), Just(1.0), Just(0.7)],
        excl in prop::collection::vec((0.0..1.0f64, 0.0..1.0f64, 5.0..40.0f64, 5.0..40.0f64), 0..3),
        plates in 1usize..4,
        hull in any::<bool>(),
    ) {
        let meshes: Vec<Mesh> = shapes.iter().map(|&(k, a, b, c, _)| shape(k, a, b, c)).collect();
        let items: Vec<PackItem> = meshes.iter().zip(&shapes).map(|(m, s)| PackItem { mesh: m, count: Count::Exact(s.4) }).collect();
        let mut bed = bed;
        let (lo, hi) = match bed.shape { BedShape::Rect { min, max } => (min, max), BedShape::Circle { center, radius } => ([center[0]-radius, center[1]-radius], [center[0]+radius, center[1]+radius]), _ => unreachable!() };
        for &(fx, fy, w, d) in &excl {
            let p = [lo[0] + fx * (hi[0] - lo[0]), lo[1] + fy * (hi[1] - lo[1])];
            bed.exclusions.push(Zone::Rect { min: p, max: [p[0] + w, p[1] + d] });
        }
        let opts = PackOptions { spacing, edge_margin: margin, resolution: res, rotation_step_deg: rot, max_plates: plates,
            footprint: if hull { FootprintMode::ConvexHull } else { FootprintMode::Exact }, threads: 2, ..PackOptions::default() };
        let r = pack(&items, &bed, &opts).unwrap();
        let v = verify_packing(&items, &bed, &opts, &r, 1e-6);
        prop_assert!(v.is_empty(), "violations: {:?}", v);
        let unplaced: usize = r.unplaced.iter().map(|u| u.copies).sum();
        prop_assert_eq!(r.placements.len() + unplaced, total_requested(&items));
        prop_assert!(r.placements.iter().all(|p| p.plate < plates));
        prop_assert!(r.plates.len() <= plates);
    }

    #[test]
    fn fill_is_valid(kind in 0u8..4, a in 8.0..50.0f64, b in 8.0..50.0f64, spacing in 0.0..5.0f64, circle in any::<bool>()) {
        let m = shape(kind, a, b, 10.0);
        let items = [PackItem { mesh: &m, count: Count::Fill }];
        let bed = if circle { Bed::circle(90.0, 100.0) } else { Bed::rect(180.0, 180.0, 100.0) };
        let opts = PackOptions { spacing, threads: 2, ..PackOptions::default() };
        let r = pack(&items, &bed, &opts).unwrap();
        prop_assert!(!r.placements.is_empty());
        let v = verify_packing(&items, &bed, &opts, &r, 1e-6);
        prop_assert!(v.is_empty(), "violations: {:?}", v);
    }

    /// Rigid transforms keep the volume, mirror included; scaling multiplies it.
    #[test]
    fn transforms_volume(ex in -180.0..180.0f64, ey in -180.0..180.0f64, ez in -180.0..180.0f64,
                         sx in 0.1..5.0f64, sy in 0.1..5.0f64, sz in 0.1..5.0f64, kind in 0u8..4) {
        let m = shape(kind, 20.0, 30.0, 40.0);
        let v0 = m.signed_volume();
        let r = rotate(&m, Rotation::EulerDeg([ex, ey, ez]), Pivot::BoxCenter);
        prop_assert!((r.mesh.signed_volume() - v0).abs() < 1e-6 * v0.abs().max(1.0));
        let q = Quat::from_axis_angle_deg([ex, ey, 1.0], ez).unwrap();
        let rq = rotate(&m, Rotation::Quaternion(q), Pivot::Origin);
        prop_assert!((rq.mesh.signed_volume() - v0).abs() < 1e-6 * v0.abs().max(1.0));
        let mi = mirror(&r.mesh, Axis::Y, Pivot::BoxCenter);
        prop_assert!((mi.mesh.signed_volume() - v0).abs() < 1e-6 * v0.abs().max(1.0));
        let s = scale(&m, Scale::PerAxis([sx, sy, sz]), Pivot::BoxBottomCenter).unwrap();
        prop_assert!((s.mesh.signed_volume() - v0 * sx * sy * sz).abs() < 1e-6 * (v0 * sx * sy * sz).abs().max(1.0));
        // matrix and mesh agree
        let again = apply(&m, &s.matrix);
        prop_assert_eq!(again, s.mesh);
    }

    #[test]
    fn scale_to_target_size(target in 1.0..500.0f64, axis in 0usize..3, cm in any::<bool>(), uniform in any::<bool>()) {
        let m = cuboid([1.0, 2.0, 3.0], [12.0, 34.0, 56.0]);
        let ax = [Axis::X, Axis::Y, Axis::Z][axis];
        let len = if cm { Length::Cm(target / 10.0) } else { Length::Mm(target) };
        let s = scale(&m, Scale::ToSize { axis: ax, size: len, uniform }, Pivot::BoxCenter).unwrap();
        let (lo, hi) = s.mesh.bounding_box().unwrap();
        prop_assert!((hi[axis] - lo[axis] - target).abs() < 1e-9 * target.max(1.0));
        let other = (axis + 1) % 3;
        let base = [12.0, 34.0, 56.0];
        let expect = if uniform { base[other] * target / base[axis] } else { base[other] };
        prop_assert!((hi[other] - lo[other] - expect).abs() < 1e-9 * expect.max(1.0));
    }

    /// A tilted box always comes back lying on its largest face (lowest height), on Z = 0.
    #[test]
    fn lay_flat_box(ex in -180.0..180.0f64, ey in -180.0..180.0f64, ez in -180.0..180.0f64) {
        let m = cuboid([0.0; 3], [10.0, 25.0, 40.0]);
        let t = rotate(&m, Rotation::EulerDeg([ex, ey, ez]), Pivot::BoxCenter).mesh;
        let (best, flat) = best_rest(&t, &RestOptions::default()).unwrap();
        let (lo, hi) = flat.mesh.bounding_box().unwrap();
        prop_assert!(lo[2].abs() < 1e-9);
        prop_assert!((hi[2] - lo[2] - 10.0).abs() < 1e-6, "height {}", hi[2] - lo[2]);
        prop_assert!((best.contact_area - 1000.0).abs() < 1e-6);
        prop_assert!((flat.mesh.signed_volume() - 10000.0).abs() < 1e-6);
    }
}

#[test]
fn deterministic_across_threads() {
    let a = l_prism(40.0, 30.0, 8.0, 10.0);
    let b = cylinder(12.0, 20.0, 32);
    let items = [
        PackItem {
            mesh: &a,
            count: Count::Exact(9),
        },
        PackItem {
            mesh: &b,
            count: Count::Fill,
        },
    ];
    let bed = Bed::rect(220.0, 220.0, 250.0);
    let o1 = PackOptions {
        threads: 1,
        rotation_step_deg: Some(15.0),
        ..PackOptions::default()
    };
    let o8 = PackOptions {
        threads: 8,
        ..o1.clone()
    };
    let r1 = pack(&items, &bed, &o1).unwrap();
    let r8 = pack(&items, &bed, &o8).unwrap();
    assert_eq!(r1, r8);
    assert!(verify_packing(&items, &bed, &o1, &r1, 1e-6).is_empty());
}

/// Found by `packing_is_valid`: two copies shifted along their shared diagonal are 3.57 mm
/// apart, but rounding made the collinear diagonals look like they cross (distance 0).
#[test]
fn copies_along_a_shared_diagonal_do_not_count_as_touching() {
    let m = pyramid(47.87662086713629, 2.0);
    let items = [PackItem {
        mesh: &m,
        count: Count::Exact(3),
    }];
    let bed = Bed::circle(80.5045007187775, 50.0);
    let opts = PackOptions {
        spacing: 2.697567345782118,
        edge_margin: 0.0,
        resolution: 0.7,
        rotation_step_deg: None,
        ..PackOptions::default()
    };
    let r = pack(&items, &bed, &opts).unwrap();
    assert_eq!(r.placements.len(), 3);
    assert_eq!(verify_packing(&items, &bed, &opts, &r, 1e-6), vec![]);
}

#[test]
fn grid_of_cubes_density() {
    let m = cuboid([0.0; 3], [20.0, 20.0, 20.0]);
    let items = [PackItem {
        mesh: &m,
        count: Count::Fill,
    }];
    let bed = Bed::rect(256.0, 256.0, 256.0);
    let opts = PackOptions::default(); // 2 mm spacing, 1 mm margin
    let r = pack(&items, &bed, &opts).unwrap();
    // ideal: floor((254 + 2) / 22) = 11 per row -> 121
    assert_eq!(r.placements.len(), 121, "{:?}", r.plates);
    assert!(verify_packing(&items, &bed, &opts, &r, 1e-6).is_empty());
}

#[test]
fn l_shapes_interlock_with_exact_footprint() {
    let m = l_prism(40.0, 40.0, 8.0, 5.0);
    let items = [PackItem {
        mesh: &m,
        count: Count::Fill,
    }];
    let bed = Bed::rect(200.0, 200.0, 100.0);
    let exact = PackOptions {
        rotation_step_deg: Some(90.0),
        ..PackOptions::default()
    };
    let hull = PackOptions {
        footprint: FootprintMode::ConvexHull,
        ..exact.clone()
    };
    let re = pack(&items, &bed, &exact).unwrap();
    let rh = pack(&items, &bed, &hull).unwrap();
    assert!(
        re.placements.len() > rh.placements.len(),
        "exact {} hull {}",
        re.placements.len(),
        rh.placements.len()
    );
    assert!(verify_packing(&items, &bed, &exact, &re, 1e-6).is_empty());
}

#[test]
fn multiple_plates_and_reasons() {
    let big = cuboid([0.0; 3], [100.0, 100.0, 10.0]);
    let tall = cuboid([0.0; 3], [10.0, 10.0, 300.0]);
    let huge = cuboid([0.0; 3], [400.0, 10.0, 10.0]);
    let items = [
        PackItem {
            mesh: &big,
            count: Count::Exact(10),
        },
        PackItem {
            mesh: &tall,
            count: Count::Exact(2),
        },
        PackItem {
            mesh: &huge,
            count: Count::Exact(1),
        },
    ];
    let bed = Bed::rect(210.0, 210.0, 250.0);
    let opts = PackOptions {
        max_plates: 2,
        ..PackOptions::default()
    };
    let r = pack(&items, &bed, &opts).unwrap();
    assert_eq!(r.plates.len(), 2);
    assert_eq!(r.placements.len(), 8);
    assert!(verify_packing(&items, &bed, &opts, &r, 1e-6).is_empty());
    let reasons: Vec<_> = r
        .unplaced
        .iter()
        .map(|u| (u.item, u.copies, u.reason))
        .collect();
    assert_eq!(reasons[0], (0, 2, UnplacedReason::NoSpace));
    assert!(matches!(reasons[1], (1, 2, UnplacedReason::TooTall { .. })));
    assert_eq!(reasons[2], (2, 1, UnplacedReason::TooLarge));
}

#[test]
fn exclusion_polygon_and_round_bed() {
    let m = cylinder(10.0, 5.0, 32);
    let items = [PackItem {
        mesh: &m,
        count: Count::Fill,
    }];
    let mut bed = Bed::circle(100.0, 200.0);
    bed.exclusions.push(Zone::Polygon(vec![
        [-30.0, -30.0],
        [30.0, -30.0],
        [0.0, 40.0],
    ]));
    bed.exclusions.push(Zone::Circle {
        center: [60.0, 0.0],
        radius: 15.0,
    });
    let opts = PackOptions {
        spacing: 1.5,
        edge_margin: 3.0,
        ..PackOptions::default()
    };
    let r = pack(&items, &bed, &opts).unwrap();
    assert!(r.placements.len() > 10);
    assert!(verify_packing(&items, &bed, &opts, &r, 1e-6).is_empty());
}

#[test]
fn polygon_bed() {
    let m = cuboid([0.0; 3], [15.0, 25.0, 5.0]);
    let items = [PackItem {
        mesh: &m,
        count: Count::Fill,
    }];
    let bed = Bed {
        shape: BedShape::Polygon(vec![
            [0.0, 0.0],
            [200.0, 0.0],
            [200.0, 120.0],
            [120.0, 200.0],
            [0.0, 200.0],
        ]),
        exclusions: vec![],
        max_height: None,
    };
    let opts = PackOptions::default();
    let r = pack(&items, &bed, &opts).unwrap();
    assert!(r.placements.len() > 40);
    assert!(verify_packing(&items, &bed, &opts, &r, 1e-6).is_empty());
}
