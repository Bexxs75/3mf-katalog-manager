//! One `.model` part (3MF Core plus everything vendors put into it), read without loss.
//!
//! Vertices and triangles are stored compactly; every other element is kept as a tree with all
//! attributes, so extensions this crate does not understand survive reading and writing.

use crate::error::{Error, Result};
use crate::limits::Limits;
use crate::transform::{parse_f64, Transform};
use crate::xml::{
    self, attr, attr_local, Attr, Budget, RawAttrs, Token, Tokenizer, XmlElement, XmlNode,
};
use std::collections::HashMap;
use std::fmt::Write as _;

const NONE: u32 = u32::MAX;

/// One additional triangle attribute (`paint_color`, `mmu_segmentation`, `pid`, `p1`, ...) for all triangles of a mesh.
/// Values are opaque text; equal values are stored once.
#[derive(Debug, Clone, Default)]
pub struct TriColumn {
    pub name: String,
    ids: Vec<u32>,
    pool: Vec<Box<str>>,
}

impl TriColumn {
    /// A column without any value for `len` triangles.
    pub fn new(name: &str, len: usize) -> Self {
        Self {
            name: name.to_owned(),
            ids: vec![NONE; len],
            pool: Vec::new(),
        }
    }

    /// Builds a column from one optional value per triangle.
    pub fn from_values<'a>(name: &str, values: impl IntoIterator<Item = Option<&'a str>>) -> Self {
        let mut col = Self::new(name, 0);
        let mut lookup: HashMap<&'a str, u32> = HashMap::new();
        for v in values {
            match v {
                None => col.ids.push(NONE),
                Some(s) => {
                    let id = *lookup.entry(s).or_insert_with(|| {
                        col.pool.push(s.into());
                        (col.pool.len() - 1) as u32
                    });
                    col.ids.push(id);
                }
            }
        }
        col
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Value of triangle `tri`, `None` if the attribute is absent there.
    pub fn get(&self, tri: usize) -> Option<&str> {
        match self.ids.get(tri) {
            Some(&id) if id != NONE => Some(&self.pool[id as usize]),
            _ => None,
        }
    }

    pub fn set(&mut self, tri: usize, value: Option<&str>) {
        if tri >= self.ids.len() {
            return;
        }
        self.ids[tri] = match value {
            None => NONE,
            Some(s) => {
                self.pool.push(s.into());
                (self.pool.len() - 1) as u32
            }
        };
    }

    /// Number of triangles that carry a value.
    pub fn count(&self) -> usize {
        self.ids.iter().filter(|&&i| i != NONE).count()
    }

    pub fn iter(&self) -> impl Iterator<Item = Option<&str>> {
        (0..self.ids.len()).map(|i| self.get(i))
    }
}

impl PartialEq for TriColumn {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name && self.ids.len() == other.ids.len() && self.iter().eq(other.iter())
    }
}

/// The `<mesh>` of an object.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MeshData {
    pub attrs: Vec<Attr>,
    pub vertices_attrs: Vec<Attr>,
    pub triangles_attrs: Vec<Attr>,
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Additional triangle attributes in order of first appearance.
    pub tri_columns: Vec<TriColumn>,
    /// Other children of `<mesh>` (triangle sets, beam lattices, ...), written after `<triangles>`.
    pub other: Vec<XmlNode>,
}

impl MeshData {
    pub fn column(&self, name: &str) -> Option<&TriColumn> {
        self.tri_columns.iter().find(|c| c.name == name)
    }

    /// Column lookup by local name (`mmu_segmentation` also finds `slic3rpe:mmu_segmentation`).
    pub fn column_local(&self, local: &str) -> Option<&TriColumn> {
        self.tri_columns
            .iter()
            .find(|c| xml::local_name(&c.name) == local)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ObjectChild {
    Mesh(MeshData),
    /// `<components>`; the children are kept as a tree, see [`Object::components`].
    Components(XmlElement),
    Other(XmlNode),
}

/// One `<object>` resource.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Object {
    pub attrs: Vec<Attr>,
    pub children: Vec<ObjectChild>,
}

/// A `<component>` reference.
#[derive(Debug, Clone, PartialEq)]
pub struct ComponentRef {
    pub object_id: u32,
    /// Production extension `p:path`: the model part that holds the object (without leading slash).
    pub path: Option<String>,
    pub transform: Transform,
}

/// A build `<item>`.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemRef {
    pub object_id: u32,
    pub path: Option<String>,
    pub transform: Transform,
    pub printable: bool,
}

fn parse_ref(el: &XmlElement) -> Result<(u32, Option<String>, Transform)> {
    let id = attr(&el.attrs, "objectid")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .ok_or_else(|| Error::Invalid(format!("<{}> without a valid objectid", el.name)))?;
    let path = el
        .attrs
        .iter()
        .find(|(n, _)| n.ends_with(":path"))
        .map(|(_, v)| normalize_part_name(v));
    let transform = match attr(&el.attrs, "transform") {
        Some(t) => Transform::parse(t)?,
        None => Transform::IDENTITY,
    };
    Ok((id, path, transform))
}

