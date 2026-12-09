//! A whole 3MF file: the package with every entry, all model parts parsed, and typed views on
//! the project data of the slicers.

use crate::bambu::{self, Filament, ModelSettings, PlateGrid, PrusaObject};
use crate::error::{Error, Result};
use crate::json::Json;
use crate::limits::Limits;
use crate::model::{self, Counters, ModelPart, TriColumn};
use crate::opc;
use crate::package::{Entry, Package};
use crate::paint::{self, PaintKind};
use crate::transform::Transform;
use crate::xml::{self, XmlDocument};
use splitter_mesh::Mesh;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Seek};

/// Which project structure a file uses. This decides how split parts are written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Structure {
    /// Plain 3MF Core (also Cura, CAD exports, ...).
    Core,
    /// Bambu Studio, OrcaSlicer and their relatives: objects in `3D/Objects/*.model`, `model_settings.config`.
    Bambu,
    /// PrusaSlicer and its relatives: `Slic3r_PE_model.config`.
    Prusa,
}

/// One build item of the root model: an object instance on the build platform.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildObject {
    /// Position in the `<build>` list.
    pub item_index: usize,
    pub object_id: u32,
    /// Model part that holds the object: the root model, or the part an item names with `p:path`.
    pub model_path: String,
    /// 0-based number among the items of the same object.
    pub instance_id: u32,
    pub name: Option<String>,
    /// Object frame → world, in millimetres.
    pub transform: Transform,
    pub printable: bool,
    /// 1-based plate number (Bambu/Orca projects).
    pub plate: Option<u32>,
    /// 1-based filament of the object.
    pub extruder: Option<u32>,
}

/// A triangle range of a resolved object that comes from one mesh (one part/volume).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPart {
    pub model_path: String,
    pub object_id: u32,
    pub name: Option<String>,
    pub extruder: Option<u32>,
    pub tri_start: usize,
    pub tri_end: usize,
    /// Mesh frame → object frame (model units).
    pub transform: Transform,
}

/// A part that is no printable geometry (modifier, negative volume, support blocker/enforcer).
#[derive(Debug, Clone, PartialEq)]
pub struct SkippedPart {
    pub model_path: String,
    pub object_id: u32,
    pub name: Option<String>,
    pub subtype: String,
    /// Its shape in the object's frame, millimetres, like [`ResolvedObject::mesh`]: a negative
    /// volume takes this shape away from the object when it is printed.
    pub mesh: Mesh,
}

impl SkippedPart {
    /// Whether the slicer subtracts this part from the object (Bambu/Orca `negative_part`,
    /// PrusaSlicer `NegativeVolume`). Every other skipped part only changes settings or supports.
    pub fn is_negative(&self) -> bool {
        matches!(self.subtype.as_str(), "negative_part" | "NegativeVolume")
    }
}

/// An object of the root model with all its meshes merged into one, in the object's own frame.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedObject {
    pub object_id: u32,
    pub name: Option<String>,
    /// Millimetres. `tri_attr` holds the filament per triangle (1-based, 0 = unknown): the
    /// dominant paint colour, else the part's filament, else the object's.
    pub mesh: Mesh,
    pub parts: Vec<ResolvedPart>,
    /// Triangle attributes of the source (paint and others) for the merged mesh, as opaque text.
    pub columns: Vec<TriColumn>,
    pub skipped: Vec<SkippedPart>,
    /// Whether at least one triangle carries subdivided colour paint (then `tri_attr` is only the dominant colour).
    pub paint_subdivided: bool,
}

/// A parsed 3MF file.
#[derive(Debug, Clone)]
pub struct Document {
    /// All archive entries as read. Model parts that were changed are regenerated on writing.
    pub package: Package,
    pub(crate) models: BTreeMap<String, ModelPart>,
    pub(crate) dirty: BTreeSet<String>,
    pub(crate) root: String,
    pub(crate) limits: Limits,
}

