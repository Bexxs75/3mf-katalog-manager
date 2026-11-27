//! Minimal sidecar-like program, used to measure the binary size:
//! `cut_stl in.stl nx ny nz d out_below.stl out_above.stl`.

use splitter_kernel::{Plane, Splitter};
use splitter_mesh::io::{read_stl_file, write_stl_file, ReadOptions, StlFormat};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() != 8 {
        eprintln!("usage: cut_stl in.stl nx ny nz d below.stl above.stl");
        std::process::exit(2);
    }
    let f = |i: usize| a[i].parse::<f64>().expect("number");
    let mesh = read_stl_file(&a[1], &ReadOptions::default()).expect("read");
    let plane = Plane::new([f(2), f(3), f(4)], f(5)).expect("plane");
    let o = Splitter::default().split(&mesh, &plane).expect("split");
    write_stl_file(&a[6], &o.split.below.mesh, StlFormat::Binary).expect("write");
    write_stl_file(&a[7], &o.split.above.mesh, StlFormat::Binary).expect("write");
    println!(
        "{:?} faces={} warnings={:?}",
        o.kernel,
        o.split.faces.len(),
        o.warnings
    );
}
