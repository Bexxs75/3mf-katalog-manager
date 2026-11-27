//! Input structure and the `splitter:origin` metadata format.

use crate::math::Transform;
use serde::{Deserialize, Serialize};
use splitter_mesh::Mesh;
use std::fmt;

/// One printable part as read from a file. Narrow on purpose; `splitter-3mf` fills it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    /// Geometry in the part's own (object-local) coordinates, mm.
    pub mesh: Mesh,
    pub name: String,
    /// Maps part coordinates back into the frame of the original, unsplit model
    /// (from `splitter:origin`). `None` for foreign files or stale metadata.
    pub original_transform: Option<Transform>,
    /// Identifier of the split job / source model the part belongs to (`model` in the metadata).
    pub source_object: Option<String>,
    /// Plate the part lies on in the file (informational).
    pub plate: Option<u32>,
    /// Filament / extruder index of the part (1-based as in slicers); used as colour index.
    pub filament: Option<u32>,
    /// Identifier of the piece within the split job (`part` in the metadata).
    pub part_id: Option<String>,
    /// `(index, count)` of the piece within the split job, 0-based index.
    pub piece: Option<(u32, u32)>,
}

impl Part {
    pub fn new(name: impl Into<String>, mesh: Mesh) -> Self {
        Self {
            mesh,
            name: name.into(),
            ..Default::default()
        }
    }

    /// Builds a part from a mesh and its metadata. If validation fails or the metadata no longer
    /// belongs to the mesh (see [`Origin::matches_mesh`]), drops the transform and returns `false`.
    pub fn with_origin(name: impl Into<String>, mesh: Mesh, origin: &Origin) -> (Self, bool) {
        let fresh = origin.validate().is_ok() && origin.matches_mesh(&mesh);
        let part = Self {
            name: name.into(),
            original_transform: fresh.then(|| origin.transform()),
            source_object: Some(origin.model.clone()),
            plate: None,
            filament: origin.filament,
            part_id: Some(origin.part.clone()),
            piece: Some((origin.index, origin.count)),
            mesh,
        };
        (part, fresh)
    }
}

/// Metadata key under which the splitter stores the origin record of every part it writes.
pub const ORIGIN_KEY: &str = "splitter:origin";
/// Format version written by this crate.
pub const ORIGIN_VERSION: u32 = 1;

/// Cheap fingerprint of the mesh the metadata was written for.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct OriginCheck {
    pub triangles: u64,
    /// `[min_x, min_y, min_z, max_x, max_y, max_z]` of the part mesh in part coordinates.
    pub bbox: [f64; 6],
}

/// The `splitter:origin` record (JSON). See the crate README for the normative description.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    /// Format version (major). Readers reject larger versions.
    pub v: u32,
    /// Identifier of the split job; equal for all parts cut from one model in one run.
    pub model: String,
    /// Identifier of this part, unique within `model`.
    pub part: String,
    /// 0-based index of this part and total number of parts of the split job.
    pub index: u32,
    pub count: u32,
    /// Row-major 3x4 affine matrix, part coordinates -> original model coordinates, mm.
    pub transform: [f64; 12],
    /// Name of the source object in the original file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_object: Option<String>,
    /// Filament / colour index of the part (1-based).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filament: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub check: Option<OriginCheck>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OriginError {
    Json(String),
    UnsupportedVersion(u32),
    Invalid(&'static str),
}

impl fmt::Display for OriginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Json(e) => write!(f, "splitter:origin is not valid JSON: {e}"),
            Self::UnsupportedVersion(v) => write!(
                f,
                "splitter:origin version {v} is newer than supported version {ORIGIN_VERSION}"
            ),
            Self::Invalid(what) => write!(f, "splitter:origin is invalid: {what}"),
        }
    }
}

impl std::error::Error for OriginError {}

fn fingerprint(mesh: &Mesh) -> Option<OriginCheck> {
    let (lo, hi) = mesh.bounding_box()?;
    Some(OriginCheck {
        triangles: mesh.triangles.len() as u64,
        bbox: [lo[0], lo[1], lo[2], hi[0], hi[1], hi[2]],
    })
}

