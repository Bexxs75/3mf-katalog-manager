//! Open Packaging Conventions parts of a 3MF: `[Content_Types].xml` and relationship parts.

use crate::error::Result;
use crate::limits::Limits;
use crate::model::normalize_part_name;
use crate::package::Package;
use crate::xml::{self, XmlDocument, XmlElement, XmlNode};

pub const CONTENT_TYPES: &str = "[Content_Types].xml";
pub const ROOT_RELS: &str = "_rels/.rels";
pub const REL_MODEL: &str = "http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel";
pub const REL_THUMBNAIL: &str =
    "http://schemas.openxmlformats.org/package/2006/relationships/metadata/thumbnail";
const NS_RELS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const NS_TYPES: &str = "http://schemas.openxmlformats.org/package/2006/content-types";
pub const TYPE_MODEL: &str = "application/vnd.ms-package.3dmanufacturing-3dmodel+xml";
pub const TYPE_RELS: &str = "application/vnd.openxmlformats-package.relationships+xml";

/// One relationship of a `.rels` part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relationship {
    pub id: String,
    pub rel_type: String,
    /// Target as an archive entry name (no leading slash).
    pub target: String,
}

/// Name of the relationship part that belongs to a part (`3D/3dmodel.model` → `3D/_rels/3dmodel.model.rels`).
pub fn rels_name_for(part: &str) -> String {
    match part.rfind('/') {
        Some(i) => format!("{}/_rels/{}.rels", &part[..i], &part[i + 1..]),
        None => format!("_rels/{part}.rels"),
    }
}

/// Relationships of a `.rels` part; empty if the part is missing or unreadable.
pub fn relationships(package: &Package, rels_name: &str, limits: &Limits) -> Vec<Relationship> {
    let Some(e) = package.find_ci(rels_name) else {
        return Vec::new();
    };
    let Ok(doc) = xml::parse(&e.data, rels_name, limits) else {
        return Vec::new();
    };
    doc.root
        .elements()
        .filter(|r| xml::local_name(&r.name) == "Relationship")
        .map(|r| Relationship {
            id: r.attr("Id").unwrap_or_default().to_owned(),
            rel_type: r.attr("Type").unwrap_or_default().to_owned(),
            target: normalize_part_name(r.attr("Target").unwrap_or_default()),
        })
        .collect()
}

fn load_or_new(
    package: &Package,
    name: &str,
    root: &str,
    ns: &str,
    limits: &Limits,
) -> XmlDocument {
    package
        .find_ci(name)
        .and_then(|e| xml::parse(&e.data, name, limits).ok())
        .unwrap_or_else(|| XmlDocument {
            decl: Some(xml::DEFAULT_DECL.to_owned()),
            root: XmlElement::new(root).with("xmlns", ns),
            ..Default::default()
        })
}

fn store(package: &mut Package, name: &str, doc: &XmlDocument) {
    let actual = package
        .find_ci(name)
        .map(|e| e.name.clone())
        .unwrap_or_else(|| name.to_owned());
    package.set(&actual, xml::write(doc));
}

/// Removes all relationships whose target matches. Returns how many were removed.
pub fn remove_relationships(
    package: &mut Package,
    rels_name: &str,
    limits: &Limits,
    mut matches: impl FnMut(&str) -> bool,
) -> Result<usize> {
    if package.find_ci(rels_name).is_none() {
        return Ok(0);
    }
    let mut doc = load_or_new(package, rels_name, "Relationships", NS_RELS, limits);
    let before = doc.root.children.len();
    doc.root.children.retain(|c| match c {
        XmlNode::Element(r) => !matches(&normalize_part_name(r.attr("Target").unwrap_or_default())),
        _ => true,
    });
    let removed = before - doc.root.children.len();
    if removed > 0 {
        store(package, rels_name, &doc);
    }
    Ok(removed)
}

