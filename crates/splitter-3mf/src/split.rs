//! Writing split parts back into a project: the original document plus a list of new part
//! meshes becomes a 3MF that the slicers open like one of their own files.
//!
//! What happens to the original:
//! * the split objects are replaced by one object per part (unless `keep_source` is set);
//!   objects that were not split stay untouched, including their plate;
//! * `model_settings.config` (objects, plates, assembly view) or `Slic3r_PE_model.config` are
//!   rewritten consistently;
//! * data that describes the old objects by position or number and would now be wrong is
//!   removed: plate pictures, sliced G-code, slice results, cut information, per-layer data;
//! * everything else (project settings, filaments, auxiliary files, unknown entries) is kept.

use crate::bambu::{self, meta, set_meta, PlateGrid};
use crate::document::{BuildObject, Document, Structure};
use crate::error::{Error, Result};
use crate::json::Json;
use crate::model::{MeshData, ModelChild, ModelPart, Object, ObjectChild, Resource, TriColumn};
use crate::opc;
use crate::origin::{self, OriginCheck, OriginRecord, ORIGIN_KEY, ORIGIN_NAMESPACE};
use crate::package::Entry;
use crate::paint::{self, PaintKind};
use crate::transform::Transform;
use crate::xml::{self, XmlDocument, XmlElement, XmlNode};
use splitter_mesh::Mesh;
use std::collections::{BTreeMap, BTreeSet};

/// Entry that records where every part came from, for putting the parts together again later.
pub const SPLIT_INFO: &str = "Metadata/modell_splitter.json";
const NS_PRODUCTION: &str = "http://schemas.microsoft.com/3dmanufacturing/production/2015/06";
const DEFAULT_BED: (f64, f64) = (256.0, 256.0);

/// One new part.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitPart {
    /// Object of the root model this part was cut from.
    pub source_object: u32,
    /// Geometry in the frame of the source object, millimetres (the frame of [`Document::resolve_object`]).
    pub mesh: Mesh,
    /// Name of the part; `None` uses the pattern of the options (`<original> – Teil n`).
    pub name: Option<String>,
    /// 1-based filament of the part; `None` takes the filament of the source object.
    pub filament: Option<u32>,
    /// 1-based plate; only with [`PlateMode::Keep`]. `None` leaves the part on the plate of its source.
    pub plate: Option<u32>,
    /// Triangle attributes (paint) of this mesh as opaque text, one value per triangle.
    pub columns: Vec<TriColumn>,
}

impl SplitPart {
    pub fn new(source_object: u32, mesh: Mesh) -> Self {
        Self {
            source_object,
            mesh,
            name: None,
            filament: None,
            plate: None,
            columns: Vec::new(),
        }
    }
}

/// Where the parts go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlateMode {
    /// Parts stay where the original was (same plate, same position), unless a part names a plate.
    #[default]
    Keep,
    /// One plate per filament: every plate prints in a single colour, without filament changes.
    PerFilament,
    /// One plate per part.
    PerPart,
}

