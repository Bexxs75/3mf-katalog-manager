//! Painting: fill a connected region, brush, height band, eraser.
//!
//! Colours are the per-triangle attribute of the mesh (`0` = unpainted). All
//! functions are plain computation; a surface passes in what the user hit
//! (triangle number, point on the surface in mm).

use crate::edit::{Edit, Recorder};
use crate::split::{cut_zero_level, inherit, refine_pass};
use crate::topo::{Topology, NONE};
use crate::vec3::{
    add, dist_to_path, dot, lerp, normalize, point_tri_dist2, scale, sub, tri_normal2, V3,
};
use splitter_mesh::Mesh;

/// Colour that stands for "not painted". The eraser paints with it.
pub const UNPAINTED: u32 = 0;

/// Which colours a fill may run over.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ColorRule {
    /// Colours do not stop the fill.
    Any,
    /// Only triangles with the colour of the start triangle.
    #[default]
    SameAsSeed,
    /// Only triangles with one of these colours.
    OneOf(Vec<u32>),
}

/// Limits of a region that grows from a start triangle over edge neighbours.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FillOptions {
    pub colors: ColorRule,
    /// Largest angle between the normals of two neighbours the fill steps
    /// over, in degrees (stops at sharp edges).
    pub max_edge_angle_deg: Option<f64>,
    /// Largest angle between a triangle's normal and the start triangle's.
    pub max_seed_angle_deg: Option<f64>,
    /// Largest distance of a triangle's corners from the plane of the start
    /// triangle in mm.
    pub plane_tolerance_mm: Option<f64>,
    /// Areas the region encloses completely (crumbs behind a tiny step or sliver) join it when
    /// they are smaller than this, in mm².
    pub fill_enclosed_mm2: Option<f64>,
}

/// What [`FillOptions::smart`] closes: enclosed areas below this, in mm².
pub const SMART_ENCLOSED_MM2: f64 = 2.0;

impl FillOptions {
    /// All connected triangles with the colour of the start triangle.
    pub fn same_color() -> Self {
        Self::default()
    }

    /// The smooth patch around the start triangle, up to edges sharper than
    /// `max_edge_angle_deg`, regardless of colour.
    pub fn smooth_patch(max_edge_angle_deg: f64) -> Self {
        Self {
            colors: ColorRule::Any,
            max_edge_angle_deg: Some(max_edge_angle_deg),
            ..Default::default()
        }
    }

    /// The smart fill of the paint tool: the smooth patch, plus the crumbs it encloses (up to
    /// [`SMART_ENCLOSED_MM2`]), so no pinholes of the old colour stay inside the painted area.
    pub fn smart(max_edge_angle_deg: f64) -> Self {
        Self {
            fill_enclosed_mm2: Some(SMART_ENCLOSED_MM2),
            ..Self::smooth_patch(max_edge_angle_deg)
        }
    }

    /// The flat face the start triangle lies in ("plane region").
    pub fn plane(angle_tolerance_deg: f64, plane_tolerance_mm: f64) -> Self {
        Self {
            colors: ColorRule::Any,
            max_edge_angle_deg: None,
            max_seed_angle_deg: Some(angle_tolerance_deg),
            plane_tolerance_mm: Some(plane_tolerance_mm),
            fill_enclosed_mm2: None,
        }
    }

    /// The same limits, but only over triangles of the start colour.
    pub fn within_seed_color(mut self) -> Self {
        self.colors = ColorRule::SameAsSeed;
        self
    }
}

fn unit_normal(mesh: &Mesh, t: usize) -> V3 {
    let [a, b, c] = mesh.corners(t);
    normalize(tri_normal2(a, b, c))
}

