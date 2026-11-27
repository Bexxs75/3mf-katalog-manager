//! Measurements for lay-flat and bed packing.
//! `cargo run --release --example bench -- [--threads N] [file.stl ...]`
//! Without files only the synthetic runs are made. STL reading here is a minimal
//! dev helper (binary + ASCII, vertices welded by exact coordinates).

use splitter_layout::testshapes::{cuboid, cylinder, l_prism};
use splitter_layout::*;
use splitter_mesh::Mesh;
use std::collections::HashMap;
use std::time::Instant;

fn read_stl(path: &str) -> std::io::Result<Mesh> {
    let data = std::fs::read(path)?;
    let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
    let binary_len = (data.len() >= 84)
        .then(|| u32::from_le_bytes([data[80], data[81], data[82], data[83]]) as usize);
    if binary_len.is_some_and(|n| 84 + n * 50 == data.len()) {
        let n = binary_len.unwrap_or(0);
        for i in 0..n {
            let o = 84 + i * 50 + 12;
            let f = |k: usize| {
                f32::from_le_bytes([
                    data[o + 4 * k],
                    data[o + 4 * k + 1],
                    data[o + 4 * k + 2],
                    data[o + 4 * k + 3],
                ])
            };
            tris.push([[f(0), f(1), f(2)], [f(3), f(4), f(5)], [f(6), f(7), f(8)]]);
        }
    } else {
        let text = String::from_utf8_lossy(&data);
        let mut cur: Vec<[f32; 3]> = Vec::new();
        for line in text.lines() {
            let mut it = line.split_whitespace();
            if it.next() == Some("vertex") {
                let v: Vec<f32> = it.filter_map(|s| s.parse().ok()).collect();
                if v.len() == 3 {
                    cur.push([v[0], v[1], v[2]]);
                }
                if cur.len() == 3 {
                    tris.push([cur[0], cur[1], cur[2]]);
                    cur.clear();
                }
            }
        }
    }
    let mut map: HashMap<[u32; 3], u32> = HashMap::new();
    let mut positions = Vec::new();
    let mut triangles = Vec::with_capacity(tris.len());
    for t in &tris {
        let mut idx = [0u32; 3];
        for (k, v) in t.iter().enumerate() {
            let key = v.map(f32::to_bits);
            idx[k] = *map.entry(key).or_insert_with(|| {
                positions.push([v[0] as f64, v[1] as f64, v[2] as f64]);
                (positions.len() - 1) as u32
            });
        }
        triangles.push(idx);
    }
    Ok(Mesh::new(positions, triangles))
}

/// Closed block `size` x `size` with a wavy top (n x n grid) and flat bottom: ~4 n² triangles.
fn wavy_block(n: usize, size: f64, h: f64) -> Mesh {
    let idx = |i: usize, j: usize, top: bool| {
        ((top as usize) * (n + 1) * (n + 1) + j * (n + 1) + i) as u32
    };
    let mut p = Vec::new();
    for top in [false, true] {
        for j in 0..=n {
            for i in 0..=n {
                let (x, y) = (i as f64 / n as f64 * size, j as f64 / n as f64 * size);
                let z = if top {
                    h * 0.75 + h * 0.25 * (x * 0.2).sin() * (y * 0.15).cos()
                } else {
                    0.0
                };
                p.push([x, y, z]);
            }
        }
    }
    let mut t = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let (a, b, c, d) = (
                idx(i, j, true),
                idx(i + 1, j, true),
                idx(i + 1, j + 1, true),
                idx(i, j + 1, true),
            );
            t.push([a, b, c]);
            t.push([a, c, d]);
            let (a, b, c, d) = (
                idx(i, j, false),
                idx(i + 1, j, false),
                idx(i + 1, j + 1, false),
                idx(i, j + 1, false),
            );
            t.push([a, c, b]);
            t.push([a, d, c]);
        }
    }
    // side walls
    let ring: Vec<(usize, usize)> = (0..n)
        .map(|i| (i, 0))
        .chain((0..n).map(|j| (n, j)))
        .chain((0..n).map(|i| (n - i, n)))
        .chain((0..n).map(|j| (0, n - j)))
        .collect();
    for k in 0..ring.len() {
        let (i0, j0) = ring[k];
        let (i1, j1) = ring[(k + 1) % ring.len()];
        t.push([idx(i0, j0, false), idx(i1, j1, false), idx(i1, j1, true)]);
        t.push([idx(i0, j0, false), idx(i1, j1, true), idx(i0, j0, true)]);
    }
    Mesh::new(p, t)
}

