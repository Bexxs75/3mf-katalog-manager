use std::collections::{BTreeMap, HashMap, HashSet};
use std::io::BufRead;

use quick_xml::events::{BytesStart, Event};
use quick_xml::reader::Reader;
use quick_xml::XmlVersion;

use super::error::ThreeMfError;
use super::geometry::Matrix3x4;
use super::paint::Dialect;

// Bound mesh allocations independently of XML size, including vertex-only objects.
const MAX_VERTICES: usize = 40_000_000;
const MAX_TRIANGLES: usize = 60_000_000;
/// The one ceiling for the 3D preview (3MF, STL, OBJ; STEP has its own, lower one). Measured in the
/// real viewer (issue #133): at 6 million triangles the browser holds about 0.4 to 0.5 GB more
/// (1.2 GB for an unwelded mesh) with a JS heap of 16 MB, and loading takes well under a second.
pub const MAX_PREVIEW_TRIANGLES: usize = 6_000_000;

// Element counts per model file. Real projects stay far below these; without them a
// small compressed file can expand into tens of millions of heap-allocated structs.
const MAX_BUILD_ITEMS: usize = 1_000_000;
const MAX_OBJECTS: usize = 1_000_000;
const MAX_COMPONENTS: usize = 1_000_000;
const MAX_MATERIALS: usize = 1_000_000;
const MAX_METADATA_ENTRIES: usize = 100_000;
/// Longer metadata values are cut: the value is display text, so an import of a
/// real file keeps working while a single node cannot grow without bound.
const MAX_METADATA_VALUE_BYTES: usize = 64 * 1024;
/// A single start/empty tag with all its attributes.
const MAX_TAG_BYTES: usize = 1024 * 1024;
/// Bytes the reader may buffer for one XML event (tag, text node, comment).
const MAX_EVENT_BYTES: usize = 4 * 1024 * 1024;

fn limit_error(what: &str, max: usize) -> ThreeMfError {
    ThreeMfError::ResourceLimitExceeded(format!("more than {max} {what} in model file"))
}

/// Bound what quick-xml can buffer between two completed events.
struct EventLimitReader<R> {
    inner: R,
    run: usize,
}

impl<R> EventLimitReader<R> {
    fn remaining(&self) -> std::io::Result<usize> {
        // Allow one extra byte to detect overflow even with a large input buffer.
        if self.run > MAX_EVENT_BYTES {
            return Err(std::io::Error::other("xml event too large"));
        }
        Ok(MAX_EVENT_BYTES + 1 - self.run)
    }
}

impl<R: std::io::Read> std::io::Read for EventLimitReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = buf.len().min(self.remaining()?);
        let n = self.inner.read(&mut buf[..len])?;
        self.run += n;
        Ok(n)
    }
}

impl<R: BufRead> BufRead for EventLimitReader<R> {
    fn fill_buf(&mut self) -> std::io::Result<&[u8]> {
        let remaining = self.remaining()?;
        let buf = self.inner.fill_buf()?;
        Ok(&buf[..buf.len().min(remaining)])
    }

    fn consume(&mut self, amt: usize) {
        self.run += amt;
        self.inner.consume(amt);
    }
}

#[cfg(test)]
thread_local! {
    static TEST_MESH_LIMITS: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
}

fn mesh_limits() -> (usize, usize) {
    #[cfg(test)]
    if let Some(limits) = TEST_MESH_LIMITS.with(|c| c.get()) {
        return limits;
    }
    (MAX_VERTICES, MAX_TRIANGLES)
}

/// Area share per paint state of one subdivided triangle.
pub type PaintAreas = Box<[(u8, f32)]>;

#[derive(Debug, Default, Clone)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    pub properties: Vec<(Option<String>, Option<usize>)>,
    /// Slicer paint state per triangle (see `paint`), empty when nothing is
    /// painted. Only read for the preview.
    pub paint: Vec<u8>,
    /// Area shares of subdivided painted triangles by triangle index, kept
    /// until the part's filament is known. Unsplit triangles need only `paint`.
    pub paint_areas: Vec<(u32, PaintAreas)>,
    /// At least one painted triangle was subdivided and is simplified.
    pub paint_split: bool,
    /// At least one paint string could not be decoded.
    pub paint_unreadable: bool,
}