/// What happens to the plate pictures, which no longer show what is on the plates.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Thumbnails {
    /// Remove them and every reference to them. The slicer renders new ones when it saves.
    #[default]
    Remove,
    /// Remove the old ones and store these PNG pictures: `(plate number, PNG bytes)`.
    Replace(Vec<(u32, Vec<u8>)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplitOptions {
    pub plate_mode: PlateMode,
    /// Parts carry no colour paint; each part prints in its one filament.
    pub single_colour: bool,
    /// Write `mesh.tri_attr` (filament per triangle) as whole-triangle colour paint where it
    /// differs from the part's filament. Ignored with `single_colour` or when the part brings its own colour paint.
    pub paint_from_tri_attr: bool,
    /// Put parts onto the bed (lowest point at Z = 0). `None`: only parts that move to another place.
    pub drop_to_bed: Option<bool>,
    /// Keep the original object next to its parts.
    pub keep_source: bool,
    /// Name of unnamed parts; `{name}` is the original name, `{n}` the part number.
    pub name_pattern: String,
    /// Distance in mm between parts that are arranged on a plate.
    pub gap: f64,
    pub thumbnails: Thumbnails,
    /// Keep the project's cover picture (`Auxiliaries/.thumbnails/…`, e.g. from a model platform).
    /// It shows the whole model: right for a file that still holds all of it, wrong for a file
    /// that holds only some parts, where a catalog would show every part with the same picture.
    pub keep_cover: bool,
    /// Id of this split run in the `splitter:origin` records. `None` derives a deterministic id
    /// from the source file and the part meshes.
    pub run_id: Option<String>,
}

impl Default for SplitOptions {
    fn default() -> Self {
        Self {
            plate_mode: PlateMode::Keep,
            single_colour: false,
            paint_from_tri_attr: true,
            drop_to_bed: None,
            keep_source: false,
            name_pattern: "{name} – Teil {n}".to_owned(),
            gap: 5.0,
            thumbnails: Thumbnails::Remove,
            keep_cover: true,
            run_id: None,
        }
    }
}

impl SplitOptions {
    /// "One plate per colour, single-coloured parts".
    pub fn plate_per_colour() -> Self {
        Self {
            plate_mode: PlateMode::PerFilament,
            single_colour: true,
            ..Self::default()
        }
    }
}

/// One written part instance.
#[derive(Debug, Clone, PartialEq)]
pub struct WrittenPart {
    /// Index into the `parts` argument.
    pub part: usize,
    /// Id of the new object in the root model.
    pub object_id: u32,
    pub instance_id: u32,
    pub name: String,
    pub source_object: u32,
    pub source_name: String,
    /// Number of the part within its source object, starting at 1.
    pub part_index: u32,
    pub part_count: u32,
    pub filament: Option<u32>,
    pub plate: Option<u32>,
    /// Where the part is now (object frame → world, mm).
    pub transform: Transform,
    /// Where the part belongs in the original model (object frame → world, mm).
    pub origin_transform: Transform,
    /// The `splitter:origin` record written for this part (JSON text).
    pub origin: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SplitReport {
    pub parts: Vec<WrittenPart>,
    /// Number of plates of the result (0 for formats without plates).
    pub plate_count: u32,
    /// Entries that were removed because they described the old state.
    pub removed_entries: Vec<String>,
    pub warnings: Vec<String>,
}

/// Applies the split and writes the file.
pub fn write_split(
    doc: &Document,
    parts: &[SplitPart],
    options: &SplitOptions,
) -> Result<(Vec<u8>, SplitReport)> {
    let (out, report) = apply_split(doc.clone(), parts, options)?;
    Ok((out.write()?, report))
}

struct Inst {
    part: usize,
    src: BuildObject,
    plate: Option<u32>,
    transform: Transform,
}

fn bbox_under(mesh: &Mesh, t: &Transform) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in &mesh.positions {
        let q = t.apply(*p);
        for k in 0..3 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    (lo, hi)
}

/// Height above the lowest point that still counts as "the foot" of a part, mm. About one
/// first layer.
const FOOT_HEIGHT: f64 = 0.2;
/// A foot whose bounding box is smaller than this (mm²) is a point or an edge, not a surface.
const MIN_FOOT_AREA: f64 = 10.0;

/// True when the part, placed with `t`, touches the bed only with a point or an edge: the
/// vertices within [`FOOT_HEIGHT`] of its lowest point span less than [`MIN_FOOT_AREA`].
fn rests_on_point_or_edge(mesh: &Mesh, t: &Transform) -> bool {
    let pts: Vec<[f64; 3]> = mesh.positions.iter().map(|p| t.apply(*p)).collect();
    let Some(low) = pts.iter().map(|p| p[2]).reduce(f64::min) else {
        return false;
    };
    let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
    for p in pts.iter().filter(|p| p[2] <= low + FOOT_HEIGHT) {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (hi[0] - lo[0]) * (hi[1] - lo[1]) < MIN_FOOT_AREA
}

fn uuid(kind: u32, n: u32) -> String {
    format!("{n:08x}-5b1e-4c{kind:02x}-9d28-80fed5dfa1dc")
}

fn clean_name(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).collect()
}

pub(crate) fn reachable(doc: &Document, start: &[(String, u32)]) -> BTreeSet<(String, u32)> {
    let mut seen: BTreeSet<(String, u32)> = BTreeSet::new();
    let mut todo: Vec<(String, u32)> = start.to_vec();
    while let Some((path, id)) = todo.pop() {
        if !seen.insert((path.clone(), id)) {
            continue;
        }
        let Some(obj) = doc.models.get(&path).and_then(|m| m.object(id)) else {
            continue;
        };
        for c in obj.components().unwrap_or_default() {
            let target = match c.path {
                Some(p) => doc
                    .models
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(&p))
                    .cloned()
                    .unwrap_or(p),
                None => path.clone(),
            };
            todo.push((target, c.object_id));
        }
    }
    seen
}

fn load_xml(doc: &Document, name: &str, root: &str) -> Result<XmlDocument> {
    Ok(doc.xml_entry(name)?.unwrap_or_else(|| XmlDocument {
        decl: Some(xml::DEFAULT_DECL.to_owned()),
        root: XmlElement::new(root),
        ..Default::default()
    }))
}

/// Applies the split to a document. The result can be inspected and written with [`Document::write`].
pub fn apply_split(
    mut doc: Document,
    parts: &[SplitPart],
    options: &SplitOptions,
) -> Result<(Document, SplitReport)> {
    let mut report = SplitReport::default();
    if parts.is_empty() {
        return Err(Error::Request("no parts given".into()));
    }
    let structure = doc.structure();
    let builds = doc.build_objects()?;
    let root_path = doc.root.clone();
    let unit = doc.root_model().unit().to_mm();

    // ---- validation -------------------------------------------------------------------------
    for (i, p) in parts.iter().enumerate() {
        if p.mesh.triangles.is_empty() || p.mesh.positions.is_empty() {
            return Err(Error::Request(format!("part {i} is empty")));
        }
        if !p.mesh.is_valid_indexing() {
            return Err(Error::Request(format!(
                "part {i} has triangle indices out of range or a wrong attribute count"
            )));
        }
        if p.mesh.positions.iter().flatten().any(|c| !c.is_finite()) {
            return Err(Error::Request(format!(
                "part {i} has non-finite coordinates"
            )));
        }
        if p.columns.iter().any(|c| c.len() != p.mesh.triangles.len()) {
            return Err(Error::Request(format!(
                "part {i}: a triangle attribute column has the wrong length"
            )));
        }
        if p.columns.iter().enumerate().any(|(k, c)| {
            p.columns[..k].iter().any(|d| d.name == c.name)
                || matches!(c.name.as_str(), "v1" | "v2" | "v3")
        }) {
            return Err(Error::Request(format!(
                "part {i}: duplicate or reserved triangle attribute name"
            )));
        }
        if p.filament == Some(0) || p.plate == Some(0) {
            return Err(Error::Request(format!(
                "part {i}: filament and plate numbers start at 1"
            )));
        }
        if p.plate.is_some() && options.plate_mode != PlateMode::Keep {
            return Err(Error::Request(format!(
                "part {i}: an explicit plate is only possible with PlateMode::Keep"
            )));
        }
        if !builds.iter().any(|b| b.object_id == p.source_object) {
            return Err(Error::Request(format!(
                "part {i}: object {} is not a build item of the root model",
                p.source_object
            )));
        }
        let home = doc.object_home(p.source_object);
        if doc
            .model(&home)
            .and_then(|m| m.object(p.source_object))
            .is_none()
        {
            return Err(Error::Request(format!(
                "part {i}: object {} does not exist in {home}",
                p.source_object
            )));
        }
    }
    if !(options.gap.is_finite() && options.gap >= 0.0) {
        return Err(Error::Request("gap must be a non-negative number".into()));
    }
    let sources: BTreeSet<u32> = parts.iter().map(|p| p.source_object).collect();
    let removed: BTreeSet<u32> = if options.keep_source {
        BTreeSet::new()
    } else {
        sources.clone()
    };

    // ---- names, filaments -------------------------------------------------------------------
    let source_name = |id: u32| -> String {
        builds
            .iter()
            .find(|b| b.object_id == id)
            .and_then(|b| b.name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| format!("Objekt {id}"))
    };
    let mut counts: BTreeMap<u32, u32> = BTreeMap::new();
    for p in parts {
        *counts.entry(p.source_object).or_default() += 1;
    }
    let mut running: BTreeMap<u32, u32> = BTreeMap::new();
    let mut part_index = Vec::with_capacity(parts.len());
    let mut names = Vec::with_capacity(parts.len());
    let mut filaments: Vec<Option<u32>> = Vec::with_capacity(parts.len());
    for p in parts {
        let n = running.entry(p.source_object).or_default();
        *n += 1;
        part_index.push(*n);
        let name = match &p.name {
            Some(s) if !s.trim().is_empty() => clean_name(s),
            _ => clean_name(
                &options
                    .name_pattern
                    .replace("{name}", &source_name(p.source_object))
                    .replace("{n}", &n.to_string()),
            ),
        };
        names.push(name);
        let uniform = p
            .mesh
            .tri_attr
            .first()
            .copied()
            .filter(|&a| a != 0 && p.mesh.tri_attr.iter().all(|&b| b == a));
        let inherited = builds
            .iter()
            .find(|b| b.object_id == p.source_object)
            .and_then(|b| b.extruder);
        filaments.push(p.filament.or(uniform).or(inherited));
    }
    let origins = origin_records(
        &doc,
        parts,
        options,
        &part_index,
        &counts,
        &filaments,
        &source_name,
    );

    // ---- plates and positions ---------------------------------------------------------------
    let settings = doc.model_settings()?;
    let has_plates = structure == Structure::Bambu;
    let old_plate_count = settings
        .as_ref()
        .map_or(0, |s| s.plates.len() as u32)
        .max(1);
    let bed = doc.project_settings().as_ref().and_then(bambu::bed_size);
    let mut insts: Vec<Inst> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        for b in builds.iter().filter(|b| b.object_id == p.source_object) {
            insts.push(Inst {
                part: i,
                src: b.clone(),
                plate: None,
                transform: b.transform,
            });
        }
    }
    // Final plate number of every old plate (None = plate disappears).
    let mut plate_map: BTreeMap<u32, u32> = BTreeMap::new();
    let mut plate_count = 0u32;
    let mut moved = vec![false; insts.len()];
    if has_plates {
        if options.plate_mode != PlateMode::Keep && bed.is_none() {
            report.warnings.push("bed size not found in the project settings; assuming 256 × 256 mm for the plate positions".into());
        }
        match options.plate_mode {
            PlateMode::Keep => {
                for n in 1..=old_plate_count {
                    plate_map.insert(n, n);
                }
                plate_count = old_plate_count;
                for (k, inst) in insts.iter_mut().enumerate() {
                    let original = inst.src.plate.unwrap_or(1);
                    let wanted = parts[inst.part].plate.unwrap_or(original);
                    inst.plate = Some(wanted);
                    moved[k] = wanted != original;
                    plate_count = plate_count.max(wanted);
                }
            }
            PlateMode::PerFilament | PlateMode::PerPart => {
                // Plates that still hold other objects stay, in order; new plates follow.
                for n in 1..=old_plate_count {
                    let keeps = builds
                        .iter()
                        .any(|b| !removed.contains(&b.object_id) && b.plate.unwrap_or(1) == n);
                    if keeps {
                        plate_count += 1;
                        plate_map.insert(n, plate_count);
                    }
                }
                let mut key_to_plate: BTreeMap<u64, u32> = BTreeMap::new();
                let mut keys: Vec<u64> = insts
                    .iter()
                    .map(|inst| match options.plate_mode {
                        PlateMode::PerFilament => u64::from(filaments[inst.part].unwrap_or(0)),
                        _ => inst.part as u64,
                    })
                    .collect();
                let per_inst = keys.clone();
                keys.sort_unstable();
                keys.dedup();
                for k in keys {
                    plate_count += 1;
                    key_to_plate.insert(k, plate_count);
                }
                for (k, inst) in insts.iter_mut().enumerate() {
                    inst.plate = Some(key_to_plate[&per_inst[k]]);
                    moved[k] = true;
                }
            }
        }
    } else if options.plate_mode != PlateMode::Keep {
        report.warnings.push(
            "this file format has no plates; the parts stay at the position of the original".into(),
        );
    }
    let old_grid = PlateGrid {
        bed: bed.unwrap_or(DEFAULT_BED),
        plate_count: old_plate_count,
    };
    let new_grid = PlateGrid {
        bed: bed.unwrap_or(DEFAULT_BED),
        plate_count: plate_count.max(1),
    };

    // Arrange the instances that move: rows on their plate, centred.
    if has_plates {
        let mut by_plate: BTreeMap<u32, Vec<usize>> = BTreeMap::new();
        for (k, inst) in insts.iter().enumerate() {
            if moved[k] {
                by_plate.entry(inst.plate.unwrap_or(1)).or_default().push(k);
            }
        }
        for (plate, list) in by_plate {
            let boxes: Vec<([f64; 3], [f64; 3])> = list
                .iter()
                .map(|&k| bbox_under(&parts[insts[k].part].mesh, &insts[k].transform))
                .collect();
            let width = new_grid.bed.0;
            let mut pos: Vec<[f64; 2]> = Vec::with_capacity(list.len());
            let (mut x, mut y, mut row_h, mut total_w) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
            for (lo, hi) in &boxes {
                let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
                if x > 0.0 && x + w > width {
                    x = 0.0;
                    y += row_h + options.gap;
                    row_h = 0.0;
                }
                pos.push([x, y]);
                x += w + options.gap;
                total_w = total_w.max(x - options.gap);
                row_h = row_h.max(h);
            }
            let total_h = y + row_h;
            if total_w > new_grid.bed.0 || total_h > new_grid.bed.1 {
                report.warnings.push(format!("plate {plate}: the parts need {total_w:.0} × {total_h:.0} mm and do not fit the bed; arrange them in the slicer"));
            }
            let c = new_grid.center(plate);
            let origin = [c[0] - total_w / 2.0, c[1] - total_h / 2.0];
            for (j, &k) in list.iter().enumerate() {
                let (lo, _) = boxes[j];
                let d = [
                    origin[0] + pos[j][0] - lo[0],
                    origin[1] + pos[j][1] - lo[1],
                    0.0,
                ];
                insts[k].transform = insts[k].transform.translated(d);
            }
        }
    }
    for (k, inst) in insts.iter_mut().enumerate() {
        if options.drop_to_bed.unwrap_or(moved[k]) {
            let (lo, _) = bbox_under(&parts[inst.part].mesh, &inst.transform);
            inst.transform = inst.transform.translated([0.0, 0.0, -lo[2]]);
        }
    }

    // ---- root model: remove the sources, add the parts ----------------------------------------
    let before = reachable(
        &doc,
        &builds
            .iter()
            .filter(|b| removed.contains(&b.object_id))
            .map(|b| (b.model_path.clone(), b.object_id))
            .collect::<Vec<_>>(),
    );
    let mut next_id = doc
        .models
        .values()
        .map(ModelPart::max_id)
        .max()
        .unwrap_or(0)
        + 1;
    let source_attrs: BTreeMap<u32, Vec<(String, String)>> = sources
        .iter()
        .filter_map(|&id| {
            doc.model(&doc.object_home(id))
                .and_then(|m| m.object(id))
                .map(|o| (id, o.attrs.clone()))
        })
        .collect();
    let sub_template: Option<ModelPart> =
        doc.models
            .iter()
            .find(|(k, _)| **k != root_path)
            .map(|(_, m)| ModelPart {
                decl: m.decl.clone(),
                root_attrs: m.root_attrs.clone(),
                children: m
                    .children
                    .iter()
                    .filter(|c| matches!(c, ModelChild::Metadata(_)))
                    .cloned()
                    .collect(),
                ..Default::default()
            });
    doc.dirty.insert(root_path.clone());
    let prod = if structure == Structure::Bambu {
        let root = doc.models.get_mut(&root_path).expect("root model exists");
        if root.prefix_of(NS_PRODUCTION).is_none() {
            root.root_attrs
                .push(("xmlns:p".into(), NS_PRODUCTION.into()));
            let req = xml::attr(&root.root_attrs, "requiredextensions")
                .unwrap_or_default()
                .to_owned();
            if !req.split_ascii_whitespace().any(|r| r == "p") {
                xml::set_attr(
                    &mut root.root_attrs,
                    "requiredextensions",
                    format!("{req} p").trim().to_owned(),
                );
            }
        }
        root.prefix_of(NS_PRODUCTION).map(str::to_owned)
    } else {
        None
    };
    let colour_attr = match structure {
        Structure::Bambu => Some("paint_color".to_owned()),
        Structure::Prusa => Some(format!(
            "{}:mmu_segmentation",
            doc.root_model()
                .root_attrs
                .iter()
                .find(|(n, v)| n.starts_with("xmlns:") && v.contains("slic3r"))
                .map_or("slic3rpe", |(n, _)| &n[6..])
        )),
        Structure::Core => None,
    };

    {
        let root = doc.models.get_mut(&root_path).expect("root model exists");
        if root.prefix_of(ORIGIN_NAMESPACE).is_none()
            && xml::attr(&root.root_attrs, "xmlns:splitter").is_none()
        {
            root.root_attrs
                .push(("xmlns:splitter".into(), ORIGIN_NAMESPACE.into()));
        }
    }
    // Part number → ids of the new objects.
    let mut new_object_id = Vec::with_capacity(parts.len());
    let mut new_mesh_id = Vec::with_capacity(parts.len());
    let mut new_objects: Vec<Resource> = Vec::new();
    let mut new_models: Vec<(String, ModelPart)> = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let mut columns: Vec<TriColumn> = p
            .columns
            .iter()
            .filter(|c| {
                !(options.single_colour && paint::paint_kind(&c.name) == Some(PaintKind::Colour))
            })
            .cloned()
            .collect();
        let has_colour = columns
            .iter()
            .any(|c| paint::paint_kind(&c.name) == Some(PaintKind::Colour));
        if !options.single_colour
            && options.paint_from_tri_attr
            && !has_colour
            && !p.mesh.tri_attr.is_empty()
        {
            if let Some(name) = &colour_attr {
                let own = filaments[i].unwrap_or(0);
                let codes: Vec<Option<String>> = p
                    .mesh
                    .tri_attr
                    .iter()
                    .map(|&a| {
                        if a == own {
                            None
                        } else {
                            paint::encode_leaf(a)
                        }
                    })
                    .collect();
                if codes.iter().any(Option::is_some) {
                    columns.push(TriColumn::from_values(
                        name,
                        codes.iter().map(|c| c.as_deref()),
                    ));
                }
            }
        }
        let mesh = MeshData {
            vertices: if unit == 1.0 {
                p.mesh.positions.clone()
            } else {
                p.mesh
                    .positions
                    .iter()
                    .map(|v| [v[0] / unit, v[1] / unit, v[2] / unit])
                    .collect()
            },
            triangles: p.mesh.triangles.clone(),
            tri_columns: columns,
            ..Default::default()
        };
        let src_attrs = &source_attrs[&p.source_object];
        if structure == Structure::Bambu {
            let (mesh_id, object_id) = (next_id, next_id + 1);
            next_id += 2;
            let prefix = prod.as_deref().unwrap_or("p");
            let path = (1u32..)
                .map(|k| format!("3D/Objects/teil_{}.model", mesh_id + k - 1))
                .find(|n| {
                    doc.package.find_ci(n).is_none() && !new_models.iter().any(|(m, _)| m == n)
                })
                .expect("a free name exists");
            let mut sub = sub_template.clone().unwrap_or_else(|| ModelPart {
                decl: Some(xml::DEFAULT_DECL.to_owned()),
                root_attrs: doc.root_model().root_attrs.clone(),
                ..Default::default()
            });
            sub.resources_mut().push(Resource::Object(Object {
                attrs: vec![
                    ("id".into(), mesh_id.to_string()),
                    (format!("{prefix}:UUID"), uuid(1, mesh_id)),
                    ("type".into(), "model".into()),
                ],
                children: vec![ObjectChild::Mesh(mesh)],
            }));
            sub.build_mut();
            let comp = XmlElement::new("component")
                .with(&format!("{prefix}:path"), format!("/{path}"))
                .with("objectid", mesh_id.to_string())
                .with(&format!("{prefix}:UUID"), uuid(2, mesh_id))
                .with("transform", Transform::IDENTITY.to_string());
            new_objects.push(Resource::Object(Object {
                attrs: vec![
                    ("id".into(), object_id.to_string()),
                    (format!("{prefix}:UUID"), uuid(3, object_id)),
                    ("type".into(), "model".into()),
                ],
                children: vec![
                    origin_group(&origins[i]),
                    ObjectChild::Components(XmlElement::new("components").child(comp)),
                ],
            }));
            new_models.push((path, sub));
            new_object_id.push(object_id);
            new_mesh_id.push(mesh_id);
        } else {
            let object_id = next_id;
            next_id += 1;
            let mut attrs: Vec<(String, String)> = vec![("id".into(), object_id.to_string())];
            for (n, v) in src_attrs {
                // Material and type of the original carry over; ids and UUIDs do not.
                if matches!(n.as_str(), "type" | "pid" | "pindex" | "partnumber") {
                    attrs.push((n.clone(), v.clone()));
                }
            }
            if xml::attr(&attrs, "type").is_none() {
                attrs.push(("type".into(), "model".into()));
            }
            attrs.push(("name".into(), names[i].clone()));
            new_objects.push(Resource::Object(Object {
                attrs,
                children: vec![origin_group(&origins[i]), ObjectChild::Mesh(mesh)],
            }));
            new_object_id.push(object_id);
            new_mesh_id.push(object_id);
        }
    }
    let item_prefix = doc.root_model().prefix_of(NS_PRODUCTION).map(str::to_owned);
    {
        let root = doc.models.get_mut(&root_path).expect("root model exists");
        let resources = root.resources_mut();
        let pos = resources.iter().position(|r| matches!(r, Resource::Object(o) if o.id().is_some_and(|id| sources.contains(&id)))).unwrap_or(resources.len());
        let tail = resources.split_off(pos);
        resources.extend(new_objects);
        resources.extend(tail);
        let build = root.build_mut();
        // Kept items whose plate moves in the grid are shifted with it.
        let mut item_index = 0usize;
        let mut kept: Vec<XmlNode> = Vec::new();
        for node in std::mem::take(&mut build.children) {
            let XmlNode::Element(mut it) = node else {
                kept.push(node);
                continue;
            };
            if it.name != "item" {
                kept.push(XmlNode::Element(it));
                continue;
            }
            let b = &builds[item_index];
            item_index += 1;
            if removed.contains(&b.object_id) {
                continue;
            }
            if has_plates {
                if let Some(old) = b.plate {
                    let new = plate_map.get(&old).copied().unwrap_or(old);
                    let (o, n) = (old_grid.origin(old), new_grid.origin(new));
                    if o != n {
                        let t = Transform::parse(
                            it.attr("transform").unwrap_or("1 0 0 0 1 0 0 0 1 0 0 0"),
                        )?;
                        it.set_attr(
                            "transform",
                            t.translated([(n[0] - o[0]) / unit, (n[1] - o[1]) / unit, 0.0])
                                .to_string(),
                        );
                    }
                }
            }
            kept.push(XmlNode::Element(it));
        }
        build.children = kept;
        for inst in &insts {
            let mut t = inst.transform.0;
            for v in &mut t[9..12] {
                *v /= unit;
            }
            let id = new_object_id[inst.part];
            let mut it = XmlElement::new("item").with("objectid", id.to_string());
            if let Some(p) = &item_prefix {
                it.attrs
                    .push((format!("{p}:UUID"), uuid(4, id * 64 + inst.src.instance_id)));
            }
            it.attrs
                .push(("transform".into(), Transform(t).to_string()));
            it.attrs.push((
                "printable".into(),
                if inst.src.printable { "1" } else { "0" }.into(),
            ));
            build.push(it);
        }
    }

    // Objects only the removed sources used go away, with their model part if it becomes empty.
    let still = reachable(
        &doc,
        &doc.build_objects()?
            .into_iter()
            .map(|b| (b.model_path, b.object_id))
            .collect::<Vec<_>>(),
    );
    let orphans: Vec<(String, u32)> = before.difference(&still).cloned().collect();
    let mut gone_models: Vec<String> = Vec::new();
    for (path, id) in &orphans {
        let Some(m) = doc.models.get_mut(path) else {
            continue;
        };
        m.resources_mut()
            .retain(|r| !matches!(r, Resource::Object(o) if o.id() == Some(*id)));
        doc.dirty.insert(path.clone());
        if *path != root_path && m.objects().next().is_none() {
            gone_models.push(path.clone());
        }
    }
    let limits = doc.limits.clone();
    let root_rels = opc::rels_name_for(&root_path);
    for path in &gone_models {
        doc.remove_model(path);
        report.removed_entries.push(path.clone());
    }
    if !gone_models.is_empty() {
        opc::remove_relationships(&mut doc.package, &root_rels, &limits, |t| {
            gone_models.iter().any(|g| g.eq_ignore_ascii_case(t))
        })?;
        opc::drop_overrides(&mut doc.package, &limits, |t| {
            gone_models.iter().any(|g| g.eq_ignore_ascii_case(t))
        });
    }
    for (path, part) in new_models {
        // New model parts go right after the root model.
        let pos = doc
            .package
            .entries
            .iter()
            .rposition(|e| doc.models.contains_key(&e.name))
            .map_or(doc.package.entries.len(), |p| p + 1);
        doc.package
            .entries
            .insert(pos, Entry::new(&path, Vec::new()));
        opc::add_relationship(&mut doc.package, &root_rels, &path, opc::REL_MODEL, &limits);
        doc.insert_model(&path, part);
    }
    opc::ensure_content_type(&mut doc.package, "rels", opc::TYPE_RELS, &limits);
    opc::ensure_content_type(&mut doc.package, "model", opc::TYPE_MODEL, &limits);

    // ---- report rows --------------------------------------------------------------------------
    let mut instance_counter: BTreeMap<u32, u32> = BTreeMap::new();
    for inst in &insts {
        let id = new_object_id[inst.part];
        let n = instance_counter.entry(id).or_default();
        report.parts.push(WrittenPart {
            part: inst.part,
            object_id: id,
            instance_id: *n,
            name: names[inst.part].clone(),
            source_object: parts[inst.part].source_object,
            source_name: source_name(parts[inst.part].source_object),
            part_index: part_index[inst.part],
            part_count: counts[&parts[inst.part].source_object],
            filament: filaments[inst.part],
            plate: inst.plate,
            transform: inst.transform,
            origin_transform: inst.src.transform,
            origin: origins[inst.part].clone(),
        });
        *n += 1;
    }
    report.plate_count = if has_plates { plate_count } else { 0 };

    // ---- slicer project data ------------------------------------------------------------------
    match structure {
        Structure::Bambu => rewrite_bambu(
            &mut doc,
            parts,
            options,
            &report.parts,
            &new_mesh_id,
            &removed,
            &plate_map,
            plate_count,
        )?,
        Structure::Prusa => rewrite_prusa(&mut doc, parts, &report.parts, &removed)?,
        Structure::Core => {}
    }
    remove_stale(&mut doc, options, structure, &mut report)?;
    write_split_info(&mut doc, &report);
    write_origin_collection(&mut doc)?;
    Ok((doc, report))
}

