//! Parts of one output file onto the plates of the printer (Bambu Studio / OrcaSlicer projects).
//!
//! A split keeps every part where its original stood. When parts of one file would lie in each
//! other (a colour solid laid flat next to the base of its house, a chimney that came loose) or
//! stand over the edge of their plate, they have to move. They move on their own plate first,
//! then onto the next plate of the file that has room, then onto a new plate; a part never lies
//! across a plate border. Plates the file does not use are left out, so every file starts with
//! plate 1 and the slicer finds no empty plates.
//!
//! The slicer puts plates into a grid whose number of columns depends on the plate count
//! ([`PlateGrid`]): positions are kept relative to the plate and converted to world coordinates
//! with the grid of the file's own plate count.

use splitter_3mf::bambu::PlateGrid;
use splitter_3mf::document::{BuildObject, Structure};
use splitter_3mf::json::Json;
use splitter_3mf::transform::Transform;
use splitter_3mf::xml::{self, XmlElement, XmlNode};
use splitter_3mf::Document;
use splitter_protocol::{EngineError, ErrorKind};
use std::collections::{BTreeMap, BTreeSet};

/// Distance between footprints without supports, mm.
const DEFAULT_GAP: f64 = 5.0;
/// Smallest tested gap for the chapel's supports; other support settings may need more room.
const SUPPORT_GAP: f64 = 10.0;
/// Distance of moved parts from the plate edge, mm.
const MARGIN: f64 = 2.0;
const EPS: f64 = 1e-6;

/// Read from the source before splitting: object overrides take precedence over the project.
pub(crate) fn gap_for_document(doc: &Document) -> Result<f64, EngineError> {
    let enabled = |value: &str| match value.trim() {
        "1" | "true" => Some(true),
        "0" | "false" => Some(false),
        _ => None,
    };
    let global = doc
        .project_settings()
        .and_then(|s| match s.get("enable_support") {
            Some(Json::String(v)) => enabled(v),
            Some(Json::Bool(v)) => Some(*v),
            Some(Json::Number(v)) => Some(*v == 1.0),
            _ => None,
        })
        .unwrap_or(false);
    let settings = doc.model_settings().map_err(crate::project::invalid)?;
    let objects = doc.build_objects().map_err(crate::project::invalid)?;
    let supports = (objects.is_empty() && global)
        || objects.iter().any(|b| {
            settings
                .as_ref()
                .and_then(|s| s.object(b.object_id))
                .and_then(|o| o.metadata.iter().find(|(k, _)| k == "enable_support"))
                .and_then(|(_, v)| enabled(v))
                .unwrap_or(global)
        });
    Ok(if supports { SUPPORT_GAP } else { DEFAULT_GAP })
}

/// Footprint of one part in world coordinates, on the plate the project names for it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Item {
    pub plate: u32,
    pub lo: [f64; 2],
    pub hi: [f64; 2],
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Layout {
    /// Per item: new plate (1-based, plates of this file only) and world translation.
    pub placed: Vec<(u32, [f64; 2])>,
    pub plate_count: u32,
    /// Per new plate: the old plate it continues (its name and settings stay), `None` for new ones.
    pub source: Vec<Option<u32>>,
    /// Items larger than the plate: each alone on a plate, centred.
    pub too_large: Vec<usize>,
    /// Items that had to move.
    pub moved: Vec<usize>,
}

struct Bin {
    source: Option<u32>,
    /// Plate-local boxes `[x0, y0, x1, y1]` of the items on it.
    boxes: Vec<(usize, [f64; 4])>,
}

fn overlaps(a: &[f64; 4], b: &[f64; 4], gap: f64) -> bool {
    a[0] < b[2] + gap - EPS
        && b[0] < a[2] + gap - EPS
        && a[1] < b[3] + gap - EPS
        && b[1] < a[3] + gap - EPS
}

