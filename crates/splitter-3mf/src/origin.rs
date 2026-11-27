//! The `splitter:origin` record (format version 1) that every written part object carries, for
//! putting the parts together again (crate `splitter-assemble`, "Zusammenbauen").
//!
//! The format is defined by `splitter-assemble` (README, section "Metadatenformat
//! `splitter:origin`"): one JSON object per part object with `v`, `model`, `part`, `index`,
//! `count`, `transform` (12 numbers, part coordinates → frame of the original model, rows of a
//! 3×4 matrix), optional `source_object`, `filament` and `check` (triangle count and bounding box
//! of the part mesh as written).
//!
//! Where it is stored:
//! * in the model part, as `<metadatagroup><metadata name="splitter:origin">…</metadata>` of the
//!   part's `<object>` in the root model (namespace prefix `splitter` declared on `<model>`);
//! * in Bambu Studio/OrcaSlicer projects additionally as `<metadata key="splitter:origin"
//!   value="…"/>` of the object in `Metadata/model_settings.config`.
//!
//! The JSON text is the same in both places.

use crate::document::Document;
use crate::error::Result;
use crate::json::Json;
use crate::model::ObjectChild;
use crate::xml::XmlNode;
use splitter_mesh::Mesh;

/// Metadata name and settings key of the record.
pub const ORIGIN_KEY: &str = "splitter:origin";
/// Model-level metadata with all records of the file as a JSON array. Bambu Studio keeps
/// model-level metadata when it saves a project, but not the per-object entries; the reader
/// assigns these records to objects by their fingerprint (`check`).
pub const ORIGIN_COLLECTION_KEY: &str = "splitter:origins";
/// Namespace bound to the `splitter` prefix in the model part.
pub const ORIGIN_NAMESPACE: &str = "urn:x-modell-splitter:3mf:origin:1";
/// Highest format version this crate writes and reads.
pub const ORIGIN_VERSION: u32 = 1;

/// Fingerprint of the mesh a record was written for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OriginCheck {
    pub triangles: u64,
    /// `[min_x, min_y, min_z, max_x, max_y, max_z]` in part coordinates, mm.
    pub bbox: [f64; 6],
}

impl OriginCheck {
    pub fn of(mesh: &Mesh) -> Option<Self> {
        let (lo, hi) = mesh.bounding_box()?;
        Some(Self {
            triangles: mesh.triangles.len() as u64,
            bbox: [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]],
        })
    }

    /// Same rule as `splitter-assemble`: equal triangle count, bounding box within 0.01 % of the
    /// largest extent.
    pub fn matches(&self, mesh: &Mesh) -> bool {
        let Some(now) = Self::of(mesh) else {
            return false;
        };
        let size = (0..3)
            .map(|k| (self.bbox[k + 3] - self.bbox[k]).abs())
            .fold(1.0, f64::max);
        self.triangles == now.triangles
            && self
                .bbox
                .iter()
                .zip(&now.bbox)
                .all(|(a, b)| (a - b).abs() <= 1e-4 * size)
    }
}

/// One `splitter:origin` record.
#[derive(Debug, Clone, PartialEq)]
pub struct OriginRecord {
    pub v: u32,
    /// Id of the split run; equal for all parts of one source object in one run.
    pub model: String,
    /// Id of the part, unique within `model`.
    pub part: String,
    /// 0-based number of the part and number of parts of `model`.
    pub index: u32,
    pub count: u32,
    /// Part coordinates → frame of the original model, `[m00,m01,m02,tx, m10,…, m22,tz]`, mm.
    pub transform: [f64; 12],
    pub source_object: Option<String>,
    pub filament: Option<u32>,
    pub check: Option<OriginCheck>,
}

/// The identity in the 12-number layout of the record.
pub const IDENTITY_ROWS: [f64; 12] = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0.];

impl OriginRecord {
    pub fn to_json(&self) -> String {
        let n = |v: f64| Json::Number(v);
        let mut m: Vec<(String, Json)> = vec![
            ("v".into(), n(f64::from(self.v))),
            ("model".into(), Json::String(self.model.clone())),
            ("part".into(), Json::String(self.part.clone())),
            ("index".into(), n(f64::from(self.index))),
            ("count".into(), n(f64::from(self.count))),
            (
                "transform".into(),
                Json::Array(self.transform.iter().map(|v| n(*v)).collect()),
            ),
        ];
        if let Some(s) = &self.source_object {
            m.push(("source_object".into(), Json::String(s.clone())));
        }
        if let Some(f) = self.filament {
            m.push(("filament".into(), n(f64::from(f))));
        }
        if let Some(c) = &self.check {
            m.push((
                "check".into(),
                Json::Object(vec![
                    ("triangles".into(), n(c.triangles as f64)),
                    (
                        "bbox".into(),
                        Json::Array(c.bbox.iter().map(|v| n(*v)).collect()),
                    ),
                ]),
            ));
        }
        Json::Object(m).to_text()
    }

