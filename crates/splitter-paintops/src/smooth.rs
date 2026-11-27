//! Smoothing of jagged colour boundaries.
//!
//! 1. The boundaries are taken from the mesh as polylines over mesh vertices
//!    ([`crate::boundary`]). Points where lines meet stay fixed.
//! 2. Every line is smoothed (Taubin or Laplace) with a cap on how far a
//!    point may move.
//! 3. For the vertices in a strip around a line the signed distance to the
//!    smoothed line is computed (positive on the side of the lower colour).
//!    An offset of the line is chosen so that the area of both colours in the
//!    strip stays what it was.
//! 4. The strip triangles are cut along the zero level of that distance by
//!    splitting edges, and the pieces get the colour of their side. Only
//!    pieces between the old and the new line change colour.
//!
//! Splitting an edge splits every triangle on it, so the mesh stays closed;
//! new vertices lie on old edges, so shape, surface area and volume stay.

use crate::boundary::{extract_chains, Chain};
use crate::edit::{Edit, Recorder};
use crate::hash::{ekey, FastMap};
use crate::split::{cut_zero_level, refine_pass};
use crate::topo::{Topology, NONE};
use crate::vec3::{
    add, closest_on_segment, cross, dist, dist2, dist_to_path, dot, lerp, normalize, scale, sub,
    tri_area, tri_normal2, V3,
};
use splitter_mesh::Mesh;