fn is_model_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".model")
}

impl Document {
    /// Reads a 3MF from memory with the default limits.
    pub fn read(bytes: &[u8]) -> Result<Self> {
        Self::read_with(bytes, &Limits::default())
    }

    pub fn read_with(bytes: &[u8], limits: &Limits) -> Result<Self> {
        Self::from_package(Package::read(bytes, limits)?, limits)
    }

    pub fn read_from<R: Read + Seek>(reader: R, limits: &Limits) -> Result<Self> {
        Self::from_package(Package::read_from(reader, limits)?, limits)
    }

    /// Builds the document from an already read package.
    pub fn from_package(package: Package, limits: &Limits) -> Result<Self> {
        let mut models = BTreeMap::new();
        let mut counters = Counters::default();
        for e in &package.entries {
            if !e.is_dir && is_model_name(&e.name) {
                models.insert(
                    e.name.clone(),
                    model::parse(&e.data, &e.name, limits, &mut counters)?,
                );
            }
        }
        let from_rels = opc::relationships(&package, opc::ROOT_RELS, limits)
            .into_iter()
            .find(|r| r.rel_type == opc::REL_MODEL)
            .and_then(|r| {
                models
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&r.target))
                    .cloned()
            });
        let root = from_rels
            .or_else(|| {
                models
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case("3D/3dmodel.model"))
                    .cloned()
            })
            .or_else(|| {
                (models.len() == 1)
                    .then(|| models.keys().next().cloned())
                    .flatten()
            })
            .ok_or_else(|| Error::MissingPart("3D/3dmodel.model".into()))?;
        Ok(Document {
            package,
            models,
            dirty: BTreeSet::new(),
            root,
            limits: limits.clone(),
        })
    }

    /// A new plain 3MF with one object per mesh (millimetres), all at their given position.
    pub fn from_meshes(objects: &[(&str, &Mesh)]) -> Result<Self> {
        let mut part = ModelPart {
            decl: Some(xml::DEFAULT_DECL.to_owned()),
            root_attrs: vec![
                ("unit".into(), "millimeter".into()),
                ("xml:lang".into(), "en-US".into()),
                (
                    "xmlns".into(),
                    "http://schemas.microsoft.com/3dmanufacturing/core/2015/02".into(),
                ),
            ],
            ..Default::default()
        };
        for (i, (name, mesh)) in objects.iter().enumerate() {
            if !mesh.is_valid_indexing() {
                return Err(Error::Request(format!(
                    "mesh {i} has triangle indices out of range"
                )));
            }
            let id = i as u32 + 1;
            let data = model::MeshData {
                vertices: mesh.positions.clone(),
                triangles: mesh.triangles.clone(),
                ..Default::default()
            };
            part.resources_mut()
                .push(model::Resource::Object(model::Object {
                    attrs: vec![
                        ("id".into(), id.to_string()),
                        ("type".into(), "model".into()),
                        ("name".into(), (*name).to_owned()),
                    ],
                    children: vec![model::ObjectChild::Mesh(data)],
                }));
            part.build_mut()
                .push(xml::XmlElement::new("item").with("objectid", id.to_string()));
        }
        let limits = Limits::default();
        let mut package = Package::default();
        opc::ensure_content_type(&mut package, "rels", opc::TYPE_RELS, &limits);
        opc::ensure_content_type(&mut package, "model", opc::TYPE_MODEL, &limits);
        opc::add_relationship(
            &mut package,
            opc::ROOT_RELS,
            "3D/3dmodel.model",
            opc::REL_MODEL,
            &limits,
        );
        package
            .entries
            .push(Entry::new("3D/3dmodel.model", model::write(&part)));
        Self::from_package(package, &limits)
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// Entry name of the root model part (normally `3D/3dmodel.model`).
    pub fn root_model_path(&self) -> &str {
        &self.root
    }

    pub fn root_model(&self) -> &ModelPart {
        &self.models[&self.root]
    }

    /// Entry names of all model parts.
    pub fn model_paths(&self) -> impl Iterator<Item = &str> {
        self.models.keys().map(String::as_str)
    }

    pub fn model(&self, path: &str) -> Option<&ModelPart> {
        self.models.get(path)
    }

    /// Mutable access; the part is written from the parsed structure afterwards.
    pub fn model_mut(&mut self, path: &str) -> Option<&mut ModelPart> {
        if self.models.contains_key(path) {
            self.dirty.insert(path.to_owned());
        }
        self.models.get_mut(path)
    }

    /// Adds or replaces a model part.
    pub fn insert_model(&mut self, path: &str, part: ModelPart) {
        if !self.package.contains(path) {
            self.package.entries.push(Entry::new(path, Vec::new()));
        }
        self.models.insert(path.to_owned(), part);
        self.dirty.insert(path.to_owned());
    }

    /// Removes a model part and its archive entry.
    pub fn remove_model(&mut self, path: &str) {
        self.models.remove(path);
        self.dirty.remove(path);
        self.package.remove(path);
    }

    pub fn structure(&self) -> Structure {
        let root = self.root_model();
        if self.package.contains(bambu::MODEL_SETTINGS)
            || root
                .root_attrs
                .iter()
                .any(|(n, _)| n == "xmlns:BambuStudio")
        {
            Structure::Bambu
        } else if self.package.contains(bambu::PRUSA_MODEL_CONFIG)
            || self.package.contains(bambu::PRUSA_CONFIG)
            || root.root_attrs.iter().any(|(n, _)| n == "xmlns:slic3rpe")
        {
            Structure::Prusa
        } else {
            Structure::Core
        }
    }

    /// The `Application` metadata of the root model (`BambuStudio-02.00.03.54`, `PrusaSlicer-2.8.0`, ...).
    pub fn application(&self) -> Option<String> {
        self.root_model().metadata("Application")
    }

    /// Parses an XML entry of the package into a tree.
    pub fn xml_entry(&self, name: &str) -> Result<Option<XmlDocument>> {
        match self.package.get(name) {
            Some(data) => xml::parse(data, name, &self.limits).map(Some),
            None => Ok(None),
        }
    }

    /// Typed view of `Metadata/model_settings.config`; `None` if the file has none.
    pub fn model_settings(&self) -> Result<Option<ModelSettings>> {
        Ok(self
            .xml_entry(bambu::MODEL_SETTINGS)?
            .map(|d| ModelSettings::from_xml(&d.root)))
    }

    /// Typed view of `Metadata/Slic3r_PE_model.config`.
    pub fn prusa_objects(&self) -> Result<Vec<PrusaObject>> {
        Ok(self
            .xml_entry(bambu::PRUSA_MODEL_CONFIG)?
            .map(|d| bambu::prusa_objects(&d.root))
            .unwrap_or_default())
    }

    /// `Metadata/project_settings.config` as JSON (Bambu/Orca); `None` if absent or unreadable.
    pub fn project_settings(&self) -> Option<Json> {
        let data = self.package.get(bambu::PROJECT_SETTINGS)?;
        Json::parse(std::str::from_utf8(data).ok()?)
    }

    /// Sets filament colours in `Metadata/project_settings.config` (Bambu/Orca) and grows every
    /// per-filament list when a slot is new. `false` if the project has no such settings.
    pub fn set_filament_colours(&mut self, colours: &[(u32, String)]) -> bool {
        let Some(mut json) = self.project_settings() else {
            return false;
        };
        if !bambu::set_filament_colours(&mut json, colours) {
            return false;
        }
        self.package
            .set(bambu::PROJECT_SETTINGS, json.to_text().into_bytes());
        true
    }

    /// Gives a plain 3MF (no slicer project of any kind) a filament list with these colours, so
    /// its paint shows in colour wherever the Bambu/Orca list is read. `false` for every file
    /// that already has slicer settings: those are changed with [`Self::set_filament_colours`]
    /// or, for PrusaSlicer, left alone.
    pub fn add_filament_list(&mut self, colours: &[(u32, String)]) -> bool {
        if self.structure() != Structure::Core
            || self.package.contains(bambu::PROJECT_SETTINGS)
            || self.package.contains(bambu::PRUSA_CONFIG)
        {
            return false;
        }
        let json = bambu::new_filament_settings(colours);
        self.package
            .set(bambu::PROJECT_SETTINGS, json.to_text().into_bytes());
        true
    }

    /// Slice results per plate (print time, filament use); empty if the project is not sliced.
    pub fn sliced_plates(&self) -> Result<Vec<bambu::SlicedPlate>> {
        Ok(self
            .xml_entry(bambu::SLICE_INFO)?
            .map(|d| bambu::sliced_plates(&d.root))
            .unwrap_or_default())
    }

    /// The picture of a plate (PNG) as stored by the slicer: the file the plate settings name,
    /// else `Metadata/plate_<n>.png`; for files without plates the package thumbnail for plate 1.
    pub fn plate_thumbnail(&self, plate: u32) -> Option<&[u8]> {
        let named = self.model_settings().ok().flatten().and_then(|s| {
            s.plates
                .iter()
                .find(|p| p.id == plate)
                .and_then(|p| p.metadata.iter().find(|(k, _)| k == "thumbnail_file"))
                .map(|(_, v)| v.trim_start_matches('/').to_owned())
        });
        if let Some(e) = named.and_then(|n| self.package.find_ci(&n)) {
            return Some(&e.data);
        }
        if let Some(e) = self.package.find_ci(&format!("Metadata/plate_{plate}.png")) {
            return Some(&e.data);
        }
        if plate != 1 {
            return None;
        }
        let target = opc::relationships(&self.package, opc::ROOT_RELS, &self.limits)
            .into_iter()
            .find(|r| r.rel_type == opc::REL_THUMBNAIL)?
            .target;
        self.package.find_ci(&target).map(|e| e.data.as_slice())
    }

    /// Filament slots of the project (colour, material), 1-based like `extruder` and the paint states.
    pub fn filaments(&self) -> Vec<Filament> {
        if let Some(json) = self.project_settings() {
            return bambu::filaments_from_project_settings(&json);
        }
        match self
            .package
            .get(bambu::PRUSA_CONFIG)
            .and_then(|d| std::str::from_utf8(d).ok())
        {
            Some(text) => bambu::filaments_from_prusa_config(text),
            None => Vec::new(),
        }
    }

    /// Plate grid of a Bambu/Orca project. The bed size comes from the project settings.
    pub fn plate_grid(&self) -> Option<PlateGrid> {
        let bed = bambu::bed_size(&self.project_settings()?)?;
        let plate_count = self
            .model_settings()
            .ok()
            .flatten()
            .map_or(1, |s| s.plates.len().max(1) as u32);
        Some(PlateGrid { bed, plate_count })
    }

    /// All build items of the root model with name, plate and filament.
    pub fn build_objects(&self) -> Result<Vec<BuildObject>> {
        let root = self.root_model();
        let unit = root.unit().to_mm();
        let settings = self.model_settings()?;
        let prusa = self.prusa_objects()?;
        let mut seen: BTreeMap<u32, u32> = BTreeMap::new();
        let mut out = Vec::new();
        for (item_index, it) in root.items()?.into_iter().enumerate() {
            let instance_id = {
                let n = seen.entry(it.object_id).or_insert(0);
                *n += 1;
                *n - 1
            };
            let model_path = it
                .path
                .as_deref()
                .and_then(|p| self.models.keys().find(|k| k.eq_ignore_ascii_case(p)))
                .unwrap_or(&self.root)
                .clone();
            let obj = self.models[&model_path].object(it.object_id);
            let so = settings.as_ref().and_then(|s| s.object(it.object_id));
            let po = prusa.iter().find(|p| p.id == it.object_id);
            let name = so
                .and_then(|o| o.name.clone())
                .or_else(|| po.and_then(|o| o.name.clone()))
                .or_else(|| obj.and_then(|o| o.name().map(str::to_owned)));
            let mut m = it.transform.0;
            for v in &mut m[9..12] {
                *v *= unit;
            }
            out.push(BuildObject {
                item_index,
                object_id: it.object_id,
                model_path,
                instance_id,
                name,
                transform: Transform(m),
                printable: it.printable,
                plate: settings
                    .as_ref()
                    .and_then(|s| s.plate_of(it.object_id, instance_id)),
                extruder: so
                    .and_then(|o| o.extruder)
                    .or_else(|| po.and_then(|o| o.extruder)),
            });
        }
        Ok(out)
    }

    /// Merges all meshes of an object of the root model (following components into other model
    /// parts) into one mesh in the object's frame, in millimetres.
    pub fn resolve_object(&self, object_id: u32) -> Result<ResolvedObject> {
        let home = self.object_home(object_id);
        self.resolve_object_in(&home, object_id)
    }

    /// The model part that holds a build object: the part its build item names, else the root model.
    pub fn object_home(&self, object_id: u32) -> String {
        self.root_model()
            .items()
            .ok()
            .and_then(|items| items.into_iter().find(|i| i.object_id == object_id))
            .and_then(|i| i.path)
            .and_then(|p| {
                self.models
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&p))
                    .cloned()
            })
            .unwrap_or_else(|| self.root.clone())
    }

    /// Like [`Self::resolve_object`] for an object of any model part.
    pub fn resolve_object_in(&self, model_path: &str, object_id: u32) -> Result<ResolvedObject> {
        self.resolve_object_in_cancellable(model_path, object_id, &|| false)
    }

    /// Like `resolve_object_in`, checking cancellation on every component visit and part.
    pub fn resolve_object_in_cancellable(&self, model_path: &str, object_id: u32, cancelled: &dyn Fn() -> bool) -> Result<ResolvedObject> {
        let settings = self.model_settings()?;
        let so = settings.as_ref().and_then(|s| s.object(object_id)).cloned();
        let prusa = self.prusa_objects()?;
        let po = prusa.into_iter().find(|p| p.id == object_id);
        let top = self
            .models
            .get(model_path)
            .and_then(|m| m.object(object_id))
            .ok_or_else(|| {
                Error::Invalid(format!("object {object_id} not found in {model_path}"))
            })?;
        let mut r = Resolver {
            doc: self,
            settings: so.as_ref(),
            prusa: po.as_ref(),
            out: ResolvedObject {
                object_id,
                name: so
                    .as_ref()
                    .and_then(|o| o.name.clone())
                    .or_else(|| po.as_ref().and_then(|o| o.name.clone()))
                    .or_else(|| top.name().map(str::to_owned)),
                mesh: Mesh::default(),
                parts: Vec::new(),
                columns: Vec::new(),
                skipped: Vec::new(),
                paint_subdivided: false,
            },
            cols: Vec::new(),
            stack: Vec::new(),
            visits: 0,
            triangles: 0,
            part_count: 0,
            cancelled,
        };
        r.collect(model_path, object_id, Transform::IDENTITY, 0)?;
        let object_extruder = so
            .as_ref()
            .and_then(|o| o.extruder)
            .or_else(|| po.as_ref().and_then(|o| o.extruder));
        let Resolver { mut out, cols, .. } = r;
        let n = out.mesh.triangles.len();
        // Filament per triangle.
        let colour = cols
            .iter()
            .find(|(name, _)| paint::paint_kind(name) == Some(PaintKind::Colour));
        let mut attr = vec![0u32; n];
        for p in &out.parts {
            let base = p.extruder.or(object_extruder).unwrap_or(0);
            attr[p.tri_start..p.tri_end].fill(base);
        }
        if let Some((_, values)) = colour {
            for (i, v) in values.iter().enumerate() {
                let Some(code) = v else { continue };
                match paint::leaf_state(code) {
                    Some(0) => {}
                    Some(s) => attr[i] = s,
                    None => {
                        out.paint_subdivided = true;
                        if let Some(s) = paint::dominant_state(code).filter(|&s| s != 0) {
                            attr[i] = s;
                        }
                    }
                }
            }
        }
        if attr.iter().any(|&a| a != 0) {
            out.mesh.tri_attr = attr;
        }
        out.columns = cols
            .into_iter()
            .map(|(name, mut values)| {
                values.resize(n, None);
                TriColumn::from_values(&name, values)
            })
            .collect();
        let unit = self.models[model_path].unit().to_mm();
        if unit != 1.0 {
            let meshes =
                std::iter::once(&mut out.mesh).chain(out.skipped.iter_mut().map(|s| &mut s.mesh));
            for mesh in meshes {
                for p in &mut mesh.positions {
                    for c in p.iter_mut() {
                        *c *= unit;
                    }
                }
            }
        }
        Ok(out)
    }

    /// The package as it will be written. Untouched entries keep their bytes; changed model parts are serialised.
    pub fn to_package(&self) -> std::borrow::Cow<'_, Package> {
        if self.dirty.is_empty() {
            return std::borrow::Cow::Borrowed(&self.package);
        }
        let entries = self
            .package
            .entries
            .iter()
            .map(|e| {
                match self
                    .models
                    .get(&e.name)
                    .filter(|_| self.dirty.contains(&e.name))
                {
                    Some(part) => Entry {
                        data: model::write(part),
                        ..entry_without_data(e)
                    },
                    None => e.clone(),
                }
            })
            .collect();
        std::borrow::Cow::Owned(Package::new(entries))
    }

    /// Writes the file. Every entry that was not changed is written with identical content.
    pub fn write(&self) -> Result<Vec<u8>> {
        self.to_package().write()
    }

    /// Writes the file with every model part and every XML part regenerated by this crate's
    /// serialisers. The result has the same content (not the same bytes); used to prove that
    /// reading captures everything.
    pub fn write_reserialized(&self) -> Result<Vec<u8>> {
        let entries = self
            .package
            .entries
            .iter()
            .map(|e| {
                if e.is_dir {
                    return e.clone();
                }
                if let Some(part) = self.models.get(&e.name) {
                    return Entry {
                        data: model::write(part),
                        ..entry_without_data(e)
                    };
                }
                if looks_like_xml(&e.name, &e.data) {
                    if let Ok(doc) = xml::parse(&e.data, &e.name, &self.limits) {
                        return Entry {
                            data: xml::write(&doc),
                            ..entry_without_data(e)
                        };
                    }
                }
                e.clone()
            })
            .collect();
        Package::new(entries).write()
    }
}

