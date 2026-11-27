//! "Fill the bed with copies": deterministic 2D packing of model footprints onto
//! one or more build plates.
//!
//! Algorithm: every model's footprint (shadow on the bed, or its convex hull) is
//! rasterised conservatively per allowed Z rotation. The plate is a bit raster in
//! which the bed outside the usable area, the exclusion zones (grown by the edge
//! margin) and every placed footprint (grown by the spacing) are blocked. Parts are
//! placed bottom-left first (lowest top edge, then leftmost) with word-parallel
//! collision tests and run skipping. Because all rasters are conservative, a
//! collision-free raster placement guarantees the real geometry keeps the requested
//! distances; the price is up to one cell (`resolution`) of wasted gap.

use crate::geom2d::{convex_hull, segment_overlaps_box, P2};
use crate::math::Mat4;
use crate::raster::{dilation_offsets, rasterize_polygon, rasterize_triangles, Bitmap};
use crate::LayoutError;
use rayon::prelude::*;
use splitter_mesh::Mesh;

/// Outline of the usable bed.
#[derive(Debug, Clone, PartialEq)]
pub enum BedShape {
    Rect {
        min: P2,
        max: P2,
    },
    Circle {
        center: P2,
        radius: f64,
    },
    /// Arbitrary simple polygon (e.g. a bed with cut corners).
    Polygon(Vec<P2>),
}

/// Area on the bed that must stay free (clips, purge chute, sensor ...).
#[derive(Debug, Clone, PartialEq)]
pub enum Zone {
    Rect { min: P2, max: P2 },
    Circle { center: P2, radius: f64 },
    Polygon(Vec<P2>),
}

impl Zone {
    /// Polygon covering the zone (circles are circumscribed, so the cover is conservative).
    pub fn polygon(&self) -> Vec<P2> {
        match self {
            Zone::Rect { min, max } => vec![*min, [max[0], min[1]], *max, [min[0], max[1]]],
            Zone::Circle { center, radius } => circle_polygon(*center, *radius, true),
            Zone::Polygon(p) => p.clone(),
        }
    }
}

fn circle_polygon(c: P2, r: f64, circumscribed: bool) -> Vec<P2> {
    let n = 96;
    let rr = if circumscribed {
        r / (std::f64::consts::PI / n as f64).cos()
    } else {
        r
    };
    (0..n)
        .map(|i| {
            let a = i as f64 / n as f64 * std::f64::consts::TAU;
            [c[0] + rr * a.cos(), c[1] + rr * a.sin()]
        })
        .collect()
}

/// Build plate description.
#[derive(Debug, Clone, PartialEq)]
pub struct Bed {
    pub shape: BedShape,
    pub exclusions: Vec<Zone>,
    /// Build height in mm; taller parts are rejected.
    pub max_height: Option<f64>,
}

impl Bed {
    pub fn rect(w: f64, d: f64, h: f64) -> Self {
        Self {
            shape: BedShape::Rect {
                min: [0.0, 0.0],
                max: [w, d],
            },
            exclusions: Vec::new(),
            max_height: Some(h),
        }
    }
    pub fn circle(radius: f64, h: f64) -> Self {
        Self {
            shape: BedShape::Circle {
                center: [0.0, 0.0],
                radius,
            },
            exclusions: Vec::new(),
            max_height: Some(h),
        }
    }
    fn bbox(&self) -> (P2, P2) {
        match &self.shape {
            BedShape::Rect { min, max } => (*min, *max),
            BedShape::Circle { center, radius } => (
                [center[0] - radius, center[1] - radius],
                [center[0] + radius, center[1] + radius],
            ),
            BedShape::Polygon(p) => {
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
        }
    }
}

/// How many copies of an item are wanted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    Exact(usize),
    /// As many as fit on the allowed plates (after all exact items).
    Fill,
}