/// The connected region around `seed` within the limits, ascending triangle
/// numbers. Empty when `seed` does not exist.
pub fn select_region(mesh: &Mesh, topo: &Topology, seed: u32, opts: &FillOptions) -> Vec<u32> {
    let n = mesh.triangles.len();
    if seed as usize >= n || topo.neighbors.len() != n {
        return Vec::new();
    }
    let seed_color = mesh.attr(seed as usize);
    let color_ok = |t: usize| match &opts.colors {
        ColorRule::Any => true,
        ColorRule::SameAsSeed => mesh.attr(t) == seed_color,
        ColorRule::OneOf(list) => list.contains(&mesh.attr(t)),
    };
    let seed_normal = unit_normal(mesh, seed as usize);
    let seed_point = mesh.corners(seed as usize)[0];
    let cos_edge = opts.max_edge_angle_deg.map(|d| d.to_radians().cos());
    let cos_seed = opts.max_seed_angle_deg.map(|d| d.to_radians().cos());
    // Rounding must not stop a fill on an exactly flat face.
    const SLACK: f64 = 1e-12;
    let mut inside = vec![false; n];
    inside[seed as usize] = true;
    let mut stack = vec![seed];
    while let Some(t) = stack.pop() {
        let nt = unit_normal(mesh, t as usize);
        for k in 0..3 {
            let nb = topo.neighbors[t as usize][k];
            if nb == NONE || inside[nb as usize] || !color_ok(nb as usize) {
                continue;
            }
            let nn = unit_normal(mesh, nb as usize);
            if cos_edge.is_some_and(|c| dot(nt, nn) < c - SLACK)
                || cos_seed.is_some_and(|c| dot(seed_normal, nn) < c - SLACK)
            {
                continue;
            }
            if let Some(tol) = opts.plane_tolerance_mm {
                if mesh
                    .corners(nb as usize)
                    .iter()
                    .any(|p| dot(seed_normal, sub(*p, seed_point)).abs() > tol)
                {
                    continue;
                }
            }
            inside[nb as usize] = true;
            stack.push(nb);
        }
    }
    if let Some(limit) = opts.fill_enclosed_mm2 {
        fill_enclosed(mesh, topo, &mut inside, limit);
    }
    (0..n as u32).filter(|&t| inside[t as usize]).collect()
}

/// Most triangles one enclosed area may have.
const ENCLOSED_TRIANGLES: usize = 100_000;

/// Adds the areas next to the region that it encloses completely and that are smaller than
/// `limit` mm². An area at an open or non-manifold edge is not enclosed.
fn fill_enclosed(mesh: &Mesh, topo: &Topology, inside: &mut [bool], limit: f64) {
    let n = inside.len();
    // Search that reached each triangle (0 = none). Areas that turned out too large or open keep
    // their mark: whatever touches them later is not enclosed either.
    let mut mark = vec![0u32; n];
    let mut search = 0u32;
    let region: Vec<u32> = (0..n as u32).filter(|&t| inside[t as usize]).collect();
    let mut found: Vec<u32> = Vec::new();
    for t in region {
        for k in 0..3 {
            let start = topo.neighbors[t as usize][k];
            if start == NONE || inside[start as usize] || mark[start as usize] != 0 {
                continue;
            }
            search += 1;
            found.clear();
            found.push(start);
            mark[start as usize] = search;
            let mut area = 0.0;
            let mut enclosed = true;
            let mut next = 0;
            while next < found.len() {
                let cur = found[next] as usize;
                next += 1;
                let [a, b, c] = mesh.corners(cur);
                area += 0.5 * crate::vec3::norm(tri_normal2(a, b, c));
                if area >= limit || found.len() > ENCLOSED_TRIANGLES {
                    enclosed = false;
                    break;
                }
                for j in 0..3 {
                    let nb = topo.neighbors[cur][j];
                    if nb == NONE {
                        enclosed = false;
                    } else if inside[nb as usize] || mark[nb as usize] == search {
                        // region, or already part of this area
                    } else if mark[nb as usize] != 0 {
                        enclosed = false;
                    } else {
                        mark[nb as usize] = search;
                        found.push(nb);
                    }
                }
            }
            if enclosed {
                for &f in &found {
                    inside[f as usize] = true;
                }
            }
        }
    }
}

/// Gives the listed triangles a colour.
pub fn paint_triangles(mesh: &mut Mesh, triangles: &[u32], color: u32) -> Edit {
    let mut rec = Recorder::new(mesh);
    for &t in triangles {
        if (t as usize) < rec.mesh.triangles.len() {
            rec.set_attr(t as usize, color);
        }
    }
    rec.finish()
}

