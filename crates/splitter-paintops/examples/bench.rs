//! Timings on a large mesh (default: icosphere with 1.31 million triangles).
//! `cargo run --release --example bench -- [subdivisions]`

use splitter_mesh::Mesh;
use splitter_paintops::*;
use std::time::Instant;

fn timed<T>(name: &str, mesh_info: &str, f: impl FnOnce() -> T) -> T {
    let start = Instant::now();
    let out = f();
    println!(
        "| {name:<52} | {:>9.1} ms | {mesh_info} |",
        start.elapsed().as_secs_f64() * 1e3
    );
    out
}

fn peak_rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines().find(|l| l.starts_with("VmHWM:")).and_then(|l| {
                l.split_whitespace()
                    .nth(1)
                    .and_then(|v| v.parse::<f64>().ok())
            })
        })
        .map_or(0.0, |kb| kb / 1024.0)
}

fn main() {
    let sub: u32 = std::env::args()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    let radius = 50.0;
    let base = models::jagged_sphere(radius, sub, [0.3, 0.2, 1.0]);
    let info = |m: &Mesh| format!("{} triangles", m.triangles.len());
    println!("| operation | time | mesh after |\n|---|---|---|");
    let topo = timed("neighbourhood (Topology::build)", &info(&base), || {
        Topology::build(&base)
    });
    let before = timed(
        "measure (areas, boundary, manifold check)",
        &info(&base),
        || measure(&base),
    );

    let seed = (0..base.triangles.len())
        .find(|t| base.attr(*t) == 1)
        .unwrap_or(0) as u32;
    let mut m = base.clone();
    let edit = timed("fill: all connected triangles of one colour", "", || {
        fill(&mut m, &topo, seed, 5, &FillOptions::same_color())
    });
    println!(
        "|   -> {} triangles recoloured | | {} |",
        edit.changed_triangles(),
        info(&m)
    );
    timed("undo of that fill", &info(&m), || {
        edit.revert(&mut m).unwrap()
    });
    assert!(m == base);

    let top = [0.0, 0.0, radius];
    let mut m = base.clone();
    let edit = timed("brush dab r = 5 mm, coarse", "", || {
        brush(&mut m, &topo, &Brush::dab(top, 5.0, 6))
    });
    println!(
        "|   -> {} triangles recoloured | | {} |",
        edit.changed_triangles(),
        info(&m)
    );
    let mut m = base.clone();
    let edit = timed("brush dab r = 5 mm, fine rim", "", || {
        brush(&mut m, &topo, &Brush::dab(top, 5.0, 6).fine())
    });
    println!(
        "|   -> {} recoloured or split, {} new | | {} |",
        edit.changed_triangles(),
        m.triangles.len() - base.triangles.len(),
        info(&m)
    );
    let path: Vec<[f64; 3]> = (0..40)
        .map(|i| {
            let a = f64::from(i) * 0.02;
            [radius * a.sin(), 0.0, radius * a.cos()]
        })
        .collect();
    let mut m = base.clone();
    let seeds = vec![(0..base.triangles.len())
        .min_by(|a, b| base.corners(*b)[0][2].total_cmp(&base.corners(*a)[0][2]))
        .unwrap_or(0) as u32];
    timed(
        "brush stroke 40 points r = 3 mm, fine, on surface",
        "",
        || {
            brush(
                &mut m,
                &topo,
                &Brush::stroke(path, 3.0, 6).fine().on_surface(seeds),
            )
        },
    );
    println!(
        "|   -> {} new triangles | | {} |",
        m.triangles.len() - base.triangles.len(),
        info(&m)
    );

    let mut m = base.clone();
    let edit = timed("height band 20 %..35 % of the height, fine", "", || {
        height_band(&mut m, &HeightBand::relative(0.2, 0.35, 7))
    });
    println!(
        "|   -> {} new triangles | | {} |",
        m.triangles.len() - base.triangles.len(),
        info(&m)
    );
    timed("undo of that band", "", || edit.revert(&mut m).unwrap());
    assert!(m == base);

    let mut m = base.clone();
    let opts = SmoothOptions {
        band: Band::Mm(1.0),
        ..Default::default()
    };
    let (edit, report) = timed("smooth boundary, band 1 mm, 30 Taubin steps", "", || {
        smooth_boundaries(&mut m, &opts).unwrap()
    });
    let after = measure(&m);
    println!(
        "|   -> length {:.2} -> {:.2} mm (ideal {:.2}), jaggedness {:.1} -> {:.1} rad, max tooth {:.2} -> {:.3} rad | | {} |",
        before.boundary.length_mm,
        after.boundary.length_mm,
        2.0 * std::f64::consts::PI * radius,
        before.boundary.turning_rad,
        after.boundary.turning_rad,
        before.boundary.max_turning_rad,
        after.boundary.max_turning_rad,
        info(&m)
    );
    println!(
        "|   -> area colour 1 {:.4} -> {:.4} mm2, deviation max {:.5} mm, watertight {} -> {}, volume change {:.1e} | | |",
        before.area_by_color[&1],
        after.area_by_color[&1],
        report.max_deviation_mm,
        before.watertight,
        after.watertight,
        (after.signed_volume - before.signed_volume) / before.signed_volume
    );
    timed("undo of the smoothing", "", || edit.revert(&mut m).unwrap());
    assert!(m == base);

    let mut m = base.clone();
    let n = [0.3f64, 0.2, 1.0];
    // A point of the boundary: on the great circle at right angles to the normal.
    let p = {
        let l = (n[0] * n[0] + n[2] * n[2]).sqrt();
        [radius * n[2] / l, 0.0, -radius * n[0] / l]
    };
    let opts = SmoothOptions {
        band: Band::Mm(1.0),
        selection: Selection::Stroke {
            points: vec![p],
            radius_mm: 10.0,
        },
        ..Default::default()
    };
    let (edit, _) = timed("smooth boundary near a click (radius 10 mm)", "", || {
        smooth_boundaries(&mut m, &opts).unwrap()
    });
    println!(
        "|   -> {} triangles changed, {} new | | {} |",
        edit.changed_triangles(),
        m.triangles.len() - base.triangles.len(),
        info(&m)
    );
    println!("\npeak memory {:.0} MB", peak_rss_mb());
}