#[derive(Debug, Clone, Copy)]
pub struct PackItem<'a> {
    /// The model in its print orientation (Z up); it is dropped onto the bed automatically.
    pub mesh: &'a Mesh,
    pub count: Count,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FootprintMode {
    /// Exact shadow of the model: concave parts may interlock.
    Exact,
    /// Convex hull of the shadow (simpler outlines, a bit less dense).
    ConvexHull,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackOptions {
    /// Minimum gap between models, mm.
    pub spacing: f64,
    /// Minimum distance to the bed edge and to exclusion zones, mm.
    pub edge_margin: f64,
    /// Raster cell size, mm (smaller = denser but slower). 0.5 mm is a good default.
    pub resolution: f64,
    /// Allowed Z rotation step in degrees (e.g. 90 or 15); `None` = no rotation.
    pub rotation_step_deg: Option<f64>,
    /// Maximum number of plates; parts that do not fit are reported as unplaced.
    pub max_plates: usize,
    pub footprint: FootprintMode,
    /// Worker threads; 0 = available cores, at most 10.
    pub threads: usize,
    /// Safety cap for `Count::Fill`.
    pub max_fill: usize,
}

impl Default for PackOptions {
    fn default() -> Self {
        Self {
            spacing: 2.0,
            edge_margin: 1.0,
            resolution: 0.5,
            rotation_step_deg: Some(90.0),
            max_plates: 1,
            footprint: FootprintMode::Exact,
            threads: 0,
            max_fill: 5000,
        }
    }
}

/// One placed copy.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    pub item: usize,
    pub copy: usize,
    pub plate: usize,
    pub rotation_deg: f64,
    /// Maps the item mesh to its position on the plate (plate coordinates, Z = 0 is the bed).
    pub matrix: Mat4,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnplacedReason {
    TooTall {
        height: f64,
        max: f64,
    },
    /// Does not fit even on an empty plate.
    TooLarge,
    /// All allowed plates are full.
    NoSpace,
    EmptyMesh,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Unplaced {
    pub item: usize,
    pub copies: usize,
    pub reason: UnplacedReason,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlateStats {
    pub parts: usize,
    /// Rasterised footprint area of the parts (upper bound of the true shadow), mm².
    pub footprint_area_mm2: f64,
    /// Usable bed area after margins and exclusion zones, mm².
    pub usable_area_mm2: f64,
    /// `footprint_area / usable_area`.
    pub utilization: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PackResult {
    pub placements: Vec<Placement>,
    pub plates: Vec<PlateStats>,
    pub unplaced: Vec<Unplaced>,
}

struct Footprint {
    rot_deg: f64,
    fp: Bitmap,
    dilated: Bitmap,
    spans: Vec<Option<(usize, usize)>>,
    /// Lower-left corner of the rotated shadow bbox (world mm, before translation).
    min: P2,
    pad: usize,
}

struct ItemData {
    zmin: f64,
    fps: Vec<Footprint>,
    area_cells: usize,
}

struct Plate {
    grid: Bitmap,
    footprint_cells: usize,
    parts: usize,
    /// Resume position per (item, rotation): earlier positions are known to be blocked.
    resume: Vec<Vec<(usize, usize)>>,
}

fn rotations(step: Option<f64>) -> Result<Vec<f64>, LayoutError> {
    match step {
        None => Ok(vec![0.0]),
        Some(s) if !(s.is_finite() && s > 0.0) => {
            Err(LayoutError::InvalidOption("rotation_step_deg must be > 0"))
        }
        Some(s) => {
            let n = ((360.0 / s) - 1e-9).ceil().max(1.0) as usize;
            Ok((0..n.min(360))
                .map(|i| i as f64 * s)
                .filter(|a| *a < 360.0 - 1e-9)
                .collect())
        }
    }
}

fn footprint(mesh: &Mesh, rot_deg: f64, opts: &PackOptions) -> Footprint {
    let (s, c) = rot_deg.to_radians().sin_cos();
    let rot = |p: &[f64; 3]| [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
    let pts: Vec<P2> = mesh.positions.iter().map(rot).collect();
    let mut min = [f64::INFINITY; 2];
    let mut max = [f64::NEG_INFINITY; 2];
    for p in &pts {
        for k in 0..2 {
            min[k] = min[k].min(p[k]);
            max[k] = max[k].max(p[k]);
        }
    }
    let res = opts.resolution;
    let w = ((max[0] - min[0]) / res).floor() as usize + 1;
    let h = ((max[1] - min[1]) / res).floor() as usize + 1;
    let fp = match opts.footprint {
        FootprintMode::Exact => {
            let tris: Vec<[P2; 3]> = mesh
                .triangles
                .iter()
                .map(|t| [pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]])
                .collect();
            rasterize_triangles(&tris, min, res, w, h)
        }
        FootprintMode::ConvexHull => {
            let hull = convex_hull(&pts);
            if hull.len() >= 3 {
                rasterize_polygon(&hull, min, res, w, h)
            } else {
                // Degenerate (line/point) shadow: rasterise as thin triangles.
                let tris: Vec<[P2; 3]> = hull.windows(2).map(|s| [s[0], s[1], s[1]]).collect();
                let mut bm = rasterize_triangles(&tris, min, res, w, h);
                if bm.count() == 0 {
                    bm.set(0, 0);
                }
                bm
            }
        }
    };
    let pad = (dilation_offsets(opts.spacing, res).len() - 1) / 2;
    let dilated = fp.dilate(opts.spacing, res, pad);
    let spans = fp.row_spans();
    Footprint {
        rot_deg,
        fp,
        dilated,
        spans,
        min,
        pad,
    }
}

/// Static blocked mask of an empty plate, including a border of `border` cells.
fn plate_mask(
    bed: &Bed,
    opts: &PackOptions,
    origin: P2,
    w: usize,
    h: usize,
    border: usize,
) -> Bitmap {
    let res = opts.resolution;
    let m = opts.edge_margin;
    let mut mask = Bitmap::new(w + 2 * border, h + 2 * border);
    mask.fill();
    let mut free = Bitmap::new(w + 2 * border, h + 2 * border);
    let rows: Vec<Vec<usize>> = (0..h)
        .into_par_iter()
        .map(|cy| {
            let mut ok = Vec::new();
            for cx in 0..w {
                let lo = [origin[0] + cx as f64 * res, origin[1] + cy as f64 * res];
                let hi = [lo[0] + res, lo[1] + res];
                let inside = match &bed.shape {
                    BedShape::Rect { min, max } => {
                        lo[0] >= min[0] + m
                            && lo[1] >= min[1] + m
                            && hi[0] <= max[0] - m
                            && hi[1] <= max[1] - m
                    }
                    BedShape::Circle { center, radius } => {
                        [lo, hi, [lo[0], hi[1]], [hi[0], lo[1]]].iter().all(|p| {
                            ((p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2)).sqrt()
                                <= radius - m
                        })
                    }
                    BedShape::Polygon(poly) => {
                        let n = poly.len();
                        let center = [lo[0] + 0.5 * res, lo[1] + 0.5 * res];
                        crate::geom2d::point_in_polygon(poly, center)
                            && !(0..n).any(|i| {
                                segment_overlaps_box(
                                    poly[i],
                                    poly[(i + 1) % n],
                                    [lo[0] - m, lo[1] - m],
                                    [hi[0] + m, hi[1] + m],
                                )
                            })
                    }
                };
                if inside {
                    ok.push(cx);
                }
            }
            ok
        })
        .collect();
    for (cy, xs) in rows.into_iter().enumerate() {
        for cx in xs {
            free.set(cx + border, cy + border);
        }
    }
    // Exclusion zones grown by the edge margin.
    let mut excl = Bitmap::new(w, h);
    for z in &bed.exclusions {
        excl.or_assign(&rasterize_polygon(&z.polygon(), origin, res, w, h));
    }
    let pad = (dilation_offsets(m, res).len() - 1) / 2;
    let excl = excl.dilate(m, res, pad);
    // mask = !free | excl
    for y in 0..mask.h {
        for x in 0..mask.w {
            let ex = x + pad >= border
                && y + pad >= border
                && excl.get(x + pad - border, y + pad - border);
            if free.get(x, y) && !ex {
                mask.clear(x, y);
            }
        }
    }
    mask
}

fn find_position(grid: &Bitmap, f: &Footprint, start: (usize, usize)) -> Option<(usize, usize)> {
    let (fw, fh) = (f.fp.w, f.fp.h);
    if fw > grid.w || fh > grid.h {
        return None;
    }
    let mut hint = 0;
    for y in start.1..=grid.h - fh {
        let mut x = if y == start.1 { start.0 } else { 0 };
        while x + fw <= grid.w {
            match grid.collision(&f.fp, x, y, hint) {
                None => return Some((x, y)),
                Some((j, col)) => {
                    hint = j;
                    let lj = f.spans[j].map(|s| s.0).unwrap_or(0);
                    let e = grid.run_end(y + j, col);
                    x = (x + 1).max(e.saturating_sub(lj));
                }
            }
        }
    }
    None
}

struct Ctx<'a> {
    opts: &'a PackOptions,
    origin: P2,
    border: usize,
    base: Bitmap,
    usable_cells: usize,
    items: Vec<Option<ItemData>>,
}

impl Ctx<'_> {
    fn new_plate(&self) -> Plate {
        Plate {
            grid: self.base.clone(),
            footprint_cells: 0,
            parts: 0,
            resume: self
                .items
                .iter()
                .map(|d| {
                    d.as_ref()
                        .map(|d| vec![(0, 0); d.fps.len()])
                        .unwrap_or_default()
                })
                .collect(),
        }
    }

    /// Best (rotation index, position) on this plate, or `None`.
    fn try_plate(&self, plate: &mut Plate, item: usize) -> Option<(usize, usize, usize)> {
        let data = self.items[item].as_ref()?;
        let found: Vec<Option<(usize, usize)>> = data
            .fps
            .par_iter()
            .enumerate()
            .map(|(r, f)| find_position(&plate.grid, f, plate.resume[item][r]))
            .collect();
        let mut best: Option<(usize, usize, usize)> = None;
        let key = |r: usize, x: usize, y: usize| (y + data.fps[r].fp.h, x + data.fps[r].fp.w, r);
        for (r, pos) in found.iter().enumerate() {
            match pos {
                Some((x, y)) => {
                    plate.resume[item][r] = (*x, *y);
                    if best.is_none_or(|(br, bx, by)| key(r, *x, *y) < key(br, bx, by)) {
                        best = Some((r, *x, *y));
                    }
                }
                None => plate.resume[item][r] = (0, plate.grid.h),
            }
        }
        best
    }

    fn commit(&self, plate: &mut Plate, item: usize, r: usize, x: usize, y: usize) -> (f64, Mat4) {
        let data = self.items[item].as_ref().expect("placed item has data");
        let f = &data.fps[r];
        plate.grid.stamp(&f.dilated, x - f.pad, y - f.pad);
        plate.footprint_cells += f.fp.count();
        plate.parts += 1;
        let res = self.opts.resolution;
        let tx = self.origin[0] + (x as f64 - self.border as f64) * res - f.min[0];
        let ty = self.origin[1] + (y as f64 - self.border as f64) * res - f.min[1];
        let m = Mat4::translation([tx, ty, -data.zmin])
            .mul(&Mat4::rotation_axis_angle_deg([0.0, 0.0, 1.0], f.rot_deg));
        (f.rot_deg, m)
    }
}

/// Packs the items onto as few plates as possible (at most `max_plates`).
pub fn pack(
    items: &[PackItem<'_>],
    bed: &Bed,
    opts: &PackOptions,
) -> Result<PackResult, LayoutError> {
    if !(opts.resolution.is_finite() && opts.resolution > 0.0) {
        return Err(LayoutError::InvalidOption("resolution must be > 0"));
    }
    if !(opts.spacing.is_finite()
        && opts.spacing >= 0.0
        && opts.edge_margin.is_finite()
        && opts.edge_margin >= 0.0)
    {
        return Err(LayoutError::InvalidOption(
            "spacing and edge_margin must be >= 0",
        ));
    }
    if opts.max_plates == 0 {
        return Err(LayoutError::InvalidOption("max_plates must be >= 1"));
    }
    let (lo, hi) = bed.bbox();
    let cells =
        ((hi[0] - lo[0]) / opts.resolution).ceil() * ((hi[1] - lo[1]) / opts.resolution).ceil();
    if !(1.0..=64e6).contains(&cells) {
        return Err(LayoutError::InvalidOption(
            "bed too small/large for the resolution (max 64 M cells)",
        ));
    }
    let threads = if opts.threads == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(10)
    } else {
        opts.threads
    };
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads)
        .build()
        .map_err(|_| LayoutError::InvalidOption("thread pool"))?;
    pool.install(|| pack_inner(items, bed, opts, lo, hi))
}

fn pack_inner(
    items: &[PackItem<'_>],
    bed: &Bed,
    opts: &PackOptions,
    lo: P2,
    hi: P2,
) -> Result<PackResult, LayoutError> {
    let res = opts.resolution;
    let rots = rotations(opts.rotation_step_deg)?;
    let w = ((hi[0] - lo[0]) / res).ceil() as usize;
    let h = ((hi[1] - lo[1]) / res).ceil() as usize;
    let mut unplaced: Vec<Unplaced> = Vec::new();

    // Footprints for all (item, rotation), in parallel.
    let wanted = |c: Count| match c {
        Count::Exact(n) => n,
        Count::Fill => usize::MAX,
    };
    let mut datas: Vec<Option<ItemData>> = Vec::with_capacity(items.len());
    for (i, it) in items.iter().enumerate() {
        let n = wanted(it.count);
        let Some((mlo, mhi)) = it.mesh.bounding_box() else {
            if n > 0 {
                unplaced.push(Unplaced {
                    item: i,
                    copies: n.min(opts.max_fill),
                    reason: UnplacedReason::EmptyMesh,
                });
            }
            datas.push(None);
            continue;
        };
        let height = mhi[2] - mlo[2];
        if let Some(max) = bed.max_height {
            if height > max + 1e-9 {
                if n > 0 {
                    unplaced.push(Unplaced {
                        item: i,
                        copies: if n == usize::MAX { 1 } else { n },
                        reason: UnplacedReason::TooTall { height, max },
                    });
                }
                datas.push(None);
                continue;
            }
        }
        if n == 0 {
            datas.push(None);
            continue;
        }
        let fps: Vec<Footprint> = rots
            .par_iter()
            .map(|&r| footprint(it.mesh, r, opts))
            .collect();
        let area_cells = fps[0].fp.count();
        datas.push(Some(ItemData {
            zmin: mlo[2],
            fps,
            area_cells,
        }));
    }
    let border = datas
        .iter()
        .flatten()
        .flat_map(|d| d.fps.iter().map(|f| f.pad))
        .max()
        .unwrap_or(0)
        + 1;
    let base = plate_mask(bed, opts, lo, w, h, border);
    let usable_cells = base.w * base.h - base.count();
    let ctx = Ctx {
        opts,
        origin: lo,
        border,
        base,
        usable_cells,
        items: datas,
    };

    let mut plates: Vec<Plate> = Vec::new();
    let mut placements: Vec<Placement> = Vec::new();
    let mut copies = vec![0usize; items.len()];

    // Exact items: largest footprint first.
    let mut order: Vec<usize> = (0..items.len())
        .filter(|&i| ctx.items[i].is_some())
        .collect();
    order.sort_by(|&a, &b| {
        let (da, db) = (
            ctx.items[a].as_ref().unwrap(),
            ctx.items[b].as_ref().unwrap(),
        );
        db.area_cells.cmp(&da.area_cells).then(a.cmp(&b))
    });
    for &i in &order {
        let Count::Exact(n) = items[i].count else {
            continue;
        };
        let mut failed: Option<UnplacedReason> = None;
        let mut missing = 0;
        for _ in 0..n {
            if failed.is_some() {
                missing += 1;
                continue;
            }
            match place_one(&ctx, &mut plates, i, true) {
                Ok((plate, rot, m)) => {
                    placements.push(Placement {
                        item: i,
                        copy: copies[i],
                        plate,
                        rotation_deg: rot,
                        matrix: m,
                    });
                    copies[i] += 1;
                }
                Err(r) => {
                    failed = Some(r);
                    missing += 1;
                }
            }
        }
        if let Some(reason) = failed {
            unplaced.push(Unplaced {
                item: i,
                copies: missing,
                reason,
            });
        }
    }

    // Fill items: round robin, largest first, until nothing fits any more.
    let mut active: Vec<usize> = order
        .iter()
        .copied()
        .filter(|&i| items[i].count == Count::Fill)
        .collect();
    let mut filled = 0;
    while !active.is_empty() && filled < opts.max_fill {
        let mut next = Vec::with_capacity(active.len());
        for &i in &active {
            if filled >= opts.max_fill {
                break;
            }
            match place_one(&ctx, &mut plates, i, true) {
                Ok((plate, rot, m)) => {
                    placements.push(Placement {
                        item: i,
                        copy: copies[i],
                        plate,
                        rotation_deg: rot,
                        matrix: m,
                    });
                    copies[i] += 1;
                    filled += 1;
                    next.push(i);
                }
                Err(UnplacedReason::TooLarge) if copies[i] == 0 => {
                    unplaced.push(Unplaced {
                        item: i,
                        copies: 1,
                        reason: UnplacedReason::TooLarge,
                    });
                }
                Err(_) => {}
            }
        }
        active = next;
    }

    let res2 = res * res;
    let plates = plates
        .iter()
        .map(|p| PlateStats {
            parts: p.parts,
            footprint_area_mm2: p.footprint_cells as f64 * res2,
            usable_area_mm2: ctx.usable_cells as f64 * res2,
            utilization: p.footprint_cells as f64 / ctx.usable_cells.max(1) as f64,
        })
        .collect();
    unplaced.sort_by_key(|u| u.item);
    Ok(PackResult {
        placements,
        plates,
        unplaced,
    })
}

fn place_one(
    ctx: &Ctx<'_>,
    plates: &mut Vec<Plate>,
    item: usize,
    may_open: bool,
) -> Result<(usize, f64, Mat4), UnplacedReason> {
    for (pi, plate) in plates.iter_mut().enumerate() {
        if let Some((r, x, y)) = ctx.try_plate(plate, item) {
            let (rot, m) = ctx.commit(plate, item, r, x, y);
            return Ok((pi, rot, m));
        }
    }
    if !may_open || plates.len() >= ctx.opts.max_plates {
        // Distinguish "never fits" from "plates full".
        let mut empty = ctx.new_plate();
        return Err(if ctx.try_plate(&mut empty, item).is_some() {
            UnplacedReason::NoSpace
        } else {
            UnplacedReason::TooLarge
        });
    }
    let mut plate = ctx.new_plate();
    match ctx.try_plate(&mut plate, item) {
        Some((r, x, y)) => {
            let (rot, m) = ctx.commit(&mut plate, item, r, x, y);
            plates.push(plate);
            Ok((plates.len() - 1, rot, m))
        }
        None => Err(UnplacedReason::TooLarge),
    }
}