/// Fills the connected region around `seed` with a colour.
pub fn fill(mesh: &mut Mesh, topo: &Topology, seed: u32, color: u32, opts: &FillOptions) -> Edit {
    let region = select_region(mesh, topo, seed, opts);
    paint_triangles(mesh, &region, color)
}

/// What a brush reaches.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum BrushShape {
    /// Ball: every triangle inside the radius, also on the far side of a
    /// thin wall.
    #[default]
    Sphere,
    /// Circle on the surface: only what hangs together with these start
    /// triangles (the triangles the user hit) inside the radius.
    SurfaceDisc { seeds: Vec<u32> },
}

/// Coarse brushes decide per triangle, without splitting any.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CoarseRule {
    /// Centre of the triangle inside the brush.
    #[default]
    Centroid,
    /// At least one corner inside.
    AnyVertex,
    /// All corners inside.
    AllVertices,
}

/// How the rim of a brush is treated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BrushEdge {
    /// Whole triangles only.
    Coarse(CoarseRule),
    /// Triangles are split so that the colour ends on the rim of the brush.
    /// Triangles on the rim are first refined to edges of at most
    /// `max_edge_mm` (default: a quarter of the radius), which decides how
    /// round the rim becomes.
    Fine { max_edge_mm: Option<f64> },
}

/// A brush dab (one point) or stroke (several points, joined by lines).
#[derive(Debug, Clone, PartialEq)]
pub struct Brush {
    /// Points on the surface in mm.
    pub path: Vec<[f64; 3]>,
    pub radius_mm: f64,
    pub shape: BrushShape,
    pub edge: BrushEdge,
    pub color: u32,
    /// Only repaint triangles that have one of these colours.
    pub only_colors: Option<Vec<u32>>,
}

impl Brush {
    pub fn dab(center: [f64; 3], radius_mm: f64, color: u32) -> Self {
        Self {
            path: vec![center],
            radius_mm,
            shape: BrushShape::Sphere,
            edge: BrushEdge::Coarse(CoarseRule::Centroid),
            color,
            only_colors: None,
        }
    }

    pub fn stroke(path: Vec<[f64; 3]>, radius_mm: f64, color: u32) -> Self {
        Self {
            path,
            ..Self::dab([0.0; 3], radius_mm, color)
        }
    }

    pub fn fine(mut self) -> Self {
        self.edge = BrushEdge::Fine { max_edge_mm: None };
        self
    }

    pub fn on_surface(mut self, seeds: Vec<u32>) -> Self {
        self.shape = BrushShape::SurfaceDisc { seeds };
        self
    }

    /// Turns the brush into an eraser.
    pub fn eraser(mut self) -> Self {
        self.color = UNPAINTED;
        self
    }
}

fn mask_ok(mask: &Option<Vec<u32>>, color: u32) -> bool {
    mask.as_ref().is_none_or(|m| m.contains(&color))
}

/// Does the triangle reach into the brush? Exact for a dab; for a stroke the
/// path points and the triangle corners are tested.
fn touches(mesh: &Mesh, t: usize, path: &[V3], radius: f64) -> bool {
    let [a, b, c] = mesh.corners(t);
    let r2 = radius * radius;
    path.iter().any(|p| point_tri_dist2(*p, a, b, c) <= r2)
        || [a, b, c].iter().any(|v| dist_to_path(*v, path) <= radius)
}