/// Triangles `a..b` of `mesh` with only the vertices they use, placed by `transform` (model units).
fn placed_range(mesh: &model::MeshData, a: usize, b: usize, transform: Transform) -> Mesh {
    let flip = transform.determinant() < 0.0;
    let mut remap = vec![u32::MAX; mesh.vertices.len()];
    let mut out = Mesh::default();
    let end = b.min(mesh.triangles.len());
    for t in &mesh.triangles[a.min(end)..end] {
        let mut m = [0u32; 3];
        for k in 0..3 {
            let Some(&p) = mesh.vertices.get(t[k] as usize) else {
                return Mesh::default();
            };
            let v = t[k] as usize;
            if remap[v] == u32::MAX {
                remap[v] = out.positions.len() as u32;
                out.positions.push(transform.apply(p));
            }
            m[k] = remap[v];
        }
        if flip {
            m.swap(1, 2);
        }
        out.triangles.push(m);
    }
    out
}

fn entry_without_data(e: &Entry) -> Entry {
    Entry {
        name: e.name.clone(),
        data: Vec::new(),
        compression: e.compression,
        modified: e.modified,
        is_dir: e.is_dir,
    }
}

/// Whether an entry is treated as an XML part (relationships, content types, slicer configuration).
pub fn looks_like_xml(name: &str, data: &[u8]) -> bool {
    let lower = name.to_ascii_lowercase();
    let by_name =
        lower.ends_with(".rels") || lower.ends_with(".xml") || lower == "[content_types].xml";
    let by_content = lower.ends_with(".config") && {
        let head = &data[..data.len().min(64)];
        let head = head.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(head);
        head.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'<')
    };
    by_name || by_content
}

