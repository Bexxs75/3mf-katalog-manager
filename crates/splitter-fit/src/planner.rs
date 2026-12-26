//! Fit-to-printer cut planning.
//!
//! Algorithm (deterministic, see README for details):
//! 1. Weld the mesh; build candidate global orientations (fixed: identity + Z-rotation onto the
//!    principal XY axis; free: identity + principal-axis frames).
//! 2. For each orientation run the recursive planner: a part that fits is a leaf; otherwise
//!    every candidate direction gets a section profile (area at regular offsets, exact
//!    extents of both halves). Each offset is scored by the estimated number of parts of both
//!    halves (lower bound from the bed capacity), the normalised section area (narrow
//!    waists first) and a small balance term. The best offsets are checked for thin section
//!    regions (thickness < minimum wall) which are penalised. The winning plane is cut with
//!    the [`Slicer`], halves are split into connected components and queued.
//! 3. Plans of all orientations are scored (weighted parts / cut area / thin cuts / height) and
//!    the best is returned with planes, tree, parts, placements and numbered cut faces in the
//!    model's original coordinates.

use crate::fit::{fit_part, fit_points, BedRotation, NoFit, Placement};
use crate::geom::{
    apply, basis, cross, dot, mul, norm, normalize, rot_z, rotation_between, scale, sub, sym_eigen,
    transpose, Mat3, Plane, IDENTITY, V3,
};
use crate::mesh_ops::{components, rotated, triangle_area, volume_centroid, weld_exact};
use crate::printer::{PrinterSpec, SpecError};
use crate::profile::profile;
use crate::section;
use crate::slicer::{CutError, Slicer};
use serde::{Deserialize, Serialize};
use splitter_mesh::Mesh;
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum OrientationMode {
    /// Every part is printed with the model's +Z up; the model may only turn about Z.
    Fixed,
    /// The model may be turned before cutting and every part may be laid on any side
    /// (preferably on a cut face).
    #[default]
    Free,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum CutMode {
    /// Planes perpendicular to the (oriented) model axes.
    #[default]
    AxisAligned,
    /// Additionally principal axes and diagonals (free orientation) or any vertical plane
    /// direction in 15 degree steps (fixed orientation).
    Arbitrary,
}

/// Weights of the plan score; larger = more important.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Weights {
    /// Per part.
    pub parts: f64,
    /// Per cut area, normalised by the largest bounding-box face of the model.
    pub cut_area: f64,
    /// Per cut through a section region thinner than `min_wall_mm`.
    pub thin: f64,
    /// Mean part height relative to the build height.
    pub height: f64,
    /// Preference for cuts near the middle of a part (tie breaker).
    pub balance: f64,
    /// Bonus (in units of build height) for printing a part on one of its cut faces.
    pub cut_face_down: f64,
    /// Per part that only fits tilted or standing on a small face (free orientation), in
    /// units of parts: a plan with flat parts wins unless it needs this many more parts each.
    pub tilted: f64,
}

