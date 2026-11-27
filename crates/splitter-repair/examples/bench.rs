//! Measurements: `bench large` (1M-triangle reference) or `bench files <dir|file>...`
//! (3MF/STL corpus: check → repair → voxel fallback, per object).
//! Threads: RAYON_NUM_THREADS. Prints one line per object and a summary.

use splitter_repair::*;
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Instant;

fn peak_rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmHWM:"))
                .map(|l| l.to_string())
        })
        .and_then(|l| {
            l.split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<f64>().ok())
        })
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

fn rss_mb() -> f64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with("VmRSS:"))
                .map(|l| l.to_string())
        })
        .and_then(|l| {
            l.split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<f64>().ok())
        })
        .map(|kb| kb / 1024.0)
        .unwrap_or(0.0)
}

/// Minimal 3MF mesh reader: every `<mesh>` of every `.model` part becomes one object.
/// Triangle attribute: Bambu/Orca `paint_color` (mapped to 1.., 0 = unpainted) or `p1`.
pub fn read_3mf(path: &Path) -> Result<Vec<(String, Mesh)>, String> {
    use quick_xml::events::Event;
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let names: Vec<String> = zip
        .file_names()
        .filter(|n| n.ends_with(".model"))
        .map(|s| s.to_string())
        .collect();
    for name in names {
        let mut xml = String::new();
        zip.by_name(&name)
            .map_err(|e| e.to_string())?
            .read_to_string(&mut xml)
            .map_err(|e| e.to_string())?;
        let mut rd = quick_xml::Reader::from_str(&xml);
        let mut cur: Option<Mesh> = None;
        let mut obj_id = String::new();
        let mut paint: HashMap<String, u32> = HashMap::new();
        loop {
            match rd.read_event() {
                Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                    let tag = e.local_name();
                    let get = |k: &[u8]| {
                        e.attributes()
                            .flatten()
                            .find(|a| a.key.local_name().as_ref() == k)
                            .map(|a| String::from_utf8_lossy(&a.value).to_string())
                    };
                    match tag.as_ref() {
                        b"object" => obj_id = get(b"id").unwrap_or_default(),
                        b"mesh" => cur = Some(Mesh::default()),
                        b"vertex" => {
                            if let Some(m) = cur.as_mut() {
                                let c = |k: &[u8]| {
                                    get(k).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0)
                                };
                                m.positions.push([c(b"x"), c(b"y"), c(b"z")]);
                            }
                        }
                        b"triangle" => {
                            if let Some(m) = cur.as_mut() {
                                let c = |k: &[u8]| {
                                    get(k).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0)
                                };
                                m.triangles.push([c(b"v1"), c(b"v2"), c(b"v3")]);
                                let a = if let Some(p) =
                                    get(b"paint_color").filter(|s| !s.is_empty())
                                {
                                    let n = paint.len() as u32 + 1;
                                    *paint.entry(p).or_insert(n)
                                } else {
                                    get(b"p1")
                                        .and_then(|v| v.parse::<u32>().ok())
                                        .map(|v| v + 1)
                                        .unwrap_or(0)
                                };
                                m.tri_attr.push(a);
                            }
                        }
                        _ => {}
                    }
                }
                Ok(Event::End(e)) => {
                    if e.local_name().as_ref() == b"mesh" {
                        if let Some(mut m) = cur.take() {
                            if m.tri_attr.iter().all(|&a| a == 0) {
                                m.tri_attr.clear();
                            }
                            let n = m.positions.len() as u32;
                            if !m.triangles.is_empty()
                                && m.triangles.iter().all(|t| t.iter().all(|&v| v < n))
                            {
                                out.push((format!("{name}#{obj_id}"), m));
                            }
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(e) => return Err(e.to_string()),
                _ => {}
            }
        }
    }
    Ok(out)
}

fn read_stl(path: &Path) -> Result<Vec<(String, Mesh)>, String> {
    let m =
        splitter_mesh::io::read_stl_file(path, &Default::default()).map_err(|e| e.to_string())?;
    Ok(vec![("stl".into(), m)])
}

