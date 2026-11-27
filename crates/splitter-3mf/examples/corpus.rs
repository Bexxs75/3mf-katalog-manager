//! Round-trip check over a folder of real 3MF files.
//!
//! `cargo run --release --example corpus -- <folder> [--jobs N] [--report file.tsv] [--save-dir dir]`
//!
//! Per file: read → write (untouched) → read → must be byte-equal per entry;
//! read → write with every model/XML part regenerated → read → must be content-equal,
//! and every resolved object mesh must be equal. Nothing is written into `<folder>`.

use splitter_3mf::verify::{
    check_consistency, compare, plate_position_mismatches, triangle_multiset, Level,
};
use splitter_3mf::{
    read_part_origins, write_split, Document, Limits, SplitOptions, SplitPart, Structure,
};
use splitter_mesh::Mesh;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

#[derive(Default)]
struct Row {
    path: String,
    bytes: u64,
    status: String,
    detail: String,
    structure: String,
    application: String,
    triangles: u64,
    objects: usize,
    plates: usize,
    models: usize,
    tri_attrs: Vec<String>,
    plate_mismatch: usize,
    plate_checked: usize,
    subdivided: bool,
    read_ms: u128,
    notes: Vec<String>,
    split: String,
    total_ms: u128,
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("3mf")) {
            out.push(p);
        }
    }
}

/// Digits replaced by N, to count kinds of messages.
fn kind(msg: &str) -> String {
    let mut out = String::new();
    let mut last_digit = false;
    for c in msg.chars() {
        if c.is_ascii_digit() {
            if !last_digit {
                out.push('N');
            }
            last_digit = true;
        } else {
            out.push(c);
            last_digit = false;
        }
    }
    out.chars().take(90).collect()
}

