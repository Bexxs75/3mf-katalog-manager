//! Minimal reader and rewriter for the meshes of a 3MF `.model` part.
//!
//! Spike-grade on purpose: it finds `<object>`, `<vertex>` and `<triangle>`
//! tags by text search and relies on what the slicers write (no `>` inside
//! attribute values, no CDATA or comments around mesh tags). The catalogue's
//! own XML reader replaces it once the splitter moves into that workspace.
//! What matters here is that paint values can be replaced in place while
//! every other byte of the document stays as it was.

use crate::subdivide::Mesh;
use std::ops::Range;

/// Colour paint of Bambu Studio and OrcaSlicer.
pub const PAINT_COLOR: &str = "paint_color";
/// Colour paint of PrusaSlicer.
pub const MMU_SEGMENTATION: &str = "slic3rpe:mmu_segmentation";

#[derive(Debug, Clone, Default)]
pub struct ScannedObject {
    /// The `id` attribute of the `<object>`; empty when it has none.
    pub id: String,
    pub mesh: Mesh,
    /// Per triangle: where its paint value stands in the document.
    pub paint: Vec<Option<Range<usize>>>,
}

/// Byte range of the value of attribute `name` inside `tag`.
fn attribute(tag: &str, name: &str) -> Option<Range<usize>> {
    let bytes = tag.as_bytes();
    let mut from = 0;
    while let Some(found) = tag[from..].find(name) {
        let start = from + found;
        let end = start + name.len();
        from = end;
        if start == 0 || !bytes[start - 1].is_ascii_whitespace() || bytes.get(end) != Some(&b'=') {
            continue;
        }
        let quote = *bytes.get(end + 1)?;
        if quote != b'"' && quote != b'\'' {
            continue;
        }
        let close = tag[end + 2..].find(quote as char)?;
        return Some(end + 2..end + 2 + close);
    }
    None
}

/// Calls `visit` with the name, the text and the document offset of every
/// tag (`<name ...>`, without the angle brackets).
fn for_each_tag<'a>(xml: &'a str, mut visit: impl FnMut(&'a str, &'a str, usize)) {
    let mut at = 0;
    while let Some(open) = xml[at..].find('<') {
        let start = at + open + 1;
        let Some(close) = xml[start..].find('>') else {
            return;
        };
        let tag = &xml[start..start + close];
        let name_end = tag
            .find(|c: char| c.is_ascii_whitespace() || c == '/')
            .unwrap_or(tag.len());
        // An end tag has an empty name here and keeps its slash in the text.
        visit(
            if tag.starts_with('/') {
                tag
            } else {
                &tag[..name_end]
            },
            tag,
            start,
        );
        at = start + close + 1;
    }
}

/// Reads the mesh of every `<object>` and locates the values of the
/// triangle attribute `paint_attribute`.
pub fn scan_objects(xml: &str, paint_attribute: &str) -> Vec<ScannedObject> {
    let mut objects: Vec<ScannedObject> = Vec::new();
    let mut inside = false;
    for_each_tag(xml, |name, tag, offset| match name {
        "object" => {
            inside = true;
            let id = attribute(tag, "id")
                .map(|r| tag[r].to_owned())
                .unwrap_or_default();
            objects.push(ScannedObject {
                id,
                ..ScannedObject::default()
            });
        }
        "/object" => inside = false,
        "vertex" if inside => {
            let coordinate = |axis| {
                attribute(tag, axis)
                    .and_then(|r| tag[r].trim().parse::<f64>().ok())
                    .unwrap_or(f64::NAN)
            };
            if let Some(object) = objects.last_mut() {
                object
                    .mesh
                    .vertices
                    .push([coordinate("x"), coordinate("y"), coordinate("z")]);
            }
        }
        "triangle" if inside => {
            let corner = |v| {
                attribute(tag, v)
                    .and_then(|r| tag[r].trim().parse::<u32>().ok())
                    .unwrap_or(u32::MAX)
            };
            if let Some(object) = objects.last_mut() {
                object
                    .mesh
                    .triangles
                    .push([corner("v1"), corner("v2"), corner("v3")]);
                object.paint.push(
                    attribute(tag, paint_attribute).map(|r| offset + r.start..offset + r.end),
                );
            }
        }
        _ => {}
    });
    objects
}

/// Returns the document with every value of the triangle attribute
/// `paint_attribute` replaced by what `replace` returns for it. Everything
/// else is copied byte for byte.
pub fn rewrite_paint(
    xml: &str,
    paint_attribute: &str,
    mut replace: impl FnMut(&str) -> String,
) -> String {
    let mut out = String::with_capacity(xml.len());
    let mut copied = 0;
    for_each_tag(xml, |name, tag, offset| {
        if name != "triangle" {
            return;
        }
        if let Some(range) = attribute(tag, paint_attribute) {
            out.push_str(&xml[copied..offset + range.start]);
            out.push_str(&replace(&tag[range.clone()]));
            copied = offset + range.end;
        }
    });
    out.push_str(&xml[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns:slic3rpe="http://schemas.slic3r.org/3mf/2017/06">
 <resources>
  <object id="7" type="model">
   <mesh>
    <vertices>
     <vertex x="0" y="0" z="0"/>
     <vertex x="10" y="0" z="0"/>
     <vertex x="0" y="-2.5e1" z="0"/>
    </vertices>
    <triangles>
     <triangle v1="0" v2="1" v3="2" paint_color="0C486"/>
     <triangle v1="2" v2="1" v3="0"/>
     <triangle v1="0" v2="1" v3="2" paint_supports="4" paint_color="8" />
    </triangles>
   </mesh>
  </object>
 </resources>
</model>"#;

    #[test]
    fn scans_meshes_and_paint_positions() {
        let objects = scan_objects(MODEL, PAINT_COLOR);
        assert_eq!(objects.len(), 1);
        let object = &objects[0];
        assert_eq!(object.id, "7");
        assert_eq!(object.mesh.vertices[2], [0.0, -25.0, 0.0]);
        assert_eq!(object.mesh.triangles, vec![[0, 1, 2], [2, 1, 0], [0, 1, 2]]);
        let values: Vec<Option<&str>> = object
            .paint
            .iter()
            .map(|r| r.clone().map(|r| &MODEL[r]))
            .collect();
        assert_eq!(values, vec![Some("0C486"), None, Some("8")]);
    }

    #[test]
    fn attribute_names_must_match_whole() {
        let objects = scan_objects(MODEL, "color");
        assert!(objects[0].paint.iter().all(Option::is_none));
        assert_eq!(
            scan_objects(MODEL, MMU_SEGMENTATION)[0].paint,
            vec![None, None, None]
        );
    }

    #[test]
    fn rewriting_touches_only_the_paint_values() {
        assert_eq!(rewrite_paint(MODEL, PAINT_COLOR, str::to_owned), MODEL);
        let changed = rewrite_paint(MODEL, PAINT_COLOR, |old| format!("[{old}]"));
        assert_eq!(
            changed,
            MODEL
                .replace("\"0C486\"", "\"[0C486]\"")
                .replace("paint_color=\"8\"", "paint_color=\"[8]\"")
        );
    }
}
