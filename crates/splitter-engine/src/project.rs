//! Project adaptation stays here; the geometry backend only sees world-space meshes.
use crate::geometry::Mesh;
use serde_json::{json, Value};
use splitter_3mf::document::{BuildObject, ResolvedObject};
use splitter_3mf::model::Resource;
use splitter_3mf::paint::{paint_kind, PaintKind};
use splitter_3mf::transform::Transform;
use splitter_3mf::xml::{self, XmlNode};
use splitter_3mf::{Document, SplitPart};
use splitter_protocol::{EngineError, ErrorKind};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn invalid(_: splitter_3mf::Error) -> EngineError {
    EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_project")
}

pub(crate) fn unsupported(key: &str) -> EngineError {
    EngineError::new(ErrorKind::Unsupported).detail(key)
}

pub(crate) fn to_shared(mesh: &Mesh) -> splitter_mesh::Mesh {
    splitter_mesh::Mesh {
        positions: mesh.positions.clone(),
        triangles: mesh.triangles.clone(),
        tri_attr: mesh.tri_attr.clone(),
    }
}

pub(crate) fn from_shared(mesh: splitter_mesh::Mesh) -> Mesh {
    Mesh {
        positions: mesh.positions,
        triangles: mesh.triangles,
        tri_attr: mesh.tri_attr,
    }
}

pub(crate) fn transform(mesh: &mut Mesh, transform: Transform) {
    for p in &mut mesh.positions {
        *p = transform.apply(*p);
    }
    if transform.determinant() < 0.0 {
        for t in &mut mesh.triangles {
            t.swap(1, 2);
        }
    }
}

pub(crate) fn painted_mesh(doc: &Document, object: &BuildObject) -> Result<Mesh, EngineError> {
    let resolved = doc
        .resolve_object_in(&object.model_path, object.object_id)
        .map_err(invalid)?;
    if !resolved.skipped.is_empty() {
        return Err(unsupported("project_modifiers"));
    }
    let mesh = decode_paint(doc, &resolved, object.extruder)?;
    let mut mesh = from_shared(mesh);
    transform(&mut mesh, object.transform);
    Ok(mesh)
}

