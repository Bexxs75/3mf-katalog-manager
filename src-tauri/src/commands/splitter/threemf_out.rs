//! A part as a minimal 3MF: one object, one build item, millimetres. Slicers
//! (Bambu Studio, Orca, Prusa) open it as a plain model; colours and project
//! settings of the original are not carried over yet.

use katalog_core::geometry::RenderMesh;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::io::{self, Write};
use std::path::Path;

const CONTENT_TYPES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>
"#;
const RELS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>
"#;

fn escape(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .map(|c| match c {
            '&' => "&amp;".to_string(),
            '<' => "&lt;".to_string(),
            '>' => "&gt;".to_string(),
            '"' => "&quot;".to_string(),
            '\'' => "&apos;".to_string(),
            other => other.to_string(),
        })
        .collect()
}

/// The model XML of `meshes`. STL stores every triangle on its own; the vertices
/// are welded here, because a 3MF object with unshared edges counts as open.
pub(crate) fn model_xml(meshes: &[RenderMesh], name: &str) -> String {
    let mut vertices = String::new();
    let mut triangles = String::new();
    let mut index: HashMap<[u32; 3], usize> = HashMap::new();
    for mesh in meshes {
        let mut ids = Vec::with_capacity(mesh.positions.len());
        for p in &mesh.positions {
            let key = p.map(|v| if v == 0.0 { 0 } else { v.to_bits() });
            let next = index.len();
            let id = *index.entry(key).or_insert(next);
            if id == next {
                let _ = writeln!(
                    vertices,
                    "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
                    p[0], p[1], p[2]
                );
            }
            ids.push(id);
        }
        for t in &mesh.indices {
            let [a, b, c] = t.map(|v| ids[v as usize]);
            if a != b && b != c && a != c {
                let _ = writeln!(triangles, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
            }
        }
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\">\n<metadata name=\"Application\">3MF Katalog Manager</metadata>\n<resources>\n<object id=\"1\" type=\"model\" name=\"{}\">\n<mesh>\n<vertices>\n{vertices}</vertices>\n<triangles>\n{triangles}</triangles>\n</mesh>\n</object>\n</resources>\n<build>\n<item objectid=\"1\"/>\n</build>\n</model>\n",
        escape(name)
    )
}

/// The names for the objects `ids` of one written file `stem`: the part itself is named like its file
/// (`<stem>_Teil01`); a file that holds several parts adds what each one was (`<stem> – <old name>`), and
/// two parts with the same name get a number.
fn part_object_names(
    ids: &[u32],
    stem: &str,
    old: impl Fn(u32) -> Option<String>,
) -> BTreeMap<u32, String> {
    if let [only] = ids {
        return BTreeMap::from([(*only, stem.to_owned())]);
    }
    let mut taken: Vec<String> = Vec::new();
    let mut out = BTreeMap::new();
    for &id in ids {
        let base = match old(id).filter(|n| !n.trim().is_empty()) {
            Some(name) => format!("{stem} – {name}"),
            None => stem.to_owned(),
        };
        let mut name = base.clone();
        let mut n = 1;
        while taken.contains(&name) {
            n += 1;
            name = format!("{base} {n}");
        }
        taken.push(name.clone());
        out.insert(id, name);
    }
    out
}

/// The engine's 3MF `source` without the build objects `unticked`: their meshes, their slicer
/// settings and their origin records go with them, everything else stays as it is.
fn without_objects(source: &Path, unticked: &BTreeSet<u32>) -> io::Result<Vec<u8>> {
    let invalid = |e: splitter_3mf::Error| io::Error::new(io::ErrorKind::InvalidData, e.to_string());
    let doc = splitter_3mf::Document::read(&std::fs::read(source)?).map_err(invalid)?;
    let kept: BTreeSet<u32> = doc
        .build_objects()
        .map_err(invalid)?
        .iter()
        .map(|o| o.object_id)
        .filter(|id| !unticked.contains(id))
        .collect();
    let mut doc = splitter_3mf::select::retain_objects(doc, &kept).map_err(invalid)?;
    // The file lists its parts twice more (for putting them together again); both lists follow.
    let key = splitter_3mf::origin::ORIGIN_COLLECTION_KEY;
    if doc.root_model().metadata(key).is_some() {
        let origins = splitter_3mf::origin_parts(&doc).map_err(invalid)?;
        let records: Vec<&str> = origins.iter().filter_map(|p| p.raw.as_deref()).collect();
        let root = doc.root_model_path().to_owned();
        if let Some(model) = doc.model_mut(&root) {
            model.set_metadata(key, &format!("[{}]", records.join(",")));
        }
    }
    let info = splitter_3mf::split::SPLIT_INFO;
    if let Some(mut json) = doc
        .package
        .get(info)
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(bytes).ok())
    {
        if let Some(parts) = json.get_mut("parts").and_then(|p| p.as_array_mut()) {
            parts.retain(|p| {
                !p["object_id"]
                    .as_u64()
                    .is_some_and(|id| u32::try_from(id).is_ok_and(|id| unticked.contains(&id)))
            });
            doc.package
                .set(info, serde_json::to_vec(&json).map_err(io::Error::other)?);
        }
    }
    doc.write().map_err(invalid)
}

