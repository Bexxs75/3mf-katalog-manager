//! One line per file: what this crate reads from it. For comparing with a slicer's own view.
//! `cargo run --release --example summary -- <file or folder>...`
//! Output (tab separated): status, objects, triangles of all objects, plates, structure, file.

use splitter_3mf::{Document, Limits};
use std::path::{Path, PathBuf};

fn walk(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        if let Ok(rd) = std::fs::read_dir(p) {
            for e in rd.flatten() {
                walk(&e.path(), out);
            }
        }
    } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("3mf")) {
        out.push(p.to_owned());
    }
}

fn main() {
    let mut files = Vec::new();
    for a in std::env::args().skip(1) {
        walk(Path::new(&a), &mut files);
    }
    files.sort();
    for f in files {
        let line = std::fs::read(&f)
            .map_err(|e| e.to_string())
            .and_then(|b| Document::read_with(&b, &Limits::default()).map_err(|e| e.to_string()))
            .and_then(|doc| {
                let builds = doc.build_objects().map_err(|e| e.to_string())?;
                let mut ids: Vec<u32> = builds.iter().map(|b| b.object_id).collect();
                ids.sort_unstable();
                ids.dedup();
                let mut tris = 0u64;
                for id in &ids {
                    let o = doc.resolve_object(*id).map_err(|e| e.to_string())?;
                    tris += o.mesh.triangles.len() as u64;
                }
                let plates = doc
                    .model_settings()
                    .map_err(|e| e.to_string())?
                    .map_or(0, |s| s.plates.len());
                // With SUMMARY_DETAIL=1: every instance as name|plate|filament|triangles, sorted, and
                // whether recorded part origins are found (and where).
                let mut detail = String::new();
                if std::env::var_os("SUMMARY_DETAIL").is_some() {
                    let mut rows: Vec<String> = Vec::new();
                    for b in &builds {
                        let o = doc.resolve_object(b.object_id).map_err(|e| e.to_string())?;
                        rows.push(format!(
                            "{}|{:?}|{:?}|{}",
                            b.name.clone().unwrap_or_default(),
                            b.plate,
                            b.extruder,
                            o.mesh.triangles.len()
                        ));
                    }
                    rows.sort();
                    let origins = splitter_3mf::read_part_origins(&doc)
                        .map_err(|e| e.to_string())?
                        .map(|(s, o)| format!("{s:?}:{}", o.len()));
                    detail = format!("\t{}\torigins={origins:?}", rows.join(" ; "));
                }
                Ok(format!(
                    "OK\t{}\t{tris}\t{plates}\t{:?}{detail}",
                    ids.len(),
                    doc.structure()
                ))
            });
        match line {
            Ok(l) => println!("{l}\t{}", f.display()),
            Err(e) => println!("ERROR\t0\t0\t0\t{e}\t{}", f.display()),
        }
    }
}
