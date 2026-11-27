//! Connectors on the shared reference models, judged by the mesh crate's own validator.

use splitter_connectors::shape::{peg_local, socket_local};
use splitter_connectors::*;
use splitter_mesh::validate::analyze;
use splitter_mesh::Mesh;
use splitter_testkit::models;

fn assert_clean(mesh: &Mesh) {
    let r = analyze(mesh);
    assert!(
        r.is_clean() && r.components == 1 && r.unreferenced_vertices == 0,
        "{r:?}"
    );
}

fn lifted(mut m: Mesh, z: f64) -> Mesh {
    m.translate([0.0, 0.0, z]);
    m
}

/// Stacks two copies of `model` (height `h`), cuts between them and joins them with connectors.
fn join_stacked(model: &Mesh, h: f64, region: &Region2, spec: &ConnectorSpec) -> (Applied, usize) {
    let (part_a, part_b) = (model.clone(), lifted(model.clone(), h));
    let frame = Frame::xy(h);
    let placed = place_auto(region, spec, &PlacementParams::default())
        .unwrap()
        .placements;
    assert!(!placed.is_empty());
    let out = apply_connectors(
        &PlanarConvexBoolean,
        &part_a,
        &part_b,
        &frame,
        spec,
        &placed,
        &ApplyOptions::default(),
    )
    .unwrap();
    assert_clean(&out.part_a);
    assert_clean(&out.part_b);
    out.dowels.iter().for_each(assert_clean);
    let n = placed.len() as f64;
    let peg = peg_local(spec, 0.0, 0.0).unwrap().signed_volume();
    let socket = socket_local(spec, 0.0, 0.0, Side::SocketPart)
        .unwrap()
        .signed_volume();
    let v = model.signed_volume();
    let want_a = if spec.peg == PegKind::Partial {
        v + n * peg
    } else {
        v - n * socket
    };
    assert!((out.part_a.signed_volume() - want_a).abs() < 1e-6 * v);
    assert!((out.part_b.signed_volume() - (v - n * socket)).abs() < 1e-6 * v);
    (out, placed.len())
}

#[test]
fn cylinder_with_fan_caps() {
    // The caps are fans around a centre vertex; a connector in the middle removes that vertex.
    let (r, h, s) = (30.0, 20.0, 48);
    let model = models::cylinder(r, h, s);
    let ring: Vec<P2> = (0..s)
        .map(|i| [model.positions[i][0], model.positions[i][1]])
        .collect();
    let region = Region2::new(ring, vec![]).unwrap();
    for shape in [
        ConnectorShape::Cylinder,
        ConnectorShape::TriangularPrism,
        ConnectorShape::Cuboid,
    ] {
        for peg in [PegKind::Partial, PegKind::Body] {
            let spec = ConnectorSpec {
                shape,
                peg,
                ..Default::default()
            };
            let (out, n) = join_stacked(&model, h, &region, &spec);
            assert_eq!(n, 7, "28.2 cm² at 4 cm² per connector");
            assert_eq!(out.dowels.len(), if peg == PegKind::Body { n } else { 0 });
        }
    }
}

#[test]
fn gridded_box() {
    let model = models::cuboid_grid([40.0, 30.0, 20.0], 8);
    let region = Region2::new(vec![[0., 0.], [40., 0.], [40., 30.], [0., 30.]], vec![]).unwrap();
    let spec = ConnectorSpec {
        shape: ConnectorShape::Cuboid,
        aspect: 2.0,
        ..Default::default()
    };
    let (_, n) = join_stacked(&model, 20.0, &region, &spec);
    assert_eq!(n, 3);
}

#[test]
fn curved_surfaces_are_rejected_by_the_reference_backend() {
    let sphere = models::icosphere(20.0, 3);
    let spec = ConnectorSpec::default();
    let frame = Frame::xy(19.0);
    let at = [Placement {
        pos: [0.0, 0.0],
        rotation: 0.0,
    }];
    let opts = ApplyOptions {
        check_depth: false,
        ..Default::default()
    };
    let r = apply_connectors(
        &PlanarConvexBoolean,
        &sphere,
        &sphere,
        &frame,
        &spec,
        &at,
        &opts,
    );
    assert!(
        matches!(
            r,
            Err(ApplyError::Boolean(
                RefBooleanError::NonPlanarContact { .. }
            ))
        ),
        "{r:?}"
    );
}
