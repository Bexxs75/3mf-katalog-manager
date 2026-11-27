//! A part as a minimal 3MF: one object, one build item, millimetres. Slicers
//! (Bambu Studio, Orca, Prusa) open it as a plain model; colours and project
//! settings of the original are not carried over yet.

use katalog_core::geometry::RenderMesh;
use std::collections::HashMap;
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

/// Reads the part STL `source` and writes it as a new 3MF `target` (never replaces a file).
pub(crate) fn write_part_3mf(source: &Path, target: &Path, name: &str) -> io::Result<()> {
    let meshes = katalog_core::read::load_render_meshes(source)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.message))?;
    let xml = model_xml(&meshes, name);
    let file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)?;
    let mut zip = zip::ZipWriter::new(io::BufWriter::new(file));
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (entry, content) in [
        ("[Content_Types].xml", CONTENT_TYPES),
        ("_rels/.rels", RELS),
        ("3D/3dmodel.model", xml.as_str()),
    ] {
        zip.start_file(entry, options).map_err(io::Error::other)?;
        zip.write_all(content.as_bytes())?;
    }
    zip.finish().map_err(io::Error::other)?.flush()
}
