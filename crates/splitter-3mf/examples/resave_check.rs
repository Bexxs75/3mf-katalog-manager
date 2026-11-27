//! Compares a file written by this crate with the same project after a slicer loaded and saved
//! it again: `cargo run --release --example resave_check -- <written folder> <resaved folder>`.
//! Files are paired by name. Compared per instance: name, plate, filament, triangle count,
//! filament per triangle (histogram), world bounding box, and the recorded original position
//! of every split part (splitter entry in the written file, assembly view in the resaved one).

use splitter_3mf::{read_part_origins, Document, Limits};
use std::collections::BTreeMap;
use std::path::Path;

type Row = (
    String,
    Option<u32>,
    Option<u32>,
    usize,
    BTreeMap<u32, usize>,
    [i64; 6],
);

fn rows(doc: &Document) -> Result<Vec<Row>, String> {
    let mut out = Vec::new();
    for b in doc.build_objects().map_err(|e| e.to_string())? {
        let o = doc.resolve_object(b.object_id).map_err(|e| e.to_string())?;
        let mut hist = BTreeMap::new();
        for i in 0..o.mesh.triangles.len() {
            *hist.entry(o.mesh.attr(i)).or_insert(0usize) += 1;
        }
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &o.mesh.positions {
            let w = b.transform.apply(*p);
            for k in 0..3 {
                lo[k] = lo[k].min(w[k]);
                hi[k] = hi[k].max(w[k]);
            }
        }
        // 0.01 mm: the slicer stores single precision.
        let q = |v: f64| (v * 100.0).round() as i64;
        out.push((
            b.name.unwrap_or_default(),
            b.plate,
            b.extruder,
            o.mesh.triangles.len(),
            hist,
            [q(lo[0]), q(lo[1]), q(lo[2]), q(hi[0]), q(hi[1]), q(hi[2])],
        ));
    }
    out.sort();
    Ok(out)
}

fn origins(doc: &Document) -> Result<BTreeMap<String, Vec<[i64; 12]>>, String> {
    let mut map: BTreeMap<String, Vec<[i64; 12]>> = BTreeMap::new();
    if let Some((_, list)) = read_part_origins(doc).map_err(|e| e.to_string())? {
        for o in list {
            let mut t = [0i64; 12];
            for (k, v) in o.origin_transform.0.iter().enumerate() {
                t[k] = (v * 1000.0).round() as i64;
            }
            map.entry(o.name.unwrap_or_default()).or_default().push(t);
        }
    }
    for v in map.values_mut() {
        v.sort();
    }
    Ok(map)
}

fn check(a: &Path, b: &Path) -> Result<Vec<String>, String> {
    let read = |p: &Path| {
        std::fs::read(p)
            .map_err(|e| e.to_string())
            .and_then(|x| Document::read_with(&x, &Limits::default()).map_err(|e| e.to_string()))
    };
    let (da, db) = (read(a)?, read(b)?);
    let mut diff = Vec::new();
    let (ra, rb) = (rows(&da)?, rows(&db)?);
    if ra.len() != rb.len() {
        diff.push(format!("instances {} -> {}", ra.len(), rb.len()));
    }
    for (x, y) in ra.iter().zip(&rb) {
        if (&x.0, x.1, x.2, x.3) != (&y.0, y.1, y.2, y.3) {
            diff.push(format!(
                "instance {:?} -> {:?}",
                (&x.0, x.1, x.2, x.3),
                (&y.0, y.1, y.2, y.3)
            ));
        } else if x.4 != y.4 {
            diff.push(format!(
                "{}: filament per triangle {:?} -> {:?}",
                x.0, x.4, y.4
            ));
        } else if x.5.iter().zip(&y.5).any(|(p, q)| (p - q).abs() > 2) {
            diff.push(format!("{}: position {:?} -> {:?}", x.0, x.5, y.5));
        }
    }
    let (oa, ob) = (origins(&da)?, origins(&db)?);
    for (name, ta) in &oa {
        match ob.get(name) {
            None => diff.push(format!("{name}: original position lost")),
            Some(tb) => {
                let same = ta.len() == tb.len()
                    && ta
                        .iter()
                        .zip(tb)
                        .all(|(p, q)| p.iter().zip(q).all(|(u, v)| (u - v).abs() <= 2));
                if !same {
                    diff.push(format!("{name}: original position {ta:?} -> {tb:?}"));
                }
            }
        }
    }
    Ok(diff)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (written, resaved) = (Path::new(&args[0]), Path::new(&args[1]));
    let mut names: Vec<_> = std::fs::read_dir(resaved)
        .expect("resaved folder")
        .flatten()
        .map(|e| e.file_name())
        .collect();
    names.sort();
    let (mut ok, mut bad) = (0, 0);
    for n in names {
        match check(&written.join(&n), &resaved.join(&n)) {
            Ok(d) if d.is_empty() => ok += 1,
            Ok(d) => {
                bad += 1;
                println!(
                    "DIFF\t{}\t{}",
                    n.to_string_lossy(),
                    d.join(" | ").chars().take(600).collect::<String>()
                );
            }
            Err(e) => {
                bad += 1;
                println!("ERROR\t{}\t{e}", n.to_string_lossy());
            }
        }
    }
    println!("same after saving in the slicer: {ok} of {}", ok + bad);
}
