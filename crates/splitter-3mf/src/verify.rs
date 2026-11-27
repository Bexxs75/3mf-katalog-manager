//! Comparison of two documents, for round-trip checks.

use crate::document::{looks_like_xml, Document};
use crate::xml;

/// How strictly entries are compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// Every entry must have identical bytes.
    Bytes,
    /// Model parts and XML parts must have equal content (parsed), everything else identical bytes.
    Content,
}

/// Differences between two documents; empty means equal at the given level.
/// Compared: entry list and order, entry content, parsed model parts (every vertex, triangle,
/// triangle attribute, object, component, build item, metadata), and the typed project views.
pub fn compare(a: &Document, b: &Document, level: Level) -> Vec<String> {
    let mut diff = Vec::new();
    let (pa, pb) = (a.to_package(), b.to_package());
    let names_a: Vec<&str> = pa.names().collect();
    let names_b: Vec<&str> = pb.names().collect();
    if names_a != names_b {
        for n in &names_a {
            if !names_b.contains(n) {
                diff.push(format!("entry missing in second: {n}"));
            }
        }
        for n in &names_b {
            if !names_a.contains(n) {
                diff.push(format!("entry only in second: {n}"));
            }
        }
        if diff.is_empty() {
            diff.push("entry order differs".into());
        }
    }
    for ea in &pa.entries {
        let Some(eb) = pb.entry(&ea.name) else {
            continue;
        };
        if ea.data == eb.data {
            continue;
        }
        if level == Level::Bytes {
            diff.push(format!("bytes differ: {}", ea.name));
            continue;
        }
        if let (Some(ma), Some(mb)) = (a.model(&ea.name), b.model(&ea.name)) {
            if ma != mb {
                diff.push(format!("model content differs: {}", ea.name));
            }
        } else if looks_like_xml(&ea.name, &ea.data) {
            match (
                xml::parse(&ea.data, &ea.name, a.limits()),
                xml::parse(&eb.data, &eb.name, b.limits()),
            ) {
                (Ok(mut xa), Ok(mut xb)) => {
                    // The declaration is normalised to UTF-8 on writing.
                    xa.decl = xml::utf8_decl(xa.decl.as_deref());
                    xb.decl = xml::utf8_decl(xb.decl.as_deref());
                    if xa != xb {
                        diff.push(format!("XML content differs: {}", ea.name));
                    }
                }
                _ => diff.push(format!("bytes differ (not parseable as XML): {}", ea.name)),
            }
        } else {
            diff.push(format!("bytes differ: {}", ea.name));
        }
    }
    if a.root_model_path() != b.root_model_path() {
        diff.push("root model path differs".into());
    }
    if a.structure() != b.structure() {
        diff.push("structure differs".into());
    }
    match (a.model_settings(), b.model_settings()) {
        (Ok(x), Ok(y)) if x == y => {}
        _ => diff.push("model settings differ".into()),
    }
    match (a.build_objects(), b.build_objects()) {
        (Ok(x), Ok(y)) if x == y => {}
        (Err(x), Err(y)) if x == y => {}
        _ => diff.push("build objects differ".into()),
    }
    if a.filaments() != b.filaments() {
        diff.push("filaments differ".into());
    }
    diff
}

