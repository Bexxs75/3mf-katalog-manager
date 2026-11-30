//! Printer description used for fitting, and the lossless mapping from the catalog's
//! printer manager (`printers` table, `PrinterDto`).
//!
//! Bed coordinates: rectangular beds span `[0, width] x [0, depth]` (front-left origin, as in
//! slicers); round beds are centred on `(0, 0)`. Keep-out zones are given in the same frame.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum PrinterKind {
    #[default]
    Filament,
    Resin,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "shape")]
pub enum BedShape {
    /// `width` = X, `depth` = Y, in mm.
    Rect { width: f64, depth: f64 },
    /// Round bed (delta printers), centred on the origin.
    Circle { diameter: f64 },
}

/// A zone on the bed where no part may be placed (clips, lidar, purge area …).
/// A 3D box blocks its XY rectangle over the full height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeepOut {
    /// Simple polygon in bed coordinates (mm), any orientation, at least 3 points.
    pub outline: Vec<[f64; 2]>,
}

impl KeepOut {
    pub fn rect(min: [f64; 2], max: [f64; 2]) -> Self {
        Self {
            outline: vec![min, [max[0], min[1]], max, [min[0], max[1]]],
        }
    }
}

/// Catalog identity of a printer; kept so a spec maps back to the catalog row unchanged.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogIdentity {
    pub id: String,
    pub manufacturer: Option<String>,
    pub model: Option<String>,
    pub nozzle_mm: Option<f64>,
}

/// Everything the planner needs to know about a printer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrinterSpec {
    pub name: String,
    pub kind: PrinterKind,
    pub bed: BedShape,
    /// Maximum print height (Z), mm.
    pub height: f64,
    /// Distance every part keeps from the bed edge and from keep-out zones, mm.
    pub margin: f64,
    pub keep_outs: Vec<KeepOut>,
    /// Set when the spec came from the catalog.
    pub catalog: Option<CatalogIdentity>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SpecError {
    /// The catalog printer has no value for this axis ("X", "Y", "Z").
    MissingBedSize(&'static str),
    /// Value not finite or not positive.
    InvalidSize(&'static str),
    UnknownKind(String),
    /// Keep-out polygon with fewer than 3 points.
    InvalidKeepOut(usize),
    /// Margins and keep-outs leave no usable bed.
    NoUsableArea,
}

impl std::fmt::Display for SpecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SpecError::MissingBedSize(a) => write!(f, "printer has no build size for axis {a}"),
            SpecError::InvalidSize(a) => write!(f, "invalid size for {a}"),
            SpecError::UnknownKind(k) => write!(f, "unknown printer kind {k:?}"),
            SpecError::InvalidKeepOut(i) => write!(f, "keep-out zone {i} needs at least 3 points"),
            SpecError::NoUsableArea => {
                f.write_str("margin and keep-out zones leave no usable bed area")
            }
        }
    }
}
impl std::error::Error for SpecError {}

/// Mirror of the catalog's printer row / `PrinterDto` (katalog-core `read::manager`), camelCase
/// as on the wire. `units` and other DTO fields are ignored when deserialising.
///
/// | catalog column (`printers`) | type        | here                    | `PrinterSpec`                     |
/// |-----------------------------|-------------|-------------------------|-----------------------------------|
/// | `id` (INTEGER, DTO: string) | i64/String  | `id`                    | `catalog.id`                      |
/// | `name` TEXT NOT NULL        | String      | `name`                  | `name`                            |
/// | `kind` 'filament'/'resin'   | String      | `kind`                  | `kind`                            |
/// | `manufacturer` TEXT         | Option      | `manufacturer`          | `catalog.manufacturer`            |
/// | `model` TEXT                | Option      | `model`                 | `catalog.model`                   |
/// | `nozzle_mm` REAL            | Option      | `nozzle_mm`             | `catalog.nozzle_mm`               |
/// | `bed_x_mm` REAL (1..2000)   | Option, mm  | `bed_x_mm`              | `bed = Rect { width }`            |
/// | `bed_y_mm` REAL (1..2000)   | Option, mm  | `bed_y_mm`              | `bed = Rect { depth }`            |
/// | `bed_z_mm` REAL (1..2000)   | Option, mm  | `bed_z_mm`              | `height`                          |
///
/// Bed shape and keep-out zones come from the catalog since schema 67 and default to
/// rectangular / none. The margin is not stored; it is [`PrinterSpec::DEFAULT_MARGIN`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct CatalogPrinter {
    pub id: String,
    pub name: String,
    pub kind: String,
    #[serde(default)]
    pub manufacturer: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub nozzle_mm: Option<f64>,
    #[serde(default)]
    pub bed_x_mm: Option<f64>,
    #[serde(default)]
    pub bed_y_mm: Option<f64>,
    #[serde(default)]
    pub bed_z_mm: Option<f64>,
    /// `"rect"` (default) or `"circle"`; a circle has `bed_x_mm == bed_y_mm` (the diameter).
    #[serde(default)]
    pub bed_shape: Option<String>,
    /// Keep-out zones (the catalog DTO also sends `id` and `name`, which are ignored here).
    #[serde(default)]
    pub keep_outs: Vec<KeepOut>,
}

