//! Smooths the colour boundaries of real painted meshes and prints the
//! measures. Input: `.pmesh` files written by `tools/realmesh`.
//!
//! `cargo run --release --example measure_file -- [--band-mm X] [--max-edge X] [--iterations N] [--taubin] a.pmesh [b.pmesh ...]`

mod support;
use splitter_paintops::{measure, smooth_boundaries, Band, Measures, SmoothOptions};
use std::time::Instant;

fn line(tag: &str, m: &Measures) {
    println!(
        "  {tag:<6} tris {:>9}  boundary {:>10.2} mm  jaggedness {:>10.1} rad (max {:.2})  junctions {:>6}  open {} nonmanifold {} flipped {} degenerate {}  volume {:.4}",
        m.triangles,
        m.boundary.length_mm,
        m.boundary.turning_rad,
        m.boundary.max_turning_rad,
        m.boundary.junction_vertices,
        m.boundary_edges,
        m.nonmanifold_edges,
        m.inconsistent_edges,
        m.degenerate_triangles,
        m.signed_volume
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut opts = SmoothOptions::default();
    let mut files = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut number = || {
            args.next()
                .and_then(|v| v.parse::<f64>().ok())
                .expect("number")
        };
        match arg.as_str() {
            "--band-mm" => opts.band = Band::Mm(number()),
            "--band-percent" => opts.band = Band::PercentOfDiagonal(number()),
            "--max-edge" => opts.max_edge_mm = Some(number()),
            "--iterations" => opts.iterations = Some(number() as u32),
            "--taubin" => opts.method = splitter_paintops::SmoothMethod::Taubin,
            "--no-refine" => opts.max_edge_mm = Some(f64::INFINITY),
            _ => files.push(arg.into()),
        }
    }
    // External samples are opt-in; the default run needs no local files.
    if files.is_empty() {
        files = support::sample_paths()?
            .into_iter()
            .map(|p| p.into_os_string())
            .collect();
    }
    let inputs: Vec<Option<std::ffi::OsString>> = if files.is_empty() {
        vec![None]
    } else {
        files.into_iter().map(Some).collect()
    };
    for path in inputs {
        let (name, mut mesh) = match path {
            Some(path) => {
                let path = std::path::PathBuf::from(path);
                (path.display().to_string(), support::load(&path)?)
            }
            None => (
                "generated jagged sphere".into(),
                splitter_paintops::models::jagged_sphere(20.0, 4, [0.3, 0.2, 1.0]),
            ),
        };
        println!("{name}");
        let before = measure(&mesh);
        line("before", &before);
        let start = Instant::now();
        let (edit, report) = smooth_boundaries(&mut mesh, &opts).expect("options");
        let secs = start.elapsed().as_secs_f64();
        let after = measure(&mesh);
        line("after", &after);
        let smoothed = report.chains.iter().filter(|c| c.smoothed).count();
        let worst = before
            .area_by_color
            .iter()
            .map(|(c, a)| {
                (after.area_by_color.get(c).copied().unwrap_or(0.0) - a).abs() / before.total_area
            })
            .fold(0.0, f64::max);
        let areas: Vec<String> = before
            .area_by_color
            .iter()
            .map(|(c, a)| {
                format!(
                    "{c}: {a:.2} -> {:.2}",
                    after.area_by_color.get(c).copied().unwrap_or(0.0)
                )
            })
            .collect();
        println!(
            "  lines {smoothed}/{}  rounds {}  cuts {}  snapped {}  guarded {}  deviation max {:.4} mean {:.5} mm  band {:.3} mm  time {secs:.2} s  undo record {}",
            report.chains.len(),
            report.rounds,
            report.cut_vertices,
            report.snapped_vertices,
            report.guarded_triangles,
            report.max_deviation_mm,
            report.mean_deviation_mm,
            report.band_mm,
            edit.changed_triangles()
        );
        println!("  area mm2 per colour  {}", areas.join("  "));
        println!(
            "  area change worst colour {:.5} % of the surface  surface {:+.2e} rel  volume {:+.2e} rel  length x{:.3}  jaggedness x{:.3}",
            worst * 100.0,
            (after.total_area - before.total_area) / before.total_area,
            (after.signed_volume - before.signed_volume) / before.signed_volume.abs().max(1e-300),
            after.boundary.length_mm / before.boundary.length_mm.max(1e-300),
            after.boundary.turning_rad / before.boundary.turning_rad.max(1e-300)
        );
    }
    Ok(())
}
