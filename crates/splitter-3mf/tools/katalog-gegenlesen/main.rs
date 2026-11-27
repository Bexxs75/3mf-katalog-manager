//! Cross-check: files written by `splitter-3mf` are read with the catalogue's own 3MF parser
//! (`katalog-core`) and compared with what that parser reads from the original.
//!
//! usage: katalog-gegenlesen <folder with originals> <folder with written files>
//!
//! Written files are named `<original path, "/" as "__", without .3mf>__<kind>.3mf` with kind
//! `regenerated` (everything rewritten, nothing changed), `keep` (one object split in place) or
//! `colour-plates` (one object split, one plate per colour). Built by `katalog-gegenlesen.sh`.

use katalog_core::threemf::{extract_render_meshes_from_path, parse_3mf_file};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq)]
struct View {
    object_count: usize,
    plate_count: Option<u32>,
    triangles: u64,
    meshes: usize,
    volume_mm3: Option<i64>,
    dims_um: Option<[i64; 3]>,
    names: Vec<String>,
    plates: Vec<Option<u32>>,
    materials: usize,
}

fn view(path: &Path) -> Result<View, String> {
    let doc = parse_3mf_file(path).map_err(|e| format!("parse: {e}"))?;
    let meshes = extract_render_meshes_from_path(path).map_err(|e| format!("meshes: {e}"))?;
    let mut names: Vec<String> = meshes.iter().map(|m| m.object_name.clone().unwrap_or_default()).collect();
    names.sort();
    let mut plates: Vec<Option<u32>> = meshes.iter().map(|m| m.plate).collect();
    plates.sort();
    Ok(View {
        object_count: doc.object_count,
        plate_count: doc.plate_count,
        triangles: meshes.iter().map(|m| m.indices.len() as u64).sum(),
        meshes: meshes.len(),
        volume_mm3: doc.volume_cm3.map(|v| (v * 1000.0).round() as i64),
        dims_um: doc.dimensions_mm.map(|d| [(d[0] * 1000.0).round() as i64, (d[1] * 1000.0).round() as i64, (d[2] * 1000.0).round() as i64]),
        names,
        plates,
        materials: doc.materials.len(),
    })
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("3mf")) {
            out.push(p);
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        eprintln!("usage: katalog-gegenlesen <originals> <written files>");
        std::process::exit(2);
    }
    let (orig_dir, out_dir) = (PathBuf::from(&args[0]), PathBuf::from(&args[1]));
    let mut originals = Vec::new();
    walk(&orig_dir, &mut originals);
    let by_key: BTreeMap<String, PathBuf> = originals
        .into_iter()
        .map(|p| {
            let rel = p.strip_prefix(&orig_dir).unwrap_or(&p).display().to_string();
            (rel.replace(['/', '\\'], "__").trim_end_matches(".3mf").to_owned(), p)
        })
        .collect();
    let mut written = Vec::new();
    walk(&out_dir, &mut written);
    written.sort();
    let mut tally: BTreeMap<String, usize> = BTreeMap::new();
    let mut cache: BTreeMap<String, Result<View, String>> = BTreeMap::new();
    for w in &written {
        let stem = w.file_stem().unwrap_or_default().to_string_lossy().to_string();
        let Some((key, kind)) = stem.rsplit_once("__") else { continue };
        let Some(orig) = by_key.get(key) else {
            *tally.entry(format!("{kind}: no original found")).or_default() += 1;
            continue;
        };
        let a = cache.entry(key.to_owned()).or_insert_with(|| view(orig)).clone();
        let b = view(w);
        let verdict = match (&a, &b) {
            (Err(ea), Err(eb)) => format!("both unreadable for the catalogue ({ea} / {eb})"),
            (Err(e), Ok(_)) => format!("original unreadable for the catalogue ({e}), written file readable"),
            (Ok(_), Err(e)) => {
                println!("FAIL\t{kind}\t{}\t{e}", w.display());
                "FAIL: written file unreadable for the catalogue".to_owned()
            }
            (Ok(a), Ok(b)) => {
                let mut diff = Vec::new();
                if a.triangles != b.triangles {
                    diff.push(format!("triangles {} -> {}", a.triangles, b.triangles));
                }
                // Volume: same triangles, so equal up to the rounding of the sum.
                match (a.volume_mm3, b.volume_mm3) {
                    (Some(x), Some(y)) if (x - y).abs() <= 1 + x.abs() / 100_000 => {}
                    (None, None) => {}
                    (x, y) => diff.push(format!("volume {x:?} -> {y:?}")),
                }
                if kind == "regenerated" {
                    if (a.object_count, a.plate_count, a.meshes, &a.names, &a.plates, a.dims_um, a.materials) != (b.object_count, b.plate_count, b.meshes, &b.names, &b.plates, b.dims_um, b.materials) {
                        diff.push(format!("view {:?} -> {:?}", (a.object_count, a.plate_count, a.meshes, a.dims_um, a.materials), (b.object_count, b.plate_count, b.meshes, b.dims_um, b.materials)));
                    }
                } else {
                    if kind == "keep" && a.dims_um != b.dims_um {
                        diff.push(format!("dimensions {:?} -> {:?}", a.dims_um, b.dims_um));
                    }
                    if kind == "keep" && a.plate_count != b.plate_count {
                        diff.push(format!("plates {:?} -> {:?}", a.plate_count, b.plate_count));
                    }
                    if b.object_count <= a.object_count.saturating_sub(1) {
                        diff.push(format!("objects {} -> {}", a.object_count, b.object_count));
                    }
                    if !b.names.iter().any(|n| n.contains("Teil")) {
                        diff.push("no part name found".into());
                    }
                }
                if diff.is_empty() {
                    "ok".to_owned()
                } else {
                    println!("DIFF\t{kind}\t{}\t{}", w.display(), diff.join("; "));
                    "DIFF".to_owned()
                }
            }
        };
        *tally.entry(format!("{kind}: {}", verdict.chars().take(70).collect::<String>())).or_default() += 1;
    }
    println!("written files checked: {}", written.len());
    for (k, v) in &tally {
        println!("{v:>5}  {k}");
    }
}