impl Origin {
    /// Record for a freshly cut part. `transform` maps the part mesh as written to the file back
    /// into the original model frame (identity if the part is written in place).
    pub fn for_part(
        model: impl Into<String>,
        part: impl Into<String>,
        index: u32,
        count: u32,
        transform: &Transform,
        mesh: &Mesh,
    ) -> Self {
        Self {
            v: ORIGIN_VERSION,
            model: model.into(),
            part: part.into(),
            index,
            count,
            transform: transform.to_rows12(),
            source_object: None,
            filament: None,
            check: fingerprint(mesh),
        }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).expect("origin record serialises")
    }

    /// Parses and validates a record. Unknown fields are ignored (minor additions stay readable).
    pub fn parse(json: &str) -> Result<Self, OriginError> {
        #[derive(Deserialize)]
        struct Version {
            v: u32,
        }
        let ver: Version =
            serde_json::from_str(json).map_err(|e| OriginError::Json(e.to_string()))?;
        if ver.v == 0 {
            return Err(OriginError::Invalid("version 0"));
        }
        if ver.v > ORIGIN_VERSION {
            return Err(OriginError::UnsupportedVersion(ver.v));
        }
        let o: Origin = serde_json::from_str(json).map_err(|e| OriginError::Json(e.to_string()))?;
        o.validate()?;
        Ok(o)
    }

    pub fn validate(&self) -> Result<(), OriginError> {
        if self.v == 0 {
            return Err(OriginError::Invalid("version 0"));
        }
        if self.v > ORIGIN_VERSION {
            return Err(OriginError::UnsupportedVersion(self.v));
        }
        let t = self.transform();
        if !t.is_finite() {
            return Err(OriginError::Invalid("transform is not finite"));
        }
        if !t.det().is_finite() || t.det().abs() < 1e-9 {
            return Err(OriginError::Invalid("transform is singular"));
        }
        if self.count == 0 || self.index >= self.count {
            return Err(OriginError::Invalid("index/count out of range"));
        }
        if self.model.is_empty() || self.part.is_empty() {
            return Err(OriginError::Invalid("empty model or part id"));
        }
        if self.filament == Some(0) {
            return Err(OriginError::Invalid("filament must be 1-based"));
        }
        if let Some(c) = &self.check {
            if c.bbox.iter().any(|x| !x.is_finite()) {
                return Err(OriginError::Invalid("check.bbox is not finite"));
            }
            if (0..3).any(|k| c.bbox[k] > c.bbox[k + 3]) {
                return Err(OriginError::Invalid("check.bbox bounds are reversed"));
            }
        }
        Ok(())
    }

    pub fn transform(&self) -> Transform {
        Transform::from_rows12(self.transform)
    }

    /// False if the fingerprint shows that the mesh was changed after the record was written
    /// (for example a slicer baked a placement into the vertices). Without fingerprint: true.
    pub fn matches_mesh(&self, mesh: &Mesh) -> bool {
        let (Some(c), Some(now)) = (&self.check, fingerprint(mesh)) else {
            return self.check.is_none();
        };
        let size = (0..3)
            .map(|k| (c.bbox[k + 3] - c.bbox[k]).abs())
            .fold(1.0, f64::max);
        c.triangles == now.triangles
            && c.bbox
                .iter()
                .zip(&now.bbox)
                .all(|(a, b)| (a - b).abs() <= 1e-4 * size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refslice::models;

    #[test]
    fn json_roundtrip_and_shape() {
        let m = models::cuboid([0.0; 3], [1.0, 2.0, 3.0]);
        let t = Transform::rotation_about([1.0, 2.0, 3.0], [0.0, 0.0, 1.0], 0.5);
        let mut o = Origin::for_part("job-1", "p2", 2, 5, &t, &m);
        o.filament = Some(3);
        let json = o.to_json();
        assert!(json.starts_with("{\"v\":1,\"model\":\"job-1\",\"part\":\"p2\",\"index\":2,\"count\":5,\"transform\":["), "{json}");
        assert_eq!(Origin::parse(&json).unwrap(), o);
        let (p, fresh) = Part::with_origin("x", m.clone(), &o);
        assert!(
            fresh
                && p.original_transform == Some(t)
                && p.filament == Some(3)
                && p.piece == Some((2, 5))
        );
        let moved = crate::refslice::transformed(&m, &Transform::translation([5.0, 0.0, 0.0]));
        let (p, fresh) = Part::with_origin("x", moved, &o);
        assert!(!fresh && p.original_transform.is_none());
    }

    #[test]
    fn rejects_bad_records() {
        assert!(matches!(Origin::parse("nope"), Err(OriginError::Json(_))));
        let base = |v: u32, tr: &str, idx: u32| {
            format!("{{\"v\":{v},\"model\":\"m\",\"part\":\"p\",\"index\":{idx},\"count\":2,\"transform\":{tr},\"future\":1}}")
        };
        let id = "[1,0,0,0,0,1,0,0,0,0,1,0]";
        assert!(
            Origin::parse(&base(1, id, 0)).is_ok(),
            "unknown fields are ignored"
        );
        assert_eq!(
            Origin::parse(&base(2, id, 0)),
            Err(OriginError::UnsupportedVersion(2))
        );
        assert!(matches!(
            Origin::parse(&base(1, "[0,0,0,0,0,1,0,0,0,0,1,0]", 0)),
            Err(OriginError::Invalid(_))
        ));
        assert!(matches!(
            Origin::parse(&base(1, id, 2)),
            Err(OriginError::Invalid(_))
        ));
        assert!(matches!(
            Origin::parse(&base(1, "[1,0,0]", 0)),
            Err(OriginError::Json(_))
        ));
    }
}