#[derive(Debug, Clone)]
pub struct Component {
    pub object_id: String,
    pub path: Option<String>,
    pub transform: Option<Matrix3x4>,
}

#[derive(Debug, Default, Clone)]
pub struct Object {
    pub object_type: Option<String>,
    pub name: Option<String>,
    pub pid: Option<String>,
    pub pindex: Option<usize>,
    pub mesh: Option<Mesh>,
    pub components: Vec<Component>,
}

#[derive(Debug, Clone)]
pub struct BuildItem {
    pub object_id: String,
    pub path: Option<String>,
    pub transform: Option<Matrix3x4>,
}

#[derive(Debug, Clone)]
pub struct Material {
    pub name: String,
    pub display_color: Option<String>,
}

#[derive(Debug, Default)]
pub struct ParsedModel {
    pub objects: HashMap<String, Object>,
    pub build_items: Vec<BuildItem>,
    pub metadata: BTreeMap<String, String>,
    pub materials: Vec<Material>,
    pub material_groups: HashMap<String, Vec<Material>>,
    /// Ids of `<colorgroup>` resources, which the preview does not render.
    pub color_groups: HashSet<String>,
}

fn local_name(qname: &[u8]) -> &str {
    let s = std::str::from_utf8(qname).unwrap_or("");
    match s.rfind(':') {
        Some(idx) => &s[idx + 1..],
        None => s,
    }
}

