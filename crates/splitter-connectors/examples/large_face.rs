//! Timing run on a large model: `cargo run --release --example large_face -- [outline_vertices] [layers]`.
//! Builds two prisms with about `4 * outline_vertices * layers` triangles in total, places
//! connectors on the shared cut face and applies them with the reference backend.

use splitter_connectors::check::is_watertight;
use splitter_connectors::solid::extrude_region;
use splitter_connectors::*;
use std::time::Instant;

fn main() {
    let mut args = std::env::args()
        .skip(1)
        .map(|a| a.parse::<usize>().expect("number"));
    let n = args.next().unwrap_or(2000);
    let layers = args.next().unwrap_or(125);
    let tau = std::f64::consts::TAU;
    let outer: Vec<P2> = (0..n)
        .map(|i| {
            let a = tau * i as f64 / n as f64;
            let r = 60.0 + 12.0 * (5.0 * a).sin() + 0.4 * (37.0 * a).cos();
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    let hole = |cx: f64, cy: f64, r: f64| -> Vec<P2> {
        (0..n / 10)
            .map(|i| {
                let a = tau * i as f64 / (n / 10) as f64;
                [cx + r * a.cos(), cy + r * a.sin()]
            })
            .collect()
    };
    let region = Region2::new(outer, vec![hole(-20.0, 5.0, 8.0), hole(18.0, -12.0, 6.0)]).unwrap();
    let frame = Frame::from_normal([10.0, 20.0, 30.0], [0.2, -0.1, 1.0]).unwrap();

    let t = Instant::now();
    let part_a = extrude_region(&region, &frame, -80.0, 0.0, layers).unwrap();
    let part_b = extrude_region(&region, &frame, 0.0, 80.0, layers).unwrap();
    println!(
        "build parts: {} + {} triangles, face area {:.1} cm², {:.2?}",
        part_a.triangles.len(),
        part_b.triangles.len(),
        region.area() / 100.0,
        t.elapsed()
    );

    for (shape, peg) in [
        (ConnectorShape::Cylinder, PegKind::Partial),
        (ConnectorShape::TriangularPrism, PegKind::Partial),
        (ConnectorShape::Cuboid, PegKind::Body),
    ] {
        let spec = ConnectorSpec {
            shape,
            peg,
            ..Default::default()
        };
        let params = PlacementParams::default();
        let t = Instant::now();
        let placed = place_auto(&region, &spec, &params).unwrap();
        let t_place = t.elapsed();
        let t = Instant::now();
        let out = apply_connectors(
            &PlanarConvexBoolean,
            &part_a,
            &part_b,
            &frame,
            &spec,
            &placed.placements,
            &ApplyOptions::default(),
        )
        .unwrap();
        let t_apply = t.elapsed();
        let t = Instant::now();
        let ok = is_watertight(&out.part_a)
            && is_watertight(&out.part_b)
            && out.dowels.iter().all(is_watertight);
        println!(
            "{shape:?}/{peg:?}: requested {}, placed {}, place {t_place:.2?}, apply (depth check + booleans) {t_apply:.2?}, watertight {ok} ({:.2?}), triangles A {} B {}, dowels {}",
            placed.requested, placed.placements.len(), t.elapsed(), out.part_a.triangles.len(), out.part_b.triangles.len(), out.dowels.len()
        );
        assert!(ok);
    }
}