/// Paints with a brush. Without splitting (`Coarse`) the triangle numbers
/// stay; a `Fine` brush appends triangles and vertices.
pub fn brush(mesh: &mut Mesh, topo: &Topology, b: &Brush) -> Edit {
    let mut rec = Recorder::new(mesh);
    let n = rec.mesh.triangles.len();
    if b.path.is_empty()
        || b.radius_mm.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        || topo.neighbors.len() != n
    {
        return rec.finish();
    }
    let r = b.radius_mm;
    // Candidates: the triangles that reach into the brush.
    let mut region = vec![NONE; n];
    match &b.shape {
        BrushShape::Sphere => {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            for p in &b.path {
                for k in 0..3 {
                    lo[k] = lo[k].min(p[k] - r);
                    hi[k] = hi[k].max(p[k] + r);
                }
            }
            for (t, flag) in region.iter_mut().enumerate() {
                let c = rec.mesh.corners(t);
                let outside = (0..3)
                    .any(|k| c.iter().all(|p| p[k] < lo[k]) || c.iter().all(|p| p[k] > hi[k]));
                if !outside && touches(rec.mesh, t, &b.path, r) {
                    *flag = 0;
                }
            }
        }
        BrushShape::SurfaceDisc { seeds } => {
            let mut stack: Vec<u32> = Vec::new();
            for &s in seeds {
                if (s as usize) < n
                    && region[s as usize] == NONE
                    && touches(rec.mesh, s as usize, &b.path, r)
                {
                    region[s as usize] = 0;
                    stack.push(s);
                }
            }
            while let Some(t) = stack.pop() {
                for nb in topo.neighbors[t as usize] {
                    if nb != NONE
                        && region[nb as usize] == NONE
                        && touches(rec.mesh, nb as usize, &b.path, r)
                    {
                        region[nb as usize] = 0;
                        stack.push(nb);
                    }
                }
            }
        }
    }
    let field = |p: V3| dist_to_path(p, &b.path) - r;
    match b.edge {
        BrushEdge::Coarse(rule) => {
            for t in 0..n {
                if region[t] == NONE || !mask_ok(&b.only_colors, rec.mesh.tri_attr[t]) {
                    continue;
                }
                let [p, q, s] = rec.mesh.corners(t);
                let hit = match rule {
                    CoarseRule::Centroid => field(scale(add(add(p, q), s), 1.0 / 3.0)) <= 0.0,
                    CoarseRule::AnyVertex => [p, q, s].iter().any(|v| field(*v) <= 0.0),
                    CoarseRule::AllVertices => [p, q, s].iter().all(|v| field(*v) <= 0.0),
                };
                if hit {
                    rec.set_attr(t, b.color);
                }
            }
        }
        BrushEdge::Fine { max_edge_mm } => {
            let max_edge = max_edge_mm
                .filter(|e| *e > 0.0)
                .unwrap_or(r / 4.0)
                .max(r / 64.0);
            // Refine the triangles on the rim (not those fully inside).
            let mut members: Vec<u32> = (0..n as u32)
                .filter(|t| region[*t as usize] != NONE)
                .collect();
            for _ in 0..24 {
                let rim: Vec<u32> = members
                    .iter()
                    .copied()
                    .filter(|&t| {
                        touches(rec.mesh, t as usize, &b.path, r)
                            && !rec.mesh.corners(t as usize).iter().all(|v| field(*v) < 0.0)
                    })
                    .collect();
                let first = rec.mesh.triangles.len() as u32;
                match refine_pass(&mut rec, max_edge, &rim) {
                    Some((_, parents)) => {
                        inherit(&mut region, &parents);
                        members.extend(
                            (0..parents.len() as u32)
                                .filter(|i| region[(first + i) as usize] != NONE)
                                .map(|i| first + i),
                        );
                    }
                    None => break,
                }
            }
            // Field at the corners of the candidates, then cut along zero.
            let mut values = vec![f64::NAN; rec.mesh.positions.len()];
            for t in 0..rec.mesh.triangles.len() {
                if region[t] != NONE {
                    for v in rec.mesh.triangles[t] {
                        if values[v as usize].is_nan() {
                            let d = field(rec.mesh.positions[v as usize]);
                            values[v as usize] = if d.abs() < 1e-9 { 0.0 } else { d };
                        }
                    }
                }
            }
            cut_zero_level(
                &mut rec,
                &mut values,
                &mut region,
                0.02,
                |rec, a, b2, sa, _sb| {
                    // The field is not linear along an edge: bisect.
                    let (pa, pb) = (
                        rec.mesh.positions[a as usize],
                        rec.mesh.positions[b2 as usize],
                    );
                    let (mut t0, mut t1) = (0.0f64, 1.0f64);
                    for _ in 0..48 {
                        let tm = 0.5 * (t0 + t1);
                        if (field(lerp(pa, pb, tm)) > 0.0) == (sa > 0.0) {
                            t0 = tm;
                        } else {
                            t1 = tm;
                        }
                    }
                    0.5 * (t0 + t1)
                },
            );
            for t in 0..rec.mesh.triangles.len() {
                if region[t] == NONE || !mask_ok(&b.only_colors, rec.mesh.tri_attr[t]) {
                    continue;
                }
                let tri = rec.mesh.triangles[t];
                let s = tri.map(|v| values[v as usize]);
                let inside = if s.iter().all(|x| *x == 0.0) {
                    let [p, q, u] = rec.mesh.corners(t);
                    field(scale(add(add(p, q), u), 1.0 / 3.0)) <= 0.0
                } else {
                    s.iter().all(|x| *x <= 0.0)
                };
                if inside {
                    rec.set_attr(t, b.color);
                }
            }
        }
    }
    rec.finish()
}