#[allow(clippy::too_many_arguments)]
fn rewrite_bambu(
    doc: &mut Document,
    parts: &[SplitPart],
    options: &SplitOptions,
    written: &[WrittenPart],
    mesh_ids: &[u32],
    removed: &BTreeSet<u32>,
    plate_map: &BTreeMap<u32, u32>,
    plate_count: u32,
) -> Result<()> {
    let mut cfg = load_xml(doc, bambu::MODEL_SETTINGS, "config")?;
    let old_children = std::mem::take(&mut cfg.root.children);
    let source_cfg: BTreeMap<u32, XmlElement> = old_children
        .iter()
        .filter_map(|c| match c {
            XmlNode::Element(e) if e.name == "object" => {
                Some((e.attr("id")?.trim().parse().ok()?, e.clone()))
            }
            _ => None,
        })
        .collect();
    let mut max_identify = 0u32;
    for c in &old_children {
        if let XmlNode::Element(p) = c {
            for i in p.elements_named("model_instance") {
                max_identify = max_identify.max(
                    meta(i, "identify_id")
                        .and_then(|v| v.trim().parse().ok())
                        .unwrap_or(0),
                );
            }
        }
    }
    // New object entries, once per part.
    let mut new_objects: Vec<XmlNode> = Vec::new();
    let mut done: BTreeSet<usize> = BTreeSet::new();
    for w in written {
        if !done.insert(w.part) {
            continue;
        }
        let faces = parts[w.part].mesh.triangles.len().to_string();
        let src = source_cfg.get(&w.source_object);
        let mut obj = XmlElement::new("object").with("id", w.object_id.to_string());
        obj.push(
            XmlElement::new("metadata")
                .with("key", "name")
                .with("value", w.name.clone()),
        );
        let extruder = w.filament.unwrap_or(1).to_string();
        obj.push(
            XmlElement::new("metadata")
                .with("key", "extruder")
                .with("value", extruder.clone()),
        );
        if let Some(src) = src {
            // Per-object print settings of the original apply to its parts as well.
            for m in src.elements_named("metadata") {
                if let Some(k) = m.attr("key") {
                    if k != "name" && k != "extruder" && k != ORIGIN_KEY {
                        obj.push(m.clone());
                    }
                }
            }
        }
        if rests_on_point_or_edge(&parts[w.part].mesh, &w.transform)
            && !obj
                .elements_named("metadata")
                .any(|m| m.attr("key") == Some("enable_support"))
        {
            // A loose piece (paint island) that touches the bed only with a point or an edge has
            // an empty first layer. Bambu Studio slices it with a warning, OrcaSlicer refuses
            // ("One object has an empty first layer ... enable supports") when supports are off.
            // A setting the source object names explicitly is the user's choice and stays.
            obj.push(
                XmlElement::new("metadata")
                    .with("key", "enable_support")
                    .with("value", "1"),
            );
        }
        obj.push(
            XmlElement::new("metadata")
                .with("key", ORIGIN_KEY)
                .with("value", w.origin.clone()),
        );
        obj.push(XmlElement::new("metadata").with("face_count", faces.clone()));
        let mut part = XmlElement::new("part")
            .with("id", mesh_ids[w.part].to_string())
            .with("subtype", "normal_part");
        part.push(
            XmlElement::new("metadata")
                .with("key", "name")
                .with("value", w.name.clone()),
        );
        part.push(
            XmlElement::new("metadata")
                .with("key", "matrix")
                .with("value", Transform::IDENTITY.to_matrix4_string()),
        );
        part.push(
            XmlElement::new("metadata")
                .with("key", "extruder")
                .with("value", extruder),
        );
        part.push(
            XmlElement::new("mesh_stat")
                .with("face_count", faces)
                .with("edges_fixed", "0")
                .with("degenerate_facets", "0")
                .with("facets_removed", "0")
                .with("facets_reversed", "0")
                .with("backwards_edges", "0"),
        );
        obj.push(part);
        new_objects.push(XmlNode::Element(obj));
    }
    let thumbnail_keys = [
        "thumbnail_file",
        "thumbnail_no_light_file",
        "top_file",
        "pick_file",
        "gcode_file",
        "pattern_file",
        "pattern_bbox_file",
    ];
    let mut plates: BTreeMap<u32, XmlElement> = BTreeMap::new();
    let mut assemble: Option<XmlElement> = None;
    let mut rest: Vec<XmlNode> = Vec::new();
    let mut objects: Vec<XmlNode> = Vec::new();
    let mut inserted = false;
    let mut old_plate_no = 0u32;
    for c in old_children {
        match c {
            XmlNode::Element(e) if e.name == "object" => {
                let id: Option<u32> = e.attr("id").and_then(|v| v.trim().parse().ok());
                let is_source = id.is_some_and(|id| written.iter().any(|w| w.source_object == id));
                if is_source && !inserted {
                    objects.append(&mut new_objects);
                    inserted = true;
                }
                if !id.is_some_and(|id| removed.contains(&id)) {
                    objects.push(XmlNode::Element(e));
                }
            }
            XmlNode::Element(mut e) if e.name == "plate" => {
                old_plate_no += 1;
                let old_id = meta(&e, "plater_id")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(old_plate_no);
                let Some(&new_id) = plate_map.get(&old_id) else {
                    continue;
                };
                e.children.retain(|c| match c {
                    XmlNode::Element(m) if m.name == "metadata" => {
                        !m.attr("key").is_some_and(|k| thumbnail_keys.contains(&k))
                    }
                    XmlNode::Element(i) if i.name == "model_instance" => !meta(i, "object_id")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .is_some_and(|id| removed.contains(&id)),
                    _ => true,
                });
                set_meta(&mut e, "plater_id", &new_id.to_string());
                plates.insert(new_id, e);
            }
            XmlNode::Element(mut e) if e.name == "assemble" => {
                e.children.retain(|c| match c {
                    XmlNode::Element(a) => !a
                        .attr("object_id")
                        .and_then(|v| v.trim().parse::<u32>().ok())
                        .is_some_and(|id| removed.contains(&id)),
                    _ => true,
                });
                assemble = Some(e);
            }
            other => rest.push(other),
        }
    }
    objects.append(&mut new_objects);
    for n in 1..=plate_count.max(1) {
        plates.entry(n).or_insert_with(|| {
            let mut p = XmlElement::new("plate");
            p.push(
                XmlElement::new("metadata")
                    .with("key", "plater_id")
                    .with("value", n.to_string()),
            );
            p.push(
                XmlElement::new("metadata")
                    .with("key", "plater_name")
                    .with("value", ""),
            );
            p.push(
                XmlElement::new("metadata")
                    .with("key", "locked")
                    .with("value", "false"),
            );
            p
        });
    }
    let mut assemble = assemble.unwrap_or_else(|| XmlElement::new("assemble"));
    for w in written {
        let plate = plates
            .get_mut(&w.plate.unwrap_or(1))
            .expect("every used plate exists");
        max_identify += 1;
        let mut inst = XmlElement::new("model_instance");
        inst.push(
            XmlElement::new("metadata")
                .with("key", "object_id")
                .with("value", w.object_id.to_string()),
        );
        inst.push(
            XmlElement::new("metadata")
                .with("key", "instance_id")
                .with("value", w.instance_id.to_string()),
        );
        inst.push(
            XmlElement::new("metadata")
                .with("key", "identify_id")
                .with("value", max_identify.to_string()),
        );
        plate.push(inst);
        // The assembly view shows the parts where they belong in the original model.
        assemble.push(
            XmlElement::new("assemble_item")
                .with("object_id", w.object_id.to_string())
                .with("instance_id", w.instance_id.to_string())
                .with("transform", w.origin_transform.to_string())
                .with("offset", "0 0 0"),
        );
    }
    if let Thumbnails::Replace(pictures) = &options.thumbnails {
        for (n, _) in pictures {
            if let Some(p) = plates.get_mut(n) {
                set_meta(p, "thumbnail_file", &format!("Metadata/plate_{n}.png"));
            }
        }
    }
    cfg.root.children = objects;
    cfg.root
        .children
        .extend(plates.into_values().map(XmlNode::Element));
    cfg.root.children.push(XmlNode::Element(assemble));
    cfg.root.children.extend(rest);
    doc.package.set(bambu::MODEL_SETTINGS, xml::write(&cfg));
    // Slice results describe the old plates: keep only the header.
    if let Some(mut info) = doc.xml_entry(bambu::SLICE_INFO)? {
        let n = info.root.children.len();
        info.root
            .children
            .retain(|c| !matches!(c, XmlNode::Element(e) if e.name == "plate"));
        if info.root.children.len() != n {
            doc.package.set(bambu::SLICE_INFO, xml::write(&info));
        }
    }
    Ok(())
}

