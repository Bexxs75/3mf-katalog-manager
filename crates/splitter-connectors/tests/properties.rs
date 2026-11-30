//! Property tests: fit, watertightness, placement rules, determinism and the end-to-end path
//! through the reference boolean backend.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use splitter_connectors::check::is_watertight;
use splitter_connectors::consts::*;
use splitter_connectors::convex::ConvexSolid;
use splitter_connectors::geom2::{
    dist_convex_convex, offset_convex, orient, signed_area, triangulate,
};
use splitter_connectors::place::{edge_distance, footprint};
use splitter_connectors::shape::{dowel_local, keepout_local, peg_local, socket_local, to_world};
use splitter_connectors::solid::extrude_region;
use splitter_connectors::*;

const TAU: f64 = std::f64::consts::TAU;

/// Star-shaped (generally concave) outline with up to two star-shaped holes near the centre.
fn region_strategy() -> impl Strategy<Value = Region2> {
    (6usize..=14, 15.0f64..40.0, 0usize..=2, 0.0f64..TAU)
        .prop_flat_map(|(n, r_min, holes, hole_angle)| {
            (
                Just((n, r_min, holes, hole_angle)),
                prop::collection::vec((0.0f64..0.8, 1.0f64..2.5), n),
                prop::collection::vec(prop::collection::vec(0.5f64..1.0, 5), holes),
            )
        })
        .prop_map(|((n, r_min, _, hole_angle), verts, hole_radii)| {
            let outer: Vec<P2> = verts
                .iter()
                .enumerate()
                .map(|(i, (jitter, f))| {
                    let a = TAU * (i as f64 + jitter) / n as f64;
                    [r_min * f * a.cos(), r_min * f * a.sin()]
                })
                .collect();
            // The outline contains the disc of radius 0.588 * r_min; holes stay within 0.54 * r_min.
            let holes: Vec<Vec<P2>> = hole_radii
                .iter()
                .enumerate()
                .map(|(k, radii)| {
                    let ca = hole_angle + std::f64::consts::PI * k as f64;
                    let c = [0.42 * r_min * ca.cos(), 0.42 * r_min * ca.sin()];
                    radii
                        .iter()
                        .enumerate()
                        .map(|(i, f)| {
                            let a = TAU * i as f64 / radii.len() as f64;
                            [
                                c[0] + 0.12 * r_min * f * a.cos(),
                                c[1] + 0.12 * r_min * f * a.sin(),
                            ]
                        })
                        .collect()
                })
                .collect();
            Region2::new(outer, holes).unwrap()
        })
}

fn frame_strategy() -> impl Strategy<Value = Frame> {
    (
        prop::array::uniform3(-50.0f64..50.0),
        prop::array::uniform3(-1.0f64..1.0),
    )
        .prop_filter("normal too short", |(_, n)| {
            n.iter().map(|x| x * x).sum::<f64>() > 0.01
        })
        .prop_map(|(o, n)| Frame::from_normal(o, n).unwrap())
}

/// Random valid spec plus a rotation; the clearance is anisotropic.
fn spec_strategy() -> impl Strategy<Value = (ConnectorSpec, f64)> {
    (
        prop_oneof![
            Just(ConnectorShape::TriangularPrism),
            Just(ConnectorShape::Cylinder),
            Just(ConnectorShape::Cuboid)
        ],
        prop_oneof![Just(PegKind::Partial), Just(PegKind::Body)],
        2.0f64..10.0,
        0.5f64..2.0,
        1.5f64..10.0,
        0.0f64..1.0,
        (
            0.0f64..0.6,
            0.0f64..0.6,
            prop::array::uniform3(-1.0f64..1.0),
        ),
        8usize..48,
        0.0f64..TAU,
    )
        .prop_map(
            |(
                shape,
                peg,
                size_mm,
                aspect,
                length_mm,
                chamfer_fraction,
                (in_layer, across, dir),
                segments,
                rotation,
            )| {
                let dir = if dir.iter().map(|x| x * x).sum::<f64>() > 0.01 {
                    dir
                } else {
                    [0.0, 0.0, 1.0]
                };
                let clearance =
                    Clearance::for_print_direction(&Frame::xy(0.0), dir, in_layer, across).unwrap();
                let mut spec = ConnectorSpec {
                    shape,
                    peg,
                    size_mm,
                    aspect,
                    length_mm,
                    chamfer_mm: 0.0,
                    clearance,
                    segments,
                    tilt: [0.0, 0.0],
                };
                spec.chamfer_mm = chamfer_fraction * spec.max_chamfer();
                spec.validate().unwrap();
                (spec, rotation)
            },
        )
}