/// A band between two heights.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightBand {
    pub z_min: f64,
    pub z_max: f64,
    /// `false`: heights in mm. `true`: shares of the model height, 0 = lowest
    /// point, 1 = highest point.
    pub relative: bool,
    /// `true`: triangles are cut at both heights, the band ends exactly
    /// there. `false`: whole triangles, decided by their centre.
    pub fine: bool,
    pub color: u32,
    /// Only repaint triangles that have one of these colours.
    pub only_colors: Option<Vec<u32>>,
}

impl HeightBand {
    pub fn mm(z_min: f64, z_max: f64, color: u32) -> Self {
        Self {
            z_min,
            z_max,
            relative: false,
            fine: true,
            color,
            only_colors: None,
        }
    }

    pub fn relative(from: f64, to: f64, color: u32) -> Self {
        Self {
            relative: true,
            ..Self::mm(from, to, color)
        }
    }

    pub fn coarse(mut self) -> Self {
        self.fine = false;
        self
    }

    /// Turns the band into an eraser.
    pub fn eraser(mut self) -> Self {
        self.color = UNPAINTED;
        self
    }
}

/// Paints everything between two heights.
pub fn height_band(mesh: &mut Mesh, band: &HeightBand) -> Edit {
    let bbox = mesh.bounding_box();
    let mut rec = Recorder::new(mesh);
    let Some((lo, hi)) = bbox else {
        return rec.finish();
    };
    let (mut z0, mut z1) = (band.z_min.min(band.z_max), band.z_min.max(band.z_max));
    if band.relative {
        let h = hi[2] - lo[2];
        z0 = lo[2] + z0 * h;
        z1 = lo[2] + z1 * h;
    }
    if !(z0.is_finite() && z1.is_finite()) {
        return rec.finish();
    }
    let eps = 1e-9 * (1.0 + (hi[2] - lo[2]).abs());
    if band.fine {
        for z in [z0, z1] {
            if z <= lo[2] || z >= hi[2] {
                continue;
            }
            let mut values: Vec<f64> = rec
                .mesh
                .positions
                .iter()
                .map(|p| {
                    let d = p[2] - z;
                    if d.abs() < eps {
                        0.0
                    } else {
                        d
                    }
                })
                .collect();
            let mut region = vec![0u32; rec.mesh.triangles.len()];
            cut_zero_level(
                &mut rec,
                &mut values,
                &mut region,
                1e-7,
                |_, _, _, sa, sb| sa / (sa - sb),
            );
        }
    }
    for t in 0..rec.mesh.triangles.len() {
        if !mask_ok(&band.only_colors, rec.mesh.tri_attr[t]) {
            continue;
        }
        let [a, b, c] = rec.mesh.corners(t);
        let z = (a[2] + b[2] + c[2]) / 3.0;
        if z >= z0 - eps && z <= z1 + eps {
            rec.set_attr(t, band.color);
        }
    }
    rec.finish()
}
