//! Time and memory of the whole colour separation on large meshes.
//!
//! `cargo run --release --example colorsplit_bench_1m -p splitter-colorsplit [torus|stripes|sphere]`

use std::time::Instant;

use splitter_colorsplit::{
    assess, check_partition, estimate_savings, find_islands, split_by_color, IslandConfig,
    SavingsParams, SplitConfig, SuitabilityConfig,
};
use splitter_mesh::Mesh;
use splitter_testkit::{models, painted};

fn peak_rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .and_then(|l| l.split_whitespace().nth(1)?.parse::<f64>().ok())
        })
        .map_or(f64::NAN, |kb| kb / 1024.0)
}

fn paint(mut m: Mesh, f: impl Fn([f64; 3]) -> u32) -> Mesh {
    m.tri_attr = (0..m.triangles.len())
        .map(|t| {
            let [a, b, c] = m.corners(t);
            f([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0))
        })
        .collect();
    m
}

fn main() {
    let which = std::env::args().nth(1).unwrap_or_else(|| "torus".into());
    let t0 = Instant::now();
    let mesh = match which.as_str() {
        // 1 000 000 triangles, two halves, ring-shaped cut.
        "torus" => painted::large_torus_1m_painted(),
        // 1 000 000 triangles, five stripes across the ring: eight cuts.
        "stripes" => paint(painted::large_torus_1m(), |c| {
            1 + (((c[0] + 65.0) / 130.0 * 5.0).floor().clamp(0.0, 4.0) as u32)
        }),
        // 1.31 million triangles, zig-zag border.
        "sphere" => paint(models::icosphere(50.0, 8), |c| {
            let phi = c[1].atan2(c[0]);
            let x = (12.0 * (phi + std::f64::consts::PI) / std::f64::consts::TAU).fract();
            if c[2] > 10.0 * (4.0 * (x - 0.5).abs() - 1.0) {
                1
            } else {
                2
            }
        }),
        other => panic!("unknown model {other}"),
    };
    let build = t0.elapsed();
    println!(
        "{which}: {} triangles, built in {:.2} s, RSS {:.0} MB",
        mesh.triangles.len(),
        build.as_secs_f64(),
        peak_rss_mb()
    );

    let t = Instant::now();
    let islands = find_islands(&mesh, &IslandConfig::default());
    let t_islands = t.elapsed();
    let t = Instant::now();
    let suit = assess(&mesh, &islands, &SuitabilityConfig::default());
    let t_assess = t.elapsed();
    let t = Instant::now();
    let result = split_by_color(&mesh, &islands, &SplitConfig::default()).expect("split");
    let t_split = t.elapsed();
    let t = Instant::now();
    let savings = estimate_savings(
        &mesh,
        &islands.colors,
        &result.parts,
        &SavingsParams::default(),
    );
    let t_savings = t.elapsed();
    let t = Instant::now();
    let check = check_partition(&mesh, &islands, &result);
    let t_check = t.elapsed();

    println!(
        "islands {} ({:.2} s) | rating {:?} ({:.2} s) | parts {} cuts {} planar {} fan {} ({:.2} s) | savings {:.2} s | check exact={} ({:.2} s)",
        islands.islands.len(),
        t_islands.as_secs_f64(),
        suit.rating,
        t_assess.as_secs_f64(),
        result.parts.len(),
        result.cuts.len(),
        result.report.planar_cuts,
        result.report.fan_cuts,
        t_split.as_secs_f64(),
        t_savings.as_secs_f64(),
        check.is_exact(),
        t_check.as_secs_f64()
    );
    println!(
        "changes before {} | time saved {:.0} min | filament saved {:.1} g | peak RSS {:.0} MB",
        savings.before.filament_changes,
        savings.saved_time / 60.0,
        savings.saved_filament,
        peak_rss_mb()
    );
    assert!(check.is_exact(), "{check:?}");
    assert!(result.parts.iter().all(|p| p.watertight));
}