fn rewrite_prusa(
    doc: &mut Document,
    parts: &[SplitPart],
    written: &[WrittenPart],
    removed: &BTreeSet<u32>,
) -> Result<()> {
    if !doc.package.contains(bambu::PRUSA_MODEL_CONFIG) {
        return Ok(());
    }
    let mut cfg = load_xml(doc, bambu::PRUSA_MODEL_CONFIG, "config")?;
    let source_cfg: BTreeMap<u32, XmlElement> = cfg
        .root
        .elements_named("object")
        .filter_map(|e| Some((e.attr("id")?.trim().parse().ok()?, e.clone())))
        .collect();
    cfg.root.children.retain(|c| !matches!(c, XmlNode::Element(e) if e.name == "object" && e.attr("id").and_then(|v| v.trim().parse::<u32>().ok()).is_some_and(|id| removed.contains(&id))));
    let mut done: BTreeSet<usize> = BTreeSet::new();
    for w in written {
        if !done.insert(w.part) {
            continue;
        }
        let instances = written.iter().filter(|x| x.part == w.part).count();
        let faces = parts[w.part].mesh.triangles.len();
        let meta_el = |kind: &str, key: &str, value: String| {
            XmlElement::new("metadata")
                .with("type", kind)
                .with("key", key)
                .with("value", value)
        };
        let mut obj = XmlElement::new("object")
            .with("id", w.object_id.to_string())
            .with("instances_count", instances.to_string());
        obj.push(meta_el("object", "name", w.name.clone()));
        if let Some(f) = w.filament {
            obj.push(meta_el("object", "extruder", f.to_string()));
        }
        if let Some(src) = source_cfg.get(&w.source_object) {
            for m in src.elements_named("metadata") {
                if m.attr("type") == Some("object")
                    && !matches!(m.attr("key"), Some("name" | "extruder" | ORIGIN_KEY))
                {
                    obj.push(m.clone());
                }
            }
        }
        let mut vol = XmlElement::new("volume")
            .with("firstid", "0")
            .with("lastid", (faces - 1).to_string());
        vol.push(meta_el("volume", "name", w.name.clone()));
        vol.push(meta_el("volume", "volume_type", "ModelPart".into()));
        vol.push(meta_el(
            "volume",
            "matrix",
            Transform::IDENTITY.to_matrix4_string(),
        ));
        if let Some(f) = w.filament {
            vol.push(meta_el("volume", "extruder", f.to_string()));
        }
        vol.push(
            XmlElement::new("mesh")
                .with("edges_fixed", "0")
                .with("degenerate_facets", "0")
                .with("facets_removed", "0")
                .with("facets_reversed", "0")
                .with("backwards_edges", "0"),
        );
        obj.push(vol);
        cfg.root.push(obj);
    }
    doc.package.set(bambu::PRUSA_MODEL_CONFIG, xml::write(&cfg));
    Ok(())
}