/// Exact volume of a prism of height `len` whose last `ch` millimetres are a 45 degree chamfer.
fn prism_volume(profile: &[P2], len: f64, ch: f64) -> f64 {
    let a = signed_area(profile);
    if ch == 0.0 {
        return a * len;
    }
    let mid = signed_area(&offset_convex(profile, |_, _| -0.5 * ch).unwrap());
    let tip = signed_area(&offset_convex(profile, |_, _| -ch).unwrap());
    a * (len - ch) + ch / 6.0 * (a + 4.0 * mid + tip)
}

/// Number of cases; `SPLITTER_PROPTEST_CASES` overrides the default for long hardening runs.
fn cases(default: u32) -> u32 {
    std::env::var("SPLITTER_PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-7 * (1.0 + a.abs().max(b.abs()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(256)))]

    #[test]
    fn triangulation_covers_region(region in region_strategy()) {
        prop_assert!(region.is_simple());
        let loops: Vec<&[P2]> = region.loops().collect();
        let pts: Vec<P2> = loops.iter().flat_map(|l| l.iter().copied()).collect();
        let tris = triangulate(&loops).unwrap();
        prop_assert_eq!(tris.len(), pts.len() + 2 * region.holes().len() - 2);
        let mut sum = 0.0;
        for t in &tris {
            let a = 0.5 * orient(pts[t[0]], pts[t[1]], pts[t[2]]);
            prop_assert!(a > 0.0);
            sum += a;
        }
        prop_assert!(close(sum, region.area()), "{} vs {}", sum, region.area());
    }

    #[test]
    fn bodies_are_watertight_with_exact_volume((spec, rot) in spec_strategy(), frame in frame_strategy(), pos in prop::array::uniform2(-30.0f64..30.0)) {
        let o = TOOL_OVERSHOOT_MM;
        let (l, d, ch) = (spec.length_mm, spec.socket_depth(), spec.chamfer_mm);
        let nominal = spec.profile(rot);
        let grown = spec.socket_profile(rot).unwrap();
        let cases = [
            (peg_local(&spec, rot, o).unwrap(), prism_volume(&nominal, l + o, ch)),
            (socket_local(&spec, rot, o, Side::SocketPart).unwrap(), prism_volume(&grown, d + o, ch)),
            (socket_local(&spec, rot, o, Side::PegPart).unwrap(), prism_volume(&grown, d + o, ch)),
            (dowel_local(&spec, rot).unwrap(), 2.0 * prism_volume(&nominal, l, ch)),
        ];
        for (local, volume) in &cases {
            let world = to_world(local, &frame, pos);
            prop_assert!(is_watertight(local) && is_watertight(&world));
            prop_assert!(close(local.signed_volume(), *volume), "{} vs {}", local.signed_volume(), volume);
            prop_assert!(close(world.signed_volume(), *volume));
            prop_assert!(ConvexSolid::from_mesh(&world).is_ok());
        }
        prop_assert!(is_watertight(&keepout_local(&spec, rot, DEFAULT_MIN_WALL_MM, Side::SocketPart).unwrap()));
        let solids = build_solids(&spec, &frame, &Placement { pos, rotation: rot }).unwrap();
        prop_assert_eq!(solids.peg.is_some(), spec.peg == PegKind::Partial);
        prop_assert_eq!(solids.dowel.is_some() && solids.socket_a.is_some(), spec.peg == PegKind::Body);
    }

    /// The peg sits in the socket with exactly the specified play on every wall.
    #[test]
    fn peg_fits_socket_with_specified_clearance((spec, rot) in spec_strategy()) {
        let peg = peg_local(&spec, rot, 0.0).unwrap();
        let socket = socket_local(&spec, rot, 0.0, Side::SocketPart).unwrap();
        let solid = ConvexSolid::from_mesh(&socket).unwrap();
        let (lateral_min, lateral_max) = spec.clearance.lateral_range();
        let axial = spec.clearance.axial();
        let mut walls = 0;
        for (n, d) in solid.planes() {
            if n[2] < -0.999 {
                continue; // the socket opening in the cut plane
            }
            let gap = -peg.positions.iter().map(|p| n[0] * p[0] + n[1] * p[1] + n[2] * p[2] - d).fold(f64::NEG_INFINITY, f64::max);
            if n[2].abs() < 1e-9 {
                let want = spec.clearance.lateral(n[0], n[1]);
                prop_assert!((gap - want).abs() < 1e-9, "side wall gap {} instead of {}", gap, want);
                prop_assert!(want >= lateral_min - 1e-12 && want <= lateral_max + 1e-12);
                walls += 1;
            } else if n[2] > 0.999 {
                prop_assert!((gap - axial).abs() < 1e-9, "bottom gap {} instead of {}", gap, axial);
            } else {
                prop_assert!(gap >= lateral_min.min(axial) - 1e-9, "chamfer gap {}", gap);
            }
        }
        prop_assert_eq!(walls, spec.profile(rot).len());
        // Every peg vertex is inside the socket, and the socket is the larger body.
        prop_assert!(peg.positions.iter().all(|p| solid.max_plane_residual(*p) <= 1e-9));
        let (vp, vs) = (peg.signed_volume(), socket.signed_volume());
        prop_assert!(vs >= vp - 1e-9);
        if axial > 1e-6 || lateral_min > 1e-6 {
            prop_assert!(vs > vp);
        }
        // The dowel fits the mirrored socket in part A the same way.
        let dowel = dowel_local(&spec, rot).unwrap();
        let mirrored = ConvexSolid::from_mesh(&socket_local(&spec, rot, 0.0, Side::PegPart).unwrap()).unwrap();
        for p in &dowel.positions {
            let s = if p[2] >= 0.0 { &solid } else { &mirrored };
            prop_assert!(s.max_plane_residual(*p) <= 1e-9);
        }
    }

    #[test]
    fn auto_placement_respects_all_rules(
        region in region_strategy(),
        (spec, rot) in spec_strategy(),
        rule in prop_oneof![
            (1usize..12).prop_map(CountRule::Fixed),
            (0.5f64..8.0).prop_map(|cm2| CountRule::AreaPerConnector { cm2 }),
            (1.0f64..30.0).prop_map(|percent| CountRule::Coverage { percent }),
        ],
        wall in 0.4f64..3.0,
        spacing in 0.0f64..5.0,
    ) {
        let params = PlacementParams { count: rule, min_wall_mm: wall, min_spacing_mm: spacing, rotation: rot, max_count: 24 };
        let res = place_auto(&region, &spec, &params).unwrap();
        prop_assert_eq!(&res, &place_auto(&region, &spec, &params).unwrap(), "placement is not deterministic");
        prop_assert!(res.requested >= 1 && res.requested <= 24);
        prop_assert!(res.placements.len() <= res.requested);
        let radius = spec.footprint_radius(rot).unwrap();
        let prints: Vec<Vec<P2>> = res.placements.iter().map(|p| footprint(&spec, p).unwrap()).collect();
        for (i, p) in res.placements.iter().enumerate() {
            prop_assert!(region.contains(p.pos));
            prop_assert!(region.boundary_distance(p.pos) >= radius + wall - 1e-9);
            // Exact outline: fully on the face, with the wall to outline and holes.
            prop_assert!(prints[i].iter().all(|&q| region.contains(q)));
            prop_assert!(edge_distance(&region, &prints[i]) >= wall - 1e-9);
            for j in 0..i {
                let gap = dist_convex_convex(&prints[i], &prints[j]);
                prop_assert!(gap >= spacing - 1e-9, "connectors {} and {} are {} mm apart", i, j, gap);
                prop_assert!(gap > 0.0 || spacing == 0.0);
            }
            // The manual check agrees with automatic placement.
            let others: Vec<Placement> = res.placements.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, q)| *q).collect();
            let relaxed = PlacementParams { min_wall_mm: wall - 1e-9, min_spacing_mm: (spacing - 1e-9).max(0.0), ..params };
            prop_assert!(check_manual(&region, &spec, &relaxed, &others, *p, &|_| true).is_ok());
        }
    }

    #[test]
    fn manual_points_are_accepted_only_if_they_fit(
        region in region_strategy(),
        (spec, rot) in spec_strategy(),
        clicks in prop::collection::vec(prop::array::uniform2(-60.0f64..60.0), 1..12),
    ) {
        let params = PlacementParams::default();
        let mut placed: Vec<Placement> = Vec::new();
        for pos in clicks {
            let candidate = Placement { pos, rotation: rot };
            match check_manual(&region, &spec, &params, &placed, candidate, &|_| true) {
                Ok(p) => {
                    let fp = footprint(&spec, &p).unwrap();
                    // Sample the socket outline densely: on the face, wall kept.
                    for i in 0..fp.len() {
                        let (a, b) = (fp[i], fp[(i + 1) % fp.len()]);
                        for s in 0..8 {
                            let t = s as f64 / 8.0;
                            let q = [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])];
                            prop_assert!(region.contains(q));
                            prop_assert!(region.boundary_distance(q) >= params.min_wall_mm - 1e-9);
                        }
                    }
                    for other in &placed {
                        prop_assert!(dist_convex_convex(&fp, &footprint(&spec, other).unwrap()) >= params.min_spacing_mm - 1e-9);
                    }
                    placed.push(p);
                }
                Err(PlacementError::OutsideFace) => {
                    let fp = footprint(&spec, &candidate).unwrap();
                    prop_assert!(!region.contains(pos) || fp.iter().any(|&q| !region.contains(q)));
                }
                Err(PlacementError::TooCloseToEdge { distance_mm, required_mm }) => prop_assert!(distance_mm < required_mm),
                Err(PlacementError::TooCloseToConnector { distance_mm, required_mm, .. }) => prop_assert!(distance_mm < required_mm),
                Err(e) => prop_assert!(false, "unexpected error {:?}", e),
            }
        }
        // Snapping always yields a point the manual check accepts.
        if let Some(snapped) = nearest_valid(&region, &spec, &params, &placed, [0.0, 0.0], rot, &|_| true).unwrap() {
            prop_assert!(check_manual(&region, &spec, &params, &placed, snapped, &|_| true).is_ok());
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(cases(128)))]

    /// Cut a prism over a random face in two, place connectors, apply them with the reference
    /// backend: all parts stay watertight and the volumes change by exactly the connector volumes.
    #[test]
    fn end_to_end_on_random_faces(region in region_strategy(), (spec, rot) in spec_strategy(), frame in frame_strategy(), colours in any::<bool>()) {
        let height = MAX_LENGTH_MM.min(10.0) + 6.0;
        let mut part_a = extrude_region(&region, &frame, -height, 0.0, 2).unwrap();
        let mut part_b = extrude_region(&region, &frame, 0.0, height, 2).unwrap();
        if colours {
            part_a.tri_attr = vec![1; part_a.triangles.len()];
            part_b.tri_attr = vec![2; part_b.triangles.len()];
        }
        prop_assert!(is_watertight(&part_a) && is_watertight(&part_b));
        let params = PlacementParams { rotation: rot, ..Default::default() };
        let placements = place_auto(&region, &spec, &params).unwrap().placements;
        let opts = ApplyOptions { attr_a: 7, attr_b: 8, ..Default::default() };
        let out = apply_connectors(&PlanarConvexBoolean, &part_a, &part_b, &frame, &spec, &placements, &opts).unwrap();
        let again = apply_connectors(&PlanarConvexBoolean, &part_a, &part_b, &frame, &spec, &placements, &opts).unwrap();
        prop_assert_eq!(&out, &again, "apply is not deterministic");
        prop_assert!(is_watertight(&out.part_a), "part A leaks");
        prop_assert!(is_watertight(&out.part_b), "part B leaks");
        // Independent second opinion from the mesh crate's validator.
        for part in [&out.part_a, &out.part_b] {
            let report = splitter_mesh::validate::analyze(part);
            prop_assert!(report.is_clean() && report.components == 1 && report.unreferenced_vertices == 0, "{:?}", report);
        }

        let n = placements.len() as f64;
        let peg = peg_local(&spec, rot, 0.0).unwrap().signed_volume();
        let socket = socket_local(&spec, rot, 0.0, Side::SocketPart).unwrap().signed_volume();
        let (va, vb) = (part_a.signed_volume(), part_b.signed_volume());
        prop_assert!(close(out.part_b.signed_volume(), vb - n * socket));
        match spec.peg {
            PegKind::Partial => {
                prop_assert!(close(out.part_a.signed_volume(), va + n * peg));
                prop_assert!(out.dowels.is_empty());
            }
            PegKind::Body => {
                prop_assert!(close(out.part_a.signed_volume(), va - n * socket));
                prop_assert_eq!(out.dowels.len(), placements.len());
                for d in &out.dowels {
                    prop_assert!(is_watertight(d));
                    prop_assert!(close(d.signed_volume(), 2.0 * peg));
                }
            }
        }
        if colours && !placements.is_empty() {
            prop_assert_eq!(out.part_a.tri_attr.len(), out.part_a.triangles.len());
            prop_assert!(out.part_a.tri_attr.iter().all(|&c| c == 1 || c == 7) && out.part_a.tri_attr.contains(&7));
            prop_assert!(out.part_b.tri_attr.iter().all(|&c| c == 2 || c == 8) && out.part_b.tri_attr.contains(&8));
        } else if !colours {
            prop_assert!(out.part_a.tri_attr.is_empty() && out.part_b.tri_attr.is_empty());
        }
    }
}