fn collect(paths: &[String]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    for p in paths {
        let p = PathBuf::from(p);
        if p.is_dir() {
            let mut entries: Vec<PathBuf> = std::fs::read_dir(&p)
                .unwrap()
                .flatten()
                .map(|e| e.path())
                .collect();
            entries.sort();
            for e in entries {
                let ext = e
                    .extension()
                    .and_then(|x| x.to_str())
                    .unwrap_or("")
                    .to_lowercase();
                if ext == "3mf" || ext == "stl" {
                    v.push(e);
                }
            }
        } else {
            v.push(p);
        }
    }
    v
}

fn files(paths: &[String]) {
    let co = CheckOptions {
        max_positions: 0,
        ..Default::default()
    };
    let ro = RepairOptions {
        check: co.clone(),
        ..Default::default()
    };
    let (mut objs, mut tris, mut wt_before, mut wt_after, mut wt_voxel, mut failed_read) =
        (0, 0usize, 0, 0, 0, 0);
    let mut risky = 0;
    let mut vol_dev: Vec<f64> = Vec::new();
    let mut t_check = 0.0;
    let mut t_repair = 0.0;
    let mut simp_h: Vec<f64> = Vec::new();
    println!("file\tobject\ttris\twatertight_before\tholes\tnonmanifold_e\tflipped\tparts\tself_x\twatertight_after\tvol_change_%\tvoxel_watertight\tcheck_s\trepair_s");
    for f in collect(paths) {
        let ext = f
            .extension()
            .and_then(|x| x.to_str())
            .unwrap_or("")
            .to_lowercase();
        let meshes = if ext == "stl" {
            read_stl(&f)
        } else {
            read_3mf(&f)
        };
        let meshes = match meshes {
            Ok(m) => m,
            Err(e) => {
                failed_read += 1;
                eprintln!("read error {}: {e}", f.display());
                continue;
            }
        };
        for (name, m) in meshes {
            objs += 1;
            tris += m.triangles.len();
            let t0 = Instant::now();
            let before = check(&m, &co);
            let tc = t0.elapsed().as_secs_f64();
            let t0 = Instant::now();
            let res = repair(&m, &ro);
            let tr = t0.elapsed().as_secs_f64();
            t_check += tc;
            t_repair += tr;
            if before.watertight {
                wt_before += 1;
            }
            if res.after.watertight {
                wt_after += 1;
            }
            if res.assessment.risky {
                risky += 1;
            }
            if before.watertight {
                vol_dev.push(res.assessment.volume_change_percent.abs());
            }
            let mut vox = String::from("-");
            if !res.after.watertight {
                match voxel_remesh(
                    &res.mesh,
                    &VoxelOptions {
                        resolution: 128,
                        ..Default::default()
                    },
                ) {
                    Ok(v) => {
                        let ok = check(
                            &v.mesh,
                            &CheckOptions {
                                weld_tolerance: -1.0,
                                self_intersections: false,
                                ..co.clone()
                            },
                        )
                        .watertight;
                        if ok {
                            wt_voxel += 1;
                        }
                        vox = ok.to_string();
                    }
                    Err(e) => vox = format!("err:{e}"),
                }
            } else if res.mesh.triangles.len() >= 2000 {
                let s = simplify(
                    &res.mesh,
                    &SimplifyOptions {
                        keep_ratio: 0.5,
                        ..Default::default()
                    },
                );
                if let (Some(h), Some((lo, hi))) = (s.report.hausdorff, res.mesh.bounding_box()) {
                    let diag = ((hi[0] - lo[0]).powi(2)
                        + (hi[1] - lo[1]).powi(2)
                        + (hi[2] - lo[2]).powi(2))
                    .sqrt();
                    simp_h.push(h / diag * 100.0);
                }
            }
            println!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:.4}\t{}\t{:.3}\t{:.3}",
                f.file_name().unwrap().to_string_lossy(),
                name,
                m.triangles.len(),
                before.watertight,
                before.hole_count(),
                before.nonmanifold_edges.count,
                before.flipped_faces.count,
                before.parts.len(),
                before
                    .self_intersections
                    .as_ref()
                    .map(|s| s.count)
                    .unwrap_or(0),
                res.after.watertight,
                res.assessment.volume_change_percent,
                vox,
                tc,
                tr
            );
        }
    }
    vol_dev.sort_by(f64::total_cmp);
    simp_h.sort_by(f64::total_cmp);
    let q = |v: &Vec<f64>, p: f64| {
        if v.is_empty() {
            f64::NAN
        } else {
            v[((v.len() - 1) as f64 * p) as usize]
        }
    };
    let broken = objs - wt_before;
    let rescued = wt_after - wt_before;
    println!("\nSUMMARY objects={objs} triangles={tris} read_errors={failed_read}");
    println!("watertight before={wt_before} after_repair={wt_after} broken={broken} rescued_by_repair={rescued} ({:.1} % of broken) still_broken={} rescued_by_voxel={wt_voxel}",
        if broken > 0 { rescued as f64 / broken as f64 * 100.0 } else { 0.0 }, objs - wt_after);
    println!("risky_assessments={risky}");
    println!(
        "volume change on already watertight objects (%): median={:.2e} p95={:.2e} max={:.2e}",
        q(&vol_dev, 0.5),
        q(&vol_dev, 0.95),
        q(&vol_dev, 1.0)
    );
    println!(
        "simplify 50% hausdorff (% of bbox diagonal): n={} median={:.4} p95={:.4} max={:.4}",
        simp_h.len(),
        q(&simp_h, 0.5),
        q(&simp_h, 0.95),
        q(&simp_h, 1.0)
    );
    println!(
        "time check={t_check:.1}s repair={t_repair:.1}s peak_rss={:.0}MB",
        peak_rss_mb()
    );
}