fn summary(r: &PackResult) -> String {
    let util: Vec<String> = r
        .plates
        .iter()
        .map(|p| format!("{:.1}%", p.utilization * 100.0))
        .collect();
    let unplaced: usize = r.unplaced.iter().map(|u| u.copies).sum();
    format!(
        "{} parts on {} plate(s) [{}], unplaced {}",
        r.placements.len(),
        r.plates.len(),
        util.join(" "),
        unplaced
    )
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut threads = 10;
    if let Some(i) = args.iter().position(|a| a == "--threads") {
        threads = args.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(10);
        args.drain(i..=(i + 1).min(args.len() - 1));
    }
    rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build_global()
        .ok();
    let bed = Bed::rect(256.0, 256.0, 256.0);
    println!("threads={threads} bed=256x256x256 spacing=2 margin=1 res=0.5");

    // Synthetic: many mixed parts.
    let mut meshes = Vec::new();
    let mut seed: u64 = 12345;
    let mut rnd = |lo: f64, hi: f64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        lo + (hi - lo) * ((seed >> 11) as f64 / (1u64 << 53) as f64)
    };
    for i in 0..60 {
        let m = match i % 3 {
            0 => cuboid([0.0; 3], [rnd(5.0, 50.0), rnd(5.0, 50.0), rnd(2.0, 40.0)]),
            1 => l_prism(
                rnd(12.0, 60.0),
                rnd(12.0, 60.0),
                rnd(3.0, 10.0),
                rnd(2.0, 20.0),
            ),
            _ => cylinder(rnd(3.0, 25.0), rnd(2.0, 30.0), 48),
        };
        meshes.push(m);
    }
    for (copies, step) in [(5usize, Some(90.0)), (5, Some(15.0)), (10, Some(90.0))] {
        let items: Vec<PackItem> = meshes
            .iter()
            .map(|m| PackItem {
                mesh: m,
                count: Count::Exact(copies),
            })
            .collect();
        let opts = PackOptions {
            rotation_step_deg: step,
            max_plates: 50,
            threads,
            ..PackOptions::default()
        };
        let t = Instant::now();
        let r = pack(&items, &bed, &opts).unwrap();
        println!(
            "synthetic {} parts (60 shapes x {copies}), rot {:?}: {:.3} s, {}",
            60 * copies,
            step,
            t.elapsed().as_secs_f64(),
            summary(&r)
        );
    }
    // Synthetic fill: cubes and L shapes.
    for (name, m) in [
        ("cube20", cuboid([0.0; 3], [20.0; 3])),
        ("L40x40x8", l_prism(40.0, 40.0, 8.0, 5.0)),
    ] {
        for (fpm, step) in [
            (FootprintMode::Exact, Some(90.0)),
            (FootprintMode::ConvexHull, Some(90.0)),
            (FootprintMode::Exact, None),
        ] {
            let items = [PackItem {
                mesh: &m,
                count: Count::Fill,
            }];
            let opts = PackOptions {
                rotation_step_deg: step,
                footprint: fpm,
                threads,
                ..PackOptions::default()
            };
            let t = Instant::now();
            let r = pack(&items, &bed, &opts).unwrap();
            println!(
                "fill {name} {fpm:?} rot {step:?}: {:.3} s, {}",
                t.elapsed().as_secs_f64(),
                summary(&r)
            );
        }
    }
    // 1M-triangle synthetic mesh.
    let big = wavy_block(707, 120.0, 80.0);
    println!("wavy block 707x707 grid: {} triangles", big.triangles.len());
    let t = Instant::now();
    let (best, _) = best_rest(&big, &RestOptions::default()).unwrap();
    println!(
        "  best_rest {:.3} s contact {:.0} mm²",
        t.elapsed().as_secs_f64(),
        best.contact_area
    );
    for step in [Some(90.0), Some(15.0)] {
        let items = [PackItem {
            mesh: &big,
            count: Count::Fill,
        }];
        let opts = PackOptions {
            rotation_step_deg: step,
            threads,
            ..PackOptions::default()
        };
        let t = Instant::now();
        let r = pack(&items, &bed, &opts).unwrap();
        println!(
            "  fill rot {step:?}: {:.3} s, {}",
            t.elapsed().as_secs_f64(),
            summary(&r)
        );
    }

    // Real meshes.
    let mut real = Vec::new();
    for path in &args {
        let t = Instant::now();
        let m = match read_stl(path) {
            Ok(m) => m,
            Err(e) => {
                println!("{path}: {e}");
                continue;
            }
        };
        let name = std::path::Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_default();
        let (lo, hi) = m.bounding_box().unwrap_or(([0.0; 3], [0.0; 3]));
        println!(
            "\n{name}: {} tris, size {:.1} x {:.1} x {:.1} mm, read {:.2} s",
            m.triangles.len(),
            hi[0] - lo[0],
            hi[1] - lo[1],
            hi[2] - lo[2],
            t.elapsed().as_secs_f64()
        );
        let t = Instant::now();
        match rest_candidates(&m, &RestOptions::default()) {
            Ok(c) => {
                println!(
                    "  rest_candidates {:.3} s, {} candidates",
                    t.elapsed().as_secs_f64(),
                    c.len()
                );
                for c in c.iter().take(3) {
                    println!(
                        "    n=({:.2},{:.2},{:.2}) contact {:.0} mm² overhang {:.0} mm² h {:.1} stable {} score {:.3}",
                        c.normal[0], c.normal[1], c.normal[2], c.contact_area, c.overhang_area, c.height, c.stable, c.score
                    );
                }
            }
            Err(e) => println!("  rest_candidates: {e}"),
        }
        // Fit into the bed first if it is too large, so the fill is meaningful.
        let fitted = if hi[0] - lo[0] > 250.0 || hi[1] - lo[1] > 250.0 || hi[2] - lo[2] > 250.0 {
            println!("  (scaled to fit 200 mm)");
            transform::scale(&m, Scale::FitInto([Length::Mm(200.0); 3]), Pivot::Origin)
                .unwrap()
                .mesh
        } else {
            m
        };
        for step in [Some(90.0), Some(15.0)] {
            let items = [PackItem {
                mesh: &fitted,
                count: Count::Fill,
            }];
            let opts = PackOptions {
                rotation_step_deg: step,
                threads,
                ..PackOptions::default()
            };
            let t = Instant::now();
            let r = pack(&items, &bed, &opts).unwrap();
            println!(
                "  fill rot {step:?}: {:.3} s, {}",
                t.elapsed().as_secs_f64(),
                summary(&r)
            );
        }
        if fitted.triangles.len() <= 10_000 {
            // Exact geometric check of a small real packing (quadratic, only for small meshes).
            let items = [PackItem {
                mesh: &fitted,
                count: Count::Exact(8),
            }];
            let opts = PackOptions {
                rotation_step_deg: Some(30.0),
                threads,
                ..PackOptions::default()
            };
            let r = pack(&items, &bed, &opts).unwrap();
            let t = Instant::now();
            let v = verify::verify_packing(&items, &bed, &opts, &r, 1e-6);
            println!(
                "  verify 8 copies: {} violations ({:.2} s)",
                v.len(),
                t.elapsed().as_secs_f64()
            );
        }
        real.push(fitted);
    }
    if !real.is_empty() {
        let items: Vec<PackItem> = real
            .iter()
            .map(|m| PackItem {
                mesh: m,
                count: Count::Exact(4),
            })
            .collect();
        let opts = PackOptions {
            rotation_step_deg: Some(45.0),
            max_plates: 20,
            threads,
            ..PackOptions::default()
        };
        let t = Instant::now();
        let r = pack(&items, &bed, &opts).unwrap();
        println!(
            "\nmixed real x4, rot 45: {:.3} s, {}",
            t.elapsed().as_secs_f64(),
            summary(&r)
        );
    }
}
