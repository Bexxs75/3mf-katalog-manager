//! Timing of plan + execute on large procedural models.
//! `cargo run --release --example bench_fit [-- <rings> <segments>]`

use splitter_fit::testmodels::{dumbbell, revolve, transformed, Z_TO_X};
use splitter_fit::*;
use std::time::Instant;

fn column(len: f64, rings: usize, segments: usize) -> splitter_mesh::Mesh {
    // Turned column with three waists, lying along X, 1 m long.
    let prof: Vec<(f64, f64)> = (0..rings)
        .map(|i| {
            let z = len * i as f64 / (rings - 1) as f64;
            let r = 45.0 + 25.0 * (z / len * 3.0 * std::f64::consts::TAU).cos();
            (z, r)
        })
        .collect();
    transformed(&revolve(&prof, segments), &Z_TO_X, [0.0, 0.0, 70.0])
}

fn run(name: &str, m: &splitter_mesh::Mesh, spec: &PrinterSpec, opts: &FitOptions) {
    let t0 = Instant::now();
    let plan = plan_fit(m, spec, opts, &ReferenceSlicer).expect("plan");
    let t_plan = t0.elapsed();
    let t1 = Instant::now();
    let parts = execute_plan(&plan, m, &ReferenceSlicer, 0).expect("execute");
    let t_exec = t1.elapsed();
    let areas: Vec<String> = plan
        .cuts
        .iter()
        .map(|c| format!("{:.0}", c.area_mm2))
        .collect();
    println!(
        "{name:<34} tris {:>8}  parts {:>2}  cuts {:>2}  faces {:>2}  all_fit {}  plan {:>7.0} ms  execute {:>6.0} ms  cut areas mm2 [{}]",
        m.triangles.len(),
        plan.part_count,
        plan.cuts.len(),
        plan.faces.len(),
        plan.all_fit,
        t_plan.as_secs_f64() * 1e3,
        t_exec.as_secs_f64() * 1e3,
        areas.join(", ")
    );
    assert_eq!(parts.len(), plan.part_count);
}

fn main() {
    let args: Vec<usize> = std::env::args()
        .skip(1)
        .filter_map(|a| a.parse().ok())
        .collect();
    let rings = args.first().copied().unwrap_or(500);
    let segments = args.get(1).copied().unwrap_or(1000);
    let spec = PrinterSpec::rect("256 mm", 256.0, 256.0, 256.0);
    let small = PrinterSpec::rect("180 mm", 180.0, 180.0, 180.0);
    let fixed_axis = FitOptions {
        orientation: OrientationMode::Fixed,
        bed_rotation: BedRotation::AxisOnly,
        ..Default::default()
    };
    let arbitrary = FitOptions {
        cut_mode: CutMode::Arbitrary,
        ..Default::default()
    };

    let col = column(1000.0, rings, segments);
    run("column 1 m, free", &col, &spec, &FitOptions::default());
    run("column 1 m, fixed/axis-only", &col, &spec, &fixed_axis);
    run("column 1 m, arbitrary planes", &col, &spec, &arbitrary);
    run(
        "column 1 m, 180 mm bed",
        &col,
        &small,
        &FitOptions::default(),
    );
    let db = dumbbell(1000.0, 120.0, 20.0, 2048);
    run(
        "dumbbell 1 m (r 120 / neck 20)",
        &db,
        &spec,
        &FitOptions::default(),
    );
    let mut torus = splitter_testkit::large::large_torus_1m();
    for p in &mut torus.positions {
        *p = p.map(|c| c * 4.0); // 520 mm outer diameter
    }
    run(
        "testkit torus 1M x4 (520 mm)",
        &torus,
        &spec,
        &FitOptions::default(),
    );
    let small_col = column(300.0, 60, 128);
    run(
        "column 0.3 m small mesh",
        &small_col,
        &spec,
        &FitOptions::default(),
    );
}