/// Copies the engine's 3MF `source` to the new file `target`, the parts `ids` named after the file
/// (`stem`), so the parts can be told apart in the slicer's object list. Anything else in the project (the
/// connectors the engine added, "Dowel n") keeps its name. No `ids` (the engine did not say which objects
/// are the parts, as after "fit to printer" or a colour split): every object of the file is named. A project that cannot be read back is copied as
/// it is: the name is only a label, the parts are what matters.
///
/// `unticked`: parts of this file the user does not want. They are left out; when that fails nothing
/// is written, because a file that still holds them would be the wrong result.
pub(crate) fn copy_3mf_named(
    source: &Path,
    target: &Path,
    ids: &[u32],
    unticked: &BTreeSet<u32>,
    stem: &str,
) -> io::Result<()> {
    let reduced = if unticked.is_empty() {
        None
    } else {
        Some(without_objects(source, unticked)?)
    };
    let current = || reduced.clone().or_else(|| std::fs::read(source).ok());
    let renamed = current().and_then(|bytes| {
        if stem.is_empty() {
            return None;
        }
        let mut doc = splitter_3mf::Document::read(&bytes).ok()?;
        let objects = doc.build_objects().ok()?;
        let all: Vec<u32> = if ids.is_empty() {
            let mut all: Vec<u32> = objects.iter().map(|o| o.object_id).collect();
            let mut seen = std::collections::HashSet::new();
            all.retain(|id| seen.insert(*id));
            all
        } else {
            ids.to_vec()
        };
        let ids = all.as_slice();
        let names = part_object_names(ids, stem, |id| {
            objects
                .iter()
                .find(|o| o.object_id == id)
                .and_then(|o| o.name.clone())
        });
        splitter_3mf::rename::rename_objects(&mut doc, &names).ok()?;
        doc.write().ok()
    });
    match renamed.or(reduced) {
        Some(bytes) => write_new(&mut bytes.as_slice(), target),
        None => copy_new(source, target),
    }
}

/// Copies `source` to the new file `target` (never replaces a file).
pub(crate) fn copy_new(source: &Path, target: &Path) -> io::Result<()> {
    // Opened first, so a missing source leaves no empty target behind.
    write_new(&mut std::fs::File::open(source)?, target)
}

fn write_new(input: &mut dyn io::Read, target: &Path) -> io::Result<()> {
    let mut output = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let written = io::copy(input, &mut output);
    finish_new_file(written.map(|_| output), target)
}

/// Closes a file this module created; an incomplete one is removed again.
fn finish_new_file(written: io::Result<std::fs::File>, target: &Path) -> io::Result<()> {
    let done = written.and_then(|file| katalog_core::safe_file::sync_at(file, target));
    if done.is_err() {
        let _ = std::fs::remove_file(target);
    }
    done.map(|_| ())
}

/// Reads the part STL `source` and writes it as a new 3MF `target` (never replaces a file).
pub(crate) fn write_part_3mf(source: &Path, target: &Path, name: &str) -> io::Result<()> {
    let meshes = katalog_core::read::load_render_meshes(source)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.message))?;
    let xml = model_xml(&meshes, name);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let written = (|| {
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (entry, content) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELS),
        ("3D/3dmodel.model", xml.as_str()),
    ] {
        zip.start_file(entry, options).map_err(io::Error::from)?;
        zip.write_all(content.as_bytes())?;
    }
    zip.finish()
        .map_err(io::Error::from)?
        .into_inner()
        .map_err(io::IntoInnerError::into_error)
    })();
    finish_new_file(written, target)
}

#[cfg(test)]
mod name_tests {
    use super::part_object_names;

    #[test]
    fn one_part_is_named_like_its_file() {
        let names = part_object_names(&[8], "Palast_Teil01", |_| Some("Palast".into()));
        assert_eq!(
            names.into_iter().collect::<Vec<_>>(),
            [(8, "Palast_Teil01".to_string())]
        );
    }

    #[test]
    fn several_parts_keep_what_each_one_was_and_stay_different() {
        let old = |id: u32| Some(if id == 3 { "Rosette" } else { "Palast" }.to_string());
        let names = part_object_names(&[1, 2, 3], "Palast_Teil02", old);
        assert_eq!(
            names.into_values().collect::<Vec<_>>(),
            [
                "Palast_Teil02 – Palast",
                "Palast_Teil02 – Palast 2",
                "Palast_Teil02 – Rosette"
            ]
        );
    }
}