/// Guards against a vacuous end-to-end property: on average a case must apply several connectors.
#[test]
fn end_to_end_is_not_vacuous() {
    let mut runner = proptest::test_runner::TestRunner::deterministic();
    let (mut faces, mut placed) = (0, 0);
    for _ in 0..64 {
        let region = region_strategy().new_tree(&mut runner).unwrap().current();
        let (spec, rot) = spec_strategy().new_tree(&mut runner).unwrap().current();
        let params = PlacementParams {
            rotation: rot,
            ..Default::default()
        };
        placed += place_auto(&region, &spec, &params)
            .unwrap()
            .placements
            .len();
        faces += 1;
    }
    println!("{placed} connectors on {faces} random faces");
    assert!(
        placed >= 3 * faces,
        "only {placed} connectors on {faces} faces"
    );
}

/// Depth check: a part that is too thin behind the cut face rejects the connector.
#[test]
fn depth_check_rejects_thin_parts() {
    let region = Region2::new(vec![[0., 0.], [30., 0.], [30., 30.], [0., 30.]], vec![]).unwrap();
    let frame = Frame::xy(0.0);
    let spec = ConnectorSpec::default(); // socket depth 5.2 mm
    let a = extrude_region(&region, &frame, -20.0, 0.0, 1).unwrap();
    let placement = Placement {
        pos: [15.0, 15.0],
        rotation: 0.0,
    };
    let opts = ApplyOptions::default();
    let thin = extrude_region(&region, &frame, 0.0, 6.0, 1).unwrap(); // 0.8 mm left: below 1.2 mm wall
    let r = apply_connectors(
        &PlanarConvexBoolean,
        &a,
        &thin,
        &frame,
        &spec,
        &[placement],
        &opts,
    );
    assert_eq!(
        r,
        Err(ApplyError::DepthCollision {
            index: 0,
            side: Side::SocketPart
        })
    );
    let thick = extrude_region(&region, &frame, 0.0, 6.5, 1).unwrap(); // 1.3 mm left
    assert!(apply_connectors(
        &PlanarConvexBoolean,
        &a,
        &thick,
        &frame,
        &spec,
        &[placement],
        &opts
    )
    .is_ok());
    // "No connector" leaves both parts untouched.
    let none = ConnectorSpec {
        shape: ConnectorShape::None,
        ..spec
    };
    let out = apply_connectors(
        &PlanarConvexBoolean,
        &a,
        &thin,
        &frame,
        &none,
        &[placement],
        &opts,
    )
    .unwrap();
    assert!(out.part_a == a && out.part_b == thin && out.dowels.is_empty());
}