fn positive(v: f64, what: &'static str) -> Result<f64, SpecError> {
    if v.is_finite() && v > 0.0 {
        Ok(v)
    } else {
        Err(SpecError::InvalidSize(what))
    }
}

impl PrinterSpec {
    pub const DEFAULT_MARGIN: f64 = 2.0;

    pub fn rect(name: impl Into<String>, width: f64, depth: f64, height: f64) -> Self {
        Self {
            name: name.into(),
            kind: PrinterKind::Filament,
            bed: BedShape::Rect { width, depth },
            height,
            margin: Self::DEFAULT_MARGIN,
            keep_outs: Vec::new(),
            catalog: None,
        }
    }

    /// Builds a spec from a catalog printer. Fails when a bed axis is missing, because the
    /// planner cannot fit without a build volume (the catalog's plate check skips such
    /// printers in the same way).
    pub fn from_catalog(p: &CatalogPrinter) -> Result<Self, SpecError> {
        let kind = match p.kind.as_str() {
            "filament" => PrinterKind::Filament,
            "resin" => PrinterKind::Resin,
            other => return Err(SpecError::UnknownKind(other.to_string())),
        };
        let x = positive(p.bed_x_mm.ok_or(SpecError::MissingBedSize("X"))?, "X")?;
        let y = positive(p.bed_y_mm.ok_or(SpecError::MissingBedSize("Y"))?, "Y")?;
        let z = positive(p.bed_z_mm.ok_or(SpecError::MissingBedSize("Z"))?, "Z")?;
        let bed = match p.bed_shape.as_deref() {
            None | Some("rect") => BedShape::Rect { width: x, depth: y },
            Some("circle") if x == y => BedShape::Circle { diameter: x },
            Some("circle") => return Err(SpecError::InvalidSize("diameter")),
            Some(_) => return Err(SpecError::InvalidSize("bed shape")),
        };
        Ok(Self {
            name: p.name.clone(),
            kind,
            bed,
            height: z,
            margin: Self::DEFAULT_MARGIN,
            keep_outs: p.keep_outs.clone(),
            catalog: Some(CatalogIdentity {
                id: p.id.clone(),
                manufacturer: p.manufacturer.clone(),
                model: p.model.clone(),
                nozzle_mm: p.nozzle_mm,
            }),
        })
    }

    /// Inverse of [`PrinterSpec::from_catalog`] for the fields the catalog stores. A round bed
    /// keeps its diameter as width and depth.
    pub fn to_catalog(&self) -> CatalogPrinter {
        let (x, y) = match self.bed {
            BedShape::Rect { width, depth } => (width, depth),
            BedShape::Circle { diameter } => (diameter, diameter),
        };
        let c = self.catalog.clone().unwrap_or_default();
        CatalogPrinter {
            id: c.id,
            name: self.name.clone(),
            kind: match self.kind {
                PrinterKind::Filament => "filament".into(),
                PrinterKind::Resin => "resin".into(),
            },
            manufacturer: c.manufacturer,
            model: c.model,
            nozzle_mm: c.nozzle_mm,
            bed_x_mm: Some(x),
            bed_y_mm: Some(y),
            bed_z_mm: Some(self.height),
            bed_shape: Some(match self.bed {
                BedShape::Rect { .. } => "rect".into(),
                BedShape::Circle { .. } => "circle".into(),
            }),
            keep_outs: self.keep_outs.clone(),
        }
    }

