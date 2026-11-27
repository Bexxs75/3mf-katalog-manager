//! `realmesh <out-dir> file.3mf [more.3mf ...]`
//!
//! Writes one `.pmesh` per painted mesh with at least two colours: the paint
//! subdivision carried out, T-junctions closed, one state per triangle.
//! Format (little endian): `PMSH1\0\0\0`, vertex count u32, triangle count
//! u32, positions 3 × f64, triangles 3 × u32, states u32.

use splitter_paint::model_text::{scan_objects, PAINT_COLOR};
use splitter_paint::{decode, subdivide};
use std::io::{Read, Write};

fn main() {
    let mut args = std::env::args().skip(1);
    let out_dir = args.next().expect("output directory");
    std::fs::create_dir_all(&out_dir).expect("create output directory");
    for path in args {
        let stem = std::path::Path::new(&path)
            .file_stem()
            .map(|s| s.to_string_lossy().replace(' ', "_"))
            .unwrap_or_default();
        let file = std::fs::File::open(&path).expect("open 3mf");
        let mut archive = zip::ZipArchive::new(file).expect("read zip");
        let names: Vec<String> = archive
            .file_names()
            .filter_map(|n| n.ok().map(|n| n.into_owned()))
            .filter(|n| n.ends_with(".model"))
            .collect();
        for (mi, name) in names.iter().enumerate() {
            let mut xml = String::new();
            archive
                .by_name(name)
                .expect("entry")
                .read_to_string(&mut xml)
                .expect("utf-8 model");
            for mut object in scan_objects(&xml, PAINT_COLOR) {
                if object.paint.iter().all(Option::is_none) {
                    continue;
                }
                let paint: Vec<_> = object
                    .paint
                    .iter()
                    .map(|r| r.as_ref().and_then(|r| decode(&xml[r.clone()]).ok()))
                    .collect();
                object.mesh.weld();
                let flat = subdivide(&object.mesh, &paint, true);
                let mut states: Vec<u16> = flat.states.clone();
                states.sort_unstable();
                states.dedup();
                if states.len() < 2 {
                    continue;
                }
                let target = format!("{out_dir}/{stem}__{mi}_{}.pmesh", object.id);
                let mut w =
                    std::io::BufWriter::new(std::fs::File::create(&target).expect("create pmesh"));
                w.write_all(b"PMSH1\0\0\0").unwrap();
                w.write_all(&(flat.vertices.len() as u32).to_le_bytes())
                    .unwrap();
                w.write_all(&(flat.triangles.len() as u32).to_le_bytes())
                    .unwrap();
                for v in &flat.vertices {
                    for c in v {
                        w.write_all(&c.to_le_bytes()).unwrap();
                    }
                }
                for t in &flat.triangles {
                    for i in t {
                        w.write_all(&i.to_le_bytes()).unwrap();
                    }
                }
                for s in &flat.states {
                    w.write_all(&u32::from(*s).to_le_bytes()).unwrap();
                }
                println!(
                    "{target}\tsource_triangles={}\ttriangles={}\tstates={states:?}",
                    object.mesh.triangles.len(),
                    flat.triangles.len()
                );
            }
        }
    }
}