/// OPC part name → archive entry name.
pub fn normalize_part_name(target: &str) -> String {
    target.trim().trim_start_matches('/').to_owned()
}

impl Object {
    pub fn id(&self) -> Option<u32> {
        attr(&self.attrs, "id").and_then(|s| s.trim().parse().ok())
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        attr(&self.attrs, name)
    }

    pub fn name(&self) -> Option<&str> {
        self.attr("name")
    }

    /// Object type; `model` if not given.
    pub fn object_type(&self) -> &str {
        self.attr("type").unwrap_or("model")
    }

    pub fn mesh(&self) -> Option<&MeshData> {
        self.children.iter().find_map(|c| match c {
            ObjectChild::Mesh(m) => Some(m),
            _ => None,
        })
    }

    pub fn mesh_mut(&mut self) -> Option<&mut MeshData> {
        self.children.iter_mut().find_map(|c| match c {
            ObjectChild::Mesh(m) => Some(m),
            _ => None,
        })
    }

    pub fn components(&self) -> Result<Vec<ComponentRef>> {
        let mut out = Vec::new();
        for c in &self.children {
            if let ObjectChild::Components(el) = c {
                for comp in el.elements_named("component") {
                    let (object_id, path, transform) = parse_ref(comp)?;
                    out.push(ComponentRef {
                        object_id,
                        path,
                        transform,
                    });
                }
            }
        }
        Ok(out)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Resource {
    Object(Object),
    /// Any other resource (`basematerials`, `m:colorgroup`, textures, slice stacks, ...), kept as a tree.
    Other(XmlNode),
}

#[derive(Debug, Clone, PartialEq)]
pub enum ModelChild {
    Metadata(XmlElement),
    Resources {
        attrs: Vec<Attr>,
        items: Vec<Resource>,
    },
    /// `<build>`; the items are kept as a tree, see [`ModelPart::items`].
    Build(XmlElement),
    Other(XmlNode),
}

/// A base material of a `<basematerials>` group.
#[derive(Debug, Clone, PartialEq)]
pub struct BaseMaterial {
    pub name: String,
    /// `#RRGGBB` or `#RRGGBBAA` as written.
    pub display_color: Option<String>,
}

/// A material or colour group resource.
#[derive(Debug, Clone, PartialEq)]
pub struct MaterialGroup {
    pub id: u32,
    /// `basematerials` or `colorgroup` (local name).
    pub kind: String,
    pub materials: Vec<BaseMaterial>,
}

/// A parsed `.model` part.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ModelPart {
    pub decl: Option<String>,
    pub before: Vec<XmlNode>,
    /// Attributes of `<model>` including all namespace declarations, `unit`, `xml:lang`, `requiredextensions`.
    pub root_attrs: Vec<Attr>,
    pub children: Vec<ModelChild>,
    pub after: Vec<XmlNode>,
}

/// Length unit of a model part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Micron,
    Millimeter,
    Centimeter,
    Inch,
    Foot,
    Meter,
}

impl Unit {
    /// Factor that converts coordinates of this unit to millimetres.
    pub fn to_mm(self) -> f64 {
        match self {
            Unit::Micron => 0.001,
            Unit::Millimeter => 1.0,
            Unit::Centimeter => 10.0,
            Unit::Inch => 25.4,
            Unit::Foot => 304.8,
            Unit::Meter => 1000.0,
        }
    }
}

impl ModelPart {
    /// Unit of the part; millimetres if absent or unknown.
    pub fn unit(&self) -> Unit {
        match attr(&self.root_attrs, "unit") {
            Some("micron") => Unit::Micron,
            Some("centimeter") => Unit::Centimeter,
            Some("inch") => Unit::Inch,
            Some("foot") => Unit::Foot,
            Some("meter") => Unit::Meter,
            _ => Unit::Millimeter,
        }
    }

    /// Prefix bound to a namespace on the root element (`p` for the production extension, ...).
    pub fn prefix_of(&self, namespace: &str) -> Option<&str> {
        self.root_attrs
            .iter()
            .find(|(n, v)| v == namespace && n.starts_with("xmlns:"))
            .map(|(n, _)| &n[6..])
    }

    pub fn objects(&self) -> impl Iterator<Item = &Object> {
        self.children
            .iter()
            .flat_map(|c| match c {
                ModelChild::Resources { items, .. } => items.as_slice(),
                _ => &[],
            })
            .filter_map(|r| match r {
                Resource::Object(o) => Some(o),
                _ => None,
            })
    }

    pub fn objects_mut(&mut self) -> impl Iterator<Item = &mut Object> {
        self.children
            .iter_mut()
            .flat_map(|c| match c {
                ModelChild::Resources { items, .. } => items.as_mut_slice(),
                _ => &mut [],
            })
            .filter_map(|r| match r {
                Resource::Object(o) => Some(o),
                _ => None,
            })
    }