/// Lowest-then-leftmost free spot for a `w × h` box on a plate of size `bed`, keeping `gap` to the
/// other boxes and `MARGIN` to the edge. Candidates are the plate corner and the right and top
/// sides of the boxes already there.
fn free_spot(bin: &Bin, w: f64, h: f64, bed: (f64, f64), gap: f64) -> Option<[f64; 2]> {
    let mut xs = vec![MARGIN];
    let mut ys = vec![MARGIN];
    for (_, b) in &bin.boxes {
        xs.push(b[2] + gap);
        ys.push(b[3] + gap);
    }
    xs.sort_by(f64::total_cmp);
    ys.sort_by(f64::total_cmp);
    for &y in &ys {
        for &x in &xs {
            if x + w > bed.0 - MARGIN + EPS || y + h > bed.1 - MARGIN + EPS {
                continue;
            }
            let cand = [x, y, x + w, y + h];
            if bin.boxes.iter().all(|(_, b)| !overlaps(&cand, b, gap)) {
                return Some([x, y]);
            }
        }
    }
    None
}

/// Places the items of one file. `grid` is the grid the items' world positions refer to.
pub(crate) fn arrange(items: &[Item], grid: PlateGrid, gap: f64) -> Layout {
    let bed = grid.bed;
    let local = |k: usize| -> [f64; 4] {
        let o = grid.origin(items[k].plate);
        [
            items[k].lo[0] - o[0],
            items[k].lo[1] - o[1],
            items[k].hi[0] - o[0],
            items[k].hi[1] - o[1],
        ]
    };
    let area = |k: usize| (items[k].hi[0] - items[k].lo[0]) * (items[k].hi[1] - items[k].lo[1]);
    // Plates in their order; on each, the largest parts claim their place first.
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| {
        items[a]
            .plate
            .cmp(&items[b].plate)
            .then(area(b).total_cmp(&area(a)))
            .then(a.cmp(&b))
    });
    let mut bins: Vec<Bin> = Vec::new();
    let mut bin_of_plate = std::collections::BTreeMap::new();
    for &k in &order {
        bin_of_plate.entry(items[k].plate).or_insert_with(|| {
            bins.push(Bin {
                source: Some(items[k].plate),
                boxes: Vec::new(),
            });
            bins.len() - 1
        });
    }
    let mut at: Vec<Option<(usize, [f64; 4])>> = vec![None; items.len()];
    let mut pending = Vec::new();
    for &k in &order {
        let b = local(k);
        let bin = &mut bins[bin_of_plate[&items[k].plate]];
        let inside = b[0] >= -EPS && b[1] >= -EPS && b[2] <= bed.0 + EPS && b[3] <= bed.1 + EPS;
        if inside && bin.boxes.iter().all(|(_, o)| !overlaps(&b, o, gap)) {
            bin.boxes.push((k, b));
            at[k] = Some((bin_of_plate[&items[k].plate], b));
        } else {
            pending.push(k);
        }
    }
    let mut too_large = Vec::new();
    for &k in &pending {
        let b = local(k);
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        if w > bed.0 - 2.0 * MARGIN + EPS || h > bed.1 - 2.0 * MARGIN + EPS {
            // Does not fit any plate: alone on a new one, centred, the slicer will say so.
            let x = (bed.0 - w) / 2.0;
            let y = (bed.1 - h) / 2.0;
            let place = [x, y, x + w, y + h];
            bins.push(Bin {
                source: None,
                boxes: vec![(k, place)],
            });
            at[k] = Some((bins.len() - 1, place));
            too_large.push(k);
            continue;
        }
        let own = bin_of_plate[&items[k].plate];
        let tries: Vec<usize> = std::iter::once(own)
            .chain((0..bins.len()).filter(|&i| i != own))
            .collect();
        let found = tries.into_iter().find_map(|i| {
            if bins[i]
                .boxes
                .first()
                .is_some_and(|(o, _)| too_large.contains(o))
            {
                return None;
            }
            free_spot(&bins[i], w, h, bed, gap).map(|p| (i, p))
        });
        let (i, p) = found.unwrap_or_else(|| {
            bins.push(Bin {
                source: None,
                boxes: Vec::new(),
            });
            let i = bins.len() - 1;
            (
                i,
                free_spot(&bins[i], w, h, bed, gap).unwrap_or([MARGIN, MARGIN]),
            )
        });
        let place = [p[0], p[1], p[0] + w, p[1] + h];
        bins[i].boxes.push((k, place));
        at[k] = Some((i, place));
    }
    // Plates without parts of this file go; the others keep their order.
    let used: Vec<usize> = (0..bins.len())
        .filter(|&i| !bins[i].boxes.is_empty())
        .collect();
    let number = |i: usize| used.iter().position(|&u| u == i).map(|p| p as u32 + 1);
    let new_grid = PlateGrid {
        bed,
        plate_count: used.len().max(1) as u32,
    };
    let placed = (0..items.len())
        .map(|k| {
            let (i, b) = at[k].expect("every item is placed");
            let n = number(i).expect("bin is used");
            let o = new_grid.origin(n);
            (
                n,
                [o[0] + b[0] - items[k].lo[0], o[1] + b[1] - items[k].lo[1]],
            )
        })
        .collect();
    let mut moved = pending;
    moved.sort_unstable();
    Layout {
        placed,
        plate_count: used.len() as u32,
        source: used.iter().map(|&i| bins[i].source).collect(),
        too_large,
        moved,
    }
}