/// Paint strings are only needed by the preview, so the import skips them.
fn record_paint(mesh: &mut Mesh, e: &BytesStart, dialect: super::paint::Dialect) {
    let code = e.attributes().flatten().find_map(|a| {
        matches!(
            local_name(a.key.as_ref()),
            "paint_color" | "mmu_segmentation"
        )
        .then(|| {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
        .flatten()
    });
    let state = match code
        .as_deref()
        .map(str::trim)
        .filter(|code| !code.is_empty())
    {
        None => 0,
        Some(code) => match super::paint::decode(code, dialect) {
            Some(paint) if paint.split => {
                mesh.paint_split = true;
                let state = super::paint::dominant(&paint.areas, 0);
                mesh.paint_areas.push((
                    (mesh.triangles.len() - 1) as u32,
                    paint.areas.into_boxed_slice(),
                ));
                state
            }
            Some(paint) => paint.areas.first().map_or(0, |(state, _)| *state),
            None => {
                mesh.paint_unreadable = true;
                0
            }
        },
    };
    // Allocate only once the first painted triangle shows up; from then on
    // every triangle gets an entry.
    if state != 0 || !mesh.paint.is_empty() {
        mesh.paint.resize(mesh.triangles.len() - 1, 0);
        mesh.paint.push(state);
    }
}

fn get_attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes().flatten().find_map(|a| {
        if local_name(a.key.as_ref()) == name {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        } else {
            None
        }
    })
}

fn model_id(e: &BytesStart, name: &str) -> Result<String, ThreeMfError> {
    Ok(optional_model_id(e, name)?.unwrap_or_default())
}

fn optional_model_id(e: &BytesStart, name: &str) -> Result<Option<String>, ThreeMfError> {
    let id = get_attr(e, name);
    if id.as_ref().is_some_and(|id| id.len() > 256) {
        return Err(limit_error("bytes in one id", 256));
    }
    Ok(id)
}

fn reference_path(e: &BytesStart) -> Result<Option<String>, ThreeMfError> {
    let path = get_attr(e, "path");
    if path.as_ref().is_some_and(|p| p.len() > 1024) {
        return Err(limit_error("bytes in one model path", 1024));
    }
    Ok(path.map(|p| p.trim_start_matches('/').to_string()))
}

#[derive(Default)]
struct ParseCtx {
    model: ParsedModel,
    vertices: usize,
    triangles: usize,
    objects: usize,
    components: usize,
    materials: usize,
    metadata_entries: usize,
    limits: (usize, usize),
    paint: bool,
    /// How the producing slicer writes paint states above 17; set from the
    /// `Application` entry (the root model names it before any mesh).
    paint_dialect: super::paint::Dialect,
    current_object: Option<(String, Object)>,
    current_mesh: Option<Mesh>,
    in_vertices: bool,
    in_triangles: bool,
    current_basematerials: Option<Vec<Material>>,
    basematerials_id: String,
    pending_metadata_name: Option<String>,
    metadata_text: String,
}

fn handle_start(ctx: &mut ParseCtx, name: &str, e: &BytesStart) -> Result<(), ThreeMfError> {
    if e.len() > MAX_TAG_BYTES {
        return Err(limit_error("bytes in one XML tag", MAX_TAG_BYTES));
    }
    match name {
        "object" => {
            if ctx.objects >= MAX_OBJECTS {
                return Err(limit_error("objects", MAX_OBJECTS));
            }
            ctx.objects += 1;
            let id = model_id(e, "id")?;
            let object_type = get_attr(e, "type");
            ctx.current_object = Some((
                id,
                Object {
                    object_type,
                    name: get_attr(e, "name"),
                    pid: optional_model_id(e, "pid")?,
                    pindex: get_attr(e, "pindex").and_then(|v| v.parse().ok()),
                    mesh: None,
                    components: Vec::new(),
                },
            ));
        }
        "mesh" => {
            ctx.current_mesh = Some(Mesh::default());
        }
        "vertices" => ctx.in_vertices = true,
        "vertex" => {
            if ctx.in_vertices {
                if let Some(mesh) = ctx.current_mesh.as_mut() {
                    if ctx.vertices >= ctx.limits.0 {
                        return Err(ThreeMfError::ResourceLimitExceeded(format!(
                            "more than {} vertices in model file",
                            ctx.limits.0
                        )));
                    }
                    ctx.vertices += 1;
                    let x = get_attr(e, "x").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    let y = get_attr(e, "y").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    let z = get_attr(e, "z").and_then(|v| v.parse().ok()).unwrap_or(0.0);
                    mesh.vertices.push([x, y, z]);
                }
            }
        }
        "triangles" => ctx.in_triangles = true,
        "triangle" => {
            if ctx.in_triangles {
                if let Some(mesh) = ctx.current_mesh.as_mut() {
                    if ctx.triangles >= ctx.limits.1 {
                        return Err(ThreeMfError::ResourceLimitExceeded(format!(
                            "more than {} triangles in model file",
                            ctx.limits.1
                        )));
                    }
                    ctx.triangles += 1;
                    // A missing or unreadable index must not silently become vertex 0.
                    let index = |name: &str| {
                        get_attr(e, name)
                            .and_then(|v| v.trim().parse::<u32>().ok())
                            .ok_or_else(|| {
                                ThreeMfError::InvalidGeometry(format!(
                                    "triangle without a valid {name}"
                                ))
                            })
                    };
                    mesh.triangles
                        .push([index("v1")?, index("v2")?, index("v3")?]);
                    mesh.properties.push((
                        optional_model_id(e, "pid")?,
                        get_attr(e, "p1").and_then(|v| v.parse().ok()),
                    ));
                    if ctx.paint {
                        record_paint(mesh, e, ctx.paint_dialect);
                    }
                }
            }
        }
        "component" => {
            if ctx.components >= MAX_COMPONENTS {
                return Err(limit_error("components", MAX_COMPONENTS));
            }
            ctx.components += 1;
            if let Some((_, obj)) = ctx.current_object.as_mut() {
                let object_id = model_id(e, "objectid")?;
                let path = reference_path(e)?;
                let transform = get_attr(e, "transform")
                    .map(|t| Matrix3x4::parse(&t))
                    .transpose()?;
                obj.components.push(Component {
                    object_id,
                    path,
                    transform,
                });
            }
        }
        "item" => {
            if ctx.model.build_items.len() >= MAX_BUILD_ITEMS {
                return Err(limit_error("build items", MAX_BUILD_ITEMS));
            }
            let object_id = model_id(e, "objectid")?;
            let path = reference_path(e)?;
            let transform = get_attr(e, "transform")
                .map(|t| Matrix3x4::parse(&t))
                .transpose()?;
            ctx.model.build_items.push(BuildItem {
                object_id,
                path,
                transform,
            });
        }
        "basematerials" => {
            ctx.basematerials_id = model_id(e, "id")?;
            ctx.current_basematerials = Some(Vec::new());
        }
        "colorgroup" => {
            ctx.model.color_groups.insert(model_id(e, "id")?);
        }
        "base" => {
            if ctx.materials >= MAX_MATERIALS {
                return Err(limit_error("base materials", MAX_MATERIALS));
            }
            ctx.materials += 1;
            if let Some(materials) = ctx.current_basematerials.as_mut() {
                let name = get_attr(e, "name").unwrap_or_default();
                let display_color = get_attr(e, "displaycolor");
                materials.push(Material {
                    name,
                    display_color,
                });
            }
        }
        "metadata" => {
            if ctx.metadata_entries >= MAX_METADATA_ENTRIES {
                return Err(limit_error("metadata entries", MAX_METADATA_ENTRIES));
            }
            ctx.metadata_entries += 1;
            ctx.pending_metadata_name = get_attr(e, "name");
            ctx.metadata_text.clear();
        }
        _ => {}
    }
    Ok(())
}

fn handle_end(ctx: &mut ParseCtx, name: &str) {
    match name {
        "vertices" => ctx.in_vertices = false,
        "triangles" => ctx.in_triangles = false,
        "mesh" => {
            if let Some((_, obj)) = ctx.current_object.as_mut() {
                obj.mesh = ctx.current_mesh.take();
            }
        }
        "object" => {
            if let Some((id, obj)) = ctx.current_object.take() {
                ctx.model.objects.insert(id, obj);
            }
        }
        "basematerials" => {
            if let Some(materials) = ctx.current_basematerials.take() {
                ctx.model.materials.extend(materials.clone());
                ctx.model
                    .material_groups
                    .insert(ctx.basematerials_id.clone(), materials);
            }
        }
        "metadata" => {
            if let Some(key) = ctx.pending_metadata_name.take() {
                let value = ctx.metadata_text.trim().to_string();
                if key == "Application" {
                    if let Some(dialect) = super::paint::Dialect::from_application(&value) {
                        ctx.paint_dialect = dialect;
                    }
                }
                ctx.model.metadata.insert(key, value);
            }
        }
        _ => {}
    }
}

// Retain the small-source entry point while production packages use readers.
#[allow(dead_code)]
pub fn parse_model_xml(xml: &str) -> Result<ParsedModel, ThreeMfError> {
    parse_model_xml_reader(xml.as_bytes())
}

pub fn parse_model_xml_reader<R: BufRead>(source: R) -> Result<ParsedModel, ThreeMfError> {
    parse_model_xml_reader_with_preview(source, None, Dialect::default())
}

/// `preview_cap` is the triangle ceiling of a preview read (`None`: not a preview).
pub(super) fn parse_model_xml_reader_with_preview<R: BufRead>(
    source: R,
    preview_cap: Option<usize>,
    dialect: Dialect,
) -> Result<ParsedModel, ThreeMfError> {
    let mut limits = mesh_limits();
    if let Some(cap) = preview_cap {
        limits.1 = limits.1.min(cap);
    }
    parse_model_xml_reader_with_limits(source, limits, preview_cap.is_some(), dialect)
}

/// `paint` keeps per-triangle paint strings, which only the preview needs.
/// `dialect` is the default for them until the file's own `Application` entry
/// names a slicer.
pub(super) fn parse_model_xml_reader_with_limits<R: BufRead>(
    source: R,
    limits: (usize, usize),
    paint: bool,
    dialect: Dialect,
) -> Result<ParsedModel, ThreeMfError> {
    let mut reader = Reader::from_reader(EventLimitReader {
        inner: source,
        run: 0,
    });
    let mut ctx = ParseCtx {
        limits,
        paint,
        paint_dialect: dialect,
        ..ParseCtx::default()
    };
    let mut buf = Vec::new();

    loop {
        let event = reader.read_event_into(&mut buf);
        if reader.get_ref().run > MAX_EVENT_BYTES {
            return Err(limit_error("bytes in one XML event", MAX_EVENT_BYTES));
        }
        let event = event?;
        reader.get_mut().run = 0;
        match event {
            Event::Eof => break,
            Event::Start(e) => {
                let name = local_name(e.name().as_ref()).to_string();
                handle_start(&mut ctx, &name, &e)?;
            }
            Event::Empty(e) => {
                let name = local_name(e.name().as_ref()).to_string();
                handle_start(&mut ctx, &name, &e)?;
                handle_end(&mut ctx, &name);
            }
            Event::Text(t) => {
                if ctx.pending_metadata_name.is_some() {
                    let text = t.decode().map_err(quick_xml::Error::from)?;
                    let room = MAX_METADATA_VALUE_BYTES.saturating_sub(ctx.metadata_text.len());
                    let mut cut = text.len().min(room);
                    while !text.is_char_boundary(cut) {
                        cut -= 1;
                    }
                    ctx.metadata_text.push_str(&text[..cut]);
                }
            }
            Event::End(e) => {
                let name = local_name(e.name().as_ref()).to_string();
                handle_end(&mut ctx, &name);
            }
            _ => {}
        }
        buf.clear();
    }

    for (id, object) in &ctx.model.objects {
        if let Some(mesh) = &object.mesh {
            validate_mesh(id, mesh)?;
        }
    }
    Ok(ctx.model)
}

/// Every consumer (volume, bounding box, render meshes) indexes `vertices` with
/// the triangle indices, so a model from an untrusted file is checked once here.
fn validate_mesh(object_id: &str, mesh: &Mesh) -> Result<(), ThreeMfError> {
    if mesh.vertices.iter().flatten().any(|c| !c.is_finite()) {
        return Err(ThreeMfError::InvalidGeometry(format!(
            "object {object_id}: non-finite coordinate"
        )));
    }
    let vertex_count = mesh.vertices.len();
    if let Some(bad) = mesh
        .triangles
        .iter()
        .flatten()
        .find(|&&i| i as usize >= vertex_count)
    {
        return Err(ThreeMfError::InvalidGeometry(format!(
            "object {object_id}: vertex index {bad} with {vertex_count} vertices"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_p_path_on_component_and_item_and_normalizes_leading_slash() {
        let xml = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06">
  <resources>
    <object id="1" type="model">
      <components>
        <component p:path="/3D/Objects/object_2.model" objectid="2"/>
      </components>
    </object>
  </resources>
  <build>
    <item p:path="/3D/Objects/object_1.model" objectid="5"/>
    <item objectid="1"/>
  </build>
</model>"##;

        let model = parse_model_xml(xml).expect("parse should succeed");

        let component = &model.objects.get("1").expect("object 1 present").components[0];
        assert_eq!(component.object_id, "2");
        assert_eq!(component.path.as_deref(), Some("3D/Objects/object_2.model"));

        assert_eq!(
            model.build_items[0].path.as_deref(),
            Some("3D/Objects/object_1.model")
        );
        assert_eq!(model.build_items[1].path, None);
    }

    fn mesh_model(vertices: &str, triangles: &str) -> String {
        format!(
            r#"<model unit="millimeter" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02"><resources><object id="1" type="model"><mesh><vertices>{vertices}</vertices><triangles>{triangles}</triangles></mesh></object></resources><build><item objectid="1"/></build></model>"#
        )
    }

    const THREE_VERTICES: &str =
        r#"<vertex x="0" y="0" z="0"/><vertex x="1" y="0" z="0"/><vertex x="0" y="1" z="0"/>"#;

    #[test]
    fn valid_triangle_is_accepted() {
        let model = parse_model_xml(&mesh_model(
            THREE_VERTICES,
            r#"<triangle v1="0" v2="1" v3="2"/>"#,
        ))
        .expect("valid mesh");
        assert_eq!(
            model.objects["1"].mesh.as_ref().unwrap().triangles,
            vec![[0, 1, 2]]
        );
    }

    #[test]
    fn triangle_index_past_the_last_vertex_is_rejected() {
        let xml = mesh_model(
            r#"<vertex x="0" y="0" z="0"/>"#,
            r#"<triangle v1="0" v2="1" v3="0"/>"#,
        );
        assert!(matches!(
            parse_model_xml(&xml),
            Err(ThreeMfError::InvalidGeometry(_))
        ));
    }

    #[test]
    fn triangle_with_huge_index_is_rejected() {
        let xml = mesh_model(
            THREE_VERTICES,
            r#"<triangle v1="0" v2="1" v3="4294967295"/>"#,
        );
        assert!(matches!(
            parse_model_xml(&xml),
            Err(ThreeMfError::InvalidGeometry(_))
        ));
    }

    #[test]
    fn triangle_without_vertices_is_rejected() {
        let xml = mesh_model("", r#"<triangle v1="0" v2="0" v3="0"/>"#);
        assert!(matches!(
            parse_model_xml(&xml),
            Err(ThreeMfError::InvalidGeometry(_))
        ));
    }

    #[test]
    fn missing_or_negative_index_is_rejected_instead_of_becoming_zero() {
        for triangle in [
            r#"<triangle v1="0" v3="2"/>"#,
            r#"<triangle v1="0" v2="-1" v3="2"/>"#,
        ] {
            let xml = mesh_model(THREE_VERTICES, triangle);
            assert!(
                matches!(parse_model_xml(&xml), Err(ThreeMfError::InvalidGeometry(_))),
                "{triangle}"
            );
        }
    }

    #[test]
    fn non_finite_coordinate_is_rejected() {
        let vertices = r#"<vertex x="0" y="0" z="0"/><vertex x="NaN" y="0" z="0"/><vertex x="0" y="inf" z="0"/>"#;
        let xml = mesh_model(vertices, r#"<triangle v1="0" v2="1" v3="2"/>"#);
        assert!(matches!(
            parse_model_xml(&xml),
            Err(ThreeMfError::InvalidGeometry(_))
        ));
    }
}

#[cfg(test)]
mod material_tests {
    use super::*;

    #[test]
    fn records_object_and_triangle_properties_and_group_ids() {
        let model = parse_model_xml(
            r##"<model><resources>
          <basematerials id="7"><base name="Red" displaycolor="#FF000080"/></basematerials>
          <object id="1" name="Body" pid="7" pindex="0"><mesh><vertices>
          <vertex x="0"/><vertex x="1"/><vertex y="1"/>
          </vertices><triangles><triangle v1="0" v2="1" v3="2" pid="8" p1="1"/>
          </triangles></mesh></object></resources></model>"##,
        )
        .unwrap();
        let obj = &model.objects["1"];
        assert_eq!(obj.name.as_deref(), Some("Body"));
        assert_eq!(obj.pid.as_deref(), Some("7"));
        assert_eq!(obj.pindex, Some(0));
        assert_eq!(
            obj.mesh.as_ref().unwrap().properties,
            vec![(Some("8".into()), Some(1))]
        );
        assert_eq!(
            model.material_groups["7"][0].display_color.as_deref(),
            Some("#FF000080")
        );
    }
}

#[cfg(test)]
mod streaming_tests {
    use super::*;
    use std::io::BufReader;

    #[test]
    fn streaming_matches_small_sources_and_rejects_broken_xml() {
        for xml in [
            "<model><resources><object id='1'><components><component objectid='2' p:path='/3D/child.model'/></components></object></resources><build><item objectid='1'/></build></model>",
            "<model><resources><basematerials id='7'><base name='red' displaycolor='#FF0000'/></basematerials><object id='2' pid='7' pindex='0'><mesh><vertices><vertex x='1'/></vertices></mesh></object></resources></model>",
        ] {
            let a = parse_model_xml(xml).unwrap();
            let b = parse_model_xml_reader(BufReader::with_capacity(7, xml.as_bytes())).unwrap();
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
        }
        assert!(parse_model_xml_reader(BufReader::with_capacity(
            3,
            &b"<model><resources></model>"[..]
        ))
        .is_err());
    }

    #[test]
    fn twenty_megabyte_stream_is_read_in_blocks() {
        use std::io::{Read, Result};
        struct Blocks {
            remaining: usize,
            offset: usize,
            largest: usize,
            total: usize,
        }
        impl Read for Blocks {
            fn read(&mut self, buf: &mut [u8]) -> Result<usize> {
                self.largest = self.largest.max(buf.len());
                let n = buf.len().min(self.remaining);
                let block = b"<!-- bounded XML event -->";
                for byte in &mut buf[..n] {
                    *byte = block[self.offset % block.len()];
                    self.offset += 1;
                }
                self.remaining -= n;
                self.total += n;
                Ok(n)
            }
        }
        let size = b"<!-- bounded XML event -->".len() * 850_000;
        let mut source = Blocks {
            remaining: size,
            offset: 0,
            largest: 0,
            total: 0,
        };
        parse_model_xml_reader(BufReader::new(&mut source)).unwrap();
        assert!(source.total >= 20 * 1024 * 1024);
        assert!(
            source.largest <= 8192,
            "requested {} bytes at once",
            source.largest
        );
    }

    #[test]
    fn counts_vertices_without_triangles_across_objects() {
        let xml = "<model><resources><object id='1'><mesh><vertices><vertex/></vertices></mesh></object><object id='2'><mesh><vertices><vertex/></vertices></mesh></object></resources></model>";
        TEST_MESH_LIMITS.with(|c| c.set(Some((1, 10))));
        let result = parse_model_xml(xml);
        TEST_MESH_LIMITS.with(|c| c.set(None));
        assert!(matches!(
            result,
            Err(ThreeMfError::ResourceLimitExceeded(_))
        ));
    }

    #[test]
    fn counts_triangles_across_objects() {
        let object = "<object id='1'><mesh><vertices><vertex/></vertices><triangles><triangle v1='0' v2='0' v3='0'/></triangles></mesh></object>";
        TEST_MESH_LIMITS.with(|c| c.set(Some((10, 1))));
        let result = parse_model_xml(&format!("<model>{object}{object}</model>"));
        TEST_MESH_LIMITS.with(|c| c.set(None));
        assert!(matches!(
            result,
            Err(ThreeMfError::ResourceLimitExceeded(_))
        ));
    }

    fn assert_limit(result: Result<ParsedModel, ThreeMfError>) {
        assert!(
            matches!(result, Err(ThreeMfError::ResourceLimitExceeded(_))),
            "{:?}",
            result.map(|_| ())
        );
    }

    #[test]
    fn rejects_more_build_items_than_the_limit() {
        let xml = format!(
            "<model><build>{}</build></model>",
            "<item objectid='1'/>".repeat(MAX_BUILD_ITEMS + 1)
        );
        assert_limit(parse_model_xml(&xml));
        let ok = format!(
            "<model><build>{}</build></model>",
            "<item objectid='1'/>".repeat(1000)
        );
        assert_eq!(parse_model_xml(&ok).unwrap().build_items.len(), 1000);
    }

    #[test]
    fn rejects_more_objects_components_materials_and_metadata_than_the_limit() {
        let objects = format!(
            "<model><resources>{}</resources></model>",
            "<object id='1'/>".repeat(MAX_OBJECTS + 1)
        );
        assert_limit(parse_model_xml(&objects));
        let components = format!("<model><resources><object id='1'><components>{}</components></object></resources></model>", "<component objectid='2'/>".repeat(MAX_COMPONENTS + 1));
        assert_limit(parse_model_xml(&components));
        let bases = format!(
            "<model><resources><basematerials id='1'>{}</basematerials></resources></model>",
            "<base name='a'/>".repeat(MAX_MATERIALS + 1)
        );
        assert_limit(parse_model_xml(&bases));
        let metadata = format!(
            "<model>{}</model>",
            "<metadata name='k'>v</metadata>".repeat(MAX_METADATA_ENTRIES + 1)
        );
        assert_limit(parse_model_xml(&metadata));
    }

    #[test]
    fn overlong_metadata_value_is_cut_not_rejected() {
        let value = "ä".repeat(MAX_METADATA_VALUE_BYTES);
        let xml = format!("<model><metadata name='Description'>{value}</metadata><metadata name='Title'>ok</metadata></model>");
        let model = parse_model_xml(&xml).unwrap();
        let cut = &model.metadata["Description"];
        assert!(cut.len() <= MAX_METADATA_VALUE_BYTES && cut.len() > MAX_METADATA_VALUE_BYTES - 4);
        assert!(cut.chars().all(|c| c == 'ä'));
        assert_eq!(model.metadata["Title"], "ok");
    }

    #[test]
    fn rejects_oversized_tag_and_oversized_xml_event() {
        let tag = format!(
            "<model><item objectid='{}'/></model>",
            "1".repeat(MAX_TAG_BYTES + 1)
        );
        assert_limit(parse_model_xml(&tag));
        let text = format!(
            "<model><metadata name='k'>{}</metadata></model>",
            "x".repeat(MAX_EVENT_BYTES + 1)
        );
        assert_limit(parse_model_xml(&text));
        let fits = format!(
            "<model><metadata name='k'>{}</metadata></model>",
            "x".repeat(MAX_EVENT_BYTES / 2)
        );
        assert!(parse_model_xml(&fits).is_ok());
    }

    #[test]
    fn bounds_optional_material_ids() {
        let xml = |object: &str, triangle: &str| {
            format!("<model><object id='1' {object}><mesh><vertices><vertex/><vertex/><vertex/></vertices><triangles><triangle v1='0' v2='1' v3='2' {triangle}/></triangles></mesh></object></model>")
        };
        let model = parse_model_xml(&xml("", "")).unwrap();
        let obj = &model.objects["1"];
        assert_eq!(obj.pid, None);
        assert_eq!(obj.mesh.as_ref().unwrap().properties[0].0, None);
        let fits = format!("pid='{}'", "ä".repeat(128));
        parse_model_xml(&xml(&fits, &fits)).unwrap();
        let over = format!("pid='{}x'", "ä".repeat(128));
        assert_limit(parse_model_xml(&xml(&over, "")));
        assert_limit(parse_model_xml(&xml("", &over)));
    }

    #[test]
    fn bounds_model_ids_and_reference_paths() {
        for (tag, attr, max) in [
            ("object", "id", 256),
            ("basematerials", "id", 256),
            ("colorgroup", "id", 256),
            ("component", "objectid", 256),
            ("item", "objectid", 256),
            ("component", "p:path", 1024),
            ("item", "path", 1024),
        ] {
            let xml = |n| {
                format!(
                    "<model><object id='1'><{tag} {attr}='{}'/></object></model>",
                    "ä".repeat(n)
                )
            };
            parse_model_xml(&xml(max / 2)).unwrap();
            assert_limit(parse_model_xml(&xml(max / 2 + 1)));
        }
    }

    #[test]
    fn greater_than_does_not_reset_event_limit() {
        let run = ">".repeat(MAX_EVENT_BYTES + 1);
        assert_limit(parse_model_xml(&format!("<model><!--{run}--></model>")));
        assert_limit(parse_model_xml(&format!("<model>{run}</model>")));
    }

    #[test]
    fn large_ignored_subtree_resets_per_event() {
        let tag = "<ignored attr='small'/>";
        let tags = tag.repeat(MAX_EVENT_BYTES / tag.len() + 1);
        let xml = format!("<model><extension>{tags}</extension><item objectid='1'/></model>");
        assert_eq!(parse_model_xml(&xml).unwrap().build_items.len(), 1);
    }
}