    pub fn object(&self, id: u32) -> Option<&Object> {
        self.objects().find(|o| o.id() == Some(id))
    }

    /// The resource list; created if the part has none.
    pub fn resources_mut(&mut self) -> &mut Vec<Resource> {
        if !self
            .children
            .iter()
            .any(|c| matches!(c, ModelChild::Resources { .. }))
        {
            let pos = self
                .children
                .iter()
                .position(|c| matches!(c, ModelChild::Build(_)))
                .unwrap_or(self.children.len());
            self.children.insert(
                pos,
                ModelChild::Resources {
                    attrs: Vec::new(),
                    items: Vec::new(),
                },
            );
        }
        self.children
            .iter_mut()
            .find_map(|c| match c {
                ModelChild::Resources { items, .. } => Some(items),
                _ => None,
            })
            .expect("resources exist")
    }

    pub fn build(&self) -> Option<&XmlElement> {
        self.children.iter().find_map(|c| match c {
            ModelChild::Build(b) => Some(b),
            _ => None,
        })
    }

    /// The `<build>` element; created if the part has none.
    pub fn build_mut(&mut self) -> &mut XmlElement {
        if self.build().is_none() {
            self.children
                .push(ModelChild::Build(XmlElement::new("build")));
        }
        self.children
            .iter_mut()
            .find_map(|c| match c {
                ModelChild::Build(b) => Some(b),
                _ => None,
            })
            .expect("build exists")
    }

    /// Build items in order.
    pub fn items(&self) -> Result<Vec<ItemRef>> {
        let mut out = Vec::new();
        if let Some(b) = self.build() {
            for it in b.elements_named("item") {
                let (object_id, path, transform) = parse_ref(it)?;
                out.push(ItemRef {
                    object_id,
                    path,
                    transform,
                    printable: attr(&it.attrs, "printable") != Some("0"),
                });
            }
        }
        Ok(out)
    }

    /// Value of a `<metadata name="...">` of the model.
    pub fn metadata(&self, name: &str) -> Option<String> {
        self.children.iter().find_map(|c| match c {
            ModelChild::Metadata(m) if m.attr("name") == Some(name) => Some(m.text()),
            _ => None,
        })
    }

    /// Sets or adds a model metadata entry.
    pub fn set_metadata(&mut self, name: &str, value: &str) {
        for c in &mut self.children {
            if let ModelChild::Metadata(m) = c {
                if m.attr("name") == Some(name) {
                    m.children = vec![XmlNode::Text(value.to_owned())];
                    return;
                }
            }
        }
        let pos = self
            .children
            .iter()
            .position(|c| !matches!(c, ModelChild::Metadata(_)))
            .unwrap_or(self.children.len());
        let mut el = XmlElement::new("metadata").with("name", name);
        el.children.push(XmlNode::Text(value.to_owned()));
        self.children.insert(pos, ModelChild::Metadata(el));
    }

    /// Material and colour groups (`basematerials`, `m:colorgroup`) of this part.
    pub fn material_groups(&self) -> Vec<MaterialGroup> {
        let mut out = Vec::new();
        for c in &self.children {
            let ModelChild::Resources { items, .. } = c else {
                continue;
            };
            for r in items {
                let Resource::Other(XmlNode::Element(el)) = r else {
                    continue;
                };
                let kind = xml::local_name(&el.name);
                if kind != "basematerials" && kind != "colorgroup" {
                    continue;
                }
                let Some(id) = el.attr("id").and_then(|s| s.trim().parse().ok()) else {
                    continue;
                };
                let materials = el
                    .elements()
                    .map(|m| BaseMaterial {
                        name: m.attr("name").unwrap_or_default().to_owned(),
                        display_color: m
                            .attr("displaycolor")
                            .or_else(|| m.attr("color"))
                            .map(str::to_owned),
                    })
                    .collect();
                out.push(MaterialGroup {
                    id,
                    kind: kind.to_owned(),
                    materials,
                });
            }
        }
        out
    }

    /// Largest object or resource id used in this part.
    pub fn max_id(&self) -> u32 {
        let mut max = 0;
        for c in &self.children {
            if let ModelChild::Resources { items, .. } = c {
                for r in items {
                    let id = match r {
                        Resource::Object(o) => o.id(),
                        Resource::Other(XmlNode::Element(e)) => {
                            e.attr("id").and_then(|s| s.trim().parse().ok())
                        }
                        _ => None,
                    };
                    max = max.max(id.unwrap_or(0));
                }
            }
        }
        max
    }

    pub fn vertex_count(&self) -> u64 {
        self.objects()
            .filter_map(|o| o.mesh())
            .map(|m| m.vertices.len() as u64)
            .sum()
    }