/// Whether an entry is a plate picture or sliced data of a Bambu/Orca project.
fn is_plate_file(name: &str) -> bool {
    let Some(file) = name.strip_prefix("Metadata/") else {
        return false;
    };
    let lower = file.to_ascii_lowercase();
    let stems = ["plate_", "plate_no_light_", "top_", "pick_"];
    let exts = [".png", ".gcode", ".gcode.md5", ".json"];
    stems.iter().any(|s| {
        lower.strip_prefix(s).is_some_and(|rest| {
            exts.iter().any(|e| {
                rest.strip_suffix(e).is_some_and(|n| {
                    !n.is_empty()
                        && n.trim_end_matches("_small")
                            .bytes()
                            .all(|b| b.is_ascii_digit())
                })
            })
        })
    })
}

fn remove_stale(
    doc: &mut Document,
    options: &SplitOptions,
    structure: Structure,
    report: &mut SplitReport,
) -> Result<()> {
    let limits = doc.limits.clone();
    // Data addressed by object order or plate number, which changed.
    let by_position = [
        bambu::CUT_INFORMATION,
        "Metadata/custom_gcode_per_layer.xml",
        "Metadata/layer_heights_profile.txt",
        "Metadata/layer_config_ranges.xml",
        "Metadata/brim_ear_points.txt",
        "Metadata/filament_sequence.json",
        "Metadata/Slic3r_PE_layer_heights_profile.txt",
        "Metadata/Prusa_Slicer_layer_config_ranges.xml",
        "Metadata/Slic3r_PE_sla_support_points.txt",
        "Metadata/Slic3r_PE_sla_drain_holes.txt",
        "Metadata/Prusa_Slicer_custom_gcode_per_print_z.xml",
        "Metadata/Prusa_Slicer_wipe_tower_information.xml",
        "Metadata/Prusa_Slicer_cut_information.xml",
    ];
    let thumb_targets: Vec<String> = opc::relationships(&doc.package, opc::ROOT_RELS, &limits)
        .into_iter()
        .filter(|r| r.rel_type.to_ascii_lowercase().contains("thumbnail"))
        // Cover pictures of the project (`Auxiliaries/…`, e.g. from a model platform) show the
        // model, not a plate; they stay valid as long as the file holds the whole model.
        .filter(|r| {
            !(options.keep_cover && r.target.to_ascii_lowercase().starts_with("auxiliaries/"))
        })
        .map(|r| r.target)
        .collect();
    let stale: Vec<String> = doc
        .package
        .names()
        .filter(|n| {
            by_position.iter().any(|b| b.eq_ignore_ascii_case(n))
                || (!options.keep_cover
                    && n.to_ascii_lowercase().starts_with("auxiliaries/.thumbnails/"))
                || (structure == Structure::Bambu && is_plate_file(n))
                || thumb_targets.iter().any(|t| t.eq_ignore_ascii_case(n))
        })
        .map(str::to_owned)
        .collect();
    for n in &stale {
        doc.package.remove(n);
        report.removed_entries.push(n.clone());
    }
    // No relationship part may keep pointing at a removed entry (Bambu Studio also keeps
    // `Metadata/_rels/model_settings.config.rels` for the sliced G-code).
    let rels_parts: Vec<String> = doc
        .package
        .names()
        .filter(|n| n.to_ascii_lowercase().ends_with(".rels"))
        .map(str::to_owned)
        .collect();
    for rels in rels_parts {
        opc::remove_relationships(&mut doc.package, &rels, &limits, |t| {
            stale.iter().any(|s| s.eq_ignore_ascii_case(t))
                || thumb_targets.iter().any(|s| s.eq_ignore_ascii_case(t))
                // Also references to plate files that were never in the archive.
                || (structure == Structure::Bambu && is_plate_file(t))
        })?;
    }
    opc::drop_overrides(&mut doc.package, &limits, |t| {
        stale.iter().any(|s| s.eq_ignore_ascii_case(t))
    });
    if let Thumbnails::Replace(pictures) = &options.thumbnails {
        for (n, png) in pictures {
            if !png.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
                return Err(Error::Request(format!(
                    "thumbnail for plate {n} is not a PNG"
                )));
            }
            if structure == Structure::Bambu {
                if *n == 0 || *n > report.plate_count.max(1) {
                    return Err(Error::Request(format!(
                        "thumbnail for plate {n}, but the result has {} plates",
                        report.plate_count.max(1)
                    )));
                }
                let name = format!("Metadata/plate_{n}.png");
                doc.package.set(&name, png.clone());
                if *n == 1 {
                    opc::add_relationship(
                        &mut doc.package,
                        opc::ROOT_RELS,
                        &name,
                        opc::REL_THUMBNAIL,
                        &limits,
                    );
                }
            } else if *n == 1 {
                doc.package.set("Metadata/thumbnail.png", png.clone());
                opc::add_relationship(
                    &mut doc.package,
                    opc::ROOT_RELS,
                    "Metadata/thumbnail.png",
                    opc::REL_THUMBNAIL,
                    &limits,
                );
            }
        }
        opc::ensure_content_type(&mut doc.package, "png", "image/png", &limits);
    }
    Ok(())
}

