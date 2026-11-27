//! Smooths the generated reference models and prints the measures.
//! `cargo run --release --example smooth_demo -- [subdivisions]`

use splitter_paintops::{measure, models, smooth_boundaries, Band, Measures, SmoothOptions};
use std::time::Instant;

fn line(tag: &str, m: &Measures) {
    let areas: Vec<String> = m
        .area_by_color
        .iter()
        .map(|(c, a)| format!("{c}:{a:.3}"))
        .collect();
    println!(
        "  {tag:<7} tris {:>8}  area[{}]  boundary {:>9.3} mm  jag {:>9.3} rad (max {:.2})  junctions {}  watertight {}  volume {:.6}",
        m.triangles,
        areas.join(" "),
        m.boundary.length_mm,
        m.boundary.turning_rad,
        m.boundary.max_turning_rad,
        m.boundary.junction_vertices,
        m.watertight,
        m.signed_volume
    );
}

fn run(name: &str, mut mesh: splitter_mesh::Mesh, opts: &SmoothOptions) {
    println!("{name}");
    let before = measure(&mesh);
    line("before", &before);
    let start = Instant::now();
    let (edit, report) = smooth_boundaries(&mut mesh, opts).expect("options");
    let secs = start.elapsed().as_secs_f64();
    let after = measure(&mesh);
    line("after", &after);
    let smoothed = report.chains.iter().filter(|c| c.smoothed).count();
    println!(
        "  lines {}/{}  rounds {}  cuts {}  snapped {}  guarded {}  deviation max {:.5} mean {:.5} mm  band {:.3} mm  time {:.3} s  undo record {} tris",
        smoothed,
        report.chains.len(),
        report.rounds,
        report.cut_vertices,
        report.snapped_vertices,
        report.guarded_triangles,
        report.max_deviation_mm,
        report.mean_deviation_mm,
        report.band_mm,
        secs,
        edit.changed_triangles()
    );
    for (c, a) in &before.area_by_color {
        let b = after.area_by_color.get(c).copied().unwrap_or(0.0);
        println!(
            "  colour {c}: area {a:.4} -> {b:.4} mm2 ({:+.4} %)",
            (b - a) / a * 100.0
        );
    }
}

fn main() {
    let sub: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(4);
    let method = if std::env::args().any(|a| a == "--taubin") {
        splitter_paintops::SmoothMethod::Taubin
    } else {
        splitter_paintops::SmoothMethod::Laplace
    };
    let opts = SmoothOptions {
        band: Band::Mm(3.0),
        method,
        ..Default::default()
    };
    run(
        "jagged sphere r=20",
        models::jagged_sphere(20.0, sub, [0.3, 0.2, 1.0]),
        &opts,
    );
    run(
        "three colour sphere r=20",
        models::three_color_sphere(20.0, sub),
        &opts,
    );
    run(
        "staircase box 40x30x20",
        models::staircase_box([40.0, 30.0, 20.0], [40, 30, 20]),
        &opts,
    );
    let refined = SmoothOptions {
        max_edge_mm: Some(0.5),
        ..opts.clone()
    };
    run(
        "jagged sphere r=20, strip refined to 0.5 mm",
        models::jagged_sphere(20.0, sub, [0.3, 0.2, 1.0]),
        &refined,
    );
}