    /// Parses and checks a record (version 1 to [`ORIGIN_VERSION`], required fields, finite
    /// numbers, `index < count`, non-empty ids). Unknown fields are ignored.
    pub fn parse(text: &str) -> Option<Self> {
        let j = Json::parse(text)?;
        let int = |v: Option<&Json>| -> Option<u64> {
            match v? {
                Json::Number(x) if *x >= 0.0 && x.fract() == 0.0 && *x <= 9.007e15 => {
                    Some(*x as u64)
                }
                _ => None,
            }
        };
        let u32_of = |v: Option<&Json>| int(v).and_then(|x| u32::try_from(x).ok());
        let nums = |v: Option<&Json>, len: usize| -> Option<Vec<f64>> {
            let a = v?.as_array()?;
            let out: Vec<f64> = a
                .iter()
                .map(|x| match x {
                    Json::Number(f) if f.is_finite() => Some(*f),
                    _ => None,
                })
                .collect::<Option<_>>()?;
            (out.len() == len).then_some(out)
        };
        let v = u32_of(j.get("v"))?;
        if v == 0 || v > ORIGIN_VERSION {
            return None;
        }
        let text_of = |k: &str| j.get(k).and_then(Json::as_str).map(str::to_owned);
        let model = text_of("model").filter(|s| !s.is_empty())?;
        let part = text_of("part").filter(|s| !s.is_empty())?;
        let index = u32_of(j.get("index"))?;
        let count = u32_of(j.get("count"))?;
        if index >= count {
            return None;
        }
        let transform: [f64; 12] = nums(j.get("transform"), 12)?.try_into().ok()?;
        let check = match j.get("check") {
            None | Some(Json::Null) => None,
            Some(c) => Some(OriginCheck {
                triangles: int(c.get("triangles"))?,
                bbox: nums(c.get("bbox"), 6)?.try_into().ok()?,
            }),
        };
        Some(Self {
            v,
            model,
            part,
            index,
            count,
            transform,
            source_object: text_of("source_object"),
            filament: u32_of(j.get("filament")),
            check,
        })
    }
}

/// Where a record was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OriginLocation {
    /// `<metadatagroup>` of the object in the model part.
    ModelMetadata,
    /// Object entry of `Metadata/model_settings.config`.
    ModelSettings,
    /// Model-level collection [`ORIGIN_COLLECTION_KEY`], assigned by fingerprint.
    Collection,
}

/// A build object with its `splitter:origin` record, if any: everything needed to fill a
/// `splitter_assemble::Part`.
#[derive(Debug, Clone, PartialEq)]
pub struct OriginPart {
    pub object_id: u32,
    pub name: Option<String>,
    /// Mesh of the object in its own frame (the "part coordinates" of the record), mm.
    pub mesh: Mesh,
    pub plate: Option<u32>,
    pub filament: Option<u32>,
    /// The record text exactly as stored (for `splitter_assemble::Origin::parse`).
    pub raw: Option<String>,
    /// The parsed record; `None` if there is none or it is not valid.
    pub record: Option<OriginRecord>,
    pub location: Option<OriginLocation>,
}

/// The record text of an object of the root model, from the model part first, then from the
/// project settings.
pub fn object_origin(doc: &Document, object_id: u32) -> Result<Option<(OriginLocation, String)>> {
    let home = doc.object_home(object_id);
    let model = if doc.root_model().object(object_id).is_some() {
        Some(doc.root_model())
    } else {
        doc.model(&home)
    };
    if let Some(obj) = model.and_then(|m| m.object(object_id)) {
        for c in &obj.children {
            let ObjectChild::Other(XmlNode::Element(g)) = c else {
                continue;
            };
            if crate::xml::local_name(&g.name) != "metadatagroup" {
                continue;
            }
            for m in g.elements() {
                if crate::xml::local_name(&m.name) == "metadata"
                    && m.attr("name") == Some(ORIGIN_KEY)
                {
                    return Ok(Some((OriginLocation::ModelMetadata, m.text())));
                }
            }
        }
    }
    if let Some(s) = doc.model_settings()? {
        if let Some(o) = s.objects.iter().find(|o| o.id == object_id) {
            if let Some((_, v)) = o.metadata.iter().find(|(k, _)| k == ORIGIN_KEY) {
                return Ok(Some((OriginLocation::ModelSettings, v.clone())));
            }
        }
    }
    Ok(None)
}

/// The records of the model-level collection, as text, in file order.
pub fn collection(doc: &Document) -> Vec<String> {
    doc.root_model()
        .metadata(ORIGIN_COLLECTION_KEY)
        .and_then(|t| Json::parse(&t))
        .and_then(|j| match j {
            Json::Array(a) => Some(a.iter().map(Json::to_text).collect()),
            _ => None,
        })
        .unwrap_or_default()
}