/// Rewrites the model-level collection of all records of the result: the objects' own records,
/// and for objects without one the record the old collection assigned to them.
fn write_origin_collection(doc: &mut Document) -> Result<()> {
    let records: Vec<String> = origin::origin_parts(doc)?
        .into_iter()
        .filter_map(|p| p.record.map(|r| r.to_json()))
        .collect();
    let root = doc.root.clone();
    let m = doc.models.get_mut(&root).expect("root model exists");
    if records.is_empty() {
        m.children.retain(|c| {
            !matches!(c, ModelChild::Metadata(e) if e.attr("name") == Some(origin::ORIGIN_COLLECTION_KEY))
        });
    } else {
        m.set_metadata(
            origin::ORIGIN_COLLECTION_KEY,
            &format!("[{}]", records.join(",")),
        );
    }
    doc.dirty.insert(root);
    Ok(())
}

/// `<metadatagroup>` with the `splitter:origin` record of a part object.
fn origin_group(json: &str) -> ObjectChild {
    let mut md = XmlElement::new("metadata")
        .with("name", ORIGIN_KEY)
        .with("preserve", "1");
    md.children.push(XmlNode::Text(json.to_owned()));
    ObjectChild::Other(XmlNode::Element(XmlElement::new("metadatagroup").child(md)))
}