    pub fn triangle_count(&self) -> u64 {
        self.objects()
            .filter_map(|o| o.mesh())
            .map(|m| m.triangles.len() as u64)
            .sum()
    }
}

// ---------------------------------------------------------------------------------------------
// Parsing
// ---------------------------------------------------------------------------------------------

/// Counters shared by all model parts of one document.
#[derive(Debug, Default, Clone)]
pub struct Counters {
    pub vertices: u64,
    pub triangles: u64,
}

struct Parser<'a, 'l> {
    tok: Tokenizer<'a>,
    budget: Budget,
    limits: &'l Limits,
    counters: &'l mut Counters,
}

fn blank(s: &str) -> bool {
    s.bytes().all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'))
}

impl<'a> Parser<'a, '_> {
    fn bad<T>(&self, msg: impl Into<String>) -> Result<T> {
        self.tok.err(msg)
    }

    /// Reads a misc node (comment, PI, non-blank text) into a tree node; `None` for blank text.
    fn misc(&mut self, t: Token<'a>) -> Result<Option<XmlNode>> {
        Ok(match t {
            Token::Comment(c) => Some(XmlNode::Comment(c.to_owned())),
            Token::Pi(p) => Some(XmlNode::Pi(p.to_owned())),
            Token::CData(c) => Some(XmlNode::CData(c.to_owned())),
            Token::Text(s) if blank(s) => None,
            Token::Text(s) => {
                let s = xml::unescape(s).map_err(|m| self.tok.error_at(self.tok.pos(), m))?;
                Some(XmlNode::Text(s.into_owned()))
            }
            Token::Decl(_) => return self.bad("XML declaration inside the document"),
            Token::Eof => return self.bad("unexpected end of document"),
            Token::Start { .. } | Token::End(_) => return self.bad("internal: unexpected tag"),
        })
    }

    fn end(&mut self, found: &str, expected: &str) -> Result<()> {
        if found != expected {
            return self.bad(format!("end tag </{found}> does not match <{expected}>"));
        }
        Ok(())
    }

    fn generic(
        &mut self,
        name: &str,
        attrs: &str,
        empty: bool,
        depth: usize,
    ) -> Result<XmlElement> {
        xml::read_element(&mut self.tok, name, attrs, empty, depth, &mut self.budget)
    }

    fn model(&mut self) -> Result<ModelPart> {
        let (decl, before, name, attrs, empty) = xml::read_prolog(&mut self.tok)?;
        if name != "model" {
            return Err(Error::Invalid(format!(
                "root element is <{name}>, expected <model>"
            )));
        }
        let mut part = ModelPart {
            decl,
            before,
            root_attrs: xml::parse_attrs(&self.tok, attrs)?,
            ..Default::default()
        };
        if !empty {
            loop {
                match self.tok.next()? {
                    Token::End(n) => {
                        self.end(n, "model")?;
                        break;
                    }
                    Token::Start { name, attrs, empty } => {
                        let child = match name {
                            "metadata" => {
                                ModelChild::Metadata(self.generic(name, attrs, empty, 1)?)
                            }
                            "resources" => self.resources(attrs, empty)?,
                            "build" => ModelChild::Build(self.generic(name, attrs, empty, 1)?),
                            _ => ModelChild::Other(XmlNode::Element(
                                self.generic(name, attrs, empty, 1)?,
                            )),
                        };
                        part.children.push(child);
                    }
                    t => {
                        if let Some(n) = self.misc(t)? {
                            part.children.push(ModelChild::Other(n));
                        }
                    }
                }
            }
        }
        part.after = xml::read_epilog(&mut self.tok)?;
        Ok(part)
    }

    fn resources(&mut self, attrs: &str, empty: bool) -> Result<ModelChild> {
        let attrs = xml::parse_attrs(&self.tok, attrs)?;
        let mut items = Vec::new();
        if !empty {
            loop {
                match self.tok.next()? {
                    Token::End(n) => {
                        self.end(n, "resources")?;
                        break;
                    }
                    Token::Start {
                        name: "object",
                        attrs,
                        empty,
                    } => items.push(Resource::Object(self.object(attrs, empty)?)),
                    Token::Start { name, attrs, empty } => items.push(Resource::Other(
                        XmlNode::Element(self.generic(name, attrs, empty, 2)?),
                    )),
                    t => {
                        if let Some(n) = self.misc(t)? {
                            items.push(Resource::Other(n));
                        }
                    }
                }
            }
        }
        Ok(ModelChild::Resources { attrs, items })
    }

    fn object(&mut self, attrs: &str, empty: bool) -> Result<Object> {
        self.budget.node()?;
        let mut obj = Object {
            attrs: xml::parse_attrs(&self.tok, attrs)?,
            children: Vec::new(),
        };
        if empty {
            return Ok(obj);
        }
        loop {
            match self.tok.next()? {
                Token::End(n) => {
                    self.end(n, "object")?;
                    return Ok(obj);
                }
                Token::Start {
                    name: "mesh",
                    attrs,
                    empty,
                } => {
                    if obj.mesh().is_some() {
                        return self.bad("object with more than one <mesh>");
                    }
                    let m = self.mesh(attrs, empty)?;
                    obj.children.push(ObjectChild::Mesh(m));
                }
                Token::Start {
                    name: "components",
                    attrs,
                    empty,
                } => {
                    let el = self.generic("components", attrs, empty, 3)?;
                    obj.children.push(ObjectChild::Components(el));
                }
                Token::Start { name, attrs, empty } => {
                    let el = self.generic(name, attrs, empty, 3)?;
                    obj.children.push(ObjectChild::Other(XmlNode::Element(el)));
                }
                t => {
                    if let Some(n) = self.misc(t)? {
                        obj.children.push(ObjectChild::Other(n));
                    }
                }
            }
        }
    }

    fn mesh(&mut self, attrs: &str, empty: bool) -> Result<MeshData> {
        self.budget.node()?;
        let mut mesh = MeshData {
            attrs: xml::parse_attrs(&self.tok, attrs)?,
            ..Default::default()
        };
        if empty {
            return Ok(mesh);
        }
        let (mut seen_v, mut seen_t) = (false, false);
        loop {
            match self.tok.next()? {
                Token::End(n) => {
                    self.end(n, "mesh")?;
                    break;
                }
                Token::Start {
                    name: "vertices",
                    attrs,
                    empty,
                } => {
                    if seen_v {
                        return self.bad("mesh with more than one <vertices>");
                    }
                    seen_v = true;
                    mesh.vertices_attrs = xml::parse_attrs(&self.tok, attrs)?;
                    if !empty {
                        self.vertices(&mut mesh)?;
                    }
                }
                Token::Start {
                    name: "triangles",
                    attrs,
                    empty,
                } => {
                    if seen_t {
                        return self.bad("mesh with more than one <triangles>");
                    }
                    seen_t = true;
                    mesh.triangles_attrs = xml::parse_attrs(&self.tok, attrs)?;
                    if !empty {
                        self.triangles(&mut mesh)?;
                    }
                }
                Token::Start { name, attrs, empty } => {
                    let el = self.generic(name, attrs, empty, 4)?;
                    mesh.other.push(XmlNode::Element(el));
                }
                t => {
                    if let Some(n) = self.misc(t)? {
                        mesh.other.push(n);
                    }
                }
            }
        }
        let n = mesh.vertices.len() as u64;
        if let Some(t) = mesh
            .triangles
            .iter()
            .find(|t| t.iter().any(|&i| i as u64 >= n))
        {
            return Err(Error::Invalid(format!(
                "triangle {t:?} refers to a vertex that does not exist ({n} vertices)"
            )));
        }
        Ok(mesh)
    }

    fn vertices(&mut self, mesh: &mut MeshData) -> Result<()> {
        loop {
            match self.tok.next()? {
                Token::End(n) => return self.end(n, "vertices"),
                Token::Start {
                    name: "vertex",
                    attrs,
                    empty,
                } => {
                    let mut p = [f64::NAN; 3];
                    for a in RawAttrs::new(attrs) {
                        let (n, v) = a.map_err(|m| self.tok.error_at(self.tok.pos(), m))?;
                        let k = match n {
                            "x" => 0,
                            "y" => 1,
                            "z" => 2,
                            _ => {
                                return Err(Error::Invalid(format!(
                                    "unsupported vertex attribute {n:?}"
                                )))
                            }
                        };
                        p[k] = parse_f64(v.trim()).ok_or_else(|| {
                            Error::Invalid(format!("bad vertex coordinate {v:?}"))
                        })?;
                    }
                    if p.iter().any(|c| c.is_nan()) {
                        return Err(Error::Invalid("vertex without x, y or z".into()));
                    }
                    self.counters.vertices += 1;
                    if self.counters.vertices > self.limits.max_vertices {
                        return Err(Error::LimitExceeded {
                            what: "vertices",
                            limit: self.limits.max_vertices,
                        });
                    }
                    mesh.vertices.push(p);
                    if !empty {
                        match self.tok.next()? {
                            Token::End("vertex") => {}
                            Token::Text(s) if blank(s) => match self.tok.next()? {
                                Token::End("vertex") => {}
                                _ => {
                                    return Err(Error::Invalid(
                                        "unsupported content inside <vertex>".into(),
                                    ))
                                }
                            },
                            _ => {
                                return Err(Error::Invalid(
                                    "unsupported content inside <vertex>".into(),
                                ))
                            }
                        }
                    }
                }
                Token::Text(s) if blank(s) => {}
                Token::Comment(_) => {}
                Token::Eof => return self.bad("unexpected end of document"),
                _ => {
                    return Err(Error::Invalid(
                        "unsupported content inside <vertices>".into(),
                    ))
                }
            }
        }
    }

    fn triangles(&mut self, mesh: &mut MeshData) -> Result<()> {
        // Interning tables per column, keyed by the raw attribute text (no allocation per triangle).
        let mut lookups: Vec<HashMap<&'a str, u32>> = Vec::new();
        loop {
            match self.tok.next()? {
                Token::End(n) => {
                    self.end(n, "triangles")?;
                    break;
                }
                Token::Start {
                    name: "triangle",
                    attrs,
                    empty,
                } => {
                    let index = mesh.triangles.len();
                    let mut t = [NONE; 3];
                    for a in RawAttrs::new(attrs) {
                        let (n, v) = a.map_err(|m| self.tok.error_at(self.tok.pos(), m))?;
                        let k = match n {
                            "v1" => 0,
                            "v2" => 1,
                            "v3" => 2,
                            _ => {
                                let ci = match mesh.tri_columns.iter().position(|c| c.name == n) {
                                    Some(ci) => ci,
                                    None => {
                                        if mesh.tri_columns.len() >= 64 {
                                            return Err(Error::LimitExceeded {
                                                what: "distinct triangle attributes",
                                                limit: 64,
                                            });
                                        }
                                        mesh.tri_columns.push(TriColumn::new(n, 0));
                                        lookups.push(HashMap::new());
                                        mesh.tri_columns.len() - 1
                                    }
                                };
                                let col = &mut mesh.tri_columns[ci];
                                if col.ids.len() > index {
                                    return Err(Error::Invalid(format!(
                                        "duplicate triangle attribute {n:?}"
                                    )));
                                }
                                let id = match lookups[ci].get(v) {
                                    Some(&id) => id,
                                    None => {
                                        let s = xml::unescape(v)
                                            .map_err(|m| self.tok.error_at(self.tok.pos(), m))?;
                                        col.pool.push(s.as_ref().into());
                                        let id = (col.pool.len() - 1) as u32;
                                        lookups[ci].insert(v, id);
                                        id
                                    }
                                };
                                col.ids.resize(index, NONE);
                                col.ids.push(id);
                                continue;
                            }
                        };
                        if t[k] != NONE {
                            return Err(Error::Invalid(format!(
                                "duplicate triangle attribute {n:?}"
                            )));
                        }
                        t[k] = v
                            .trim()
                            .parse::<u32>()
                            .ok()
                            .filter(|&i| i != NONE)
                            .ok_or_else(|| Error::Invalid(format!("bad vertex index {v:?}")))?;
                    }
                    if t.contains(&NONE) {
                        return Err(Error::Invalid("triangle without v1, v2 or v3".into()));
                    }
                    self.counters.triangles += 1;
                    if self.counters.triangles > self.limits.max_triangles {
                        return Err(Error::LimitExceeded {
                            what: "triangles",
                            limit: self.limits.max_triangles,
                        });
                    }
                    mesh.triangles.push(t);
                    if !empty {
                        match self.tok.next()? {
                            Token::End("triangle") => {}
                            Token::Text(s) if blank(s) => match self.tok.next()? {
                                Token::End("triangle") => {}
                                _ => {
                                    return Err(Error::Invalid(
                                        "unsupported content inside <triangle>".into(),
                                    ))
                                }
                            },
                            _ => {
                                return Err(Error::Invalid(
                                    "unsupported content inside <triangle>".into(),
                                ))
                            }
                        }
                    }
                }
                Token::Text(s) if blank(s) => {}
                Token::Comment(_) => {}
                Token::Eof => return self.bad("unexpected end of document"),
                _ => {
                    return Err(Error::Invalid(
                        "unsupported content inside <triangles>".into(),
                    ))
                }
            }
        }
        let n = mesh.triangles.len();
        for c in &mut mesh.tri_columns {
            c.ids.resize(n, NONE);
        }
        Ok(())
    }
}