/// Adds a relationship unless the same target and type already exist.
pub fn add_relationship(
    package: &mut Package,
    rels_name: &str,
    target: &str,
    rel_type: &str,
    limits: &Limits,
) {
    let mut doc = load_or_new(package, rels_name, "Relationships", NS_RELS, limits);
    let exists = doc.root.elements().any(|r| {
        normalize_part_name(r.attr("Target").unwrap_or_default()) == target
            && r.attr("Type") == Some(rel_type)
    });
    if exists {
        return;
    }
    let mut n = doc.root.elements().count() + 1;
    let id = loop {
        let id = format!("rel-{n}");
        if !doc.root.elements().any(|r| r.attr("Id") == Some(&id)) {
            break id;
        }
        n += 1;
    };
    doc.root.push(
        XmlElement::new("Relationship")
            .with("Target", format!("/{target}"))
            .with("Id", id)
            .with("Type", rel_type),
    );
    store(package, rels_name, &doc);
}

/// Makes sure `[Content_Types].xml` declares the extension.
pub fn ensure_content_type(
    package: &mut Package,
    extension: &str,
    content_type: &str,
    limits: &Limits,
) {
    let mut doc = load_or_new(package, CONTENT_TYPES, "Types", NS_TYPES, limits);
    let known = doc.root.elements().any(|d| {
        xml::local_name(&d.name) == "Default"
            && d.attr("Extension")
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    });
    if known && package.find_ci(CONTENT_TYPES).is_some() {
        return;
    }
    if !known {
        doc.root.push(
            XmlElement::new("Default")
                .with("Extension", extension)
                .with("ContentType", content_type),
        );
    }
    if package.find_ci(CONTENT_TYPES).is_none() {
        // The content types part goes first.
        package.entries.insert(
            0,
            crate::package::Entry::new(CONTENT_TYPES, xml::write(&doc)),
        );
    } else {
        store(package, CONTENT_TYPES, &doc);
    }
}

/// Removes `<Override>` entries for parts that no longer exist.
pub fn drop_overrides(package: &mut Package, limits: &Limits, mut gone: impl FnMut(&str) -> bool) {
    if package.find_ci(CONTENT_TYPES).is_none() {
        return;
    }
    let mut doc = load_or_new(package, CONTENT_TYPES, "Types", NS_TYPES, limits);
    let before = doc.root.children.len();
    doc.root.children.retain(|c| match c {
        XmlNode::Element(o) if xml::local_name(&o.name) == "Override" => {
            !gone(&normalize_part_name(o.attr("PartName").unwrap_or_default()))
        }
        _ => true,
    });
    if doc.root.children.len() != before {
        store(package, CONTENT_TYPES, &doc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rels_and_types() {
        let l = Limits::small();
        let mut p = Package::default();
        ensure_content_type(&mut p, "rels", TYPE_RELS, &l);
        ensure_content_type(&mut p, "model", TYPE_MODEL, &l);
        ensure_content_type(&mut p, "MODEL", TYPE_MODEL, &l);
        add_relationship(&mut p, ROOT_RELS, "3D/3dmodel.model", REL_MODEL, &l);
        add_relationship(&mut p, ROOT_RELS, "3D/3dmodel.model", REL_MODEL, &l);
        add_relationship(&mut p, ROOT_RELS, "Metadata/plate_1.png", REL_THUMBNAIL, &l);
        let rels = relationships(&p, ROOT_RELS, &l);
        assert_eq!(rels.len(), 2);
        assert_eq!(rels[0].target, "3D/3dmodel.model");
        assert_ne!(rels[0].id, rels[1].id);
        assert_eq!(
            remove_relationships(&mut p, ROOT_RELS, &l, |t| t.ends_with(".png")).unwrap(),
            1
        );
        assert_eq!(relationships(&p, ROOT_RELS, &l).len(), 1);
        assert_eq!(p.entries[0].name, CONTENT_TYPES);
        let types = String::from_utf8(p.get(CONTENT_TYPES).unwrap().to_vec()).unwrap();
        assert_eq!(types.matches("Extension=").count(), 2);
        assert_eq!(
            rels_name_for("3D/3dmodel.model"),
            "3D/_rels/3dmodel.model.rels"
        );
    }
}