struct Resolver<'d> {
    doc: &'d Document,
    settings: Option<&'d bambu::ObjectSettings>,
    prusa: Option<&'d PrusaObject>,
    out: ResolvedObject,
    cols: Vec<(String, Vec<Option<&'d str>>)>,
    stack: Vec<(&'d str, u32)>,
    visits: u64,
    triangles: u64,
    part_count: u64,
    cancelled: &'d dyn Fn() -> bool,
}

impl<'d> Resolver<'d> {
    fn collect(&mut self, path: &str, id: u32, transform: Transform, depth: usize) -> Result<()> {
        if (self.cancelled)() { return Err(Error::Cancelled); }
        if self.visits >= self.doc.limits.max_component_instances {
            return Err(Error::LimitExceeded { what: "component instances", limit: self.doc.limits.max_component_instances });
        }
        self.visits += 1;
        let doc = self.doc;
        if depth > doc.limits.max_component_depth {
            return Err(Error::LimitExceeded {
                what: "component nesting depth",
                limit: doc.limits.max_component_depth as u64,
            });
        }
        let (path, part) = doc
            .models
            .get_key_value(path)
            .ok_or_else(|| Error::MissingPart(path.to_owned()))?;
        let obj = part
            .object(id)
            .ok_or_else(|| Error::Invalid(format!("object {id} not found in {path}")))?;
        if self.stack.iter().any(|&(p, i)| p == path && i == id) {
            return Err(Error::Invalid(format!(
                "component cycle at object {id} in {path}"
            )));
        }
        self.stack.push((path.as_str(), id));
        if let Some(mesh) = obj.mesh() {
            self.add_mesh(path, id, obj, mesh, transform)?;
        }
        for c in obj.components()? {
            let target = match &c.path {
                Some(p) => doc
                    .models
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(p))
                    .map(String::as_str)
                    .ok_or_else(|| Error::MissingPart(p.clone()))?,
                None => path.as_str(),
            };
            self.collect(target, c.object_id, c.transform.then(&transform), depth + 1)?;
        }
        self.stack.pop();
        Ok(())
    }

    fn reserve_part(&mut self, triangles: usize) -> Result<()> {
        if (self.cancelled)() { return Err(Error::Cancelled); }
        let limits = &self.doc.limits;
        if self.part_count >= limits.max_component_instances {
            return Err(Error::LimitExceeded { what: "component instances", limit: limits.max_component_instances });
        }
        if triangles as u64 > limits.max_resolved_triangles.saturating_sub(self.triangles) {
            return Err(Error::LimitExceeded { what: "triangles of a resolved object", limit: limits.max_resolved_triangles });
        }
        self.part_count += 1;
        self.triangles += triangles as u64;
        Ok(())
    }

    fn add_mesh(
        &mut self,
        path: &'d str,
        id: u32,
        obj: &'d model::Object,
        mesh: &'d model::MeshData,
        transform: Transform,
    ) -> Result<()> {
        // Triangle ranges with their own name/filament; the whole mesh by default.
        let part_settings = self
            .settings
            .and_then(|s| s.parts.iter().find(|p| p.id == id));
        let mut ranges: Vec<(usize, usize, Option<String>, Option<u32>)> = Vec::new();
        if let Some(ps) = part_settings {
            if ps.subtype != "normal_part" {
                self.reserve_part(mesh.triangles.len())?;
                self.out.skipped.push(SkippedPart {
                    model_path: path.to_owned(),
                    object_id: id,
                    name: ps.name.clone(),
                    subtype: ps.subtype.clone(),
                    mesh: placed_range(mesh, 0, mesh.triangles.len(), transform),
                });
                return Ok(());
            }
            self.reserve_part(mesh.triangles.len())?;
            ranges.push((0, mesh.triangles.len(), ps.name.clone(), ps.extruder));
        } else if let Some(po) = self
            .prusa
            .filter(|po| !po.volumes.is_empty() && po.id == id)
        {
            for v in &po.volumes {
                let (a, b) = (
                    v.first_triangle as usize,
                    (v.last_triangle as usize + 1).min(mesh.triangles.len()),
                );
                if a >= b {
                    continue;
                }
                if v.volume_type != "ModelPart" {
                    self.reserve_part(b - a)?;
                    self.out.skipped.push(SkippedPart {
                        model_path: path.to_owned(),
                        object_id: id,
                        name: v.name.clone(),
                        subtype: v.volume_type.clone(),
                        mesh: placed_range(mesh, a, b, transform),
                    });
                    continue;
                }
                self.reserve_part(b - a)?;
                ranges.push((a, b, v.name.clone(), v.extruder));
            }
        } else {
            self.reserve_part(mesh.triangles.len())?;
            ranges.push((0, mesh.triangles.len(), obj.name().map(str::to_owned), None));
        }
        let flip = transform.determinant() < 0.0;
        // Without a transform the coordinates are taken over bit for bit (keeps -0.0).
        let identity = transform.is_identity();
        let place = |p: [f64; 3]| if identity { p } else { transform.apply(p) };
        for (a, b, name, extruder) in ranges {
            let out = &mut self.out;
            let tri_start = out.mesh.triangles.len();
            // Only the vertices this range uses.
            let whole = a == 0 && b == mesh.triangles.len();
            let base = out.mesh.positions.len() as u32;
            let mut remap: Vec<u32> = Vec::new();
            if whole {
                out.mesh
                    .positions
                    .extend(mesh.vertices.iter().map(|&p| place(p)));
            } else {
                remap = vec![u32::MAX; mesh.vertices.len()];
            }
            for t in &mesh.triangles[a..b] {
                let mut t = *t;
                if flip {
                    t.swap(1, 2);
                }
                if whole {
                    out.mesh
                        .triangles
                        .push([t[0] + base, t[1] + base, t[2] + base]);
                } else {
                    let mut m = [0u32; 3];
                    for k in 0..3 {
                        let v = t[k] as usize;
                        if remap[v] == u32::MAX {
                            remap[v] = out.mesh.positions.len() as u32;
                            out.mesh.positions.push(place(mesh.vertices[v]));
                        }
                        m[k] = remap[v];
                    }
                    out.mesh.triangles.push(m);
                }
            }
            for c in &mesh.tri_columns {
                let ci = match self.cols.iter().position(|(n, _)| *n == c.name) {
                    Some(ci) => ci,
                    None => {
                        self.cols.push((c.name.clone(), Vec::new()));
                        self.cols.len() - 1
                    }
                };
                let values = &mut self.cols[ci].1;
                values.resize(tri_start, None);
                values.extend((a..b).map(|i| c.get(i)));
            }
            let tri_end = out.mesh.triangles.len();
            out.parts.push(ResolvedPart {
                model_path: path.to_owned(),
                object_id: id,
                name,
                extruder,
                tri_start,
                tri_end,
                transform,
            });
        }
        Ok(())
    }
}