/// Parses one model part. `counters` accumulates vertex and triangle counts over all parts of a document.
pub fn parse(
    bytes: &[u8],
    part: &str,
    limits: &Limits,
    counters: &mut Counters,
) -> Result<ModelPart> {
    let text = xml::decode(bytes, part)?;
    let mut p = Parser {
        tok: Tokenizer::new(&text, part),
        budget: Budget::new(limits),
        limits,
        counters,
    };
    p.model()
}

// ---------------------------------------------------------------------------------------------
// Writing
// ---------------------------------------------------------------------------------------------

fn write_mesh(out: &mut String, m: &MeshData, level: usize) {
    xml::push_indent(out, level);
    out.push_str("<mesh");
    xml::push_attrs(out, &m.attrs);
    out.push_str(">\n");
    xml::push_indent(out, level + 1);
    out.push_str("<vertices");
    xml::push_attrs(out, &m.vertices_attrs);
    out.push_str(">\n");
    out.reserve(m.vertices.len() * 48 + m.triangles.len() * 40);
    for v in &m.vertices {
        xml::push_indent(out, level + 2);
        let _ = writeln!(
            out,
            "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>",
            v[0], v[1], v[2]
        );
    }
    xml::push_indent(out, level + 1);
    out.push_str("</vertices>\n");
    xml::push_indent(out, level + 1);
    out.push_str("<triangles");
    xml::push_attrs(out, &m.triangles_attrs);
    out.push_str(">\n");
    for (i, t) in m.triangles.iter().enumerate() {
        xml::push_indent(out, level + 2);
        let _ = write!(
            out,
            "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"",
            t[0], t[1], t[2]
        );
        for c in &m.tri_columns {
            if let Some(v) = c.get(i) {
                out.push(' ');
                out.push_str(&c.name);
                out.push_str("=\"");
                xml::push_attr_value(out, v);
                out.push('"');
            }
        }
        out.push_str("/>\n");
    }
    xml::push_indent(out, level + 1);
    out.push_str("</triangles>\n");
    for n in &m.other {
        xml::write_node(out, n, level + 1);
    }
    xml::push_indent(out, level);
    out.push_str("</mesh>\n");
}

