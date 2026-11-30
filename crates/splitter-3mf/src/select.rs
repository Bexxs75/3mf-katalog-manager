//! Keeping only some objects of a project: the splitter works on one figure of a file that
//! holds several, and the others must not end up in its parts.
//!
//! The build items of the other objects go, with their entries in `model_settings.config` or
//! `Slic3r_PE_model.config` (object records, plate and assembly instances). Objects only they
//! used are removed, a model part that becomes empty with its relationship. Everything else
//! (project settings, filaments, plates) stays, so the kept objects keep their place and plate.

use crate::bambu;
use crate::document::Document;
use crate::error::{Error, Result};
use crate::model::Resource;
use crate::opc;
use crate::xml::{self, XmlNode};
use std::collections::BTreeSet;

/// The document with only the build items of `keep` (object ids of the root model's build).
/// Every id must name a build object, and at least one must remain.
pub fn retain_objects(mut doc: Document, keep: &BTreeSet<u32>) -> Result<Document> {
    let builds = doc.build_objects()?;
    if keep.is_empty()
        || keep
            .iter()
            .any(|id| !builds.iter().any(|b| b.object_id == *id))
    {
        return Err(Error::Invalid("unknown object".into()));
    }
    let removed: BTreeSet<u32> = builds
        .iter()
        .map(|b| b.object_id)
        .filter(|id| !keep.contains(id))
        .collect();
    if removed.is_empty() {
        return Ok(doc);
    }
    let gone = |id: Option<u32>| id.is_some_and(|id| removed.contains(&id));
    let before = crate::split::reachable(
        &doc,
        &builds
            .iter()
            .filter(|b| removed.contains(&b.object_id))
            .map(|b| (b.model_path.clone(), b.object_id))
            .collect::<Vec<_>>(),
    );
    let root = doc.root_model_path().to_owned();
    doc.model_mut(&root)
        .expect("root model")
        .build_mut()
        .children
        .retain(|n| match n {
            XmlNode::Element(e) if xml::local_name(&e.name) == "item" => {
                !gone(e.attr("objectid").and_then(|s| s.parse().ok()))
            }
            _ => true,
        });
    for name in [bambu::MODEL_SETTINGS, bambu::PRUSA_MODEL_CONFIG] {
        let Some(mut cfg) = doc.xml_entry(name)? else {
            continue;
        };
        cfg.root.children.retain(|n| {
            !matches!(n, XmlNode::Element(e) if e.name == "object"
                && gone(e.attr("id").and_then(|s| s.parse().ok())))
        });
        for e in cfg.root.elements_mut() {
            if e.name == "plate" || e.name == "assemble" {
                e.children.retain(|n| match n {
                    XmlNode::Element(child) => {
                        let id = if child.name == "model_instance" {
                            bambu::meta(child, "object_id")
                        } else {
                            child.attr("object_id")
                        };
                        !gone(id.and_then(|s| s.parse().ok()))
                    }
                    _ => true,
                });
            }
        }
        doc.package.set(name, xml::write(&cfg));
    }
    // Objects (and model parts) only the removed items used.
    let still = crate::split::reachable(
        &doc,
        &doc.build_objects()?
            .into_iter()
            .map(|b| (b.model_path, b.object_id))
            .collect::<Vec<_>>(),
    );
    let mut gone_models: Vec<String> = Vec::new();
    for (path, id) in before.difference(&still) {
        let Some(m) = doc.models.get_mut(path) else {
            continue;
        };
        m.resources_mut()
            .retain(|r| !matches!(r, Resource::Object(o) if o.id() == Some(*id)));
        doc.dirty.insert(path.clone());
        if *path != root && m.objects().next().is_none() && !gone_models.contains(path) {
            gone_models.push(path.clone());
        }
    }
    if !gone_models.is_empty() {
        let limits = doc.limits.clone();
        let root_rels = opc::rels_name_for(&root);
        for path in &gone_models {
            doc.remove_model(path);
        }
        opc::remove_relationships(&mut doc.package, &root_rels, &limits, |t| {
            gone_models.iter().any(|g| g.eq_ignore_ascii_case(t))
        })?;
        opc::drop_overrides(&mut doc.package, &limits, |t| {
            gone_models.iter().any(|g| g.eq_ignore_ascii_case(t))
        });
    }
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use splitter_mesh::Mesh;

    fn cube(offset: f64) -> Mesh {
        let mut positions = Vec::new();
        for i in 0..8 {
            positions.push([
                offset + f64::from(i & 1) * 10.0,
                f64::from((i >> 1) & 1) * 10.0,
                f64::from((i >> 2) & 1) * 10.0,
            ]);
        }
        let triangles = vec![
            [0, 2, 1],
            [1, 2, 3],
            [4, 5, 6],
            [5, 7, 6],
            [0, 1, 4],
            [1, 5, 4],
            [2, 6, 3],
            [3, 6, 7],
            [0, 4, 2],
            [2, 4, 6],
            [1, 3, 5],
            [3, 7, 5],
        ];
        Mesh {
            tri_attr: vec![0; triangles.len()],
            positions,
            triangles,
        }
    }

    #[test]
    fn keeps_only_the_chosen_objects() {
        let (a, b, c) = (cube(0.0), cube(20.0), cube(40.0));
        let doc = Document::from_meshes(&[("A", &a), ("B", &b), ("C", &c)]).unwrap();
        let ids: Vec<u32> = doc
            .build_objects()
            .unwrap()
            .iter()
            .map(|o| o.object_id)
            .collect();
        assert_eq!(ids.len(), 3);
        let keep = BTreeSet::from([ids[1]]);
        let kept = retain_objects(doc, &keep).unwrap();
        let bytes = kept.write().unwrap();
        let again = Document::read(&bytes).unwrap();
        let objects = again.build_objects().unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].object_id, ids[1]);
        assert_eq!(objects[0].name.as_deref(), Some("B"));
        // The other meshes are gone from the file, not just from the build.
        assert_eq!(again.root_model().objects().count(), 1);
    }

    #[test]
    fn refuses_unknown_or_no_objects() {
        let a = cube(0.0);
        let doc = Document::from_meshes(&[("A", &a)]).unwrap();
        assert!(retain_objects(doc.clone(), &BTreeSet::new()).is_err());
        assert!(retain_objects(doc, &BTreeSet::from([999])).is_err());
    }

    #[test]
    fn keeping_everything_changes_nothing() {
        let (a, b) = (cube(0.0), cube(20.0));
        let doc = Document::from_meshes(&[("A", &a), ("B", &b)]).unwrap();
        let all: BTreeSet<u32> = doc
            .build_objects()
            .unwrap()
            .iter()
            .map(|o| o.object_id)
            .collect();
        let before = doc.write().unwrap();
        let kept = retain_objects(doc, &all).unwrap();
        assert_eq!(kept.write().unwrap(), before);
    }
}
