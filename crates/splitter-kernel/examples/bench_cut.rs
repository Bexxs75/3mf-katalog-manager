//! Timing of plane cuts on large meshes (run in release mode):
//! `cargo run --release --example bench_cut [--features manifold] -- [own|manifold|auto] [file.stl]`
//! Without a file the 1 000 000-triangle painted torus from splitter-testkit is used.
//! Peak memory: run under `/usr/bin/time -v`.

use std::time::Instant;

use splitter_kernel::{KernelChoice, Plane, Splitter};
use splitter_mesh::io::{read_stl_file, ReadOptions};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let choice = match args.get(1).map(String::as_str) {
        Some("own") => KernelChoice::Own,
        #[cfg(feature = "manifold")]
        Some("manifold") => KernelChoice::Manifold,
        _ => KernelChoice::Auto,
    };
    let t0 = Instant::now();
    let mesh = match args.get(2) {
        Some(p) => read_stl_file(p, &ReadOptions::default()).expect("read stl"),
        None => splitter_testkit::large::large_torus_1m_painted(),
    };
    println!(
        "input: {} triangles, load {:.0} ms",
        mesh.triangles.len(),
        t0.elapsed().as_secs_f64() * 1e3
    );
    let (lo, hi) = mesh.bounding_box().unwrap();
    let c = [
        (lo[0] + hi[0]) / 2.0,
        (lo[1] + hi[1]) / 2.0,
        (lo[2] + hi[2]) / 2.0,
    ];
    let cases = [
        (
            "mid-z",
            Plane::from_point_normal(
                [c[0], c[1], c[2] + 0.013 * (hi[2] - lo[2])],
                [0.0, 0.0, 1.0],
            )
            .unwrap(),
        ),
        (
            "oblique",
            Plane::from_point_normal(c, [1.0, 1.1, 0.9]).unwrap(),
        ),
    ];
    let s = Splitter::new(choice);
    for (name, p) in cases {
        let t = Instant::now();
        let o = s.split(&mesh, &p).expect("split");
        let ms = t.elapsed().as_secs_f64() * 1e3;
        let rb = splitter_mesh::analyze(&o.split.below.mesh);
        let ra = splitter_mesh::analyze(&o.split.above.mesh);
        let v0 = mesh.signed_volume();
        let dv = (rb.volume + ra.volume - v0).abs() / v0.abs();
        println!(
            "{name}: kernel {:?}, {ms:.0} ms (incl. weld/check), tris {}+{}, watertight {}/{}, dV {dv:.1e}, faces {}, warnings {:?}",
            o.kernel,
            rb.triangles,
            ra.triangles,
            rb.is_watertight(),
            ra.is_watertight(),
            o.split.faces.len(),
            o.warnings
        );
    }
    let t = Instant::now();
    let planes = [
        Plane::axis(0, c[0]),
        Plane::axis(1, c[1]),
        Plane::from_point_normal(c, [0.3, 0.2, 1.0]).unwrap(),
    ];
    let tree = s.split_multi(&mesh, &planes).expect("multi");
    let ms = t.elapsed().as_secs_f64() * 1e3;
    let wt = tree
        .leaves()
        .iter()
        .filter(|(_, p)| splitter_mesh::analyze(&p.mesh).is_watertight())
        .count();
    println!(
        "3 planes: {} leaves ({} watertight), {} faces, {ms:.0} ms",
        tree.leaves().len(),
        wt,
        tree.faces.len()
    );
}