fn write_object(out: &mut String, o: &Object, level: usize) {
    xml::push_indent(out, level);
    out.push_str("<object");
    xml::push_attrs(out, &o.attrs);
    if o.children.is_empty() {
        out.push_str("/>\n");
        return;
    }
    out.push_str(">\n");
    for c in &o.children {
        match c {
            ObjectChild::Mesh(m) => write_mesh(out, m, level + 1),
            ObjectChild::Components(el) => {
                xml::write_node(out, &XmlNode::Element(el.clone()), level + 1)
            }
            ObjectChild::Other(n) => xml::write_node(out, n, level + 1),
        }
    }
    xml::push_indent(out, level);
    out.push_str("</object>\n");
}

/// Serialises a model part. Parsing the result gives an equal [`ModelPart`].
pub fn write(part: &ModelPart) -> Vec<u8> {
    let mut out = String::new();
    xml::push_decl(&mut out, xml::utf8_decl(part.decl.as_deref()).as_deref());
    for n in &part.before {
        xml::write_node(&mut out, n, 0);
    }
    out.push_str("<model");
    xml::push_attrs(&mut out, &part.root_attrs);
    out.push_str(">\n");
    for c in &part.children {
        match c {
            ModelChild::Metadata(m) => xml::write_node(&mut out, &XmlNode::Element(m.clone()), 1),
            ModelChild::Build(b) => xml::write_node(&mut out, &XmlNode::Element(b.clone()), 1),
            ModelChild::Other(n) => xml::write_node(&mut out, n, 1),
            ModelChild::Resources { attrs, items } => {
                out.push_str(" <resources");
                xml::push_attrs(&mut out, attrs);
                out.push_str(">\n");
                for r in items {
                    match r {
                        Resource::Object(o) => write_object(&mut out, o, 2),
                        Resource::Other(n) => xml::write_node(&mut out, n, 2),
                    }
                }
                out.push_str(" </resources>\n");
            }
        }
    }
    out.push_str("</model>\n");
    for n in &part.after {
        xml::write_node(&mut out, n, 0);
    }
    out.into_bytes()
}