    pub fn validate(&self) -> Result<(), SpecError> {
        match self.bed {
            BedShape::Rect { width, depth } => {
                positive(width, "width")?;
                positive(depth, "depth")?;
            }
            BedShape::Circle { diameter } => {
                positive(diameter, "diameter")?;
            }
        }
        positive(self.height, "height")?;
        if !(self.margin.is_finite() && self.margin >= 0.0) {
            return Err(SpecError::InvalidSize("margin"));
        }
        for (i, k) in self.keep_outs.iter().enumerate() {
            if k.outline.len() < 3 || k.outline.iter().flatten().any(|c| !c.is_finite()) {
                return Err(SpecError::InvalidKeepOut(i));
            }
        }
        if self.place(0.0, 0.0).is_none() {
            return Err(SpecError::NoUsableArea);
        }
        Ok(())
    }

    /// Largest footprint extents ignoring keep-outs (for estimates): `(x, y)` after margin.
    pub fn usable_extent(&self) -> (f64, f64) {
        let m2 = 2.0 * self.margin;
        match self.bed {
            BedShape::Rect { width, depth } => ((width - m2).max(0.0), (depth - m2).max(0.0)),
            BedShape::Circle { diameter } => {
                let s = (diameter - m2).max(0.0) / std::f64::consts::SQRT_2;
                (s, s)
            }
        }
    }

    /// Finds a position for an axis-aligned footprint `w x d` (mm, without margin).
    /// Returns the footprint's minimum corner in bed coordinates, or `None`.
    ///
    /// Rectangular bed: exact for rectangular keep-outs (candidate positions = bed edges and
    /// keep-out edges; any feasible placement slides to one of them). Polygonal keep-outs use
    /// their bounding-box edges as candidates and an exact overlap test, so a fit next to a
    /// slanted edge may be missed (conservative). Round bed without keep-outs: exact (centred);
    /// with keep-outs a candidate grid is searched (conservative).
    pub fn place(&self, w: f64, d: f64) -> Option<[f64; 2]> {
        self.place_among(w, d, &[], 0.0)
    }

    /// Like [`PrinterSpec::place`], but the footprint also keeps at least `gap` mm from every
    /// footprint in `others` (minimum and maximum corners, bed coordinates, without margin).
    /// Rectangular bed: positions are tried bottom-left first (lowest Y, then lowest X).
    pub fn place_among(
        &self,
        w: f64,
        d: f64,
        others: &[[[f64; 2]; 2]],
        gap: f64,
    ) -> Option<[f64; 2]> {
        const EPS: f64 = 1e-6;
        let m = self.margin;
        let (iw, id) = (w + 2.0 * m, d + 2.0 * m);
        let free = |x: f64, y: f64| {
            let r = [[x, y], [x + iw, y + id]];
            let (px, py) = (x + m, y + m);
            !self
                .keep_outs
                .iter()
                .any(|k| overlap_area(&k.outline, r) > EPS * (1.0 + iw * id))
                && others.iter().all(|o| {
                    // Apart along X or along Y by at least the gap (touching at the gap is fine).
                    px >= o[1][0] + gap - EPS
                        || px + w <= o[0][0] - gap + EPS
                        || py >= o[1][1] + gap - EPS
                        || py + d <= o[0][1] - gap + EPS
                })
        };
        // Positions right of / above every other footprint and left of / below it.
        let near = |xs: &mut Vec<f64>, ys: &mut Vec<f64>| {
            for o in others {
                xs.extend([o[1][0] + gap - m, o[0][0] - gap - w - m]);
                ys.extend([o[1][1] + gap - m, o[0][1] - gap - d - m]);
            }
        };
        match self.bed {
            BedShape::Rect { width, depth } => {
                if iw > width + EPS || id > depth + EPS {
                    return None;
                }
                let (mx, my) = ((width - iw).max(0.0), (depth - id).max(0.0));
                let mut xs = vec![0.0, mx];
                let mut ys = vec![0.0, my];
                for k in &self.keep_outs {
                    let (lo, hi) = bbox2(&k.outline);
                    xs.extend([hi[0], lo[0] - iw]);
                    ys.extend([hi[1], lo[1] - id]);
                }
                near(&mut xs, &mut ys);
                let clean = |v: &mut Vec<f64>, max: f64| {
                    v.retain(|&a| a >= -EPS && a <= max + EPS);
                    for a in v.iter_mut() {
                        *a = a.clamp(0.0, max);
                    }
                    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
                    v.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
                };
                clean(&mut xs, mx);
                clean(&mut ys, my);
                for &y in &ys {
                    for &x in &xs {
                        if free(x, y) {
                            return Some([x + m, y + m]);
                        }
                    }
                }
                None
            }
            BedShape::Circle { diameter } => {
                let r = diameter / 2.0;
                let inside = |x: f64, y: f64| {
                    [[x, y], [x + iw, y], [x, y + id], [x + iw, y + id]]
                        .iter()
                        .all(|c| c[0] * c[0] + c[1] * c[1] <= r * r * (1.0 + 1e-12) + EPS)
                };
                let (cx, cy) = (-iw / 2.0, -id / 2.0);
                if !inside(cx, cy) {
                    return None;
                }
                if free(cx, cy) {
                    return Some([cx + m, cy + m]);
                }
                let mut xs = vec![cx];
                let mut ys = vec![cy];
                for k in &self.keep_outs {
                    let (lo, hi) = bbox2(&k.outline);
                    xs.extend([hi[0], lo[0] - iw]);
                    ys.extend([hi[1], lo[1] - id]);
                }
                near(&mut xs, &mut ys);
                let steps = 32;
                for i in 0..=steps {
                    let f = -r + 2.0 * r * i as f64 / steps as f64;
                    xs.push(f);
                    ys.push(f);
                }
                let mut cands: Vec<(f64, f64)> = Vec::new();
                for &y in &ys {
                    for &x in &xs {
                        if inside(x, y) {
                            cands.push((x, y));
                        }
                    }
                }
                // Prefer positions near the centre, deterministic order.
                cands.sort_by(|a, b| {
                    let da = (a.0 - cx).hypot(a.1 - cy);
                    let db = (b.0 - cx).hypot(b.1 - cy);
                    da.partial_cmp(&db)
                        .unwrap()
                        .then(a.1.partial_cmp(&b.1).unwrap())
                        .then(a.0.partial_cmp(&b.0).unwrap())
                });
                cands
                    .into_iter()
                    .find(|&(x, y)| free(x, y))
                    .map(|(x, y)| [x + m, y + m])
            }
        }
    }
}