/// Checks that the parts of a file fit together the way the slicers expect it. Returns the
/// problems found; empty means consistent. Checked:
/// relationships point to existing entries; `.model`/`.rels` have content types; every build item
/// and every component refers to an existing object; Bambu/Orca: every object of the build has
/// settings, every part id exists, plates are numbered 1..n, every instance is on exactly one
/// plate, plate pictures named in the settings exist; PrusaSlicer: configured objects exist and
/// volume ranges lie inside the mesh.
pub fn check_consistency(doc: &Document) -> Vec<String> {
    use crate::bambu;
    use crate::opc;
    let mut problems = Vec::new();
    let package = doc.to_package();
    let package: &crate::Package = &package;
    let limits = doc.limits();
    // Relationships.
    for e in &package.entries {
        if !e.name.to_ascii_lowercase().ends_with(".rels") {
            continue;
        }
        for r in opc::relationships(package, &e.name, limits) {
            // An unsliced project keeps naming its G-code; the slicers write it like that.
            if package.find_ci(&r.target).is_none()
                && !r.target.to_ascii_lowercase().ends_with(".gcode")
            {
                problems.push(format!(
                    "{}: relationship target missing: {}",
                    e.name, r.target
                ));
            }
        }
    }
    if !opc::relationships(package, opc::ROOT_RELS, limits)
        .iter()
        .any(|r| r.rel_type == opc::REL_MODEL)
    {
        problems.push("no root model relationship".into());
    }
    // Content types.
    match package
        .find_ci(opc::CONTENT_TYPES)
        .map(|e| xml::parse(&e.data, &e.name, limits))
    {
        Some(Ok(types)) => {
            for ext in ["rels", "model"] {
                let declared = types.root.elements().any(|d| {
                    d.attr("Extension")
                        .is_some_and(|x| x.eq_ignore_ascii_case(ext))
                });
                let overridden = |name: &str| {
                    types.root.elements().any(|d| {
                        d.attr("PartName")
                            .is_some_and(|p| p.trim_start_matches('/').eq_ignore_ascii_case(name))
                    })
                };
                if !declared
                    && package.names().any(|n| {
                        n.to_ascii_lowercase().ends_with(&format!(".{ext}")) && !overridden(n)
                    })
                {
                    problems.push(format!("content type for .{ext} is not declared"));
                }
            }
        }
        _ => problems.push("[Content_Types].xml missing or unreadable".into()),
    }
    // References inside the models.
    let builds = match doc.build_objects() {
        Ok(b) => b,
        Err(e) => {
            problems.push(format!("build items: {e}"));
            return problems;
        }
    };
    if builds.is_empty() {
        problems.push("no build items".into());
    }
    let mut ids: Vec<u32> = builds.iter().map(|b| b.object_id).collect();
    ids.sort_unstable();
    ids.dedup();
    let mut resolved = std::collections::BTreeMap::new();
    for &id in &ids {
        match doc.resolve_object(id) {
            Ok(r) => {
                resolved.insert(id, r);
            }
            Err(e) => problems.push(format!("object {id}: {e}")),
        }
    }
    for path in doc.model_paths() {
        let part = doc.model(path).expect("listed model exists");
        let mut seen = std::collections::BTreeSet::new();
        for o in part.objects() {
            match o.id() {
                Some(id) if seen.insert(id) => {}
                Some(id) => problems.push(format!("{path}: duplicate object id {id}")),
                None => problems.push(format!("{path}: object without a valid id")),
            }
        }
    }
    // Bambu/Orca project data.
    match doc.model_settings() {
        Err(e) => problems.push(format!("model settings: {e}")),
        Ok(None) => {}
        Ok(Some(settings)) => {
            for o in &settings.objects {
                let home = doc.object_home(o.id);
                if doc.model(&home).and_then(|m| m.object(o.id)).is_none() {
                    problems.push(format!("settings for object {} that does not exist", o.id));
                    continue;
                }
                let reach: Vec<u32> = resolved
                    .get(&o.id)
                    .map(|r| {
                        r.parts
                            .iter()
                            .map(|p| p.object_id)
                            .chain(r.skipped.iter().map(|s| s.object_id))
                            .collect()
                    })
                    .unwrap_or_default();
                for p in &o.parts {
                    if resolved.contains_key(&o.id) && !reach.contains(&p.id) && p.id != o.id {
                        problems.push(format!(
                            "object {}: settings for part {} that does not exist",
                            o.id, p.id
                        ));
                    }
                }
            }
            for (i, p) in settings.plates.iter().enumerate() {
                if p.id != i as u32 + 1 {
                    problems.push(format!("plate {} has the number {}", i + 1, p.id));
                }
                for inst in &p.instances {
                    if !builds
                        .iter()
                        .any(|b| b.object_id == inst.object_id && b.instance_id == inst.instance_id)
                    {
                        problems.push(format!(
                            "plate {}: instance {}/{} does not exist",
                            p.id, inst.object_id, inst.instance_id
                        ));
                    }
                }
                for (k, v) in &p.metadata {
                    if k.ends_with("_file")
                        && k != "gcode_file"
                        && !v.is_empty()
                        && package.find_ci(v.trim_start_matches('/')).is_none()
                    {
                        problems.push(format!("plate {}: {k} names a missing entry: {v}", p.id));
                    }
                }
            }
            if !settings.plates.is_empty() {
                for b in &builds {
                    let n = settings
                        .plates
                        .iter()
                        .filter(|p| {
                            p.instances.iter().any(|i| {
                                i.object_id == b.object_id && i.instance_id == b.instance_id
                            })
                        })
                        .count();
                    if n > 1 {
                        problems.push(format!(
                            "object {} instance {} is on {n} plates",
                            b.object_id, b.instance_id
                        ));
                    }
                }
            }
            let mut seen = std::collections::BTreeSet::new();
            for p in &settings.plates {
                for i in &p.instances {
                    if let Some(id) = i.identify_id {
                        if !seen.insert(id) {
                            problems.push(format!("identify_id {id} is used twice"));
                        }
                    }
                }
            }
            for a in &settings.assemble {
                if !builds
                    .iter()
                    .any(|b| b.object_id == a.object_id && b.instance_id == a.instance_id)
                {
                    problems.push(format!(
                        "assembly item for instance {}/{} that does not exist",
                        a.object_id, a.instance_id
                    ));
                }
            }
        }
    }
    // PrusaSlicer project data.
    match doc.prusa_objects() {
        Err(e) => problems.push(format!("PrusaSlicer model config: {e}")),
        Ok(objects) => {
            for o in objects {
                let Some(obj) = doc.root_model().object(o.id) else {
                    problems.push(format!(
                        "PrusaSlicer config for object {} that does not exist",
                        o.id
                    ));
                    continue;
                };
                let n = obj.mesh().map_or(0, |m| m.triangles.len() as u32);
                for v in &o.volumes {
                    if obj.mesh().is_some()
                        && (v.first_triangle > v.last_triangle || v.last_triangle >= n)
                    {
                        problems.push(format!(
                            "PrusaSlicer config object {}: volume {}..{} outside of {n} triangles",
                            o.id, v.first_triangle, v.last_triangle
                        ));
                    }
                }
            }
        }
    }
    if doc.package.contains(bambu::PROJECT_SETTINGS) && doc.project_settings().is_none() {
        problems.push("project_settings.config is not valid JSON".into());
    }
    problems
}