/// Width of the strip on each side of a boundary in which the mesh may be
/// re-triangulated and colours may change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Band {
    Mm(f64),
    /// Percent of the diagonal of the model's bounding box.
    PercentOfDiagonal(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SmoothMethod {
    /// Plain averaging. Leaves straight stretches alone and has no
    /// overshoot. It pulls curved lines inwards; the area balance
    /// (`preserve_area`) pushes them back out, so regions do not shrink.
    #[default]
    Laplace,
    /// Low-pass without shrinking (alternating `lambda` and `mu` steps).
    /// Keeps wide bends better, at the price of slight ripples next to
    /// sharp corners.
    Taubin,
}

/// Which parts of the boundaries are smoothed.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Selection {
    #[default]
    All,
    /// Only near a click (one point) or a drawn line (several points) on the
    /// surface: full effect within `radius_mm`, fading out up to 1.5 times
    /// that distance.
    Stroke {
        points: Vec<[f64; 3]>,
        radius_mm: f64,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct SmoothOptions {
    pub band: Band,
    /// Largest distance a boundary point may move, in mm. Default and upper
    /// limit: 0.8 times the band. Long straight pieces of a boundary are
    /// sampled every half band, so the band also sets the size of the bends
    /// that get rounded.
    pub max_displacement_mm: Option<f64>,
    pub method: SmoothMethod,
    /// Step of the smoothing, 0..1.
    pub lambda: f64,
    /// Counter step of Taubin smoothing (negative, a little larger than
    /// `lambda` in size).
    pub mu: f64,
    /// Smoothing steps. `None`: as many as it takes to even out teeth up to
    /// about the band in size (30 to 400, from the spacing of the points of
    /// each line).
    pub iterations: Option<u32>,
    /// Teeth smaller than this are left alone (mm); between this and twice
    /// this the smoothing fades in.
    pub min_move_mm: f64,
    pub selection: Selection,
    /// Only boundaries between these colour pairs.
    pub pairs: Option<Vec<(u32, u32)>>,
    /// Triangles near a smoothed line are refined to edges of at most this
    /// length before they are cut, so that the cut can follow the bends of
    /// the line. `None`: half the band. `Some(f64::INFINITY)`: never refine.
    pub max_edge_mm: Option<f64>,
    /// A cut closer than this share of an edge to a vertex goes through the
    /// vertex instead (avoids needle triangles).
    pub snap: f64,
    /// Shift each smoothed line so that the colour areas stay the same.
    pub preserve_area: bool,
    /// Boundaries that run along a sharp edge of the model stay where they
    /// are: points on mesh edges whose two faces meet at more than this angle
    /// are fixed. `None` smooths them like any other.
    pub crease_angle_deg: Option<f64>,
    /// Only smooth where a boundary zigzags: within one band length (at
    /// least four mesh edges) to each side of a point the line must turn left
    /// and right by at least this angle each (sum of the turns minus the net
    /// turn, halved). Stretches
    /// that already run smoothly, and single corners, then stay exactly as
    /// they are. `None` smooths every boundary point (corners get rounded).
    pub min_zigzag_deg: Option<f64>,
}

impl Default for SmoothOptions {
    fn default() -> Self {
        Self {
            band: Band::PercentOfDiagonal(2.0),
            max_displacement_mm: None,
            method: SmoothMethod::Laplace,
            lambda: 0.5,
            mu: -0.53,
            iterations: None,
            min_move_mm: 0.02,
            selection: Selection::All,
            pairs: None,
            max_edge_mm: None,
            snap: 0.02,
            preserve_area: true,
            crease_angle_deg: Some(30.0),
            min_zigzag_deg: Some(45.0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmoothError {
    /// Band, radius or step sizes are not usable numbers.
    InvalidOptions,
}

impl std::fmt::Display for SmoothError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "smoothing options are out of range")
    }
}

impl std::error::Error for SmoothError {}

/// What happened to one boundary line.
#[derive(Debug, Clone, PartialEq)]
pub struct ChainReport {
    pub lo: u32,
    pub hi: u32,
    pub closed: bool,
    /// Mesh vertices of the line before smoothing.
    pub vertices: usize,
    pub length_before_mm: f64,
    /// Length of the smoothed line (before it is cut into the mesh).
    pub length_smoothed_mm: f64,
    /// Largest distance a point of the line was moved by the smoothing.
    pub max_displacement_mm: f64,
    /// Shift of the line for the area balance (positive: towards `hi`).
    pub area_offset_mm: f64,
    /// Triangles of the strip after refinement and cutting.
    pub strip_triangles: usize,
    /// Area of colour `lo` in the strip before and after.
    pub lo_area_before: f64,
    pub lo_area_after: f64,
    /// `false`: left as it was (too short, not selected, nothing to do).
    pub smoothed: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SmoothReport {
    pub band_mm: f64,
    pub chains: Vec<ChainReport>,
    /// Passes needed because strips of neighbouring lines overlapped.
    pub rounds: usize,
    /// New vertices on the smoothed lines.
    pub cut_vertices: usize,
    /// Cuts that were moved into an existing vertex (`snap`).
    pub snapped_vertices: usize,
    /// Distance between the vertices of the new colour boundary and the
    /// smoothed line they stand for: largest and mean, in mm.
    pub max_deviation_mm: f64,
    pub mean_deviation_mm: f64,
    /// Pieces that lay on the other side of a smoothed line but not between
    /// the old and the new line, and therefore kept their colour.
    pub guarded_triangles: usize,
}

/// A smoothed line with what is needed to ask for signed distances.
struct Curve {
    lo: u32,
    hi: u32,
    closed: bool,
    pts: Vec<V3>,
    /// Weight of the area offset per point (0 at fixed points).
    ow: Vec<f64>,
    /// Per point: how far from here colours can change (0 where the line
    /// did not move).
    reach: Vec<f64>,
    /// Per segment: unit vector in the surface pointing to the `lo` side.
    left: Vec<V3>,
    /// Per segment: unit surface normal.
    nrm: Vec<V3>,
    cell: f64,
    grid: FastMap<u64, Vec<u32>>,
}

#[derive(Clone, Copy)]
struct Hit {
    /// Signed distance measured within the surface, positive on the `lo` side.
    s: f64,
    omega: f64,
    /// How far from the line colours can change at the nearest point.
    reach: f64,
    /// The point lies past an open end of the line.
    beyond: bool,
    /// Distance in space.
    d: f64,
}

fn cell_key(c: [i64; 3]) -> u64 {
    const OFF: i64 = 1 << 20;
    const MASK: u64 = (1 << 21) - 1;
    (((c[0] + OFF) as u64 & MASK) << 42)
        | (((c[1] + OFF) as u64 & MASK) << 21)
        | ((c[2] + OFF) as u64 & MASK)
}

impl Curve {
    fn segments(&self) -> usize {
        if self.closed {
            self.pts.len()
        } else {
            self.pts.len() - 1
        }
    }

    fn seg(&self, j: usize) -> (V3, V3) {
        (self.pts[j], self.pts[(j + 1) % self.pts.len()])
    }

    fn cell_of(&self, p: V3) -> [i64; 3] {
        [
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
            (p[2] / self.cell).floor() as i64,
        ]
    }

    fn new(
        chain: &Chain,
        pts: Vec<V3>,
        normals: &[V3],
        ow: Vec<f64>,
        reach: Vec<f64>,
        cell: f64,
    ) -> Self {
        let mut curve = Curve {
            lo: chain.lo,
            hi: chain.hi,
            closed: chain.closed,
            pts,
            ow,
            reach,
            left: Vec::new(),
            nrm: Vec::new(),
            cell,
            grid: FastMap::default(),
        };
        let n = curve.pts.len();
        for j in 0..curve.segments() {
            let (a, b) = curve.seg(j);
            let normal = add(normals[j], normals[(j + 1) % n]);
            curve.left.push(normalize(cross(normal, sub(b, a))));
            curve.nrm.push(normalize(normal));
            let (ca, cb) = (curve.cell_of(a), curve.cell_of(b));
            for x in ca[0].min(cb[0])..=ca[0].max(cb[0]) {
                for y in ca[1].min(cb[1])..=ca[1].max(cb[1]) {
                    for z in ca[2].min(cb[2])..=ca[2].max(cb[2]) {
                        curve
                            .grid
                            .entry(cell_key([x, y, z]))
                            .or_default()
                            .push(j as u32);
                    }
                }
            }
        }
        curve
    }

    /// Nearest segment: (segment, parameter, point, squared distance).
    fn nearest(&self, p: V3) -> (usize, f64, V3, f64) {
        let mut best = (usize::MAX, 0.0, [0.0; 3], f64::INFINITY);
        let consider = |j: usize, best: &mut (usize, f64, V3, f64)| {
            let (a, b) = self.seg(j);
            let (t, q) = closest_on_segment(p, a, b);
            let d2 = dist2(p, q);
            if d2 < best.3 || (d2 == best.3 && j < best.0) {
                *best = (j, t, q, d2);
            }
        };
        let c = self.cell_of(p);
        let mut r: i64 = 1;
        while r <= 4 {
            for x in c[0] - r..=c[0] + r {
                for y in c[1] - r..=c[1] + r {
                    for z in c[2] - r..=c[2] + r {
                        if let Some(list) = self.grid.get(&cell_key([x, y, z])) {
                            for &j in list {
                                consider(j as usize, &mut best);
                            }
                        }
                    }
                }
            }
            // Everything within r cells' width has been seen.
            if best.3.sqrt() <= r as f64 * self.cell {
                return best;
            }
            r *= 2;
        }
        // Far away: only the side and a rough distance matter. Look at
        // every `stride`-th point, then closely around the nearest one.
        let n = self.pts.len();
        let segs = self.segments();
        let stride = (n / 512).max(1);
        let mut near = (0usize, f64::INFINITY);
        for i in (0..n).step_by(stride) {
            let d2 = dist2(p, self.pts[i]);
            if d2 < near.1 {
                near = (i, d2);
            }
        }
        let span = (stride + 1).min(segs);
        for k in 0..=2 * span {
            let j = near.0 as i64 + k as i64 - span as i64;
            let j = if self.closed {
                j.rem_euclid(segs as i64)
            } else {
                j
            };
            if j >= 0 && (j as usize) < segs {
                consider(j as usize, &mut best);
            }
        }
        best
    }

    fn query(&self, p: V3) -> Hit {
        let (j, t, q, d2) = self.nearest(p);
        let n = self.pts.len();
        let to_p = sub(p, q);
        let mut side = dot(self.left[j], to_p);
        let mut decides = j;
        let mut beyond = false;
        // At a point shared by two segments the better placed one decides.
        let other = if t <= 0.0 {
            if j > 0 {
                Some(j - 1)
            } else if self.closed {
                Some(self.segments() - 1)
            } else {
                None
            }
        } else if t >= 1.0 {
            if j + 1 < self.segments() {
                Some(j + 1)
            } else if self.closed {
                Some(0)
            } else {
                None
            }
        } else {
            Some(j)
        };
        match other {
            Some(k) if k != j => {
                let alt = dot(self.left[k], to_p);
                if alt.abs() > side.abs() {
                    side = alt;
                    decides = k;
                }
            }
            Some(_) => {}
            None => beyond = d2.sqrt() > 1e-9,
        }
        // Distance within the surface: the smoothed line may hover a little
        // above or below the surface, that part must not count.
        let normal = self.nrm[decides];
        let d = dist(to_p, scale(normal, dot(normal, to_p)));
        let omega = self.ow[j] * (1.0 - t) + self.ow[(j + 1) % n] * t;
        let reach = self.reach[j] * (1.0 - t) + self.reach[(j + 1) % n] * t;
        Hit {
            s: if side < 0.0 { -d } else { d },
            omega,
            reach,
            beyond,
            d: d2.sqrt(),
        }
    }

    fn length(&self) -> f64 {
        (0..self.segments())
            .map(|j| dist(self.seg(j).0, self.seg(j).1))
            .sum()
    }
}

/// Sample points of a line (its mesh vertices plus points on edges longer
/// than `spacing`) and their positions along the line. For an open line the
/// last point is its end; for a closed one the last value of the second list
/// is the whole length.
fn line_points(mesh: &Mesh, chain: &Chain, spacing: f64) -> (Vec<V3>, Vec<f64>) {
    let nm = chain.verts.len();
    let mesh_segs = if chain.closed { nm } else { nm - 1 };
    let mut points = Vec::with_capacity(nm);
    let mut arcs = Vec::with_capacity(nm + 1);
    let mut walked = 0.0;
    for i in 0..mesh_segs {
        let a = mesh.positions[chain.verts[i] as usize];
        let b = mesh.positions[chain.verts[(i + 1) % nm] as usize];
        let len = dist(a, b);
        let parts = ((len / spacing).ceil() as usize).clamp(1, 4096);
        for k in 0..parts {
            let t = k as f64 / parts as f64;
            points.push(lerp(a, b, t));
            arcs.push(walked + len * t);
        }
        walked += len;
    }
    if !chain.closed {
        points.push(mesh.positions[chain.verts[nm - 1] as usize]);
    }
    arcs.push(walked);
    (points, arcs)
}

/// Smooths one line. `w` is the share of the smoothing per point (0 = fixed).
/// Points only move within the surface (at right angles to their normal), so
/// the line does not sink into a curved surface.
fn smooth_points(
    p0: &[V3],
    normals: &[V3],
    w: &[f64],
    closed: bool,
    opts: &SmoothOptions,
    iterations: u32,
    limits: &[f64],
) -> Vec<V3> {
    let n = p0.len();
    let mut p = p0.to_vec();
    let mut q = p.clone();
    let step = |p: &mut Vec<V3>, q: &mut Vec<V3>, f: f64| {
        for i in 0..n {
            if w[i] <= 0.0 || (!closed && (i == 0 || i == n - 1)) {
                q[i] = p[i];
                continue;
            }
            let (a, b) = (p[(i + n - 1) % n], p[(i + 1) % n]);
            let target = scale(add(a, b), 0.5);
            let pull = sub(target, p[i]);
            let pull = sub(pull, scale(normals[i], dot(normals[i], pull)));
            let mut x = add(p[i], scale(pull, f * w[i]));
            let off = sub(x, p0[i]);
            let d = dot(off, off).sqrt();
            if d > limits[i] {
                x = add(p0[i], scale(off, limits[i] / d.max(1e-300)));
            }
            q[i] = x;
        }
        std::mem::swap(p, q);
    };
    for _ in 0..iterations {
        step(&mut p, &mut q, opts.lambda);
        if opts.method == SmoothMethod::Taubin {
            step(&mut p, &mut q, opts.mu);
        }
    }
    p
}

/// Area of the part of a triangle where the linear field `s` is positive.
/// A triangle with field 0 everywhere counts as `zero_is_positive` says.
fn positive_area(area: f64, s: [f64; 3], zero_is_positive: bool) -> f64 {
    let pos = s.iter().filter(|x| **x > 0.0).count();
    let neg = s.iter().filter(|x| **x < 0.0).count();
    if neg == 0 {
        return if pos > 0 || zero_is_positive {
            area
        } else {
            0.0
        };
    }
    if pos == 0 {
        return 0.0;
    }
    // Corner cut off by the zero line: product of the two edge shares.
    let corner = |i: usize| {
        let (a, b, c) = (s[i], s[(i + 1) % 3], s[(i + 2) % 3]);
        (a / (a - b)) * (a / (a - c))
    };
    if pos == 1 {
        let i = s.iter().position(|x| *x > 0.0).unwrap_or(0);
        area * corner(i)
    } else {
        let i = s.iter().position(|x| *x < 0.0).unwrap_or(0);
        area * (1.0 - corner(i))
    }
}

/// Per strip triangle: it lies (partly) on the other side of the line than
/// its colour, but no chain of such triangles leads to the old line, so the
/// recolouring will leave it alone. `data` holds `(area, corners, is_lo)`.
fn unreached_wants(
    data: &[(f64, [u32; 3], bool)],
    old_edges: &FastMap<u64, ()>,
    value: impl Fn(u32) -> f64,
) -> Vec<bool> {
    let mut wants = vec![false; data.len()];
    let mut by_edge: FastMap<u64, [usize; 2]> = FastMap::default();
    let mut stack: Vec<usize> = Vec::new();
    let mut reached = vec![false; data.len()];
    for (i, (_, tri, is_lo)) in data.iter().enumerate() {
        let s = tri.map(&value);
        let pos = s.iter().any(|x| *x > 0.0);
        let neg = s.iter().any(|x| *x < 0.0);
        // The strip holds the two colours of the line; `is_lo` tells which.
        wants[i] = (pos && neg) || (pos && !*is_lo) || (neg && *is_lo);
        if !wants[i] {
            continue;
        }
        let mut seed = false;
        for k in 0..3 {
            let key = ekey(tri[k], tri[(k + 1) % 3]);
            seed |= old_edges.contains_key(&key);
            let slot = by_edge.entry(key).or_insert([usize::MAX; 2]);
            if slot[0] == usize::MAX {
                slot[0] = i;
            } else if slot[1] == usize::MAX {
                slot[1] = i;
            }
        }
        if seed {
            reached[i] = true;
            stack.push(i);
        }
    }
    while let Some(i) = stack.pop() {
        let tri = data[i].1;
        for k in 0..3 {
            if let Some(pair) = by_edge.get(&ekey(tri[k], tri[(k + 1) % 3])) {
                for &nb in pair {
                    if nb != usize::MAX && !reached[nb] {
                        reached[nb] = true;
                        stack.push(nb);
                    }
                }
            }
        }
    }
    (0..data.len()).map(|i| wants[i] && !reached[i]).collect()
}

struct Work {
    curve: Curve,
    /// Current mesh edges of the line as it was before smoothing.
    edges: Vec<(u32, u32)>,
    report: usize,
    /// Shift of the line for the area balance and its limit.
    delta: f64,
    delta_limit: f64,
}

/// Per-vertex state of the strips of one round.
struct Field {
    /// Line whose strip the vertex belongs to.
    owner: Vec<u32>,
    /// Line whose course before smoothing runs through the vertex.
    on_line: Vec<u32>,
    /// Signed distance to the smoothed line as measured.
    geo: Vec<f64>,
    /// Distance in space.
    dist: Vec<f64>,
    omega: Vec<f64>,
    /// Beyond this distance from the smoothed line the colour cannot change.
    reach: Vec<f64>,
    /// Side the vertex was on before: 1 = `lo`, -1 = `hi`, 0 = unknown (on
    /// the line), 2 = both.
    side: Vec<i8>,
    /// Value used for cutting.
    value: Vec<f64>,
}

impl Field {
    fn new(nv: usize) -> Self {
        Self {
            owner: vec![NONE; nv],
            on_line: vec![NONE; nv],
            geo: vec![f64::NAN; nv],
            dist: vec![f64::INFINITY; nv],
            omega: vec![0.0; nv],
            reach: vec![0.0; nv],
            side: vec![0; nv],
            value: vec![f64::NAN; nv],
        }
    }

    fn grow(&mut self, nv: usize) {
        self.owner.resize(nv, NONE);
        self.on_line.resize(nv, NONE);
        self.geo.resize(nv, f64::NAN);
        self.dist.resize(nv, f64::INFINITY);
        self.omega.resize(nv, 0.0);
        self.reach.resize(nv, 0.0);
        self.side.resize(nv, 0);
        self.value.resize(nv, f64::NAN);
    }

    fn mark_lines(&mut self, work: &[Work], chains: &[usize]) {
        for &c in chains {
            for &(a, b) in &work[c].edges {
                self.on_line[a as usize] = c as u32;
                self.on_line[b as usize] = c as u32;
            }
        }
    }

    fn set(&mut self, v: usize, c: u32, h: &Hit) {
        self.owner[v] = c;
        self.geo[v] = h.s;
        self.dist[v] = h.d;
        self.omega[v] = h.omega;
        self.reach[v] = h.reach;
    }

    /// Notes that a triangle of colour side `side` (1 or -1) uses the vertex.
    fn see_side(&mut self, v: usize, c: u32, side: i8) {
        if self.on_line[v] == c {
            return;
        }
        self.side[v] = match self.side[v] {
            0 => side,
            s if s == side => s,
            _ => 2,
        };
    }

    /// Signed distance with the side decided: a vertex farther from the
    /// smoothed line than the line can have moved is still on the side it
    /// was on, whatever the measurement says (the nearest piece of a winding
    /// line is not always the piece that separates).
    fn decided(&self, v: usize) -> f64 {
        let s = self.geo[v];
        // Far from the line in space: the side it was on, at its distance.
        // (The measured value is the distance within the surface next to
        // the line; around a corner of the model that says little.)
        if self.dist[v] > self.reach[v] {
            match self.side[v] {
                1 => return self.dist[v],
                -1 => return -self.dist[v],
                _ => {}
            }
        }
        s
    }
}

/// Smooths the colour boundaries of a mesh. Returns the undo record and a
/// report. The triangle and vertex numbers that existed before stay; cut
/// triangles keep their number for one piece, the other pieces and all new
/// vertices are appended.
pub fn smooth_boundaries(
    mesh: &mut Mesh,
    opts: &SmoothOptions,
) -> Result<(Edit, SmoothReport), SmoothError> {
    if mesh.triangles.is_empty() {
        return Ok((Recorder::new(mesh).finish(), SmoothReport::default()));
    }
    let band = match opts.band {
        Band::Mm(mm) => mm,
        Band::PercentOfDiagonal(pct) => {
            let diag = mesh.bounding_box().map_or(0.0, |(lo, hi)| dist(lo, hi));
            diag * pct / 100.0
        }
    };
    let ok = |x: f64| x.is_finite();
    if !(ok(band)
        && band > 0.0
        && ok(opts.lambda)
        && opts.lambda > 0.0
        && opts.lambda <= 1.0
        && ok(opts.mu)
        && ok(opts.snap))
        || !(0.0..0.5).contains(&opts.snap)
        || opts.max_edge_mm.is_some_and(|e| e.is_nan() || e <= 0.0)
        || opts
            .max_displacement_mm
            .is_some_and(|d| !(ok(d) && d >= 0.0))
        || !(ok(opts.min_move_mm) && opts.min_move_mm >= 0.0)
        || opts
            .crease_angle_deg
            .is_some_and(|a| !ok(a) || !(0.0..=180.0).contains(&a))
        || opts.min_zigzag_deg.is_some_and(|a| !ok(a) || a < 0.0)
    {
        return Err(SmoothError::InvalidOptions);
    }
    if let Selection::Stroke { points, radius_mm } = &opts.selection {
        if points.is_empty()
            || points.iter().flatten().any(|c| !ok(*c))
            || !(ok(*radius_mm) && *radius_mm > 0.0)
        {
            return Err(SmoothError::InvalidOptions);
        }
    }
    let dmax = opts
        .max_displacement_mm
        .unwrap_or(f64::INFINITY)
        .min(0.8 * band);
    let max_edge = opts.max_edge_mm.unwrap_or(0.5 * band);
    let spacing = 0.5 * band;
    let deadband = opts.min_move_mm.max(1e-6 * band);
    let mut rec = Recorder::new(mesh);
    let mut report = SmoothReport {
        band_mm: band,
        ..Default::default()
    };
    let mut topo = Topology::build(rec.mesh);
    let chains = extract_chains(rec.mesh, &topo);

    // Area-weighted vertex normals.
    // Boundary edges on sharp edges of the model.
    let mut creases: FastMap<u64, ()> = FastMap::default();
    if let Some(angle) = opts.crease_angle_deg {
        let limit = angle.to_radians().cos();
        for t in 0..rec.mesh.triangles.len() {
            for k in 0..3 {
                let nb = topo.neighbors[t][k];
                if nb == NONE
                    || (nb as usize) < t
                    || rec.mesh.tri_attr[t] == rec.mesh.tri_attr[nb as usize]
                {
                    continue;
                }
                let [a, b, c] = rec.mesh.corners(t);
                let [d, e, f] = rec.mesh.corners(nb as usize);
                if dot(
                    normalize(tri_normal2(a, b, c)),
                    normalize(tri_normal2(d, e, f)),
                ) < limit
                {
                    let tri = rec.mesh.triangles[t];
                    creases.insert(ekey(tri[k], tri[(k + 1) % 3]), ());
                }
            }
        }
    }
    let mut normals = vec![[0.0f64; 3]; rec.mesh.positions.len()];
    for t in 0..rec.mesh.triangles.len() {
        let [a, b, c] = rec.mesh.corners(t);
        let n = tri_normal2(a, b, c);
        for v in rec.mesh.triangles[t] {
            normals[v as usize] = add(normals[v as usize], n);
        }
    }

    // Points along all boundaries. A line may only move part of the way
    // towards another line or another stretch of itself, so that lines never
    // run into each other where regions are narrow.
    let search = 2.5 * dmax;
    let grid_key = |p: V3| {
        [
            (p[0] / search).floor() as i64,
            (p[1] / search).floor() as i64,
            (p[2] / search).floor() as i64,
        ]
    };
    let mut obstacles: FastMap<u64, Vec<(u32, f64, V3)>> = FastMap::default();
    let mut line_lengths: Vec<f64> = Vec::with_capacity(chains.len());
    if search > 0.0 {
        for (ci, chain) in chains.iter().enumerate() {
            let (points, arcs) = line_points(rec.mesh, chain, spacing);
            line_lengths.push(arcs.last().copied().unwrap_or(0.0));
            for (p, arc) in points.iter().zip(&arcs) {
                obstacles
                    .entry(cell_key(grid_key(*p)))
                    .or_default()
                    .push((ci as u32, *arc, *p));
            }
        }
    }
    let room = |ci: usize, closed: bool, arc: f64, p: V3| -> f64 {
        let mut nearest = f64::INFINITY;
        if search <= 0.0 {
            return nearest;
        }
        let c = grid_key(p);
        for x in c[0] - 1..=c[0] + 1 {
            for y in c[1] - 1..=c[1] + 1 {
                for z in c[2] - 1..=c[2] + 1 {
                    let Some(list) = obstacles.get(&cell_key([x, y, z])) else {
                        continue;
                    };
                    for &(other, other_arc, q) in list {
                        let d = dist(p, q);
                        if d >= nearest {
                            continue;
                        }
                        if other as usize == ci {
                            // The same line counts where it comes back
                            // after a detour of at least four times the gap.
                            let mut along = (arc - other_arc).abs();
                            if closed {
                                along = along.min(line_lengths[ci] - along);
                            }
                            if along <= 4.0 * d {
                                continue;
                            }
                        }
                        nearest = d;
                    }
                }
            }
        }
        // The other line is only known at its sample points.
        (nearest - 0.5 * spacing).max(0.0)
    };

    // Smooth every line.
    let mut work: Vec<Work> = Vec::new();
    for (ci, chain) in chains.iter().enumerate() {
        let nm = chain.verts.len();
        let mesh_segs = if chain.closed { nm } else { nm - 1 };
        // Sample points: the mesh vertices of the line, and points in
        // between where its edges are long.
        let mut p0: Vec<V3> = Vec::with_capacity(nm);
        let mut vertex_normals: Vec<V3> = Vec::with_capacity(nm);
        let mut length_before = 0.0;
        let mut on_crease: Vec<bool> = Vec::with_capacity(nm);
        // Mesh edge each sample lies on (its start vertex for the first).
        let mut sample_edge: Vec<usize> = Vec::with_capacity(nm);
        for i in 0..mesh_segs {
            let (va, vb) = (chain.verts[i] as usize, chain.verts[(i + 1) % nm] as usize);
            let (a, b) = (rec.mesh.positions[va], rec.mesh.positions[vb]);
            let (na, nb) = (normalize(normals[va]), normalize(normals[vb]));
            let len = dist(a, b);
            length_before += len;
            let parts = ((len / spacing).ceil() as usize).clamp(1, 4096);
            let crease = creases.contains_key(&ekey(va as u32, vb as u32));
            let crease_before = {
                let j = if i > 0 {
                    Some(i - 1)
                } else if chain.closed {
                    Some(mesh_segs - 1)
                } else {
                    None
                };
                j.is_some_and(|j| {
                    creases.contains_key(&ekey(chain.verts[j], chain.verts[(j + 1) % nm]))
                })
            };
            for k in 0..parts {
                on_crease.push(crease || (k == 0 && crease_before));
                sample_edge.push(i);
                let t = k as f64 / parts as f64;
                p0.push(lerp(a, b, t));
                vertex_normals.push(normalize(lerp(na, nb, t)));
            }
        }
        if !chain.closed {
            let last = chain.verts[nm - 1] as usize;
            p0.push(rec.mesh.positions[last]);
            vertex_normals.push(normalize(normals[last]));
            on_crease.push(true);
            sample_edge.push(mesh_segs);
        }
        let n = p0.len();
        let mut entry = ChainReport {
            lo: chain.lo,
            hi: chain.hi,
            closed: chain.closed,
            vertices: nm,
            length_before_mm: length_before,
            length_smoothed_mm: length_before,
            max_displacement_mm: 0.0,
            area_offset_mm: 0.0,
            strip_triangles: 0,
            lo_area_before: 0.0,
            lo_area_after: 0.0,
            smoothed: false,
        };
        let wanted = opts.pairs.as_ref().is_none_or(|p| {
            p.iter()
                .any(|(a, b)| (*a.min(b), *a.max(b)) == (chain.lo, chain.hi))
        });
        let long_enough = if chain.closed { n >= 4 } else { n >= 3 };
        let mut w = vec![1.0f64; n];
        if let Selection::Stroke { points, radius_mm } = &opts.selection {
            for (i, wi) in w.iter_mut().enumerate() {
                let d = dist_to_path(p0[i], points);
                *wi = (1.0 - (d - radius_mm) / (0.5 * radius_mm)).clamp(0.0, 1.0);
            }
        }
        if let Some(limit) = opts.min_zigzag_deg {
            // Signed turn at every mesh vertex of the line and its position
            // along the line.
            let pos = |i: usize| rec.mesh.positions[chain.verts[i % nm] as usize];
            let mut turn = vec![0.0f64; nm];
            let mut at = vec![0.0f64; nm];
            for i in 0..nm {
                if i > 0 {
                    at[i] = at[i - 1] + dist(pos(i - 1), pos(i));
                }
                if !chain.closed && (i == 0 || i == nm - 1) {
                    continue;
                }
                let (a, b, c) = (pos(i + nm - 1), pos(i), pos(i + 1));
                let (e_in, e_out) = (sub(b, a), sub(c, b));
                let normal = normalize(normals[chain.verts[i] as usize]);
                turn[i] = dot(normal, cross(e_in, e_out)).atan2(dot(e_in, e_out));
            }
            // Zigzag around a vertex: turns close by that cancel each other.
            let window = band.max(4.0 * length_before / mesh_segs as f64);
            let mut zigzag = vec![false; nm];
            for i in 0..nm {
                let (mut total, mut net) = (turn[i].abs(), turn[i]);
                for dir in [1i64, -1] {
                    let mut j = i as i64;
                    let mut walked = 0.0;
                    for _ in 0..nm {
                        let next = j + dir;
                        if !chain.closed && (next < 0 || next >= nm as i64) {
                            break;
                        }
                        let (ju, nu) = (
                            j.rem_euclid(nm as i64) as usize,
                            next.rem_euclid(nm as i64) as usize,
                        );
                        if nu == i {
                            break;
                        }
                        walked += dist(pos(ju), pos(nu));
                        if walked > window {
                            break;
                        }
                        total += turn[nu].abs();
                        net += turn[nu];
                        j = next;
                    }
                }
                zigzag[i] = 0.5 * (total - net.abs()) >= limit.to_radians();
            }
            // Samples on an edge follow the vertices at its ends.
            let mut k = 0;
            for i in 0..mesh_segs {
                let active = zigzag[i] || zigzag[(i + 1) % nm];
                while k < n && sample_edge[k] == i {
                    let on_vertex = k == 0 || sample_edge[k - 1] != i;
                    if !(if on_vertex { zigzag[i] } else { active }) {
                        w[k] = 0.0;
                    }
                    k += 1;
                }
            }
        }
        for (wi, crease) in w.iter_mut().zip(&on_crease) {
            if *crease {
                *wi = 0.0;
            }
        }
        if !chain.closed {
            w[0] = 0.0;
            w[n - 1] = 0.0;
        }
        if !wanted || !long_enough || w.iter().all(|x| *x <= 0.0) {
            report.chains.push(entry);
            continue;
        }
        let iterations = opts.iterations.unwrap_or_else(|| {
            let step = length_before / (n as f64);
            let wanted = (band / step).powi(2) / opts.lambda;
            wanted.clamp(30.0, 400.0) as u32
        });
        let (_, arcs) = line_points(rec.mesh, chain, spacing);
        let limits: Vec<f64> = (0..n)
            .map(|i| dmax.min(0.4 * room(ci, chain.closed, arcs[i], p0[i])))
            .collect();
        let mut pts = smooth_points(
            &p0,
            &vertex_normals,
            &w,
            chain.closed,
            opts,
            iterations,
            &limits,
        );
        // Points that hardly moved stay where they were: the mesh edges
        // there already are the smooth line.
        let mut moved_by: Vec<f64> = (0..n).map(|i| dist(p0[i], pts[i])).collect();
        for i in 0..n {
            let keep = ((moved_by[i] - deadband) / deadband).clamp(0.0, 1.0);
            if keep < 1.0 {
                pts[i] = lerp(p0[i], pts[i], keep);
                moved_by[i] *= keep;
            }
        }
        let moved = moved_by.iter().copied().fold(0.0, f64::max);
        entry.max_displacement_mm = moved;
        if moved <= 1e-9 * (1.0 + band) {
            // Already as smooth as these settings make it.
            report.chains.push(entry);
            continue;
        }
        // Around every point: the largest movement of it and its two
        // neighbours on each side. Colours can change within about twice
        // that (movement plus area balance), and the area balance shifts the
        // line in proportion to it, so parts that stayed put stay put.
        let around: Vec<f64> = (0..n)
            .map(|i| {
                (-2i64..=2)
                    .filter_map(|k| {
                        let j = i as i64 + k;
                        if chain.closed {
                            Some(j.rem_euclid(n as i64) as usize)
                        } else {
                            (j >= 0 && j < n as i64).then_some(j as usize)
                        }
                    })
                    .map(|j| moved_by[j])
                    .fold(0.0, f64::max)
            })
            .collect();
        // (Never by more than the room there is.)
        let ow: Vec<f64> = (0..n)
            .map(|i| {
                if w[i] > 0.0 {
                    around[i].min(limits[i]) / moved
                } else {
                    0.0
                }
            })
            .collect();
        let reach: Vec<f64> = around
            .iter()
            .map(|m| if *m > 0.0 { 2.1 * m + 1e-9 } else { 0.0 })
            .collect();
        // Normals along the line, calmed a little.
        let mut ns = vertex_normals;
        for _ in 0..iterations.min(8) {
            let prev = ns.clone();
            for i in 0..n {
                if !chain.closed && (i == 0 || i == n - 1) {
                    continue;
                }
                ns[i] = normalize(add(
                    add(prev[(i + n - 1) % n], scale(prev[i], 2.0)),
                    prev[(i + 1) % n],
                ));
            }
        }
        // The line moved by at most `moved`, the area balance may shift it
        // by as much again.
        let segs = if chain.closed { n } else { n - 1 };
        let cell = (2.1 * moved).max(length_before / segs as f64);
        let curve = Curve::new(chain, pts, &ns, ow, reach, cell);
        entry.length_smoothed_mm = curve.length();
        entry.smoothed = true;
        work.push(Work {
            curve,
            edges: chain.edges(),
            report: report.chains.len(),
            delta: 0.0,
            delta_limit: moved,
        });
        report.chains.push(entry);
    }

    let mut remaining: Vec<usize> = (0..work.len()).collect();
    let mut deviation_sum = 0.0;
    let mut deviation_count = 0usize;
    while !remaining.is_empty() {
        if report.rounds > 0 {
            topo = Topology::build(rec.mesh);
        }
        report.rounds += 1;
        let nt = rec.mesh.triangles.len();
        // Which line owns which mesh edge, and the triangles on those edges.
        let mut edge_chain: FastMap<u64, u32> = FastMap::default();
        for &c in &remaining {
            for &(a, b) in &work[c].edges {
                edge_chain.insert(ekey(a, b), c as u32);
            }
        }
        let mut seeds: Vec<Vec<u32>> = vec![Vec::new(); work.len()];
        for t in 0..nt {
            let tri = rec.mesh.triangles[t];
            for k in 0..3 {
                if let Some(&c) = edge_chain.get(&ekey(tri[k], tri[(k + 1) % 3])) {
                    seeds[c as usize].push(t as u32);
                }
            }
        }
        // Claim a strip per line; lines whose strips touch wait for the next round.
        let mut claimed = vec![NONE; nt];
        let mut field = Field::new(rec.mesh.positions.len());
        field.mark_lines(&work, &remaining);
        let mut strips: Vec<Vec<u32>> = vec![Vec::new(); work.len()];
        let mut owned: Vec<Vec<u32>> = vec![Vec::new(); work.len()];
        let mut active: Vec<usize> = Vec::new();
        let mut waiting: Vec<usize> = Vec::new();
        for &c in &remaining {
            let cu = c as u32;
            let curve = &work[c].curve;
            let mut cache: FastMap<u32, Hit> = FastMap::default();
            let mut tris: Vec<u32> = Vec::new();
            let mut verts: Vec<u32> = Vec::new();
            let mut conflict = false;
            let mut visited: FastMap<u32, ()> = FastMap::default();
            let mut queue: Vec<u32> = Vec::new();
            for &t in seeds[c].iter().rev() {
                if visited.insert(t, ()).is_none() {
                    queue.push(t);
                }
            }
            while let Some(t) = queue.pop() {
                let tu = t as usize;
                let color = rec.mesh.tri_attr[tu];
                if color != curve.lo && color != curve.hi {
                    continue;
                }
                let tri = rec.mesh.triangles[tu];
                let hits = tri.map(|v| {
                    *cache
                        .entry(v)
                        .or_insert_with(|| curve.query(rec.mesh.positions[v as usize]))
                });
                let admit = hits.iter().all(|h| !h.beyond)
                    && hits.iter().any(|h| h.d <= h.reach)
                    && hits.iter().any(|h| h.omega > 0.0);
                if !admit {
                    continue;
                }
                if claimed[tu] != NONE
                    || tri
                        .iter()
                        .any(|v| field.owner[*v as usize] != NONE && field.owner[*v as usize] != cu)
                {
                    conflict = true;
                    break;
                }
                claimed[tu] = cu;
                tris.push(t);
                let side = if color == curve.lo { 1 } else { -1 };
                for (v, h) in tri.iter().zip(&hits) {
                    let v = *v as usize;
                    if field.owner[v] == NONE {
                        field.set(v, cu, h);
                        verts.push(v as u32);
                    }
                    field.see_side(v, cu, side);
                }
                for k in 0..3 {
                    let nb = topo.neighbors[tu][k];
                    if nb == NONE || visited.contains_key(&nb) {
                        continue;
                    }
                    if rec.mesh.tri_attr[nb as usize] != color
                        && edge_chain.get(&ekey(tri[k], tri[(k + 1) % 3])) != Some(&cu)
                    {
                        continue;
                    }
                    visited.insert(nb, ());
                    queue.push(nb);
                }
            }
            if conflict {
                for t in tris {
                    claimed[t as usize] = NONE;
                }
                for v in verts {
                    field.owner[v as usize] = NONE;
                    field.side[v as usize] = 0;
                }
                waiting.push(c);
            } else if tris.is_empty() {
                report.chains[work[c].report].smoothed = false;
            } else {
                strips[c] = tris;
                owned[c] = verts;
                active.push(c);
            }
        }

        // Triangles and vertices that a pass appended join the strip of
        // their parent.
        let adopt =
            |rec: &Recorder, parents: &[u32], claimed: &mut Vec<u32>, strips: &mut [Vec<u32>]| {
                let first = claimed.len();
                for (i, &p) in parents.iter().enumerate() {
                    let c = claimed[p as usize];
                    claimed.push(c);
                    if c != NONE {
                        strips[c as usize].push((first + i) as u32);
                    }
                }
                debug_assert_eq!(claimed.len(), rec.mesh.triangles.len());
            };
        let take_in = |rec: &Recorder,
                       field: &mut Field,
                       work: &[Work],
                       strips: &[Vec<u32>],
                       owned: &mut [Vec<u32>],
                       active: &[usize],
                       from: usize| {
            for &c in active {
                let (cu, lo) = (c as u32, work[c].curve.lo);
                for &t in &strips[c] {
                    let side = if rec.mesh.tri_attr[t as usize] == lo {
                        1
                    } else {
                        -1
                    };
                    for v in rec.mesh.triangles[t as usize] {
                        let v = v as usize;
                        if v < from {
                            continue;
                        }
                        if field.owner[v] == NONE {
                            let h = work[c].curve.query(rec.mesh.positions[v]);
                            field.set(v, cu, &h);
                            owned[c].push(v as u32);
                        }
                        field.see_side(v, cu, side);
                    }
                }
            }
        };

        // Refine the triangles the smoothed lines can run through.
        if max_edge.is_finite() {
            for _ in 0..24 {
                let from = rec.mesh.positions.len();
                let mut candidates: Vec<u32> = Vec::new();
                for &c in &active {
                    for &t in &strips[c] {
                        let tri = rec.mesh.triangles[t as usize];
                        let p = tri.map(|v| rec.mesh.positions[v as usize]);
                        let longest = dist2(p[0], p[1])
                            .max(dist2(p[1], p[2]))
                            .max(dist2(p[2], p[0]))
                            .sqrt();
                        // Only where the smoothed line (give or take the
                        // area shift) passes through the triangle.
                        let values = tri.map(|v| field.decided(v as usize));
                        let margin = tri
                            .iter()
                            .map(|v| 0.5 * field.reach[*v as usize])
                            .fold(0.0, f64::max);
                        let low = values.iter().copied().fold(f64::INFINITY, f64::min);
                        let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                        if longest > max_edge && low <= margin && high >= -margin {
                            candidates.push(t);
                        }
                    }
                }
                let Some((plan, parents)) = refine_pass(&mut rec, max_edge, &candidates) else {
                    break;
                };
                adopt(&rec, &parents, &mut claimed, &mut strips);
                for &c in &remaining {
                    plan.update_edges(&mut work[c].edges);
                }
                field.grow(rec.mesh.positions.len());
                field.mark_lines(&work, &remaining);
                take_in(&rec, &mut field, &work, &strips, &mut owned, &active, from);
            }
        }

        // Area balance: shift each line so that its colours keep their area.
        // Cuts that would fall next to a vertex are moved into it first
        // (`snap`), so the balance already counts with the final cut.
        let mut pinned = vec![false; rec.mesh.positions.len()];
        for &c in &active {
            let lo = work[c].curve.lo;
            for &v in &owned[c] {
                field.value[v as usize] = field.decided(v as usize);
            }
            let tris = &strips[c];
            let mut data: Vec<(f64, [u32; 3], bool)> = Vec::with_capacity(tris.len());
            let mut lo_before = 0.0;
            let mut total = 0.0;
            for &t in tris {
                let [p, q, r] = rec.mesh.corners(t as usize);
                let area = tri_area(p, q, r);
                let is_lo = rec.mesh.tri_attr[t as usize] == lo;
                total += area;
                if is_lo {
                    lo_before += area;
                }
                data.push((area, rec.mesh.triangles[t as usize], is_lo));
            }
            let mut delta = 0.0;
            // Pieces that will keep their colour although the line passes
            // them (the recolouring only follows what the old line reaches).
            // They must not take part in the area balance.
            let mut frozen = vec![false; data.len()];
            let old_edges: FastMap<u64, ()> = work[c]
                .edges
                .iter()
                .map(|&(a, b)| (ekey(a, b), ()))
                .collect();
            for _ in 0..10 {
                let value = |v: u32, delta: f64| -> f64 {
                    let s = field.value[v as usize] + delta * field.omega[v as usize];
                    if pinned[v as usize] || s.abs() < 1e-9 {
                        0.0
                    } else {
                        s
                    }
                };
                let f = |delta: f64| -> f64 {
                    data.iter()
                        .zip(&frozen)
                        .map(|((a, tri, is_lo), frozen)| {
                            if *frozen {
                                if *is_lo {
                                    *a
                                } else {
                                    0.0
                                }
                            } else {
                                positive_area(*a, tri.map(|v| value(v, delta)), *is_lo)
                            }
                        })
                        .sum::<f64>()
                        - lo_before
                };
                delta = 0.0;
                if opts.preserve_area {
                    let tol = 1e-12 * total;
                    let f0 = f(0.0);
                    if f0.abs() > tol {
                        let limit = work[c].delta_limit;
                        let (mut a, mut b) = if f0 > 0.0 {
                            (-limit, 0.0)
                        } else {
                            (0.0, limit)
                        };
                        if f0 > 0.0 && f(a) > 0.0 {
                            delta = a;
                        } else if f0 < 0.0 && f(b) < 0.0 {
                            delta = b;
                        } else {
                            for _ in 0..60 {
                                let m = 0.5 * (a + b);
                                if f(m) > 0.0 {
                                    b = m;
                                } else {
                                    a = m;
                                }
                            }
                            // Where the line leaves a whole triangle the area
                            // jumps; take the side that is closer to the
                            // balance instead of whichever the midpoint hits.
                            delta = [a, 0.5 * (a + b), b]
                                .into_iter()
                                .min_by(|x, y| f(*x).abs().total_cmp(&f(*y).abs()))
                                .unwrap_or(0.0);
                        }
                    }
                }
                let mut pins: Vec<(u32, f64)> = Vec::new();
                for (_, tri, _) in &data {
                    for k in 0..3 {
                        let (a, b) = (tri[k], tri[(k + 1) % 3]);
                        let (sa, sb) = (value(a, delta), value(b, delta));
                        if (sa > 0.0 && sb < 0.0) || (sa < 0.0 && sb > 0.0) {
                            let t = sa / (sa - sb);
                            if t < opts.snap {
                                pins.push((a, sa));
                            } else if t > 1.0 - opts.snap {
                                pins.push((b, sb));
                            }
                        }
                    }
                }
                let unreached = unreached_wants(&data, &old_edges, |v| value(v, delta));
                let changed = unreached != frozen;
                frozen = unreached;
                if pins.is_empty() && !changed {
                    break;
                }
                for (v, s) in pins {
                    if !pinned[v as usize] {
                        pinned[v as usize] = true;
                        report.snapped_vertices += 1;
                        report.max_deviation_mm = report.max_deviation_mm.max(s.abs());
                        deviation_sum += s.abs();
                        deviation_count += 1;
                    }
                }
            }
            work[c].delta = delta;
            let entry = &mut report.chains[work[c].report];
            entry.area_offset_mm = delta;
            entry.lo_area_before = lo_before;
        }
        // Final field values; tiny values count as "on the line".
        let mut before_snap: Vec<(u32, f64)> = Vec::new();
        for &c in &active {
            for &v in &owned[c] {
                let v = v as usize;
                let s = field.value[v] + work[c].delta * field.omega[v];
                field.value[v] = if pinned[v] || s.abs() < 1e-9 { 0.0 } else { s };
                if field.value[v] != 0.0 {
                    before_snap.push((v as u32, field.value[v]));
                }
            }
        }

        // Cut along the smoothed lines.
        let from = rec.mesh.positions.len();
        let first_new = rec.mesh.triangles.len();
        let (plan, new_vertices) = cut_zero_level(
            &mut rec,
            &mut field.value,
            &mut claimed,
            opts.snap,
            |_, _, _, sa, sb| sa / (sa - sb),
        );
        for (t, &c) in claimed.iter().enumerate().skip(first_new) {
            if c != NONE {
                strips[c as usize].push(t as u32);
            }
        }
        for (v, s) in before_snap {
            if field.value[v as usize] == 0.0 {
                report.snapped_vertices += 1;
                report.max_deviation_mm = report.max_deviation_mm.max(s.abs());
                deviation_sum += s.abs();
                deviation_count += 1;
            }
        }
        field.grow(rec.mesh.positions.len());
        for &c in &active {
            for &t in &strips[c] {
                for v in rec.mesh.triangles[t as usize] {
                    if v as usize >= from {
                        field.owner[v as usize] = c as u32;
                    }
                }
            }
        }
        for &v in &new_vertices {
            let c = field.owner[v as usize];
            if c == NONE {
                continue;
            }
            let h = work[c as usize].curve.query(rec.mesh.positions[v as usize]);
            let dev = (h.s + work[c as usize].delta * h.omega).abs();
            report.max_deviation_mm = report.max_deviation_mm.max(dev);
            deviation_sum += dev;
            deviation_count += 1;
        }
        report.cut_vertices += new_vertices.len();
        for &c in &remaining {
            plan.update_edges(&mut work[c].edges);
        }

        // Recolour: only pieces between the old and the new line.
        for &c in &active {
            let (lo, hi) = (work[c].curve.lo, work[c].curve.hi);
            let old_edges: FastMap<u64, ()> = work[c]
                .edges
                .iter()
                .map(|&(a, b)| (ekey(a, b), ()))
                .collect();
            // Pieces that want the other colour, with their neighbourhood.
            let mut wants: FastMap<u32, u32> = FastMap::default();
            let mut by_edge: FastMap<u64, [u32; 2]> = FastMap::default();
            let mut stack: Vec<u32> = Vec::new();
            let mut reached: FastMap<u32, ()> = FastMap::default();
            for &t in &strips[c] {
                let tri = rec.mesh.triangles[t as usize];
                let s = tri.map(|v| field.value[v as usize]);
                let target = if s.iter().any(|x| *x > 0.0) {
                    lo
                } else if s.iter().any(|x| *x < 0.0) {
                    hi
                } else {
                    continue;
                };
                if target == rec.mesh.tri_attr[t as usize] {
                    continue;
                }
                wants.insert(t, target);
                let mut seed = false;
                for k in 0..3 {
                    let key = ekey(tri[k], tri[(k + 1) % 3]);
                    seed |= old_edges.contains_key(&key);
                    let slot = by_edge.entry(key).or_insert([NONE; 2]);
                    if slot[0] == NONE {
                        slot[0] = t;
                    } else if slot[1] == NONE {
                        slot[1] = t;
                    }
                }
                if seed {
                    reached.insert(t, ());
                    stack.push(t);
                }
            }
            while let Some(t) = stack.pop() {
                let tri = rec.mesh.triangles[t as usize];
                for k in 0..3 {
                    if let Some(pair) = by_edge.get(&ekey(tri[k], tri[(k + 1) % 3])) {
                        for &nb in pair {
                            if nb != NONE && nb != t && reached.insert(nb, ()).is_none() {
                                stack.push(nb);
                            }
                        }
                    }
                }
            }
            let mut lo_after = 0.0;
            for &t in &strips[c] {
                if let Some(&target) = wants.get(&t) {
                    if reached.contains_key(&t) {
                        rec.set_attr(t as usize, target);
                    } else {
                        report.guarded_triangles += 1;
                    }
                }
                if rec.mesh.tri_attr[t as usize] == lo {
                    let [p, q, r] = rec.mesh.corners(t as usize);
                    lo_after += tri_area(p, q, r);
                }
            }
            let entry = &mut report.chains[work[c].report];
            entry.lo_area_after = lo_after;
            entry.strip_triangles = strips[c].len();
        }
        remaining = waiting;
    }
    if deviation_count > 0 {
        report.mean_deviation_mm = deviation_sum / deviation_count as f64;
    }
    Ok((rec.finish(), report))
}
