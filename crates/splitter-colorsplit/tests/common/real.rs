//! Painted meshes from real slicer projects (shared by the test and the example).

use std::io::Read;
use std::path::Path;

use splitter_mesh::Mesh;
use splitter_paint::model_text::{scan_objects, PAINT_COLOR};
use splitter_paint::{decode, subdivide};

/// One painted object of a project, ready for the colour split.
pub struct RealObject {
    pub name: String,
    pub mesh: Mesh,
}

/// Every object with colour paint in a `.3mf`: welded, paint subdivided with T-junctions
/// closed, unpainted (state 0) given filament 1 (the object's real extruder is in the
/// project settings, which this reader does not look at).
pub fn painted_objects(path: &Path) -> Vec<RealObject> {
    let file = std::fs::File::open(path).expect("open");
    let mut archive = zip::ZipArchive::new(file).expect("zip");
    let entries: Vec<String> = archive
        .file_names()
        .filter_map(Result::ok)
        .map(|n| n.into_owned())
        .filter(|n| n.to_ascii_lowercase().ends_with(".model"))
        .collect();
    let mut out = Vec::new();
    for entry in entries {
        let mut xml = String::new();
        if archive
            .by_name(&entry)
            .expect("entry")
            .read_to_string(&mut xml)
            .is_err()
        {
            continue;
        }
        if !xml.contains(" paint_color=") {
            continue;
        }
        for object in scan_objects(&xml, PAINT_COLOR) {
            if object.mesh.triangles.is_empty() {
                continue;
            }
            let trees: Vec<_> = object
                .paint
                .iter()
                .map(|r| r.as_ref().and_then(|r| decode(&xml[r.clone()]).ok()))
                .collect();
            if trees.iter().all(Option::is_none) {
                continue;
            }
            let mut mesh = object.mesh.clone();
            mesh.weld();
            let mut flat = subdivide(&mesh, &trees, true);
            flat.resolve_unpainted(1);
            out.push(RealObject {
                name: format!("{entry}#{}", object.id),
                mesh: flat.to_mesh(),
            });
        }
    }
    out
}