fn decode_paint(
    doc: &Document,
    resolved: &ResolvedObject,
    extruder: Option<u32>,
) -> Result<splitter_mesh::Mesh, EngineError> {
    use splitter_paint::{decode_with, subdivide};
    let column = resolved
        .columns
        .iter()
        .find(|c| paint_kind(&c.name) == Some(PaintKind::Colour));
    let Some(column) = column else {
        return Ok(resolved.mesh.clone());
    };
    let dialect = paint_dialect(doc);
    let trees = column
        .iter()
        .map(|code| {
            code.filter(|s| !s.is_empty())
                .map(|s| decode_with(s, dialect))
                .transpose()
                .map_err(|_| EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_paint"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let leaves: usize = trees
        .iter()
        .map(|tree| tree.as_ref().map_or(1, |t| t.leaf_count()))
        .sum();
    if leaves > crate::mesh_io::MAX_TRIANGLES as usize {
        return Err(EngineError::new(ErrorKind::MeshUnreadable).detail("paint_triangle_limit"));
    }
    let mut mesh = splitter_paint::Mesh {
        vertices: resolved.mesh.positions.clone(),
        triangles: resolved.mesh.triangles.clone(),
    };
    mesh.weld();
    let flat = subdivide(&mesh, &trees, true);
    if flat.triangles.len() > crate::mesh_io::MAX_TRIANGLES as usize {
        return Err(EngineError::new(ErrorKind::MeshUnreadable).detail("paint_triangle_limit"));
    }
    let mut output = flat.to_mesh();
    for (i, state) in output.tri_attr.iter_mut().enumerate() {
        if *state == 0 {
            let source = flat.source[i] as usize;
            // Unpainted leaves inherit the volume's filament, never the triangle's dominant paint.
            *state = resolved
                .parts
                .iter()
                .find(|p| p.tri_start <= source && source < p.tri_end)
                .and_then(|p| p.extruder)
                .or(extruder)
                .unwrap_or(0);
        }
    }
    Ok(output)
}

fn paint_dialect(doc: &Document) -> splitter_paint::Dialect {
    use splitter_paint::Dialect;
    let application = doc.application().unwrap_or_default().to_ascii_lowercase();
    if application.contains("orca") {
        Dialect::OrcaSlicer
    } else if doc.structure() == splitter_3mf::document::Structure::Prusa {
        Dialect::PrusaSlicer
    } else {
        Dialect::BambuStudio
    }
}

pub(crate) fn split_part(
    doc: &Document,
    object: &BuildObject,
    mesh: &Mesh,
) -> Result<SplitPart, EngineError> {
    let mut local = mesh.clone();
    transform(
        &mut local,
        object
            .transform
            .inverse()
            .ok_or_else(|| unsupported("singular_transform"))?,
    );
    let mut part = SplitPart::new(object.object_id, to_shared(&local));
    part.name = object.name.clone();
    part.filament = object.extruder;
    part.plate = object.plate;
    // Core documents have no automatic paint writer; explicit columns also preserve the dialect.
    let dialect = paint_dialect(doc);
    let codes = (0..part.mesh.triangles.len())
        .map(|i| {
            let state = part.mesh.attr(i);
            let state = u16::try_from(state).map_err(|_| unsupported("paint_state_range"))?;
            if state == 0 {
                return Ok(None);
            }
            splitter_paint::encode_with(&splitter_paint::Node::Leaf(state), dialect)
                .map(Some)
                .map_err(|_| unsupported("paint_state_range"))
        })
        .collect::<Result<Vec<_>, EngineError>>()?;
    let name = if doc.structure() == splitter_3mf::document::Structure::Prusa {
        doc.root_model()
            .root_attrs
            .iter()
            .find(|(n, v)| n.starts_with("xmlns:") && v.contains("slic3r"))
            .map_or_else(
                || "slic3rpe:mmu_segmentation".into(),
                |(n, _)| format!("{}:mmu_segmentation", &n[6..]),
            )
    } else {
        "paint_color".into()
    };
    part.columns
        .push(splitter_3mf::model::TriColumn::from_values(
            &name,
            codes.iter().map(|s| s.as_deref()),
        ));
    Ok(part)
}

/// Select from a fully split document so part counts/ids and origins stay identical across files.
/// Keep all plates (including empty ones) to preserve their numbering and world transforms.
pub(crate) fn select(
    doc: &Document,
    keep: &BTreeSet<u32>,
    generated: &BTreeSet<u32>,
) -> Result<Vec<u8>, EngineError> {
    let removed: BTreeSet<_> = generated.difference(keep).copied().collect();
    let kept: BTreeSet<u32> = doc
        .build_objects()
        .map_err(invalid)?
        .iter()
        .map(|b| b.object_id)
        .filter(|id| !removed.contains(id))
        .collect();
    // Also drops the objects and model files only the other parts used; otherwise every part
    // file would carry the meshes of all parts.
    let mut out = splitter_3mf::select::retain_objects(doc.clone(), &kept).map_err(invalid)?;
    let root = out.root_model_path().to_owned();
    let model = out.model_mut(&root).expect("root model");
    model.build_mut().children.retain(|n| match n {
        XmlNode::Element(e) if xml::local_name(&e.name) == "item" => !e
            .attr("objectid")
            .and_then(|s| s.parse().ok())
            .is_some_and(|id| removed.contains(&id)),
        _ => true,
    });
    model.resources_mut().retain(
        |r| !matches!(r, Resource::Object(o) if o.id().is_some_and(|id| removed.contains(&id))),
    );
    for name in [
        splitter_3mf::bambu::MODEL_SETTINGS,
        splitter_3mf::bambu::PRUSA_MODEL_CONFIG,
    ] {
        if let Some(mut cfg) = out.xml_entry(name).map_err(invalid)? {
            cfg.root.children.retain(|n| {
                !matches!(n, XmlNode::Element(e) if e.name == "object" &&
                e.attr("id").and_then(|s| s.parse().ok()).is_some_and(|id| removed.contains(&id)))
            });
            for e in cfg.root.elements_mut() {
                if e.name == "plate" || e.name == "assemble" {
                    e.children.retain(|n| match n {
                        XmlNode::Element(child) => {
                            let id = if child.name == "model_instance" {
                                splitter_3mf::bambu::meta(child, "object_id")
                            } else {
                                child.attr("object_id")
                            };
                            !id.and_then(|s| s.parse().ok())
                                .is_some_and(|id| removed.contains(&id))
                        }
                        _ => true,
                    });
                }
            }
            out.package.set(name, xml::write(&cfg));
        }
    }
    // Refresh the redundant origin collection; object records are authoritative.
    let origins = splitter_3mf::origin::origin_parts(&out).map_err(invalid)?;
    let records = origins
        .iter()
        .filter_map(|p| p.raw.as_deref())
        .collect::<Vec<_>>()
        .join(",");
    out.model_mut(&root).expect("root model").set_metadata(
        splitter_3mf::origin::ORIGIN_COLLECTION_KEY,
        &format!("[{records}]"),
    );
    if let Some(bytes) = out.package.get(splitter_3mf::split::SPLIT_INFO) {
        let mut info: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|_| EngineError::new(ErrorKind::Io).detail("invalid_split_info"))?;
        if let Some(parts) = info.get_mut("parts").and_then(|p| p.as_array_mut()) {
            parts.retain(|p| {
                !p["object_id"]
                    .as_u64()
                    .is_some_and(|id| removed.contains(&(id as u32)))
            });
        }
        out.package.set(
            splitter_3mf::split::SPLIT_INFO,
            serde_json::to_vec(&info).expect("split info serializes"),
        );
    }
    out.write()
        .map_err(|_| EngineError::new(ErrorKind::Io).detail("project_write_failed"))
}

/// Sets the build transform (millimetres, source -> bed) of every listed object, also in the
/// split information.
pub(crate) fn set_transforms(
    doc: &mut Document,
    transforms: &BTreeMap<u32, Transform>,
) -> Result<(), EngineError> {
    let root = doc.root_model_path().to_owned();
    let model = doc.model_mut(&root).expect("root model");
    let unit = model.unit().to_mm();
    for item in model.build_mut().elements_mut() {
        if let Some(t) = item
            .attr("objectid")
            .and_then(|s| s.parse().ok())
            .and_then(|id| transforms.get(&id))
        {
            let mut t = *t;
            for x in &mut t.0[9..] {
                *x /= unit;
            }
            item.set_attr("transform", t.to_string());
        }
    }
    if let Some(bytes) = doc.package.get(splitter_3mf::split::SPLIT_INFO) {
        let mut info: Value = serde_json::from_slice(bytes)
            .map_err(|_| EngineError::new(ErrorKind::Io).detail("invalid_split_info"))?;
        if let Some(parts) = info["parts"].as_array_mut() {
            for part in parts {
                if let Some(t) = part["object_id"]
                    .as_u64()
                    .and_then(|id| transforms.get(&(id as u32)))
                {
                    part["transform"] = json!(t.0);
                }
            }
        }
        doc.package.set(
            splitter_3mf::split::SPLIT_INFO,
            serde_json::to_vec(&info).expect("split info"),
        );
    }
    Ok(())
}