/// The `splitter:origin` record of every part. Parts of one source object form one "model" of
/// the record; the part mesh is written in the frame of its source object, so the transform
/// back into the original is the identity.
fn origin_records(
    doc: &Document,
    parts: &[SplitPart],
    options: &SplitOptions,
    part_index: &[u32],
    counts: &BTreeMap<u32, u32>,
    filaments: &[Option<u32>],
    source_name: &dyn Fn(u32) -> String,
) -> Vec<String> {
    let run = options
        .run_id
        .clone()
        .filter(|r| !r.trim().is_empty())
        .unwrap_or_else(|| {
            let mut a = origin::Fnv::new(0);
            let mut b = origin::Fnv::new(0x9e37_79b9_7f4a_7c15);
            let mut feed = |bytes: &[u8]| {
                a.write(bytes);
                b.write(bytes);
            };
            for e in &doc.package.entries {
                feed(e.name.as_bytes());
                feed(&(e.data.len() as u64).to_le_bytes());
                feed(&e.data);
            }
            for p in parts {
                feed(&p.source_object.to_le_bytes());
                for v in p.mesh.positions.iter().flatten() {
                    feed(&v.to_bits().to_le_bytes());
                }
                for t in p.mesh.triangles.iter().flatten() {
                    feed(&t.to_le_bytes());
                }
            }
            let (x, y) = (a.finish(), b.finish());
            format!(
                "{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}",
                x >> 32,
                (x >> 16) & 0xffff,
                x & 0x0fff,
                ((y >> 48) & 0x3fff) | 0x8000,
                y & 0xffff_ffff_ffff
            )
        });
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let index = part_index[i] - 1;
            OriginRecord {
                v: origin::ORIGIN_VERSION,
                model: format!("{run}/{}", p.source_object),
                part: format!("p{index}"),
                index,
                count: counts[&p.source_object],
                transform: origin::IDENTITY_ROWS,
                source_object: Some(source_name(p.source_object)),
                filament: filaments[i],
                check: OriginCheck::of(&p.mesh),
            }
            .to_json()
        })
        .collect()
}