fn bbox2(p: &[[f64; 2]]) -> ([f64; 2], [f64; 2]) {
    let mut lo = [f64::INFINITY; 2];
    let mut hi = [f64::NEG_INFINITY; 2];
    for q in p {
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    (lo, hi)
}

/// Area of `poly ∩ rect` (Sutherland–Hodgman against the convex rectangle; exact area for any
/// simple subject polygon).
pub fn overlap_area(poly: &[[f64; 2]], rect: [[f64; 2]; 2]) -> f64 {
    let mut pts: Vec<[f64; 2]> = poly.to_vec();
    let [lo, hi] = rect;
    // (axis, bound, keep_greater)
    for (axis, bound, greater) in [
        (0, lo[0], true),
        (0, hi[0], false),
        (1, lo[1], true),
        (1, hi[1], false),
    ] {
        if pts.is_empty() {
            break;
        }
        let inside = |p: &[f64; 2]| {
            if greater {
                p[axis] >= bound
            } else {
                p[axis] <= bound
            }
        };
        let mut out = Vec::with_capacity(pts.len() + 4);
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            let (ia, ib) = (inside(&a), inside(&b));
            if ia {
                out.push(a);
            }
            if ia != ib {
                let t = (bound - a[axis]) / (b[axis] - a[axis]);
                out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
            }
        }
        pts = out;
    }
    crate::triangulate::signed_area(&pts).abs()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cat(x: Option<f64>) -> CatalogPrinter {
        CatalogPrinter {
            id: "7".into(),
            name: "Werkstatt".into(),
            kind: "filament".into(),
            manufacturer: Some("Hersteller".into()),
            model: Some("M1".into()),
            nozzle_mm: Some(0.4),
            bed_x_mm: x,
            bed_y_mm: Some(220.0),
            bed_z_mm: Some(250.0),
            bed_shape: Some("rect".into()),
            keep_outs: Vec::new(),
        }
    }

    #[test]
    fn catalog_circle_bed_and_keep_outs_map_both_ways() {
        let mut c = cat(Some(220.0));
        c.bed_shape = Some("circle".into());
        c.keep_outs = vec![KeepOut::rect([0.0, 0.0], [20.0, 20.0])];
        let s = PrinterSpec::from_catalog(&c).unwrap();
        assert_eq!(s.bed, BedShape::Circle { diameter: 220.0 });
        assert_eq!(s.keep_outs.len(), 1);
        assert_eq!(s.to_catalog(), c);
        c.bed_x_mm = Some(200.0);
        assert!(PrinterSpec::from_catalog(&c).is_err());
        c.bed_shape = Some("oval".into());
        assert!(PrinterSpec::from_catalog(&c).is_err());
    }

    #[test]
    fn catalog_roundtrip_is_lossless() {
        let c = cat(Some(235.5));
        let s = PrinterSpec::from_catalog(&c).unwrap();
        assert_eq!(
            s.bed,
            BedShape::Rect {
                width: 235.5,
                depth: 220.0
            }
        );
        assert_eq!(s.to_catalog(), c);
        assert_eq!(
            PrinterSpec::from_catalog(&cat(None)),
            Err(SpecError::MissingBedSize("X"))
        );
        // Deserialises the catalog's PrinterDto JSON (extra fields ignored).
        let json = r#"{"id":"3","name":"Harz","kind":"resin","units":[],"manufacturer":null,
            "model":null,"nozzleMm":null,"bedXMm":153.36,"bedYMm":77.76,"bedZMm":165,
            "bedShape":"rect","keepOuts":[{"id":"1","name":null,"outline":[[0,0],[5,0],[5,5]]}]}"#;
        let c: CatalogPrinter = serde_json::from_str(json).unwrap();
        let s = PrinterSpec::from_catalog(&c).unwrap();
        assert_eq!(s.kind, PrinterKind::Resin);
        assert_eq!(s.to_catalog(), c);
    }

    #[test]
    fn placement_with_margin_and_keep_outs() {
        let mut s = PrinterSpec::rect("p", 200.0, 200.0, 200.0);
        s.margin = 5.0;
        assert_eq!(s.place(190.0, 190.0), Some([5.0, 5.0]));
        assert_eq!(s.place(190.1, 10.0), None);
        // Keep-out in the front-left corner.
        s.keep_outs.push(KeepOut::rect([0.0, 0.0], [50.0, 50.0]));
        assert_eq!(s.place(190.0, 190.0), None);
        let p = s.place(100.0, 190.0).unwrap();
        assert!(
            (p[0] - 55.0).abs() < 1e-9 && (p[1] - 5.0).abs() < 1e-9,
            "{p:?}"
        );
        let p = s.place(190.0, 100.0).unwrap();
        assert!((p[1] - 55.0).abs() < 1e-9, "{p:?}");
        assert!(s.validate().is_ok());
        s.keep_outs.push(KeepOut::rect([0.0, 0.0], [200.0, 200.0]));
        assert_eq!(s.validate(), Err(SpecError::NoUsableArea));
    }

    #[test]
    fn round_bed() {
        let mut s = PrinterSpec::rect("d", 0.0, 0.0, 300.0);
        s.bed = BedShape::Circle { diameter: 200.0 };
        s.margin = 0.0;
        let side = 200.0 / 2f64.sqrt();
        assert!(s.place(side - 0.01, side - 0.01).is_some());
        assert!(s.place(side + 0.1, side).is_none());
        assert!(s.place(190.0, 20.0).is_some());
        s.keep_outs
            .push(KeepOut::rect([-10.0, -10.0], [10.0, 10.0]));
        let p = s.place(60.0, 60.0).unwrap();
        let r = [[p[0], p[1]], [p[0] + 60.0, p[1] + 60.0]];
        assert!(overlap_area(&s.keep_outs[0].outline, r) < 1e-9);
    }

    #[test]
    fn overlap_area_basics() {
        let tri = [[0.0, 0.0], [10.0, 0.0], [0.0, 10.0]];
        assert!((overlap_area(&tri, [[0.0, 0.0], [10.0, 10.0]]) - 50.0).abs() < 1e-9);
        assert!((overlap_area(&tri, [[0.0, 0.0], [5.0, 5.0]]) - 25.0).abs() < 1e-9);
        assert!(overlap_area(&tri, [[6.0, 6.0], [9.0, 9.0]]) < 1e-12);
    }
}