/// Bed of projects that name none, as `splitter_3mf::split` assumes it.
const DEFAULT_BED: (f64, f64) = (256.0, 256.0);

/// Puts the listed build objects of a Bambu/Orca project onto its plates ([`arrange`]) and writes
/// the plates of `model_settings.config` for them alone: plates without these objects go, the
/// others are numbered from 1. Other build objects must be removed afterwards (the file holds
/// these objects only). Returns `None` for projects without plates.
pub(crate) fn place_on_plates(
    doc: &mut Document,
    ids: &BTreeSet<u32>,
    gap: f64,
) -> Result<Option<Layout>, EngineError> {
    use crate::project::invalid;
    if doc.structure() != Structure::Bambu {
        return Ok(None);
    }
    let grid = doc.plate_grid().unwrap_or(PlateGrid {
        bed: DEFAULT_BED,
        plate_count: doc
            .model_settings()
            .map_err(invalid)?
            .map_or(1, |s| s.plates.len().max(1) as u32),
    });
    let builds: Vec<BuildObject> = doc
        .build_objects()
        .map_err(invalid)?
        .into_iter()
        .filter(|b| ids.contains(&b.object_id))
        .collect();
    let mut items = Vec::with_capacity(builds.len());
    for b in &builds {
        let r = doc.resolve_object(b.object_id).map_err(invalid)?;
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &r.mesh.positions {
            let q = b.transform.apply(*p);
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        if !(lo[0].is_finite() && hi[0].is_finite()) {
            lo = [0.0; 2];
            hi = [0.0; 2];
        }
        items.push(Item {
            plate: b.plate.unwrap_or(1).clamp(1, grid.plate_count.max(1)),
            lo,
            hi,
        });
    }
    let layout = arrange(&items, grid, gap);
    let transforms: BTreeMap<u32, Transform> = builds
        .iter()
        .zip(&layout.placed)
        .map(|(b, (_, d))| (b.object_id, b.transform.translated([d[0], d[1], 0.0])))
        .collect();
    crate::project::set_transforms(doc, &transforms)?;
    let plate_of: Vec<((u32, u32), u32)> = builds
        .iter()
        .zip(&layout.placed)
        .map(|(b, (n, _))| ((b.object_id, b.instance_id), *n))
        .collect();
    set_plates(doc, &plate_of, &layout.source)?;
    Ok(Some(layout))
}

/// Rewrites the plates of `model_settings.config`: plate `n` (1-based) continues old plate
/// `source[n - 1]` (name, lock, filament settings) and holds the listed instances.
fn set_plates(
    doc: &mut Document,
    plate_of: &[((u32, u32), u32)],
    source: &[Option<u32>],
) -> Result<(), EngineError> {
    use crate::project::invalid;
    use splitter_3mf::bambu::{self, meta, set_meta};
    let Some(mut cfg) = doc.xml_entry(bambu::MODEL_SETTINGS).map_err(invalid)? else {
        return Ok(());
    };
    let mut old: BTreeMap<u32, XmlElement> = BTreeMap::new();
    let mut instances: BTreeMap<(u32, u32), XmlElement> = BTreeMap::new();
    let mut first = None;
    let mut ordinal = 0u32;
    let mut kept = Vec::new();
    for node in std::mem::take(&mut cfg.root.children) {
        match node {
            XmlNode::Element(mut e) if e.name == "plate" => {
                ordinal += 1;
                first.get_or_insert(kept.len());
                let id = meta(&e, "plater_id")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(ordinal);
                e.children.retain(|c| match c {
                    XmlNode::Element(m) if m.name == "model_instance" => {
                        let key = (
                            meta(m, "object_id").and_then(|v| v.trim().parse().ok()),
                            meta(m, "instance_id").and_then(|v| v.trim().parse().ok()),
                        );
                        if let (Some(o), i) = key {
                            instances.insert((o, i.unwrap_or(0)), m.clone());
                        }
                        false
                    }
                    _ => true,
                });
                old.insert(id, e);
            }
            other => kept.push(other),
        }
    }
    let mut plates = Vec::with_capacity(source.len());
    for (k, src) in source.iter().enumerate() {
        let n = k as u32 + 1;
        let mut plate = src.and_then(|s| old.get(&s).cloned()).unwrap_or_else(|| {
            XmlElement::new("plate")
                .child(
                    XmlElement::new("metadata")
                        .with("key", "plater_id")
                        .with("value", "0"),
                )
                .child(
                    XmlElement::new("metadata")
                        .with("key", "plater_name")
                        .with("value", ""),
                )
                .child(
                    XmlElement::new("metadata")
                        .with("key", "locked")
                        .with("value", "false"),
                )
        });
        set_meta(&mut plate, "plater_id", &n.to_string());
        for &((object, instance), p) in plate_of {
            if p != n {
                continue;
            }
            let inst = instances
                .get(&(object, instance))
                .cloned()
                .unwrap_or_else(|| {
                    XmlElement::new("model_instance")
                        .child(
                            XmlElement::new("metadata")
                                .with("key", "object_id")
                                .with("value", object.to_string()),
                        )
                        .child(
                            XmlElement::new("metadata")
                                .with("key", "instance_id")
                                .with("value", instance.to_string()),
                        )
                });
            plate.push(inst);
        }
        plates.push(XmlNode::Element(plate));
    }
    // The plates go where the first old plate was (after the objects, before the assembly).
    let at = first.unwrap_or_else(|| {
        kept.iter()
            .position(|n| matches!(n, XmlNode::Element(e) if e.name == "assemble"))
            .unwrap_or(kept.len())
    });
    kept.splice(at..at, plates);
    cfg.root.children = kept;
    doc.package.set(bambu::MODEL_SETTINGS, xml::write(&cfg));
    // The split information names the plate of every part as well.
    if let Some(bytes) = doc.package.get(splitter_3mf::split::SPLIT_INFO) {
        let mut info: serde_json::Value = serde_json::from_slice(bytes)
            .map_err(|_| EngineError::new(ErrorKind::Io).detail("invalid_split_info"))?;
        if let Some(parts) = info["parts"].as_array_mut() {
            for part in parts {
                let key = (
                    part["object_id"].as_u64().unwrap_or(u64::MAX) as u32,
                    part["instance_id"].as_u64().unwrap_or(0) as u32,
                );
                if let Some((_, p)) = plate_of.iter().find(|(k, _)| *k == key) {
                    part["plate"] = serde_json::json!(p);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn support_project(global: Option<&str>, overrides: [Option<&str>; 2]) -> Document {
        // Chapel: measured footprint, height and position. The neighbour's footprint is a
        // stand-in ending at X=19, so the chapel starts exactly 5 mm away at X=24.
        let chapel = splitter_layout::testshapes::cuboid([24.0, 2.0, 0.0], [27.6, 19.7, 18.7]);
        let neighbour = splitter_layout::testshapes::cuboid([2.0, 2.0, 0.0], [17.0, 40.0, 30.0]);
        let mut doc =
            Document::from_meshes(&[("Kapelle", &chapel), ("Giebelhaus", &neighbour)]).unwrap();
        let mut project = serde_json::json!({
            "printable_area": ["0x0", "180x0", "180x180", "0x180"]
        });
        if let Some(value) = global {
            project["enable_support"] = serde_json::from_str(value).unwrap();
        }
        doc.package.set(
            splitter_3mf::bambu::PROJECT_SETTINGS,
            serde_json::to_vec(&project).unwrap(),
        );
        let mut settings = String::from("<config>");
        for (object, value) in doc.build_objects().unwrap().iter().zip(overrides) {
            // An absent entry tests inheritance even when model_settings omits the object.
            if let Some(value) = value {
                settings.push_str(&format!(
                    r#"<object id="{}"><metadata key="enable_support" value="{value}"/></object>"#,
                    object.object_id
                ));
            }
        }
        settings.push_str("</config>");
        doc.package
            .set(splitter_3mf::bambu::MODEL_SETTINGS, settings.into_bytes());
        doc
    }

    #[test]
    fn support_gap_resolves_global_and_object_overrides() {
        for (global, overrides, expected) in [
            (None, [None, None], 5.0),
            (Some(r#""0""#), [None, None], 5.0),
            (Some(r#""false""#), [None, None], 5.0),
            (Some(r#""1""#), [None, None], 10.0),
            (Some(r#""true""#), [None, None], 10.0),
            (Some("true"), [None, None], 10.0),
            (Some("1"), [None, None], 10.0),
            (None, [Some("1"), None], 10.0),
            (Some(r#""0""#), [None, Some("true")], 10.0),
            (Some(r#""1""#), [Some("0"), None], 10.0),
            (Some(r#""1""#), [Some("0"), Some("0")], 5.0),
            (Some(r#""true""#), [Some("0"), Some("false")], 5.0),
            (Some(r#""1""#), [Some("0"), Some("true")], 10.0),
            (Some(r#""1""#), [Some("0"), Some("unknown")], 10.0),
            (None, [Some("unknown"), None], 5.0),
        ] {
            let doc = support_project(global, overrides);
            assert_eq!(
                gap_for_document(&doc).unwrap(),
                expected,
                "{global:?} {overrides:?}"
            );
        }
        let mesh = splitter_layout::testshapes::cuboid([0.0; 3], [10.0; 3]);
        let doc = Document::from_meshes(&[("Plain", &mesh)]).unwrap();
        assert_eq!(gap_for_document(&doc).unwrap(), 5.0);
    }

    #[test]
    fn chapel_at_five_mm_moves_for_supports_and_stays_without_them() {
        for (global, overrides, expected) in [
            (None, [None, None], 5.0),
            (Some(r#""1""#), [None, None], 10.0),
            (None, [Some("true"), None], 10.0),
            (Some(r#""1""#), [Some("0"), Some("0")], 5.0),
        ] {
            let mut doc = support_project(global, overrides);
            let project_settings = doc.project_settings();
            let object_settings = doc.model_settings().unwrap().unwrap().objects;
            let builds = doc.build_objects().unwrap();
            let ids = builds.iter().map(|b| b.object_id).collect();
            let gap = gap_for_document(&doc).unwrap();
            let layout = place_on_plates(&mut doc, &ids, gap).unwrap().unwrap();
            assert_eq!(layout.plate_count, 1);
            assert_eq!(layout.source, vec![Some(1)]);
            assert!(layout.too_large.is_empty());
            assert_eq!(layout.placed[1], (1, [0.0, 0.0]));
            let moved = expected == 10.0;
            assert_eq!(layout.moved, if moved { vec![0] } else { vec![] });
            let after = doc.build_objects().unwrap();
            let chapel_left = after[0].transform.apply([24.0, 2.0, 0.0]);
            let neighbour_right = after[1].transform.apply([19.0, 2.0, 0.0]);
            assert!((chapel_left[0] - neighbour_right[0] - expected).abs() < EPS);
            assert_eq!(chapel_left[1], 2.0);
            assert_eq!(doc.project_settings(), project_settings);
            assert_eq!(
                doc.model_settings().unwrap().unwrap().objects,
                object_settings
            );
        }
    }

    #[test]
    fn support_gap_spills_to_another_plate_or_a_new_one() {
        let mut items = vec![
            item(1, [2.0, 86.0], [2.0, 172.0]),
            item(1, [91.0, 175.0], [2.0, 172.0]),
        ];
        let without = arrange(&items, grid(1), 5.0);
        assert!(without.moved.is_empty());
        assert_eq!(without.plate_count, 1);
        let with = arrange(&items, grid(1), 10.0);
        assert_eq!(with.moved, vec![1]);
        assert_eq!(with.source, vec![Some(1), None]);
        check(&items, &with);

        items.push(item(2, [218.0, 258.0], [2.0, 42.0]));
        let with = arrange(&items, grid(2), 10.0);
        assert_eq!(with.source, vec![Some(1), Some(2)]);
        assert_eq!(with.placed[0], (1, [0.0, 0.0]));
        assert_eq!(with.placed[1].0, 2);
        assert_eq!(with.placed[2], (2, [0.0, 0.0]));
        let (a, _) = after(&items, &with, 1);
        let (b, _) = after(&items, &with, 2);
        assert!(!overlaps(&a, &b, 10.0));
        check(&items, &with);
    }

    fn grid(n: u32) -> PlateGrid {
        PlateGrid {
            bed: (180.0, 180.0),
            plate_count: n,
        }
    }

    fn item(plate: u32, x: [f64; 2], y: [f64; 2]) -> Item {
        Item {
            plate,
            lo: [x[0], y[0]],
            hi: [x[1], y[1]],
        }
    }

    /// World box of an item after the layout, and the plate it lies on in the new grid.
    fn after(items: &[Item], l: &Layout, k: usize) -> ([f64; 4], Option<u32>) {
        let (_, d) = l.placed[k];
        let b = [
            items[k].lo[0] + d[0],
            items[k].lo[1] + d[1],
            items[k].hi[0] + d[0],
            items[k].hi[1] + d[1],
        ];
        let g = grid(l.plate_count);
        let lo = g.plate_at([b[0], b[1]]);
        let hi = g.plate_at([b[2] - 1e-9, b[3] - 1e-9]);
        (b, if lo == hi { lo } else { None })
    }

    fn check(items: &[Item], l: &Layout) {
        let g = grid(l.plate_count);
        let mut boxes = Vec::new();
        for k in 0..items.len() {
            let (b, plate) = after(items, l, k);
            assert_eq!(plate, Some(l.placed[k].0), "item {k} {b:?}");
            let o = g.origin(l.placed[k].0);
            assert!(
                b[0] >= o[0] - 1e-6 && b[2] <= o[0] + 180.0 + 1e-6,
                "item {k} {b:?}"
            );
            assert!(
                b[1] >= o[1] - 1e-6 && b[3] <= o[1] + 180.0 + 1e-6,
                "item {k} {b:?}"
            );
            boxes.push(b);
        }
        for a in 0..boxes.len() {
            for b in a + 1..boxes.len() {
                assert!(!overlaps(&boxes[a], &boxes[b], 0.0), "{a} {b}");
            }
        }
    }

    #[test]
    fn parts_in_place_stay() {
        // The plate of the snow and the houses on plate 2 (A1 mini: plate 2 starts at x = 216).
        let items = [
            item(1, [4.0, 176.0], [4.0, 176.0]),
            item(2, [248.8, 298.8], [37.4, 94.6]),
            item(2, [312.1, 372.0], [102.6, 149.4]),
        ];
        let l = arrange(&items, grid(2), DEFAULT_GAP);
        assert_eq!(l.plate_count, 2);
        assert!(l.moved.is_empty());
        assert!(l.placed.iter().all(|p| p.1 == [0.0, 0.0]), "{l:?}");
        check(&items, &l);
    }

    #[test]
    fn overlapping_and_overhanging_parts_move_onto_free_spots() {
        // The white file of the Christmas village: the house of plate 2 and a loose chimney in
        // its footprint, another house at x ≈ 393 over the edge of plate 2 (216..396).
        let items = [
            item(1, [4.0, 176.0], [4.0, 176.0]),
            item(2, [248.8, 298.8], [37.4, 94.6]),
            item(2, [256.0, 290.0], [80.0, 88.0]),
            item(2, [368.7, 417.9], [37.4, 85.4]),
            item(2, [303.8, 363.7], [37.4, 84.2]),
        ];
        let l = arrange(&items, grid(2), DEFAULT_GAP);
        assert_eq!(l.plate_count, 2, "{l:?}");
        assert_eq!(l.moved, vec![2, 3]);
        check(&items, &l);
        // Untouched parts keep their place.
        assert_eq!(l.placed[0].1, [0.0, 0.0]);
        assert_eq!(l.placed[1].1, [0.0, 0.0]);
        assert_eq!(l.placed[4].1, [0.0, 0.0]);
    }

    #[test]
    fn flattened_facade_is_repacked_inside_plate() {
        let upright = splitter_layout::testshapes::cuboid([170.0, 100.0, 0.0], [1.5, 30.0, 72.9]);
        let flat = splitter_layout::transform::apply(
            &upright,
            &splitter_layout::settle_flat(&upright).unwrap(),
        );
        let (lo, hi) = flat.bounding_box().unwrap();
        let items = [item(1, [lo[0], hi[0]], [lo[1], hi[1]])];
        assert!(hi[0] > grid(1).bed.0);
        let layout = arrange(&items, grid(1), DEFAULT_GAP);
        assert_eq!(layout.moved, vec![0]);
        assert!(layout.too_large.is_empty());
        check(&items, &layout);
    }

    #[test]
    fn hull_supported_roof_is_repacked_away_from_other_parts_and_plate_edge() {
        let shell = splitter_layout::testshapes::prism(
            &[
                [-23.4, 0.0],
                [0.0, 35.3],
                [23.4, 0.0],
                [22.0, 1.5],
                [0.0, 33.3],
                [-22.0, 1.5],
            ],
            0.0,
            47.9,
        );
        let flat = splitter_layout::transform::apply(
            &shell,
            &splitter_layout::settle_flat(&shell).unwrap(),
        );
        let (lo, hi) = flat.bounding_box().unwrap();
        let items = [
            item(1, [140.0, 175.0], [130.0, 175.0]),
            item(
                1,
                [lo[0] + 170.0, hi[0] + 170.0],
                [lo[1] + 150.0, hi[1] + 150.0],
            ),
        ];
        let layout = arrange(&items, grid(1), DEFAULT_GAP);
        assert_eq!(layout.moved, vec![1]);
        assert!(layout.too_large.is_empty());
        check(&items, &layout);
    }

    /// Optional local proof with the user's copied red result; no fixture is distributed.
    #[test]
    #[ignore = "requires SPLITTER_ROOF_COPY pointing to the copied c-rot.3mf"]
    fn copied_christmas_roofs_settle_and_fit() {
        use sha2::{Digest, Sha256};
        let path = std::env::var("SPLITTER_ROOF_COPY").expect("path to a copy of c-rot.3mf");
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(
            format!("{:x}", Sha256::digest(&bytes)),
            "8c49b82d46ffcd2f8c6bdca20aa30a597b7a7afe6779d8d0c154a0e34c044ef8"
        );
        let mut doc = Document::read(&bytes).unwrap();
        let settings = doc.project_settings();
        let builds = doc.build_objects().unwrap();
        let expected = [35.338604, 18.753405, 1.961611, 1.791397, 38.599002];
        assert_eq!(builds.len(), expected.len());
        let mut transforms = BTreeMap::new();
        for (i, b) in builds.iter().enumerate() {
            let mut mesh = doc
                .resolve_object_in(&b.model_path, b.object_id)
                .unwrap()
                .mesh;
            for p in &mut mesh.positions {
                *p = b.transform.apply(*p);
            }
            let (lo, hi) = mesh.bounding_box().unwrap();
            let before = hi[2] - lo[2];
            let matrix =
                splitter_layout::settle_flat(&mesh).unwrap_or(splitter_layout::Mat4::IDENTITY);
            let flat = splitter_layout::transform::apply(&mesh, &matrix);
            let (lo, hi) = flat.bounding_box().unwrap();
            let after = hi[2] - lo[2];
            println!(
                "{} {:?}: {:.6} -> {:.6} mm",
                b.object_id, b.name, before, after
            );
            assert!((after - expected[i]).abs() < 1e-4);
            assert!(lo[2].abs() < 1e-6);
            assert!((mesh.signed_volume() - flat.signed_volume()).abs() < 1e-5);
            assert_eq!(splitter_layout::settle_flat(&flat), None);
            let m = matrix.0;
            let t = Transform([
                m[0][0], m[1][0], m[2][0], m[0][1], m[1][1], m[2][1], m[0][2], m[1][2], m[2][2],
                m[0][3], m[1][3], m[2][3],
            ]);
            transforms.insert(b.object_id, b.transform.then(&t));
        }
        crate::project::set_transforms(&mut doc, &transforms).unwrap();
        let ids = builds.iter().map(|b| b.object_id).collect();
        let gap = gap_for_document(&doc).unwrap();
        let layout = place_on_plates(&mut doc, &ids, gap).unwrap().unwrap();
        assert!(layout.too_large.is_empty());
        let grid = doc.plate_grid().unwrap();
        let mut boxes = Vec::new();
        for b in doc.build_objects().unwrap() {
            let mut mesh = doc
                .resolve_object_in(&b.model_path, b.object_id)
                .unwrap()
                .mesh;
            for p in &mut mesh.positions {
                *p = b.transform.apply(*p);
            }
            let (lo, hi) = mesh.bounding_box().unwrap();
            let origin = grid.origin(b.plate.unwrap());
            for k in 0..2 {
                assert!(lo[k] >= origin[k] - 1e-6);
                assert!(hi[k] <= origin[k] + [grid.bed.0, grid.bed.1][k] + 1e-6);
            }
            boxes.push((b.plate, [lo[0], lo[1], hi[0], hi[1]]));
        }
        for (i, (plate, a)) in boxes.iter().enumerate() {
            for (other, b) in &boxes[i + 1..] {
                if plate == other {
                    assert!(!overlaps(a, b, gap - 1e-3));
                }
            }
        }
        assert_eq!(doc.project_settings(), settings);
        assert_eq!(std::fs::read(path).unwrap(), bytes);
        println!(
            "{} parts within {} plate(s); source support settings unchanged",
            boxes.len(),
            layout.plate_count
        );
    }

    #[test]
    fn parts_closer_than_the_gap_move_apart() {
        // Two roof sides of one house, 0.8 mm apart where they were cut: the slicer would report
        // G-code path conflicts between them.
        let items = [
            item(1, [106.8, 132.5], [30.6, 78.5]),
            item(1, [133.3, 150.3], [30.6, 78.4]),
        ];
        let l = arrange(&items, grid(1), DEFAULT_GAP);
        assert_eq!(l.moved, vec![1]);
        let (a, _) = after(&items, &l, 0);
        let (b, _) = after(&items, &l, 1);
        assert!(!overlaps(&a, &b, DEFAULT_GAP - 1e-3), "{a:?} {b:?}");
        check(&items, &l);
    }

    #[test]
    fn a_full_plate_spills_onto_a_new_one_and_empty_plates_go() {
        // Everything of this file on plate 2 of 3 (plate 1 and 3 hold parts of other files).
        let items: Vec<Item> = (0..5)
            .map(|i| {
                item(
                    2,
                    [216.0 + 10.0, 216.0 + 90.0],
                    [10.0 + i as f64, 90.0 + i as f64],
                )
            })
            .collect();
        let l = arrange(&items, grid(3), DEFAULT_GAP);
        // 80 × 80 mm parts: four fit on a 180 mm plate, the fifth goes onto a new plate.
        assert_eq!(l.plate_count, 2, "{l:?}");
        assert_eq!(l.source, vec![Some(2), None]);
        check(&items, &l);
    }

    #[test]
    fn a_part_larger_than_the_plate_gets_a_plate_of_its_own() {
        let items = [
            item(1, [0.0, 50.0], [0.0, 50.0]),
            item(1, [0.0, 200.0], [60.0, 100.0]),
        ];
        let l = arrange(&items, grid(1), DEFAULT_GAP);
        assert_eq!(l.too_large, vec![1]);
        assert_eq!(l.plate_count, 2);
        assert_eq!(l.placed[0], (1, [0.0, 0.0]));
        assert_eq!(l.placed[1].0, 2);
    }
}