/// Splits the first object with geometry (by colour if it has several, else in two halves of its
/// triangle list), writes it in two ways, reads the result and checks it.
fn split_check(
    doc: &Document,
    name: &str,
    save_dir: Option<&Path>,
    max_save: u64,
) -> Result<String, String> {
    let builds = doc.build_objects().map_err(|e| e.to_string())?;
    let Some((source, original)) = builds.iter().find_map(|b| {
        doc.resolve_object(b.object_id)
            .ok()
            .filter(|o| o.mesh.triangles.len() >= 2)
            .map(|o| (b.clone(), o))
    }) else {
        return Ok("no object".into());
    };
    let mut groups: std::collections::BTreeMap<u32, Vec<usize>> = std::collections::BTreeMap::new();
    for i in 0..original.mesh.triangles.len() {
        groups.entry(original.mesh.attr(i)).or_default().push(i);
    }
    let by_colour = groups.len() > 1;
    if !by_colour {
        let n = original.mesh.triangles.len();
        groups.clear();
        groups.insert(1, (0..n / 2).collect());
        groups.insert(2, (n / 2..n).collect());
    }
    let parts: Vec<SplitPart> = groups
        .iter()
        .map(|(attr, tris)| {
            let mut mesh = Mesh::new(
                original.mesh.positions.clone(),
                tris.iter().map(|&i| original.mesh.triangles[i]).collect(),
            );
            if by_colour {
                mesh.tri_attr = vec![*attr; mesh.triangles.len()];
            }
            let columns = original
                .columns
                .iter()
                .map(|c| {
                    splitter_3mf::model::TriColumn::from_values(
                        &c.name,
                        tris.iter().map(|&i| c.get(i)),
                    )
                })
                .collect();
            SplitPart {
                columns,
                ..SplitPart::new(source.object_id, mesh)
            }
        })
        .collect();
    let want = triangle_multiset(&original.mesh, &source.transform);
    let instances = builds
        .iter()
        .filter(|b| b.object_id == source.object_id)
        .count();
    let untouched: Vec<&str> = doc
        .package
        .names()
        .filter(|n| {
            n.starts_with("Auxiliaries/")
                || n.ends_with("project_settings.config")
                || n.ends_with("Slic3r_PE.config")
        })
        .collect();
    for (label, options) in [
        ("keep", SplitOptions::default()),
        ("colour-plates", SplitOptions::plate_per_colour()),
    ] {
        let (bytes, report) =
            write_split(doc, &parts, &options).map_err(|e| format!("{label}: write: {e}"))?;
        let read = Document::read_with(&bytes, &Limits::default())
            .map_err(|e| format!("{label}: read: {e}"))?;
        let problems = check_consistency(&read);
        if !problems.is_empty() {
            return Err(format!("{label}: inconsistent: {}", problems.join("; ")));
        }
        let new_ids: Vec<u32> = report.parts.iter().map(|p| p.object_id).collect();
        let off: Vec<_> = plate_position_mismatches(&read)
            .into_iter()
            .filter(|m| new_ids.contains(&m.0))
            .collect();
        if !off.is_empty() && !report.warnings.iter().any(|w| w.contains("do not fit")) {
            return Err(format!("{label}: parts not on their plate: {off:?}"));
        }
        let (_, origins) = read_part_origins(&read)
            .map_err(|e| e.to_string())?
            .ok_or(format!("{label}: no origins"))?;
        let mut got = Vec::new();
        for o in origins
            .iter()
            .filter(|o| o.origin_transform == source.transform)
        {
            got.extend(triangle_multiset(
                &read
                    .resolve_object(o.object_id)
                    .map_err(|e| e.to_string())?
                    .mesh,
                &o.origin_transform,
            ));
        }
        got.sort_unstable();
        // Every new part object carries a valid `splitter:origin` record that fits its mesh.
        for p in splitter_3mf::origin_parts(&read)
            .map_err(|e| e.to_string())?
            .iter()
            .filter(|p| new_ids.contains(&p.object_id))
        {
            let ok = p
                .record
                .as_ref()
                .is_some_and(|r| r.check.is_some_and(|c| c.matches(&p.mesh)));
            if !ok {
                return Err(format!(
                    "{label}: object {}: splitter:origin missing or stale",
                    p.object_id
                ));
            }
        }
        if got != want {
            return Err(format!("{label}: parts do not add up to the original ({} of {} triangles, {instances} instances)", got.len(), want.len()));
        }
        for n in &untouched {
            if read.package.get(n) != doc.package.get(n) {
                return Err(format!("{label}: entry changed: {n}"));
            }
        }
        if let Some(dir) = save_dir.filter(|_| bytes.len() as u64 <= max_save) {
            let file = format!(
                "{}__{label}.3mf",
                name.replace(['/', '\\'], "__").trim_end_matches(".3mf")
            );
            let _ = std::fs::write(dir.join(file), &bytes);
        }
    }
    Ok(format!(
        "{} parts{}",
        parts.len(),
        if by_colour { " by colour" } else { "" }
    ))
}

