#[allow(dead_code)]
#[path = "bench.rs"]
mod bench;
use splitter_repair::*;
use std::collections::HashMap;
fn main() {
    let p = std::env::args().nth(1).unwrap();
    // reuse bench reader via include
    let m = bench::read_3mf(std::path::Path::new(&p))
        .unwrap()
        .into_iter()
        .map(|x| x.1)
        .max_by_key(|m| m.triangles.len())
        .unwrap();
    println!("tris {}", m.triangles.len());
    let res = repair(&m, &RepairOptions::default());
    println!(
        "after nm {} watertight {} parts {}",
        res.after.nonmanifold_edges.count,
        res.after.watertight,
        res.after.parts.len()
    );
    let out = &res.mesh;
    let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (t, tr) in out.triangles.iter().enumerate() {
        for i in 0..3 {
            let (a, b) = (tr[i], tr[(i + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(t);
        }
    }
    for ((a, b), ts) in edges.iter().filter(|(_, v)| v.len() > 2) {
        println!(
            "edge {a}-{b} {:?} {:?} uses {}",
            out.positions[*a as usize],
            out.positions[*b as usize],
            ts.len()
        );
        for &t in ts {
            println!(
                "   t{t} {:?} attr {}",
                out.triangles[t].map(|v| out.positions[v as usize]),
                out.attr(t)
            );
        }
    }
}