fn large() {
    let threads = rayon::current_num_threads();
    let t0 = Instant::now();
    let m = splitter_testkit::large::large_torus_1m_painted();
    println!(
        "threads={threads} model=torus_1m_painted tris={} gen={:.2}s rss={:.0}MB",
        m.triangles.len(),
        t0.elapsed().as_secs_f64(),
        rss_mb()
    );
    let v0 = m.signed_volume();

    let t0 = Instant::now();
    let r = check(&m, &CheckOptions::default());
    println!(
        "check: {:.2}s watertight={} self_x={:?} rss={:.0}MB",
        t0.elapsed().as_secs_f64(),
        r.watertight,
        r.self_intersections.map(|s| s.count),
        rss_mb()
    );

    // Damage: 2000 removed triangles (independent), 5000 flipped, STL-like soup.
    let mut d = m.clone();
    let mut used = vec![false; d.positions.len()];
    let mut gone = vec![false; d.triangles.len()];
    let mut n = 0;
    let mut t = 7usize;
    while n < 2000 {
        t = (t * 2_654_435_761 + 12345) % d.triangles.len();
        if d.triangles[t].iter().all(|&v| !used[v as usize]) {
            d.triangles[t].iter().for_each(|&v| used[v as usize] = true);
            gone[t] = true;
            n += 1;
        }
    }
    let keep: Vec<usize> = (0..d.triangles.len()).filter(|&i| !gone[i]).collect();
    d.triangles = keep.iter().map(|&i| d.triangles[i]).collect();
    d.tri_attr = keep.iter().map(|&i| d.tri_attr[i]).collect();
    for k in 0..5000 {
        let i = (k * 7919) % d.triangles.len();
        d.triangles[i].swap(1, 2);
    }
    let soup = splitter_testkit::broken::triangle_soup(&d);
    drop_mesh(d);
    let t0 = Instant::now();
    let res = repair(
        &soup,
        &RepairOptions {
            check: CheckOptions {
                self_intersections: false,
                ..Default::default()
            },
            ..Default::default()
        },
    );
    println!(
        "repair (soup, 2000 holes, 5000 flips): {:.2}s watertight_after={} holes_filled={} volume_dev={:.2e}% tris={} rss={:.0}MB",
        t0.elapsed().as_secs_f64(),
        res.after.watertight,
        res.assessment.holes_filled,
        (res.mesh.signed_volume() - v0) / v0 * 100.0,
        res.mesh.triangles.len(),
        rss_mb()
    );
    for st in &res.steps {
        println!("    step {}: {} ({})", st.name, st.changed, st.note);
    }
    drop(res);

    for ratio in [0.5, 0.1, 0.02] {
        let t0 = Instant::now();
        let s = simplify(
            &m,
            &SimplifyOptions {
                keep_ratio: ratio,
                measure: false,
                ..Default::default()
            },
        );
        let ts = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let (hd, mean) = deviation(&m, &s.mesh);
        let w = check(
            &s.mesh,
            &CheckOptions {
                weld_tolerance: -1.0,
                self_intersections: false,
                max_positions: 0,
                ..Default::default()
            },
        );
        println!(
            "simplify keep={ratio}: {ts:.2}s (+{:.2}s measure) tris={} hausdorff={hd:.4}mm mean={mean:.5}mm vol_dev={:.3}% watertight={} colours={:?} rss={:.0}MB",
            t1.elapsed().as_secs_f64(),
            s.mesh.triangles.len(),
            (s.mesh.signed_volume() - v0) / v0 * 100.0,
            w.watertight,
            {
                let mut c: Vec<u32> = s.mesh.tri_attr.clone();
                c.sort_unstable();
                c.dedup();
                c
            },
            rss_mb()
        );
    }
    let d1 = splitter_testkit::large::large_torus_1m_painted();
    let det = simplify(
        &d1,
        &SimplifyOptions {
            keep_ratio: 0.1,
            measure: false,
            ..Default::default()
        },
    )
    .mesh
        == simplify(
            &m,
            &SimplifyOptions {
                keep_ratio: 0.1,
                measure: false,
                ..Default::default()
            },
        )
        .mesh;
    println!("simplify deterministic (two runs equal): {det}");

    for res_ in [256usize, 512] {
        let t0 = Instant::now();
        let v = voxel_remesh(
            &m,
            &VoxelOptions {
                resolution: res_,
                ..Default::default()
            },
        )
        .unwrap();
        let tv = t0.elapsed().as_secs_f64();
        let w = check(
            &v.mesh,
            &CheckOptions {
                weld_tolerance: -1.0,
                self_intersections: false,
                max_positions: 0,
                ..Default::default()
            },
        );
        let (hd, mean) = deviation(&m, &v.mesh);
        println!(
            "voxel res={res_}: {tv:.2}s h={:.3}mm grid={:?} grid_mem={:.0}MB tris={} watertight={} vol_dev={:.3}% hausdorff={hd:.3} mean={mean:.4} reverted={} peak_rss={:.0}MB",
            v.report.voxel_size,
            v.report.grid,
            v.report.memory_mb,
            v.mesh.triangles.len(),
            w.watertight,
            (v.mesh.signed_volume() - v0) / v0 * 100.0,
            v.report.projections_reverted,
            peak_rss_mb()
        );
    }
    println!("peak_rss={:.0}MB", peak_rss_mb());
}