/// For Bambu/Orca projects with several plates: instances whose centre does not lie on the plate
/// the settings name, as `(object id, instance id, named plate, plate at that position)`.
pub fn plate_position_mismatches(doc: &Document) -> Vec<(u32, u32, u32, Option<u32>)> {
    let mut out = Vec::new();
    let (Some(grid), Ok(builds)) = (doc.plate_grid(), doc.build_objects()) else {
        return out;
    };
    for b in &builds {
        let Some(plate) = b.plate else { continue };
        let Ok(r) = doc.resolve_object(b.object_id) else {
            continue;
        };
        let Some((lo, hi)) = r.mesh.bounding_box() else {
            continue;
        };
        let c = b.transform.apply([
            (lo[0] + hi[0]) / 2.0,
            (lo[1] + hi[1]) / 2.0,
            (lo[2] + hi[2]) / 2.0,
        ]);
        let at = grid.plate_at([c[0], c[1]]);
        if at != Some(plate) {
            out.push((b.object_id, b.instance_id, plate, at));
        }
    }
    out
}

/// All triangles of a mesh under a transform, each rotated to start at its smallest corner
/// (winding kept), coordinates rounded to 10⁻⁶ mm, sorted. Two meshes describe the same
/// triangles, independent of vertex numbering and triangle order, if these lists are equal.
pub fn triangle_multiset(
    mesh: &splitter_mesh::Mesh,
    transform: &crate::Transform,
) -> Vec<[[i64; 3]; 3]> {
    let q = |p: [f64; 3]| {
        let w = transform.apply(p);
        [
            (w[0] * 1e6).round() as i64,
            (w[1] * 1e6).round() as i64,
            (w[2] * 1e6).round() as i64,
        ]
    };
    let flip = transform.determinant() < 0.0;
    let mut v: Vec<[[i64; 3]; 3]> = (0..mesh.triangles.len())
        .map(|i| {
            let c = mesh.corners(i);
            let mut tri = [q(c[0]), q(c[1]), q(c[2])];
            if flip {
                tri.swap(1, 2);
            }
            let k = (0..3).min_by_key(|&k| tri[k]).unwrap_or(0);
            tri.rotate_left(k);
            tri
        })
        .collect();
    v.sort_unstable();
    v
}