/// Looks up an attribute by local name on an object, item or component (`UUID` finds `p:UUID`).
pub fn attr_by_local<'a>(attrs: &'a [Attr], local: &str) -> Option<&'a str> {
    attr_local(attrs, local)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<model unit="inch" xml:lang="en-US" xmlns="http://schemas.microsoft.com/3dmanufacturing/core/2015/02" xmlns:p="http://schemas.microsoft.com/3dmanufacturing/production/2015/06" xmlns:m="http://schemas.microsoft.com/3dmanufacturing/material/2015/02" requiredextensions="p">
 <metadata name="Application">Test &amp; Co</metadata>
 <resources>
  <basematerials id="5"><base name="PLA" displaycolor="#FF0000"/><base name="PETG" displaycolor="#00FF00FF"/></basematerials>
  <m:colorgroup id="6"><m:color color="#112233"/></m:colorgroup>
  <object id="1" type="model" p:UUID="0001" pid="5" pindex="0">
   <mesh>
    <vertices>
     <vertex x="0" y="0" z="0"/><vertex x="1.5" y="0" z="0"/>
     <vertex x="0" y="1e-3" z="0"></vertex><vertex x="0" y="0" z="-2.25"/>
    </vertices>
    <triangles>
     <triangle v1="0" v2="2" v3="1" paint_color="4"/>
     <triangle v1="0" v2="1" v3="3"/>
     <triangle v1="1" v2="2" v3="3" paint_color="0C" pid="5" p1="1"/>
     <triangle v1="2" v2="0" v3="3" slic3rpe:mmu_segmentation="8"/>
    </triangles>
    <future:thing a="1"><x/></future:thing>
   </mesh>
  </object>
  <object id="2" type="model">
   <components>
    <component p:path="/3D/Objects/o.model" objectid="1" transform="1 0 0 0 1 0 0 0 1 5 6 7"/>
   </components>
  </object>
 </resources>
 <build p:UUID="b">
  <item objectid="2" transform="1 0 0 0 1 0 0 0 1 10 0 0" printable="0"/>
 </build>
 <unknown:ext k="v">text</unknown:ext>