/// Every build object (once per object, first instance) with mesh and origin record. Objects
/// without their own record get one from the model-level collection when an unused record's
/// fingerprint fits their mesh (several fitting records only if they are interchangeable).
pub fn origin_parts(doc: &Document) -> Result<Vec<OriginPart>> {
    let mut out = own_origin_parts(doc)?;
    let pool: Vec<(String, OriginRecord)> = collection(doc)
        .into_iter()
        .filter_map(|t| OriginRecord::parse(&t).map(|r| (t, r)))
        .filter(|(_, r)| {
            !out.iter().any(|p| {
                p.record
                    .as_ref()
                    .is_some_and(|q| q.model == r.model && q.part == r.part)
            })
        })
        .collect();
    let mut used = vec![false; pool.len()];
    for p in out.iter_mut().filter(|p| p.raw.is_none()) {
        let fits: Vec<usize> = (0..pool.len())
            .filter(|&k| !used[k] && pool[k].1.check.is_some_and(|c| c.matches(&p.mesh)))
            .collect();
        // Several fitting records are only taken when the choice does not matter: same group and
        // same transform (parts with equal fingerprints, e.g. mirror-symmetric halves).
        let interchangeable = fits.iter().all(|&k| {
            pool[k].1.model == pool[fits[0]].1.model
                && pool[k].1.transform == pool[fits[0]].1.transform
        });
        if let (Some(&k), true) = (fits.first(), interchangeable) {
            used[k] = true;
            p.raw = Some(pool[k].0.clone());
            p.record = Some(pool[k].1.clone());
            p.location = Some(OriginLocation::Collection);
        }
    }
    Ok(out)
}

fn own_origin_parts(doc: &Document) -> Result<Vec<OriginPart>> {
    let mut out: Vec<OriginPart> = Vec::new();
    for b in doc.build_objects()? {
        if out.iter().any(|p| p.object_id == b.object_id) {
            continue;
        }
        let resolved = doc.resolve_object(b.object_id)?;
        if resolved.mesh.triangles.is_empty() {
            continue;
        }
        let found = object_origin(doc, b.object_id)?;
        let record = found.as_ref().and_then(|(_, t)| OriginRecord::parse(t));
        out.push(OriginPart {
            object_id: b.object_id,
            name: b.name.clone(),
            mesh: resolved.mesh,
            plate: b.plate,
            filament: b.extruder,
            location: found.as_ref().map(|(l, _)| *l),
            raw: found.map(|(_, t)| t),
            record,
        });
    }
    Ok(out)
}

/// FNV-1a, 64 bit; used for a deterministic run id.
#[derive(Clone, Copy)]
pub(crate) struct Fnv(u64);

impl Fnv {
    pub(crate) fn new(seed: u64) -> Self {
        Self(0xcbf2_9ce4_8422_2325 ^ seed)
    }
    pub(crate) fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }
    pub(crate) fn finish(self) -> u64 {
        self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> OriginRecord {
        OriginRecord {
            v: 1,
            model: "3f6c0b9e-7a41-4d55-9f0e-0c8a2f1b77aa".into(),
            part: "p2".into(),
            index: 2,
            count: 5,
            transform: [1., 0., 0., 12.5, 0., 1., 0., -3.25, 0., 0., 1., 40.],
            source_object: Some("Drache \"rot\" & <grün>".into()),
            filament: Some(3),
            check: Some(OriginCheck {
                triangles: 18244,
                bbox: [-21.5, -10.0, 0.0, 18.25, 14.5, 36.0],
            }),
        }
    }

    #[test]
    fn json_shape_matches_the_assemble_format() {
        let json = record().to_json();
        assert_eq!(
            json,
            r#"{"v":1,"model":"3f6c0b9e-7a41-4d55-9f0e-0c8a2f1b77aa","part":"p2","index":2,"count":5,"transform":[1,0,0,12.5,0,1,0,-3.25,0,0,1,40],"source_object":"Drache \"rot\" & <grün>","filament":3,"check":{"triangles":18244,"bbox":[-21.5,-10,0,18.25,14.5,36]}}"#
        );
        assert_eq!(OriginRecord::parse(&json), Some(record()));
    }

    #[test]
    fn invalid_records_are_rejected() {
        let ok = record().to_json();
        for bad in [
            ok.replace("\"v\":1", "\"v\":2"),
            ok.replace("\"v\":1", "\"v\":0"),
            ok.replace("\"index\":2", "\"index\":5"),
            ok.replace("\"part\":\"p2\"", "\"part\":\"\""),
            ok.replace("12.5,", ""),
            ok.replace("12.5", "\"x\""),
            "{}".to_owned(),
            "kein json".to_owned(),
        ] {
            assert_eq!(OriginRecord::parse(&bad), None, "{bad}");
        }
        // Unknown fields and a missing check are fine.
        let extra = ok.replace("{\"v\":1,", "{\"neu\":[1,2],\"v\":1,");
        assert!(OriginRecord::parse(&extra).is_some());
    }

    #[test]
    fn numbers_round_trip_bit_exact() {
        let mut r = record();
        r.transform = [
            0.1,
            1.0 / 3.0,
            -2.0f64.sqrt(),
            1e-300,
            6.02e23,
            -0.0,
            f64::MIN_POSITIVE,
            123_456.789_012_345_67,
            1.0,
            0.0,
            std::f64::consts::PI,
            -1e15,
        ];
        let back = OriginRecord::parse(&r.to_json()).unwrap();
        for (a, b) in back.transform.iter().zip(&r.transform) {
            assert_eq!(a.to_bits(), b.to_bits());
        }
    }
}