fn check(path: &Path, root: &Path, save_dir: Option<&Path>, do_split: bool, max_save: u64) -> Row {
    let mut row = Row {
        path: path
            .strip_prefix(root)
            .unwrap_or(path)
            .display()
            .to_string(),
        ..Default::default()
    };
    let t0 = Instant::now();
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            row.status = "IO".into();
            row.detail = e.to_string();
            return row;
        }
    };
    row.bytes = bytes.len() as u64;
    let limits = Limits::default();
    let doc = match Document::read_with(&bytes, &limits) {
        Ok(d) => d,
        Err(e) => {
            row.status = "READ_ERROR".into();
            row.detail = e.to_string();
            return row;
        }
    };
    row.read_ms = t0.elapsed().as_millis();
    row.structure = match doc.structure() {
        Structure::Bambu => "bambu",
        Structure::Prusa => "prusa",
        Structure::Core => "core",
    }
    .into();
    row.application = doc
        .application()
        .unwrap_or_default()
        .chars()
        .take(40)
        .collect();
    row.models = doc.model_paths().count();
    let mut attrs: BTreeMap<String, ()> = BTreeMap::new();
    for p in doc.model_paths() {
        let m = doc.model(p).unwrap();
        row.triangles += m.triangle_count();
        for o in m.objects() {
            if let Some(mesh) = o.mesh() {
                for c in &mesh.tri_columns {
                    attrs.insert(c.name.clone(), ());
                }
            }
        }
    }
    row.tri_attrs = attrs.into_keys().collect();
    let mut problems: Vec<String> = Vec::new();
    let builds = match doc.build_objects() {
        Ok(b) => b,
        Err(e) => {
            problems.push(format!("build objects: {e}"));
            Vec::new()
        }
    };
    row.objects = builds.len();
    row.notes = check_consistency(&doc).iter().map(|m| kind(m)).collect();
    if !doc.package.skipped_duplicates.is_empty() {
        row.notes.push(format!(
            "duplicate entries dropped: {}",
            doc.package.skipped_duplicates.len()
        ));
    }
    let settings = doc.model_settings().ok().flatten();
    row.plates = settings.as_ref().map_or(0, |s| s.plates.len());
    // 1) untouched write
    match doc
        .write()
        .and_then(|out| Document::read_with(&out, &limits))
    {
        Ok(again) => {
            let d = compare(&doc, &again, Level::Bytes);
            if !d.is_empty() {
                problems.push(format!("passthrough: {}", d.join("; ")));
            }
        }
        Err(e) => problems.push(format!("passthrough write/read: {e}")),
    }
    // 2) everything regenerated
    let regenerated = doc.write_reserialized();
    match regenerated
        .as_ref()
        .map_err(|e| e.clone())
        .and_then(|out| Document::read_with(out, &limits))
    {
        Ok(again) => {
            let d = compare(&doc, &again, Level::Content);
            if !d.is_empty() {
                problems.push(format!("regenerated: {}", d.join("; ")));
            }
            let mut ids: Vec<u32> = builds.iter().map(|b| b.object_id).collect();
            ids.sort_unstable();
            ids.dedup();
            let grid = doc.plate_grid();
            for id in ids {
                match (doc.resolve_object(id), again.resolve_object(id)) {
                    (Ok(a), Ok(b)) => {
                        if a != b {
                            problems.push(format!("resolved object {id} differs"));
                        }
                        row.subdivided |= a.paint_subdivided;
                        // Plate grid check: does the instance sit on the plate the settings name?
                        if let (Some(grid), Some((lo, hi))) = (grid, a.mesh.bounding_box()) {
                            if grid.plate_count > 1 {
                                for b in builds.iter().filter(|b| b.object_id == id) {
                                    let Some(plate) = b.plate else { continue };
                                    let c = b.transform.apply([
                                        (lo[0] + hi[0]) / 2.0,
                                        (lo[1] + hi[1]) / 2.0,
                                        (lo[2] + hi[2]) / 2.0,
                                    ]);
                                    row.plate_checked += 1;
                                    if grid.plate_at([c[0], c[1]]) != Some(plate) {
                                        row.plate_mismatch += 1;
                                    }
                                }
                            }
                        }
                    }
                    (Err(a), Err(b)) if a == b => {
                        problems.push(format!("resolve object {id}: {a}"))
                    }
                    (a, b) => problems.push(format!(
                        "resolve object {id} differs: {:?} / {:?}",
                        a.err(),
                        b.err()
                    )),
                }
            }
        }
        Err(e) => problems.push(format!("regenerated write/read: {e}")),
    }
    if let (Some(dir), Ok(out)) = (save_dir, regenerated.as_ref()) {
        if out.len() as u64 <= max_save {
            let name = format!(
                "{}__regenerated.3mf",
                row.path.replace(['/', '\\'], "__").trim_end_matches(".3mf")
            );
            let _ = std::fs::write(dir.join(name), out);
        }
    }
    drop(regenerated);
    if do_split {
        match split_check(&doc, &row.path, save_dir, max_save) {
            Ok(s) => row.split = s,
            Err(e) => {
                row.split = "FAILED".into();
                problems.push(format!("split: {e}"));
            }
        }
    }
    row.total_ms = t0.elapsed().as_millis();
    row.status = if problems.is_empty() {
        "OK".into()
    } else {
        "DIFF".into()
    };
    row.detail = problems.join(" | ");
    row
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut folder = None;
    let mut jobs = 4usize;
    let mut report = None;
    let mut save_dir: Option<PathBuf> = None;
    let mut do_split = false;
    let mut max_save = u64::MAX;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--jobs" => {
                i += 1;
                jobs = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(4);
            }
            "--report" => {
                i += 1;
                report = args.get(i).cloned();
            }
            "--split" => do_split = true,
            "--max-save-bytes" => {
                i += 1;
                max_save = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(u64::MAX);
            }
            "--save-dir" => {
                i += 1;
                save_dir = args.get(i).map(PathBuf::from);
            }
            other => folder = Some(PathBuf::from(other)),
        }
        i += 1;
    }
    let Some(folder) = folder else {
        eprintln!("usage: corpus <folder> [--jobs N] [--report file.tsv] [--save-dir dir]");
        std::process::exit(2);
    };
    if let Some(d) = &save_dir {
        std::fs::create_dir_all(d).expect("create save dir");
    }
    let mut files = Vec::new();
    walk(&folder, &mut files);
    files.sort();
    let next = AtomicUsize::new(0);
    let rows: Mutex<Vec<Row>> = Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..jobs.max(1) {
            s.spawn(|| loop {
                let k = next.fetch_add(1, Ordering::Relaxed);
                let Some(p) = files.get(k) else { break };
                // A panic must not hide a file: report it as an outlier.
                let row = std::panic::catch_unwind(|| {
                    check(p, &folder, save_dir.as_deref(), do_split, max_save)
                })
                .unwrap_or_else(|_| Row {
                    path: p.display().to_string(),
                    status: "PANIC".into(),
                    ..Default::default()
                });
                rows.lock().unwrap().push(row);
            });
        }
    });
    let mut rows = rows.into_inner().unwrap();
    rows.sort_by(|a, b| a.path.cmp(&b.path));
    let mut tsv = String::from("status\tstructure\tapplication\tbytes\ttriangles\tmodels\tobjects\tplates\tplate_checked\tplate_mismatch\tsubdivided\tread_ms\ttotal_ms\ttri_attrs\tpath\tdetail\n");
    let mut by_status: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_structure: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_attr: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_app: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_note: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_split: BTreeMap<String, usize> = BTreeMap::new();
    let (mut tris, mut bytes, mut pc, mut pm, mut sub) = (0u64, 0u64, 0usize, 0usize, 0usize);
    for r in &rows {
        *by_status.entry(r.status.clone()).or_default() += 1;
        *by_structure.entry(r.structure.clone()).or_default() += 1;
        let app: String = r
            .application
            .split(['-', ' ', '/'])
            .next()
            .unwrap_or_default()
            .to_owned();
        *by_app.entry(app).or_default() += 1;
        for a in &r.tri_attrs {
            *by_attr.entry(a.clone()).or_default() += 1;
        }
        tris += r.triangles;
        bytes += r.bytes;
        pc += r.plate_checked;
        pm += r.plate_mismatch;
        sub += r.subdivided as usize;
        for n in &r.notes {
            *by_note.entry(n.clone()).or_default() += 1;
        }
        if do_split {
            *by_split
                .entry(r.split.split(' ').skip(1).collect::<Vec<_>>().join(" "))
                .or_default() += 1;
        }
        tsv.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            r.status,
            r.structure,
            r.application,
            r.bytes,
            r.triangles,
            r.models,
            r.objects,
            r.plates,
            r.plate_checked,
            r.plate_mismatch,
            r.subdivided,
            r.read_ms,
            r.total_ms,
            r.tri_attrs.join(","),
            r.path,
            r.detail.replace(['\t', '\n'], " ")
        ));
    }
    if let Some(p) = report {
        std::fs::write(&p, &tsv).expect("write report");
    }
    println!(
        "files: {}  bytes: {}  triangles: {}",
        rows.len(),
        bytes,
        tris
    );
    println!("status: {by_status:?}");
    println!("structure: {by_structure:?}");
    println!("application: {by_app:?}");
    println!("files per triangle attribute: {by_attr:?}");
    println!("files with subdivided colour paint: {sub}");
    println!(
        "plate grid check (multi-plate projects): {pc} instances, {pm} not on the named plate"
    );
    println!("consistency notes on the originals (kind: files):");
    for (k, v) in &by_note {
        println!("  {v:>4}  {k}");
    }
    if do_split {
        println!("split test: {by_split:?}");
    }
    for r in rows.iter().filter(|r| r.status != "OK") {
        println!("OUTLIER {}\t{}\t{}", r.status, r.path, r.detail);
    }
    let ok = by_status.get("OK").copied().unwrap_or(0);
    println!(
        "round-trip quota: {ok}/{} = {:.2} %",
        rows.len(),
        100.0 * ok as f64 / rows.len().max(1) as f64
    );
}