</model>
"##;

    fn parse_s(s: &str) -> Result<ModelPart> {
        parse(
            s.as_bytes(),
            "t.model",
            &Limits::small(),
            &mut Counters::default(),
        )
    }

    #[test]
    fn reads_everything() {
        let m = parse_s(SAMPLE).unwrap();
        assert_eq!(m.unit(), Unit::Inch);
        assert_eq!(
            m.prefix_of("http://schemas.microsoft.com/3dmanufacturing/production/2015/06"),
            Some("p")
        );
        assert_eq!(m.metadata("Application").as_deref(), Some("Test & Co"));
        let o = m.object(1).unwrap();
        let mesh = o.mesh().unwrap();
        assert_eq!(mesh.vertices[1], [1.5, 0., 0.]);
        assert_eq!(mesh.vertices[2], [0., 0.001, 0.]);
        assert_eq!(mesh.triangles.len(), 4);
        let pc = mesh.column("paint_color").unwrap();
        assert_eq!(
            pc.iter().collect::<Vec<_>>(),
            vec![Some("4"), None, Some("0C"), None]
        );
        assert_eq!(
            mesh.column_local("mmu_segmentation").unwrap().get(3),
            Some("8")
        );
        assert_eq!(mesh.column("p1").unwrap().get(2), Some("1"));
        assert_eq!(mesh.other.len(), 1);
        let comps = m.object(2).unwrap().components().unwrap();
        assert_eq!(comps[0].path.as_deref(), Some("3D/Objects/o.model"));
        assert_eq!(comps[0].transform.apply([0., 0., 0.]), [5., 6., 7.]);
        let items = m.items().unwrap();
        assert_eq!((items[0].object_id, items[0].printable), (2, false));
        let groups = m.material_groups();
        assert_eq!(groups.len(), 2);
        assert_eq!(
            groups[0].materials[1].display_color.as_deref(),
            Some("#00FF00FF")
        );
        assert_eq!(
            groups[1].materials[0].display_color.as_deref(),
            Some("#112233")
        );
        assert_eq!(m.max_id(), 6);
    }

    #[test]
    fn write_then_read_is_equal() {
        let m = parse_s(SAMPLE).unwrap();
        let bytes = write(&m);
        let again = parse(
            &bytes,
            "t.model",
            &Limits::small(),
            &mut Counters::default(),
        )
        .unwrap();
        assert_eq!(m, again);
        assert_eq!(bytes, write(&again));
    }

    #[test]
    fn refuses_bad_meshes() {
        let wrap = |inner: &str| {
            format!("<model><resources><object id=\"1\"><mesh>{inner}</mesh></object></resources></model>")
        };
        for inner in [
            "<vertices><vertex x=\"0\" y=\"0\"/></vertices>",
            "<vertices><vertex x=\"0\" y=\"0\" z=\"nan\"/></vertices>",
            "<vertices><vertex x=\"0\" y=\"0\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"0\" v3=\"1\"/></triangles>",
            "<vertices><vertex x=\"0\" y=\"0\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"0\"/></triangles>",
            "<vertices><vertex x=\"0\" y=\"0\" z=\"0\"/></vertices><triangles><triangle v1=\"0\" v2=\"0\" v3=\"-1\"/></triangles>",
            "<vertices><vertex x=\"0\" y=\"0\" z=\"0\" q=\"1\"/></vertices>",
            "<vertices><bogus/></vertices>",
        ] {
            assert!(parse_s(&wrap(inner)).is_err(), "{inner}");
        }
        assert!(parse_s("<notmodel/>").is_err());
    }

    #[test]
    fn counts_against_limits() {
        let mut l = Limits::small();
        l.max_vertices = 2;
        let r = parse(SAMPLE.as_bytes(), "t", &l, &mut Counters::default());
        assert!(matches!(
            r,
            Err(Error::LimitExceeded {
                what: "vertices",
                ..
            })
        ));
    }

    #[test]
    fn tri_column_api() {
        let mut c = TriColumn::from_values("paint_color", [Some("4"), None, Some("4")]);
        assert_eq!((c.len(), c.count()), (3, 2));
        c.set(1, Some("8"));
        c.set(0, None);
        assert_eq!(
            c.iter().collect::<Vec<_>>(),
            vec![None, Some("8"), Some("4")]
        );
        assert_eq!(
            c,
            TriColumn::from_values("paint_color", [None, Some("8"), Some("4")])
        );
    }
}