fn numbers(t: &Transform) -> Json {
    Json::Array(t.0.iter().map(|v| Json::Number(*v)).collect())
}

fn write_split_info(doc: &mut Document, report: &SplitReport) {
    let parts = report
        .parts
        .iter()
        .map(|w| {
            Json::Object(vec![
                ("object_id".into(), Json::Number(f64::from(w.object_id))),
                ("instance_id".into(), Json::Number(f64::from(w.instance_id))),
                ("name".into(), Json::String(w.name.clone())),
                (
                    "source_object_id".into(),
                    Json::Number(f64::from(w.source_object)),
                ),
                ("source_name".into(), Json::String(w.source_name.clone())),
                ("part_index".into(), Json::Number(f64::from(w.part_index))),
                ("part_count".into(), Json::Number(f64::from(w.part_count))),
                (
                    "filament".into(),
                    w.filament
                        .map_or(Json::Null, |f| Json::Number(f64::from(f))),
                ),
                (
                    "plate".into(),
                    w.plate.map_or(Json::Null, |p| Json::Number(f64::from(p))),
                ),
                ("transform".into(), numbers(&w.transform)),
                ("origin_transform".into(), numbers(&w.origin_transform)),
            ])
        })
        .collect();
    let json = Json::Object(vec![
        ("format".into(), Json::String("modell-splitter".into())),
        ("version".into(), Json::Number(1.0)),
        ("unit".into(), Json::String("millimeter".into())),
        ("parts".into(), Json::Array(parts)),
    ]);
    doc.package.set(SPLIT_INFO, json.to_text().into_bytes());
}

/// Origin of one part as recorded when the file was written.
#[derive(Debug, Clone, PartialEq)]
pub struct PartOrigin {
    pub object_id: u32,
    pub instance_id: u32,
    pub name: Option<String>,
    pub source_object: Option<u32>,
    pub source_name: Option<String>,
    pub part_index: Option<u32>,
    pub part_count: Option<u32>,
    pub filament: Option<u32>,
    /// Object frame → world of the original, assembled model (mm).
    pub origin_transform: Transform,
}

/// Where the origins were found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginSource {
    /// The splitter's own entry: complete.
    SplitInfo,
    /// The assembly view of a Bambu/Orca project: positions only. This survives saving in the slicer.
    AssemblyView,
}

/// Reads the recorded original positions of the parts, for putting a split model together again.
/// Falls back to the assembly view of Bambu/Orca projects when the splitter's entry is gone
/// (the slicers drop unknown entries when they save).
pub fn read_part_origins(doc: &Document) -> Result<Option<(OriginSource, Vec<PartOrigin>)>> {
    let u = |v: Option<&Json>| {
        v.and_then(Json::as_f64)
            .filter(|n| *n >= 0.0 && n.fract() == 0.0 && *n <= f64::from(u32::MAX))
            .map(|n| n as u32)
    };
    if let Some(json) = doc
        .package
        .get(SPLIT_INFO)
        .and_then(|d| std::str::from_utf8(d).ok())
        .and_then(Json::parse)
    {
        if json.get("format").and_then(Json::as_str) == Some("modell-splitter") {
            let existing: BTreeSet<u32> =
                doc.build_objects()?.iter().map(|b| b.object_id).collect();
            let mut out = Vec::new();
            for p in json
                .get("parts")
                .and_then(Json::as_array)
                .unwrap_or_default()
            {
                let Some(object_id) = u(p.get("object_id")) else {
                    continue;
                };
                let nums: Vec<f64> = p
                    .get("origin_transform")
                    .and_then(Json::as_array)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(Json::as_f64)
                    .collect();
                let Ok(m) = <[f64; 12]>::try_from(nums) else {
                    continue;
                };
                if !existing.contains(&object_id) {
                    continue;
                }
                out.push(PartOrigin {
                    object_id,
                    instance_id: u(p.get("instance_id")).unwrap_or(0),
                    name: p.get("name").and_then(Json::as_str).map(str::to_owned),
                    source_object: u(p.get("source_object_id")),
                    source_name: p
                        .get("source_name")
                        .and_then(Json::as_str)
                        .map(str::to_owned),
                    part_index: u(p.get("part_index")),
                    part_count: u(p.get("part_count")),
                    filament: u(p.get("filament")),
                    origin_transform: Transform(m),
                });
            }
            if !out.is_empty() {
                return Ok(Some((OriginSource::SplitInfo, out)));
            }
        }
    }
    let Some(settings) = doc.model_settings()? else {
        return Ok(None);
    };
    let builds = doc.build_objects()?;
    let out: Vec<PartOrigin> = settings
        .assemble
        .iter()
        .filter_map(|a| {
            let b = builds
                .iter()
                .find(|b| b.object_id == a.object_id && b.instance_id == a.instance_id)?;
            Some(PartOrigin {
                object_id: a.object_id,
                instance_id: a.instance_id,
                name: b.name.clone(),
                source_object: None,
                source_name: None,
                part_index: None,
                part_count: None,
                filament: b.extruder,
                origin_transform: a.transform?,
            })
        })
        .collect();
    Ok(if out.is_empty() {
        None
    } else {
        Some((OriginSource::AssemblyView, out))
    })
}
