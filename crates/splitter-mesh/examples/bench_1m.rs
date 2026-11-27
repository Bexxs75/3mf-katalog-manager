//! Timing / memory benchmark with 1 000 000 triangles.
//!
//! `cargo run --release --example bench_1m -- [phase] [workdir]`
//! phase: `all` (default) or one of the phase names printed below (run separately under
//! `/usr/bin/time -v` to get the peak memory of a single phase).

use std::path::PathBuf;
use std::time::Instant;

use splitter_mesh::io::{
    read_obj_file, read_stl_file, write_obj_file, write_stl_file, ReadOptions, StlFormat,
};
use splitter_mesh::*;
use splitter_testkit::broken::{jittered_soup, triangle_soup};
use splitter_testkit::large::large_torus_1m_painted;

fn rss_mb() -> (f64, f64) {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let get = |k: &str| {
        s.lines()
            .find(|l| l.starts_with(k))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0)
            / 1024.0
    };
    (get("VmRSS:"), get("VmHWM:"))
}

fn timed<T>(name: &str, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let r = f();
    let (rss, hwm) = rss_mb();
    println!(
        "{name:<28} {:>9.1} ms   rss {rss:>7.1} MB   peak {hwm:>7.1} MB",
        t.elapsed().as_secs_f64() * 1e3
    );
    r
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let phase = args.get(1).map(String::as_str).unwrap_or("all");
    let dir = PathBuf::from(args.get(2).map(String::as_str).unwrap_or("/tmp"));
    let run = |p: &str| phase == "all" || phase == p;

    let m = timed("generate torus 1M", large_torus_1m_painted);
    println!(
        "  vertices {}  triangles {}",
        m.positions.len(),
        m.triangles.len()
    );
    if run("weld_exact") {
        let soup = triangle_soup(&m);
        let w = timed("weld exact (soup 3M verts)", || weld_vertices(&soup, 0.0));
        assert_eq!(w.positions.len(), m.positions.len());
    }
    if run("weld_tol") {
        let soup = jittered_soup(&m, 1e-5, 1);
        let w = timed("weld tol 1e-4 (jittered soup)", || {
            weld_vertices(&soup, 1e-4)
        });
        assert_eq!(w.positions.len(), m.positions.len());
    }
    if run("topology") {
        let t = timed("Topology::build", || Topology::build(&m));
        timed("components", || t.components());
        timed("singular_vertices", || t.singular_vertices());
    }
    if run("analyze") {
        let r = timed("analyze (MeshReport)", || analyze(&m));
        assert!(r.is_clean());
    }
    if run("orient") {
        let mut c = m.clone();
        for i in (0..c.triangles.len()).step_by(7) {
            c.triangles[i].swap(1, 2);
        }
        let r = timed("orient_outward (1/7 flipped)", || orient_outward(&mut c));
        assert_eq!(r.flipped, m.triangles.len().div_ceil(7));
    }
    if run("mass") {
        timed("mass_properties", || mass_properties(&m));
    }
    if run("split") {
        let parts = timed("split_by_attr", || split_by_attr(&m));
        assert_eq!(parts.len(), 2);
    }
    if run("stl_bin") {
        let p = dir.join("bench_1m.stl");
        timed("write STL binary", || {
            write_stl_file(&p, &m, StlFormat::Binary).unwrap()
        });
        let r = timed("read STL binary (+merge)", || {
            read_stl_file(&p, &ReadOptions::default()).unwrap()
        });
        assert_eq!(r.triangles.len(), m.triangles.len());
        let _ = std::fs::remove_file(&p);
    }
    if run("stl_ascii") {
        let p = dir.join("bench_1m_ascii.stl");
        timed("write STL ASCII", || {
            write_stl_file(&p, &m, StlFormat::Ascii).unwrap()
        });
        let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        println!("  ASCII size {:.0} MB", size as f64 / 1e6);
        let r = timed("read STL ASCII (+merge)", || {
            read_stl_file(&p, &ReadOptions::default()).unwrap()
        });
        assert_eq!(r.triangles.len(), m.triangles.len());
        let _ = std::fs::remove_file(&p);
    }
    if run("obj") {
        let p = dir.join("bench_1m.obj");
        timed("write OBJ", || write_obj_file(&p, &m).unwrap());
        let r = timed("read OBJ", || {
            read_obj_file(&p, &ReadOptions::default()).unwrap()
        });
        assert_eq!(r.mesh, m);
        let _ = std::fs::remove_file(&p);
    }
}