fn drop_mesh(_m: Mesh) {}

/// Prints the repair log and the remaining problems for each object of the given files.
fn explain(paths: &[String]) {
    for f in collect(paths) {
        for (name, m) in read_3mf(&f).unwrap_or_default() {
            let res = repair(&m, &RepairOptions::default());
            if res.before.watertight && res.after.watertight {
                continue;
            }
            println!("== {} {name} tris={}", f.display(), m.triangles.len());
            for st in &res.steps {
                println!("  {}: {} ({})", st.name, st.changed, st.note);
            }
            let a = &res.after;
            println!(
                "  after: watertight={} open_edges={} holes={} nm_edges={} nm_vertices={} conflicts={} non_orientable={} degenerate={} parts={}",
                a.watertight, a.open_edges.count, a.holes.len(), a.nonmanifold_edges.count, a.nonmanifold_vertices.count,
                a.orientation_conflicts.count, a.non_orientable, a.degenerate.count, a.parts.len()
            );
            for h in a.holes.iter().take(5) {
                println!(
                    "    hole edges={} closed={} len={:.2} at {:?}",
                    h.edges, h.closed, h.length, h.center
                );
            }
            println!("  assessment: {:?}", res.assessment);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("large") => large(),
        Some("files") => files(&args[1..]),
        Some("explain") => explain(&args[1..]),
        _ => eprintln!("usage: bench large | bench files <dir|file>..."),
    }
}
