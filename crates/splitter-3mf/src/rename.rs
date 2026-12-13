//! Renaming objects of a project: the name a slicer shows in its object list.
//!
//! The name lives in several places that have to agree: the `name` attribute of the `<object>` in the
//! model part, and the object (and, for an object of one part, that part) in `model_settings.config`
//! or `Slic3r_PE_model.config`. Slicers read the configuration first, so all of them are set.

use crate::bambu::{self, set_meta};
use crate::document::Document;
use crate::error::Result;
use crate::xml;
use std::collections::BTreeMap;

/// Sets the name of every object in `names` (object id → new name); ids the project does not have are
/// ignored. An object with a single part or volume gives that part the same name, because a slicer lists
/// only the object then and a part left with the old name would show up on its own once it is split.
pub fn rename_objects(doc: &mut Document, names: &BTreeMap<u32, String>) -> Result<()> {
    if names.is_empty() {
        return Ok(());
    }
    let paths: Vec<String> = doc.model_paths().map(str::to_owned).collect();
    for path in paths {
        let Some(model) = doc.model_mut(&path) else {
            continue;
        };
        for object in model.objects_mut() {
            if let Some(name) = object.id().and_then(|id| names.get(&id)) {
                xml::set_attr(&mut object.attrs, "name", name.clone());
            }
        }
    }
    for (entry, part_tag) in [
        (bambu::MODEL_SETTINGS, "part"),
        (bambu::PRUSA_MODEL_CONFIG, "volume"),
    ] {
        let Some(mut cfg) = doc.xml_entry(entry)? else {
            continue;
        };
        let mut changed = false;
        for object in cfg.root.elements_mut().filter(|e| e.name == "object") {
            let Some(name) = object
                .attr("id")
                .and_then(|v| v.trim().parse::<u32>().ok())
                .and_then(|id| names.get(&id))
            else {
                continue;
            };
            set_meta(object, "name", name);
            let mut parts: Vec<_> = object
                .elements_mut()
                .filter(|e| e.name == part_tag)
                .collect();
            if let [only] = parts.as_mut_slice() {
                set_meta(only, "name", name);
            }
            changed = true;
        }
        if changed {
            doc.package.set(entry, xml::write(&cfg));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESH: &str = r#"<mesh><vertices><vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/><vertex x="0" y="0" z="1"/></vertices><triangles><triangle v1="0" v2="1" v3="2"/><triangle v1="0" v2="1" v3="3"/><triangle v1="1" v2="2" v3="3"/><triangle v1="0" v2="2" v3="3"/></triangles></mesh>"#;

    fn project(settings: Option<&str>) -> Document {
        let model = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?><model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model" name="Quader">{MESH}</object><object id="2" type="model" name="Dowel 1">{MESH}</object></resources><build><item objectid="1"/><item objectid="2"/></build></model>"#
        );
        let mut package = crate::package::Package::default();
        package.set("[Content_Types].xml", br#"<?xml version="1.0"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="model" ContentType="application/vnd.ms-package.3dmanufacturing-3dmodel+xml"/></Types>"#.to_vec());
        package.set("_rels/.rels", br#"<?xml version="1.0"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Target="/3D/3dmodel.model" Id="rel0" Type="http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel"/></Relationships>"#.to_vec());
        package.set("3D/3dmodel.model", model.into_bytes());
        if let Some(settings) = settings {
            package.set(bambu::MODEL_SETTINGS, settings.as_bytes().to_vec());
        }
        Document::from_package(package, &crate::Limits::default()).expect("project reads")
    }

    const SETTINGS: &str = r#"<?xml version="1.0" encoding="UTF-8"?><config><object id="1"><metadata key="name" value="Quader"/><metadata key="extruder" value="1"/><part id="1" subtype="normal_part"><metadata key="name" value="Quader"/></part></object><object id="2"><metadata key="name" value="Dowel 1"/><part id="1" subtype="normal_part"><metadata key="name" value="Dowel 1"/></part></object></config>"#;

    #[test]
    fn renames_the_object_everywhere_and_leaves_the_others_alone() {
        let mut doc = project(Some(SETTINGS));
        let names = BTreeMap::from([(1, "Quader_Teil01".to_owned())]);
        rename_objects(&mut doc, &names).unwrap();
        let written = Document::read(&doc.write().unwrap()).unwrap();
        let objects = written.build_objects().unwrap();
        let by_id = |id: u32| {
            objects
                .iter()
                .find(|o| o.object_id == id)
                .and_then(|o| o.name.clone())
        };
        assert_eq!(by_id(1).as_deref(), Some("Quader_Teil01"));
        assert_eq!(by_id(2).as_deref(), Some("Dowel 1"));
        assert_eq!(
            written.root_model().object(1).and_then(|o| o.name()),
            Some("Quader_Teil01")
        );
        let settings = written.xml_entry(bambu::MODEL_SETTINGS).unwrap().unwrap();
        let object = settings.root.elements_named("object").next().unwrap();
        let part = object.first("part").unwrap();
        assert_eq!(bambu::meta(part, "name"), Some("Quader_Teil01"));
        assert_eq!(bambu::meta(object, "extruder"), Some("1"));
    }

    #[test]
    fn a_project_without_a_configuration_is_renamed_in_the_model() {
        let mut doc = project(None);
        rename_objects(&mut doc, &BTreeMap::from([(2, "Stift".to_owned())])).unwrap();
        assert_eq!(
            doc.build_objects().unwrap()[1].name.as_deref(),
            Some("Stift")
        );
    }

    #[test]
    fn unknown_ids_and_an_empty_map_change_nothing() {
        let mut doc = project(Some(SETTINGS));
        let before = doc.build_objects().unwrap();
        rename_objects(&mut doc, &BTreeMap::new()).unwrap();
        rename_objects(&mut doc, &BTreeMap::from([(99, "x".to_owned())])).unwrap();
        assert_eq!(doc.build_objects().unwrap(), before);
    }
}