impl Default for Weights {
    fn default() -> Self {
        Self {
            parts: 1.0,
            cut_area: 0.3,
            thin: 3.0,
            height: 0.05,
            balance: 0.01,
            cut_face_down: 0.25,
            tilted: 2.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FitOptions {
    pub orientation: OrientationMode,
    pub cut_mode: CutMode,
    pub bed_rotation: BedRotation,
    /// Section regions thinner than this count as thin features, mm.
    pub min_wall_mm: f64,
    /// No cut closer than this to a part's end along the cut direction, mm.
    pub min_part_mm: f64,
    /// Stop cutting when this many parts exist (remaining parts are reported as not fitting).
    pub max_parts: usize,
    /// Maximum section samples per direction (about one per mm below that).
    pub samples: usize,
    /// Try other global orientations (see [`OrientationMode`]).
    pub search_orientation: bool,
    pub weights: Weights,
    /// Gap between two parts on a build plate, mm; never less than
    /// [`crate::arrange::MIN_PART_GAP_MM`]. Used by [`crate::arrange::arrange`].
    pub part_gap_mm: f64,
}

impl Default for FitOptions {
    fn default() -> Self {
        Self {
            orientation: OrientationMode::Free,
            cut_mode: CutMode::AxisAligned,
            bed_rotation: BedRotation::Free,
            min_wall_mm: 2.0,
            min_part_mm: 10.0,
            max_parts: 64,
            samples: 160,
            search_orientation: true,
            weights: Weights::default(),
            part_gap_mm: crate::arrange::DEFAULT_PART_GAP_MM,
        }
    }
}

/// Side of a cut: `A` = behind the plane normal (negative), `B` = in front (positive).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Hash, PartialOrd, Ord)]
pub enum Side {
    A,
    B,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedCut {
    /// Execution order, 0-based; display number is `index + 1`.
    pub index: usize,
    /// Tree node that is cut.
    pub node: usize,
    /// In the model's original coordinates.
    pub plane: Plane,
    pub area_mm2: f64,
    /// Thinnest section region (estimate), mm; `None` if the section could not be analysed.
    pub min_thickness_mm: Option<f64>,
    /// Section regions thinner than the minimum wall.
    pub thin_regions: usize,
    /// Numbers of the cut faces this cut created.
    pub faces: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanNode {
    pub id: usize,
    pub parent: Option<usize>,
    /// Side of the parent's cut this node lies on.
    pub side: Option<Side>,
    /// Cut applied to this node (index into `cuts`), `None` for leaves.
    pub cut: Option<usize>,
    pub children: Vec<usize>,
    /// Leaf: index into `parts`.
    pub part: Option<usize>,
    /// Volume centroid and volume, original coordinates; used to match the connected
    /// components of a cut to child nodes when the plan is executed.
    pub centroid: V3,
    pub volume: f64,
}

/// One label on one part: where to emboss/print `label` on a cut face.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceLabel {
    pub face: u32,
    pub side: Side,
    /// "A12" / "B12".
    pub label: String,
    pub part: usize,
    pub area_mm2: f64,
    /// Point on the face farthest from its boundary (among triangle centroids).
    pub anchor: V3,
    /// Outward normal of the face on this part.
    pub normal: V3,
    /// Reading direction and up direction of the text, seen from outside the part.
    pub text_right: V3,
    pub text_up: V3,
    /// Distance from the anchor to the face boundary, mm.
    pub clearance_mm: f64,
    /// Suggested text height (0.6 x clearance, at most 12 mm).
    pub text_height_mm: f64,
}

/// A numbered cut face: the pair of matching surfaces `A{n}` and `B{n}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutFace {
    pub number: u32,
    pub cut: usize,
    pub area_mm2: f64,
    pub centroid: V3,
    /// Plane normal (= outward normal on side A).
    pub normal: V3,
    /// Labels on the final parts (a face split by later cuts has several fragments per side).
    pub labels: Vec<FaceLabel>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlannedPart {
    pub index: usize,
    pub node: usize,
    pub volume_mm3: f64,
    pub triangle_count: usize,
    pub fits: bool,
    /// How to put the part (in original coordinates) on the bed; `None` if it does not fit.
    pub placement: Option<Placement>,
    /// Labels on this part (indices into `CutFace::labels` are not needed: label text + face).
    pub faces: Vec<(u32, Side)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum PlanWarning {
    ThinCut { cut: usize, thickness_mm: f64 },
    PartLimitReached { max_parts: usize },
    NoFit { part: usize, overshoot_mm: f64 },
    CutFailed { node: usize, error: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CutPlan {
    pub printer: String,
    /// Rotation applied to the model before planning (informational; all geometry in the plan
    /// is in original coordinates).
    pub orientation: Mat3,
    pub cuts: Vec<PlannedCut>,
    pub nodes: Vec<PlanNode>,
    pub parts: Vec<PlannedPart>,
    pub faces: Vec<CutFace>,
    pub part_count: usize,
    pub total_cut_area_mm2: f64,
    pub all_fit: bool,
    pub score: f64,
    pub warnings: Vec<PlanWarning>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PlanError {
    Printer(SpecError),
    EmptyMesh,
}

impl std::fmt::Display for PlanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanError::Printer(e) => write!(f, "printer: {e}"),
            PlanError::EmptyMesh => f.write_str("mesh is empty"),
        }
    }
}
impl std::error::Error for PlanError {}

/// Attribute the planner gives fresh caps until they are numbered.
const TMP_CAP: u32 = u32::MAX;

fn face_attr(number: u32, side: Side) -> u32 {
    2 * number + if side == Side::B { 1 } else { 0 }
}
fn attr_face(attr: u32) -> Option<(u32, Side)> {
    if (2..TMP_CAP).contains(&attr) {
        Some((attr / 2, if attr % 2 == 1 { Side::B } else { Side::A }))
    } else {
        None
    }
}

/// `max_depth(w)` table: largest footprint depth that fits next to width `w`, any allowed angle.
#[derive(Clone)]
struct Capacity {
    step: f64,
    dmax: Vec<f64>,
    height: f64,
}

impl Capacity {
    fn new(spec: &PrinterSpec, rot: BedRotation) -> Self {
        let (ux, uy) = spec.usable_extent();
        let wmax = (ux * ux + uy * uy).sqrt().max(1e-3);
        let step = (wmax / 600.0).max(0.5);
        let fits = |w: f64, d: f64| -> bool {
            let try_ab = |a: f64, b: f64| spec.place(a, b).is_some() || spec.place(b, a).is_some();
            match rot {
                BedRotation::AxisOnly => try_ab(w, d),
                BedRotation::Free => (0..=30).any(|k| {
                    let t = (k as f64 * 3.0).to_radians();
                    let (s, c) = t.sin_cos();
                    try_ab(w * c + d * s, w * s + d * c)
                }),
            }
        };
        let n = (wmax / step).ceil() as usize + 1;
        let mut dmax = vec![0.0; n];
        let mut prev_hi = wmax;
        for (i, slot) in dmax.iter_mut().enumerate() {
            let w = i as f64 * step;
            if !fits(w, 0.0) {
                break;
            }
            let (mut lo, mut hi) = (0.0, prev_hi);
            for _ in 0..24 {
                let mid = 0.5 * (lo + hi);
                if fits(w, mid) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            *slot = lo;
            prev_hi = lo.max(1e-9) * 1.0001 + step;
        }
        Self {
            step,
            dmax,
            height: spec.height,
        }
    }

    /// Conservative max depth for width `w`.
    fn depth_for(&self, w: f64) -> f64 {
        let i = (w / self.step - 1e-9).ceil().max(0.0) as usize;
        self.dmax.get(i).copied().unwrap_or(0.0)
    }

    fn xy_pieces(&self, a: f64, b: f64) -> f64 {
        let mut best = f64::INFINITY;
        for k1 in 1..=64u32 {
            if k1 as f64 >= best {
                break;
            }
            let dm = self.depth_for(a / k1 as f64);
            if dm <= 1e-9 {
                continue;
            }
            let k2 = (b / dm - 1e-9).ceil().max(1.0);
            best = best.min(k1 as f64 * k2);
        }
        if best.is_finite() {
            best
        } else {
            4096.0
        }
    }

    fn pieces(&self, ext: [f64; 3], z_axis: Option<usize>) -> f64 {
        let h_pieces = |h: f64| (h / self.height - 1e-9).ceil().max(1.0);
        let others = |k: usize| {
            let o: Vec<f64> = (0..3).filter(|&j| j != k).map(|j| ext[j]).collect();
            (o[0], o[1])
        };
        match z_axis {
            Some(z) => {
                let (a, b) = others(z);
                h_pieces(ext[z]) * self.xy_pieces(a, b)
            }
            None => (0..3)
                .map(|k| {
                    let (a, b) = others(k);
                    h_pieces(ext[k]) * self.xy_pieces(a, b)
                })
                .fold(f64::INFINITY, f64::min),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Frame {
    axes: [V3; 3],
    /// Which axis is world Z (fixed orientation).
    z_axis: Option<usize>,
}

struct Candidate {
    frame: usize,
    sample: usize,
    plane: Plane,
    area: f64,
    score: f64,
    min_thickness: Option<f64>,
    thin: usize,
}

struct WorkNode {
    mesh: Mesh,
    parent: Option<usize>,
    side: Option<Side>,
    cut: Option<usize>,
    children: Vec<usize>,
    part: Option<usize>,
}

struct Raw {
    cuts: Vec<PlannedCut>,
    nodes: Vec<WorkNode>,
    parts: Vec<(usize, Option<Placement>, f64)>,
    faces: Vec<(u32, usize, f64, V3, V3)>,
    warnings: Vec<PlanWarning>,
}

/// Outward unit normals of the cut faces on a part, largest face first.
fn cut_normals(mesh: &Mesh) -> Vec<V3> {
    let mut faces: HashMap<u32, (f64, V3)> = HashMap::new();
    for t in 0..mesh.triangles.len() {
        let a = mesh.attr(t);
        if attr_face(a).is_some() {
            let [p, q, r] = mesh.corners(t);
            let n = cross(sub(q, p), sub(r, p));
            let e = faces.entry(a).or_insert((0.0, [0.0; 3]));
            e.0 += 0.5 * norm(n);
            e.1 = crate::geom::add(e.1, n);
        }
    }
    let mut fl: Vec<(u32, f64, V3)> = faces.into_iter().map(|(k, (a, n))| (k, a, n)).collect();
    fl.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
    fl.into_iter()
        .map(|(_, _, n)| normalize(n))
        .filter(|n| norm(*n) > 0.5)
        .collect()
}

struct Planner<'a, S: Slicer> {
    spec: &'a PrinterSpec,
    opts: &'a FitOptions,
    /// Plans upright (fixed orientation) but lays every part flat afterwards when it can:
    /// the free-orientation variant for a model turned onto one of its large faces.
    lay_free: bool,
    slicer: &'a S,
    cap: Capacity,
    ref_area: f64,
}

fn z_up() -> V3 {
    [0.0, 0.0, 1.0]
}

fn world_frames(fixed: bool) -> Vec<Frame> {
    let e = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    (0..3)
        .map(|k| Frame {
            axes: [e[k], e[(k + 1) % 3], e[(k + 2) % 3]],
            z_axis: if fixed { Some((2 + 3 - k) % 3) } else { None },
        })
        .collect()
}

fn frame_for(d: V3) -> Frame {
    let (u, v) = basis(d);
    Frame {
        axes: [d, u, v],
        z_axis: None,
    }
}

fn horizontal_frame(angle_deg: f64) -> Frame {
    let a = angle_deg.to_radians();
    let d = [a.cos(), a.sin(), 0.0];
    let y = cross(z_up(), d);
    Frame {
        axes: [d, y, z_up()],
        z_axis: Some(2),
    }
}

fn principal_axes(points: &[V3]) -> [V3; 3] {
    let n = points.len().max(1) as f64;
    let c = scale(
        points.iter().fold([0.0; 3], |s, &p| crate::geom::add(s, p)),
        1.0 / n,
    );
    let mut m = [[0.0; 3]; 3];
    for &p in points {
        let d = sub(p, c);
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += d[i] * d[j];
            }
        }
    }
    sym_eigen(m).1
}

fn bbox_ext(m: &Mesh) -> [f64; 3] {
    match m.bounding_box() {
        Some((lo, hi)) => [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]],
        None => [0.0; 3],
    }
}

impl<'a, S: Slicer> Planner<'a, S> {
    fn frames(&self, mesh: &Mesh) -> Vec<Frame> {
        let fixed = self.opts.orientation == OrientationMode::Fixed;
        let mut f = world_frames(fixed);
        if self.opts.cut_mode == CutMode::Arbitrary {
            if fixed {
                for k in 1..12 {
                    if k != 6 {
                        f.push(horizontal_frame(k as f64 * 15.0));
                    }
                }
                let xy: Vec<V3> = mesh.positions.iter().map(|p| [p[0], p[1], 0.0]).collect();
                let pa = principal_axes(&xy);
                let d = normalize([pa[0][0], pa[0][1], 0.0]);
                if norm(d) > 0.5 {
                    f.push(horizontal_frame(d[1].atan2(d[0]).to_degrees()));
                }
            } else {
                let pa = principal_axes(&mesh.positions);
                for d in pa {
                    f.push(frame_for(d));
                }
                let s = std::f64::consts::FRAC_1_SQRT_2;
                let t = 1.0 / 3f64.sqrt();
                for d in [
                    [s, s, 0.0],
                    [s, -s, 0.0],
                    [s, 0.0, s],
                    [s, 0.0, -s],
                    [0.0, s, s],
                    [0.0, s, -s],
                    [t, t, t],
                    [t, t, -t],
                    [t, -t, t],
                    [-t, t, t],
                ] {
                    f.push(frame_for(d));
                }
            }
        }
        // Drop near-duplicate directions (first wins).
        let mut out: Vec<Frame> = Vec::new();
        for fr in f {
            if !out
                .iter()
                .any(|o| dot(o.axes[0], fr.axes[0]).abs() > 0.9995)
            {
                out.push(fr);
            }
        }
        out
    }

    /// Lays a part on the bed. Upright planning (fixed orientation) decides with model +Z up;
    /// with `lay_free` the part is then laid flat if it can be (see [`fit_part`]), otherwise it
    /// keeps +Z up. Free orientation lays the part flat on its best resting face and tilts it
    /// only when no flat way fits.
    fn fit(&self, mesh: &Mesh) -> Result<Placement, NoFit> {
        let ups = self.ups(mesh);
        let rot = self.opts.bed_rotation;
        let bonus = self.opts.weights.cut_face_down;
        if self.opts.orientation == OrientationMode::Fixed {
            let upright = fit_points(&mesh.positions, self.spec, &ups, rot)?;
            if !self.lay_free {
                return Ok(upright);
            }
            let cuts = cut_normals(mesh);
            return Ok(fit_part(mesh, self.spec, &cuts, bonus, &ups, rot).unwrap_or(upright));
        }
        let cuts = cut_normals(mesh);
        fit_part(mesh, self.spec, &cuts, bonus, &ups, rot)
    }

    fn ups(&self, mesh: &Mesh) -> Vec<(V3, f64)> {
        if self.opts.orientation == OrientationMode::Fixed {
            return vec![(z_up(), 0.0)];
        }
        // Cut faces (largest first) laid down, then the six axis directions.
        let bonus = self.opts.weights.cut_face_down;
        let mut ups: Vec<(V3, f64)> = cut_normals(mesh)
            .into_iter()
            .map(|n| (scale(n, -1.0), bonus))
            .collect();
        for a in [
            [0.0, 0.0, 1.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
            [-1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, -1.0, 0.0],
        ] {
            ups.push((a, 0.0));
        }
        let mut out: Vec<(V3, f64)> = Vec::new();
        for u in ups {
            if !out.iter().any(|o| dot(o.0, u.0) > 0.9999) {
                out.push(u);
            }
        }
        out
    }

    fn thin_check(&self, mesh: &Mesh, plane: &Plane) -> (Option<f64>, usize) {
        match section::loops(mesh, plane) {
            Ok(l) => {
                let regs = section::regions(plane, &l);
                let min_t = regs
                    .iter()
                    .map(|r| r.thickness)
                    .fold(f64::INFINITY, f64::min);
                let thin = regs
                    .iter()
                    .filter(|r| {
                        r.thickness < self.opts.min_wall_mm
                            || r.area < self.opts.min_wall_mm * self.opts.min_wall_mm
                    })
                    .count();
                (min_t.is_finite().then_some(min_t), thin)
            }
            Err(_) => (None, 0),
        }
    }

    /// Ranked cut candidates for a part that does not fit.
    fn candidates(&self, mesh: &Mesh) -> Vec<Candidate> {
        let w = &self.opts.weights;
        let frames = self.frames(mesh);
        let mut cands: Vec<Candidate> = Vec::new();
        for (fi, fr) in frames.iter().enumerate() {
            let c0: Vec<f64> = mesh.positions.iter().map(|&p| dot(p, fr.axes[0])).collect();
            let lo = c0.iter().copied().fold(f64::INFINITY, f64::min);
            let hi = c0.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let len = hi - lo;
            if len <= 1e-6 {
                continue;
            }
            let n = (len.ceil() as usize).clamp(16, self.opts.samples.max(16));
            let prof = profile(mesh, fr.axes, n);
            let minp = self.opts.min_part_mm.min(len / 4.0);
            let mid = 0.5 * (lo + hi);
            for i in 0..prof.offsets.len() {
                let t = prof.offsets[i];
                if t - lo < minp || hi - t < minp || prof.area[i] <= 0.0 {
                    continue;
                }
                let ext =
                    |e: &[[f64; 2]; 3]| [e[0][1] - e[0][0], e[1][1] - e[1][0], e[2][1] - e[2][0]];
                let est = self.cap.pieces(ext(&prof.below[i]), fr.z_axis)
                    + self.cap.pieces(ext(&prof.above[i]), fr.z_axis);
                let score = w.parts * est
                    + w.cut_area * prof.area[i] / self.ref_area
                    + w.balance * (t - mid).abs() / len;
                cands.push(Candidate {
                    frame: fi,
                    sample: i,
                    plane: Plane::new(scale(fr.axes[0], t), fr.axes[0]),
                    area: prof.area[i],
                    score,
                    min_thickness: None,
                    thin: 0,
                });
            }
        }
        cands.sort_by(|a, b| {
            a.score
                .total_cmp(&b.score)
                .then(a.frame.cmp(&b.frame))
                .then(a.sample.cmp(&b.sample))
        });
        // Thin-feature check on a diverse top set.
        let mut top: Vec<Candidate> = Vec::new();
        for c in cands {
            if top.len() >= 8 {
                break;
            }
            if top
                .iter()
                .any(|t| t.frame == c.frame && t.sample.abs_diff(c.sample) <= 2)
            {
                continue;
            }
            top.push(c);
        }
        for c in &mut top {
            let (mt, thin) = self.thin_check(mesh, &c.plane);
            c.min_thickness = mt;
            c.thin = thin;
            c.score += w.thin * thin as f64;
        }
        top.sort_by(|a, b| {
            a.score
                .total_cmp(&b.score)
                .then(a.frame.cmp(&b.frame))
                .then(a.sample.cmp(&b.sample))
        });
        top
    }

    fn run(&self, mesh: Mesh) -> Raw {
        let mut raw = Raw {
            cuts: Vec::new(),
            nodes: Vec::new(),
            parts: Vec::new(),
            faces: Vec::new(),
            warnings: Vec::new(),
        };
        raw.nodes.push(WorkNode {
            mesh,
            parent: None,
            side: None,
            cut: None,
            children: Vec::new(),
            part: None,
        });
        let mut queue: VecDeque<usize> = VecDeque::from([0]);
        let mut limit_warned = false;
        while let Some(id) = queue.pop_front() {
            let overshoot = match self.fit(&raw.nodes[id].mesh) {
                Ok(pl) => {
                    raw.nodes[id].part = Some(raw.parts.len());
                    raw.parts.push((id, Some(pl), 0.0));
                    continue;
                }
                Err(nf) => nf.overshoot,
            };
            let leaf_nofit = |raw: &mut Raw| {
                raw.nodes[id].part = Some(raw.parts.len());
                raw.parts.push((id, None, overshoot));
            };
            if raw.parts.len() + queue.len() + 2 > self.opts.max_parts {
                if !limit_warned {
                    raw.warnings.push(PlanWarning::PartLimitReached {
                        max_parts: self.opts.max_parts,
                    });
                    limit_warned = true;
                }
                leaf_nofit(&mut raw);
                continue;
            }
            let cands = self.candidates(&raw.nodes[id].mesh);
            let mut done = false;
            let mut last_err = None;
            for c in cands {
                match self.slicer.cut(&raw.nodes[id].mesh, &c.plane, TMP_CAP) {
                    Ok((a, b)) => {
                        let ca: Vec<Mesh> = components(&a)
                            .into_iter()
                            .filter(|m| !m.triangles.is_empty())
                            .collect();
                        let cb: Vec<Mesh> = components(&b)
                            .into_iter()
                            .filter(|m| !m.triangles.is_empty())
                            .collect();
                        if ca.is_empty() || cb.is_empty() {
                            continue;
                        }
                        self.apply_cut(&mut raw, id, c, ca, cb, &mut queue);
                        done = true;
                        break;
                    }
                    Err(e) => last_err = Some(e),
                }
            }
            if !done {
                raw.warnings.push(PlanWarning::CutFailed {
                    node: id,
                    error: last_err
                        .map(|e: CutError| e.to_string())
                        .unwrap_or_else(|| "no cut candidate".into()),
                });
                leaf_nofit(&mut raw);
            }
        }
        raw
    }

    fn apply_cut(
        &self,
        raw: &mut Raw,
        id: usize,
        c: Candidate,
        mut ca: Vec<Mesh>,
        mut cb: Vec<Mesh>,
        queue: &mut VecDeque<usize>,
    ) {
        let cut_index = raw.cuts.len();
        // Cap patches per side: (component, triangle list, area, centroid).
        let patches = |comps: &[Mesh]| {
            let mut out: Vec<(usize, Vec<usize>, f64, V3)> = Vec::new();
            for (ci, m) in comps.iter().enumerate() {
                let tris: Vec<usize> = (0..m.triangles.len())
                    .filter(|&t| m.attr(t) == TMP_CAP)
                    .collect();
                for group in connected_groups(m, &tris) {
                    let (area, cen) = area_centroid(m, &group);
                    out.push((ci, group, area, cen));
                }
            }
            out
        };
        let pa = patches(&ca);
        let pb = patches(&cb);
        let (u, v) = basis(c.plane.normal);
        let mut used_b = vec![false; pb.len()];
        let mut pairs: Vec<(Option<usize>, Option<usize>, V3, f64)> = Vec::new();
        for (ia, a) in pa.iter().enumerate() {
            let best = (0..pb.len()).filter(|&j| !used_b[j]).min_by(|&x, &y| {
                norm(sub(pb[x].3, a.3))
                    .total_cmp(&norm(sub(pb[y].3, a.3)))
                    .then(x.cmp(&y))
            });
            if let Some(j) = best {
                used_b[j] = true;
            }
            pairs.push((Some(ia), best, a.3, a.2));
        }
        for (j, b) in pb.iter().enumerate() {
            if !used_b[j] {
                pairs.push((None, Some(j), b.3, b.2));
            }
        }
        pairs.sort_by(|x, y| {
            dot(x.2, u)
                .total_cmp(&dot(y.2, u))
                .then(dot(x.2, v).total_cmp(&dot(y.2, v)))
        });
        let mut face_numbers = Vec::new();
        for (pa_i, pb_i, cen, area) in pairs {
            let number = raw.faces.len() as u32 + 1;
            face_numbers.push(number);
            raw.faces
                .push((number, cut_index, area, cen, c.plane.normal));
            if let Some(i) = pa_i {
                let (ci, ref tris, _, _) = pa[i];
                for &t in tris {
                    ca[ci].tri_attr[t] = face_attr(number, Side::A);
                }
            }
            if let Some(j) = pb_i {
                let (ci, ref tris, _, _) = pb[j];
                for &t in tris {
                    cb[ci].tri_attr[t] = face_attr(number, Side::B);
                }
            }
        }
        raw.cuts.push(PlannedCut {
            index: cut_index,
            node: id,
            plane: c.plane,
            area_mm2: c.area,
            min_thickness_mm: c.min_thickness,
            thin_regions: c.thin,
            faces: face_numbers,
        });
        if c.thin > 0 {
            raw.warnings.push(PlanWarning::ThinCut {
                cut: cut_index,
                thickness_mm: c.min_thickness.unwrap_or(0.0),
            });
        }
        raw.nodes[id].cut = Some(cut_index);
        raw.nodes[id].mesh = Mesh::default(); // free memory; children hold the geometry
        for (side, comps) in [(Side::A, ca), (Side::B, cb)] {
            for m in comps {
                let nid = raw.nodes.len();
                raw.nodes.push(WorkNode {
                    mesh: m,
                    parent: Some(id),
                    side: Some(side),
                    cut: None,
                    children: Vec::new(),
                    part: None,
                });
                raw.nodes[id].children.push(nid);
                queue.push_back(nid);
            }
        }
    }
}

/// Groups triangles (indices into `m`) into vertex-connected groups, ordered by first triangle.
fn connected_groups(m: &Mesh, tris: &[usize]) -> Vec<Vec<usize>> {
    let mut parent: HashMap<u32, u32> = HashMap::new();
    fn find(p: &mut HashMap<u32, u32>, x: u32) -> u32 {
        let mut r = x;
        while let Some(&q) = p.get(&r) {
            if q == r {
                break;
            }
            r = q;
        }
        let mut c = x;
        while c != r {
            let n = p[&c];
            p.insert(c, r);
            c = n;
        }
        r
    }
    for &t in tris {
        let tr = m.triangles[t];
        for &v in &tr {
            parent.entry(v).or_insert(v);
        }
        for &v in &tr[1..] {
            // The first union can change tr[0]'s root. Reusing the old root
            // could overwrite its parent and disconnect the second vertex.
            let a = find(&mut parent, tr[0]);
            let b = find(&mut parent, v);
            if a != b {
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                parent.insert(hi, lo);
            }
        }
    }
    let mut group_of: HashMap<u32, usize> = HashMap::new();
    let mut out: Vec<Vec<usize>> = Vec::new();
    for &t in tris {
        let r = find(&mut parent, m.triangles[t][0]);
        let g = *group_of.entry(r).or_insert_with(|| {
            out.push(Vec::new());
            out.len() - 1
        });
        out[g].push(t);
    }
    out
}

fn area_centroid(m: &Mesh, tris: &[usize]) -> (f64, V3) {
    let mut area = 0.0;
    let mut c = [0.0; 3];
    for &t in tris {
        let a = triangle_area(m, t);
        let [p, q, r] = m.corners(t);
        area += a;
        c = crate::geom::add(
            c,
            scale(crate::geom::add(crate::geom::add(p, q), r), a / 3.0),
        );
    }
    (
        area,
        if area > 0.0 {
            scale(c, 1.0 / area)
        } else {
            m.corners(tris[0])[0]
        },
    )
}

fn point_seg_dist(p: V3, a: V3, b: V3) -> f64 {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 > 0.0 {
        (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    norm(sub(p, crate::geom::add(a, scale(ab, t))))
}

/// Label anchor of a face fragment: the triangle centroid farthest from the fragment's boundary.
fn label_anchor(m: &Mesh, tris: &[usize]) -> (V3, f64, V3, f64) {
    let mut edges: HashMap<(u32, u32), ()> = HashMap::new();
    for &t in tris {
        let tr = m.triangles[t];
        for k in 0..3 {
            edges.insert((tr[k], tr[(k + 1) % 3]), ());
        }
    }
    let mut boundary: Vec<(V3, V3)> = Vec::new();
    for &t in tris {
        let tr = m.triangles[t];
        for k in 0..3 {
            let (a, b) = (tr[k], tr[(k + 1) % 3]);
            if !edges.contains_key(&(b, a)) {
                boundary.push((m.positions[a as usize], m.positions[b as usize]));
            }
        }
    }
    let mut normal = [0.0; 3];
    for &t in tris {
        let [p, q, r] = m.corners(t);
        normal = crate::geom::add(normal, cross(sub(q, p), sub(r, p)));
    }
    let (area, _) = area_centroid(m, tris);
    let stride = (tris.len() / 256).max(1);
    let mut best = (m.corners(tris[0])[0], -1.0);
    for &t in tris.iter().step_by(stride) {
        let [p, q, r] = m.corners(t);
        let c = scale(crate::geom::add(crate::geom::add(p, q), r), 1.0 / 3.0);
        let mut d = f64::INFINITY;
        for &(a, b) in &boundary {
            d = d.min(point_seg_dist(c, a, b));
            if d <= best.1 {
                break;
            }
        }
        if d > best.1 {
            best = (c, d);
        }
    }
    (best.0, best.1.max(0.0), normalize(normal), area)
}

fn orientation_candidates(mesh: &Mesh, opts: &FitOptions) -> Vec<Mat3> {
    let mut c = vec![IDENTITY];
    if !opts.search_orientation {
        return c;
    }
    match opts.orientation {
        OrientationMode::Fixed => {
            let xy: Vec<V3> = mesh.positions.iter().map(|p| [p[0], p[1], 0.0]).collect();
            let pa = principal_axes(&xy);
            let d = [pa[0][0], pa[0][1]];
            if d[0].hypot(d[1]) > 0.5 {
                c.push(rot_z(-d[1].atan2(d[0])));
            }
        }
        OrientationMode::Free => {
            let e = principal_axes(&mesh.positions);
            // rows = new axes: (e0 -> X, e1 -> Y, e2 -> Z), and the two other "up" choices.
            for (x, y) in [(0usize, 1usize), (0, 2), (1, 2)] {
                let ex = e[x];
                let ey = e[y];
                let ez = cross(ex, ey);
                c.push([ex, ey, ez]);
            }
        }
    }
    let mut out: Vec<Mat3> = Vec::new();
    for m in c {
        let same =
            |a: &Mat3, b: &Mat3| (0..3).all(|i| (0..3).all(|j| (a[i][j] - b[i][j]).abs() < 1e-6));
        if !out.iter().any(|o| same(o, &m)) {
            out.push(m);
        }
    }
    out
}

/// Rotations that put one of the model's largest stable flat faces on the bed (at most two
/// faces), each also turned about Z onto the footprint's main axis.
fn flat_frames(mesh: &Mesh) -> Vec<Mat3> {
    let rests = splitter_layout::rest_candidates(
        mesh,
        &splitter_layout::RestOptions {
            max_candidates: 24,
            ..Default::default()
        },
    )
    .unwrap_or_default();
    let best = rests.iter().map(|r| r.contact_area).fold(0.0, f64::max);
    let mut out: Vec<Mat3> = Vec::new();
    for r in rests
        .iter()
        .filter(|r| r.stable && r.contact_area >= crate::fit::FLAT_CONTACT_SHARE * best)
        .take(2)
    {
        let down = rotation_between(r.normal, [0.0, 0.0, -1.0]);
        let xy: Vec<V3> = mesh
            .positions
            .iter()
            .map(|&p| {
                let q = apply(&down, p);
                [q[0], q[1], 0.0]
            })
            .collect();
        let pa = principal_axes(&xy);
        out.push(down);
        if pa[0][0].hypot(pa[0][1]) > 0.5 {
            out.push(mul(&rot_z(-pa[0][1].atan2(pa[0][0])), &down));
        }
    }
    out
}

/// Plans the cuts that make every part fit the printer. Deterministic for equal input.
pub fn plan_fit<S: Slicer + Sync>(
    mesh: &Mesh,
    spec: &PrinterSpec,
    opts: &FitOptions,
    slicer: &S,
) -> Result<CutPlan, PlanError> {
    spec.validate().map_err(PlanError::Printer)?;
    let welded = weld_exact(mesh);
    if welded.triangles.is_empty() {
        return Err(PlanError::EmptyMesh);
    }
    let mut base = welded;
    base.tri_attr = vec![0; base.triangles.len()];
    let ext = bbox_ext(&base);
    let ref_area = (ext[0] * ext[1])
        .max(ext[1] * ext[2])
        .max(ext[0] * ext[2])
        .max(1e-9);
    // With arbitrary planes the axis-aligned plan runs as well, so "arbitrary" is never worse
    // (by score) than "axis-aligned"; on equal score the axis-aligned plan wins.
    let mut variants: Vec<FitOptions> = Vec::new();
    if opts.cut_mode == CutMode::Arbitrary {
        variants.push(FitOptions {
            cut_mode: CutMode::AxisAligned,
            ..opts.clone()
        });
    }
    variants.push(opts.clone());
    let cap = Capacity::new(spec, opts.bed_rotation);
    fn planner<'a, S: Slicer>(
        spec: &'a PrinterSpec,
        opts: &'a FitOptions,
        lay_free: bool,
        slicer: &'a S,
        cap: &Capacity,
        ref_area: f64,
    ) -> Planner<'a, S> {
        Planner {
            spec,
            opts,
            lay_free,
            slicer,
            cap: cap.clone(),
            ref_area,
        }
    }
    let planners: Vec<Planner<S>> = variants
        .iter()
        .map(|o| planner(spec, o, false, slicer, &cap, ref_area))
        .collect();
    let rotations = orientation_candidates(&base, opts);
    let mut jobs: Vec<(&Planner<S>, Mat3)> = planners
        .iter()
        .flat_map(|p| rotations.iter().map(move |r| (p, *r)))
        .collect();
    // Free orientation: also plan the model turned onto each of its largest flat faces and cut
    // upright there, so parts of slabs and boxes are cut to lie flat instead of standing on edge.
    let flat_variants: Vec<FitOptions> = variants
        .iter()
        .map(|o| FitOptions {
            orientation: OrientationMode::Fixed,
            ..o.clone()
        })
        .collect();
    let flat_planners: Vec<Planner<S>> = if opts.orientation == OrientationMode::Free {
        flat_variants
            .iter()
            .map(|o| planner(spec, o, true, slicer, &cap, ref_area))
            .collect()
    } else {
        Vec::new()
    };
    let flat_rotations = if opts.search_orientation {
        flat_frames(&base)
    } else {
        Vec::new()
    };
    for p in &flat_planners {
        for r in &flat_rotations {
            jobs.push((p, *r));
        }
    }
    // Jobs are independent: plan them on scoped threads (at most 8), then pick the best in job
    // order, so the result does not depend on scheduling.
    let plans: Vec<CutPlan> = std::thread::scope(|scope| {
        let handles: Vec<_> = jobs
            .iter()
            .map(|(planner, r)| {
                let base = &base;
                scope.spawn(move || {
                    finish(
                        planner.run(rotated(base, r)),
                        r,
                        spec,
                        planner.opts,
                        ref_area,
                    )
                })
            })
            .collect();
        handles
            .into_iter()
            .map(|h| h.join().expect("planner thread panicked"))
            .collect()
    });
    // A model that fits as a whole is never cut, even if it would then lie flatter.
    let whole = |p: &CutPlan| p.all_fit && p.cuts.is_empty();
    let mut best: Option<CutPlan> = None;
    for plan in plans {
        let better = match &best {
            None => true,
            Some(b) if whole(&plan) != whole(b) => whole(&plan),
            Some(b) => plan.score < b.score - 1e-9,
        };
        if better {
            best = Some(plan);
        }
    }
    Ok(best.expect("at least one orientation"))
}

fn finish(raw: Raw, r: &Mat3, spec: &PrinterSpec, opts: &FitOptions, ref_area: f64) -> CutPlan {
    let rt = transpose(r);
    let back = |p: V3| apply(&rt, p);
    let mut faces: Vec<CutFace> = raw
        .faces
        .iter()
        .map(|&(number, cut, area, cen, n)| CutFace {
            number,
            cut,
            area_mm2: area,
            centroid: back(cen),
            normal: back(n),
            labels: Vec::new(),
        })
        .collect();
    let mut parts = Vec::new();
    let mut warnings = raw.warnings.clone();
    for (pi, (node, pl, overshoot)) in raw.parts.iter().enumerate() {
        let m = &raw.nodes[*node].mesh;
        let (vol, _) = volume_centroid(m);
        // Face fragments on this part.
        let mut by_attr: Vec<(u32, Vec<usize>)> = Vec::new();
        let mut idx: HashMap<u32, usize> = HashMap::new();
        for t in 0..m.triangles.len() {
            let a = m.attr(t);
            if attr_face(a).is_some() {
                let k = *idx.entry(a).or_insert_with(|| {
                    by_attr.push((a, Vec::new()));
                    by_attr.len() - 1
                });
                by_attr[k].1.push(t);
            }
        }
        by_attr.sort_by_key(|x| x.0);
        let mut part_faces = Vec::new();
        for (a, tris) in by_attr {
            let (number, side) = attr_face(a).expect("face attr");
            for group in connected_groups(m, &tris) {
                let (anchor, clearance, normal, area) = label_anchor(m, &group);
                let plane_n = raw.faces[(number - 1) as usize].4;
                let (u, v) = basis(plane_n);
                let right = if side == Side::A { u } else { scale(u, -1.0) };
                let letter = if side == Side::A { "A" } else { "B" };
                faces[(number - 1) as usize].labels.push(FaceLabel {
                    face: number,
                    side,
                    label: format!("{letter}{number}"),
                    part: pi,
                    area_mm2: area,
                    anchor: back(anchor),
                    normal: back(normal),
                    text_right: back(right),
                    text_up: back(v),
                    clearance_mm: clearance,
                    text_height_mm: (0.6 * clearance).min(12.0),
                });
            }
            part_faces.push((number, side));
        }
        let placement = pl.clone().map(|mut p| {
            p.up = back(p.up);
            p.rotation = mul(&p.rotation, r);
            p
        });
        if placement.is_none() {
            warnings.push(PlanWarning::NoFit {
                part: pi,
                overshoot_mm: *overshoot,
            });
        }
        parts.push(PlannedPart {
            index: pi,
            node: *node,
            volume_mm3: vol,
            triangle_count: m.triangles.len(),
            fits: placement.is_some(),
            placement,
            faces: part_faces,
        });
    }
    // Node volumes: leaves from their meshes, inner nodes as sums (meshes were released).
    let n = raw.nodes.len();
    let mut vol = vec![0.0; n];
    let mut cen = vec![[0.0; 3]; n];
    for id in (0..n).rev() {
        let wn = &raw.nodes[id];
        if wn.children.is_empty() {
            let (v, c) = volume_centroid(&wn.mesh);
            vol[id] = v;
            cen[id] = c;
        } else {
            let v: f64 = wn.children.iter().map(|&c| vol[c]).sum();
            let c = wn.children.iter().fold([0.0; 3], |s, &ch| {
                crate::geom::add(s, scale(cen[ch], vol[ch]))
            });
            vol[id] = v;
            cen[id] = if v.abs() > 0.0 { scale(c, 1.0 / v) } else { c };
        }
    }
    let nodes: Vec<PlanNode> = raw
        .nodes
        .iter()
        .enumerate()
        .map(|(id, wn)| PlanNode {
            id,
            parent: wn.parent,
            side: wn.side,
            cut: wn.cut,
            children: wn.children.clone(),
            part: wn.part,
            centroid: back(cen[id]),
            volume: vol[id],
        })
        .collect();
    let cuts: Vec<PlannedCut> = raw
        .cuts
        .iter()
        .map(|c| PlannedCut {
            plane: c.plane.transformed(&rt),
            ..c.clone()
        })
        .collect();
    let total_area: f64 = cuts.iter().map(|c| c.area_mm2).sum();
    let all_fit = parts.iter().all(|p| p.fits);
    let w = &opts.weights;
    let n_parts = parts.len() as f64;
    let mean_h = parts
        .iter()
        .filter_map(|p| p.placement.as_ref().map(|pl| pl.height))
        .sum::<f64>()
        / n_parts.max(1.0);
    let thin_cuts = cuts.iter().filter(|c| c.thin_regions > 0).count() as f64;
    let unfit = parts.iter().filter(|p| !p.fits).count() as f64;
    // A tilted part costs `w.tilted` parts: a plan whose parts lie flat wins.
    let tilted = parts
        .iter()
        .filter(|p| p.placement.as_ref().is_some_and(|pl| pl.tilted))
        .count() as f64;
    let score = w.parts * n_parts
        + w.tilted * tilted
        + w.cut_area * total_area / ref_area
        + w.thin * thin_cuts
        + w.height * mean_h / spec.height
        + 1000.0 * unfit;
    CutPlan {
        printer: spec.name.clone(),
        orientation: *r,
        cuts,
        nodes,
        parts,
        faces,
        part_count: n_parts as usize,
        total_cut_area_mm2: total_area,
        all_fit,
        score,
        warnings,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExecError {
    Cut {
        cut: usize,
        error: CutError,
    },
    /// The cut produced a different number of components than planned.
    ComponentMismatch {
        cut: usize,
    },
}

impl std::fmt::Display for ExecError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ExecError::Cut { cut, error } => write!(f, "cut {}: {error}", cut + 1),
            ExecError::ComponentMismatch { cut } => {
                write!(f, "cut {} produced unexpected pieces", cut + 1)
            }
        }
    }
}
impl std::error::Error for ExecError {}

/// Executes a plan on the model (original coordinates) and returns the parts in plan order.
/// Cap triangles get `cap_attr`. Components are matched to the planned child nodes by side
/// and nearest centroid.
pub fn execute_plan<S: Slicer>(
    plan: &CutPlan,
    mesh: &Mesh,
    slicer: &S,
    cap_attr: u32,
) -> Result<Vec<Mesh>, ExecError> {
    let mut meshes: Vec<Option<Mesh>> = vec![None; plan.nodes.len()];
    meshes[0] = Some(weld_exact(mesh));
    for cut in &plan.cuts {
        let m = meshes[cut.node]
            .take()
            .expect("node mesh present (cuts are in order)");
        let (a, b) = slicer
            .cut(&m, &cut.plane, cap_attr)
            .map_err(|error| ExecError::Cut {
                cut: cut.index,
                error,
            })?;
        let node = &plan.nodes[cut.node];
        for (side, half) in [(Side::A, a), (Side::B, b)] {
            let comps: Vec<Mesh> = components(&half)
                .into_iter()
                .filter(|m| !m.triangles.is_empty())
                .collect();
            let kids: Vec<usize> = node
                .children
                .iter()
                .copied()
                .filter(|&c| plan.nodes[c].side == Some(side))
                .collect();
            if comps.len() != kids.len() {
                return Err(ExecError::ComponentMismatch { cut: cut.index });
            }
            let cents: Vec<V3> = comps.iter().map(|m| volume_centroid(m).1).collect();
            let mut taken = vec![false; comps.len()];
            let mut comps: Vec<Option<Mesh>> = comps.into_iter().map(Some).collect();
            for k in kids {
                let target = plan.nodes[k].centroid;
                let j = (0..cents.len())
                    .filter(|&j| !taken[j])
                    .min_by(|&x, &y| {
                        norm(sub(cents[x], target))
                            .total_cmp(&norm(sub(cents[y], target)))
                            .then(x.cmp(&y))
                    })
                    .ok_or(ExecError::ComponentMismatch { cut: cut.index })?;
                taken[j] = true;
                meshes[k] = comps[j].take();
            }
        }
    }
    Ok(plan
        .parts
        .iter()
        .map(|p| meshes[p.node].take().unwrap_or_default())
        .collect())
}
