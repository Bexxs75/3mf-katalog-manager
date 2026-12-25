//! Colour layers: every painted colour becomes a solid with depth, the rest stays the base.
//!
//! A colour split along the paint border alone gives sheets without thickness (the painted
//! surface plus a cap right under it) and, on hollow models, caps that run through the hollow.
//! Here a colour is cut out as the material **under** its painted surface instead:
//!
//! * every painted triangle is thickened inwards into a small convex body (its corners, moved
//!   against the triangle's normal and against the smoothed corner normals of the painted area
//!   by the layer depth), all of them united are the "tool" of the colour;
//! * the colour part is `model ∩ tool`, what remains is `model − colour part`. Both come from the
//!   same boolean cut, so by default they fit without a gap and their volumes add up to the model;
//! * optional lateral/depth play expands only the base pockets in the painted faces' local
//!   directions. Colour layers keep their nominal size; removed material is measured separately;
//! * where the wall under the paint is too thin to leave a printable rest (thinner than the depth
//!   plus the smallest wall), the layer goes through the whole wall: a painted roof slab becomes
//!   one roof part instead of two skins;
//! * solids below a smallest volume are no parts of their own: colour crumbs stay with the base,
//!   base crumbs go to a colour.
//!
//! Outer surface triangles keep their colour (`tri_attr`) and are tagged [`FaceTag::SURFACE`]; the
//! new inner faces carry the colour of their part and [`FaceTag::NEW_CAP`].

#[path = "layer_pegs.rs"]
mod pegs;
#[path = "layer_rebate.rs"]
mod rebate;
#[path = "layer_ribs.rs"]
mod ribs;
#[path = "layer_union.rs"]
mod union;

/// Ranks the union work of the calling thread against other threads' when cores are short
/// (lower = earlier). Used when several objects are split side by side; timing only.
pub use union::set_thread_priority;

use std::collections::BTreeMap;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use manifold_csg::{ExecutionContext, Manifold};
use splitter_mesh::math::{add, cross, dot, length, normalize, scale, sub, Vec3};
use splitter_mesh::Mesh;

use crate::clearance::{classify, retain_pocket_components, Bounds, Direction, SurfaceBounds};
use crate::kernel::KernelError;
use crate::manifold_kernel::{from_manifold, to_manifold};
use crate::{FaceTag, Piece};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    Auto,
    Pegs,
    Rebate,
    Ribs,
    None,
}

#[derive(Debug, Clone, PartialEq)]
pub struct IslandConnection {
    pub color: u32,
    pub island: usize,
    pub kind: &'static str,
    pub reason: Option<&'static str>,
    pub access_check: Option<&'static str>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerConfig {
    /// Depth of a colour layer under its painted surface, mm.
    pub depth: f64,
    /// Smallest wall worth printing, mm. A wall under the paint that would leave less than this
    /// goes to the colour as a whole; it is also the limit of the thin-spot check.
    pub min_wall: f64,
    /// Solids below this volume (mm³) are not parts of their own.
    pub min_volume: f64,
    /// Pocket expansion in the local painted tangent plane and along its inward normal, mm.
    pub lateral_clearance: f64,
    pub depth_clearance: f64,
    pub pegs: bool,
    pub connection: Option<Connection>,
    pub rib_count: usize,
    pub rib_spacing_mm: f64,
    pub rib_width_mm: f64,
    pub rib_thickness_mm: f64,
    pub rib_reach_mm: f64,
    pub rib_clearance_mm: f64,
    pub lip_mm: f64,
    pub rebate_width_mm: f64,
    pub rebate_clearance_mm: f64,
    pub peg_diameter: f64,
    pub peg_length: f64,
    pub peg_clearance: f64,
    pub peg_spacing: f64,
    /// The colour that keeps everything that is not cut out. `None`: the colour with the
    /// largest painted area.
    pub base_color: Option<u32>,
    /// Only these colours are cut out; the others stay on the base as paint. `None`: all.
    pub only: Option<Vec<u32>>,
    /// Most painted triangles (all colours but the base) the tool is built for.
    pub max_painted_triangles: usize,
}

impl Default for LayerConfig {
    fn default() -> Self {
        Self {
            depth: 1.2,
            min_wall: 0.8,
            min_volume: 50.0,
            lateral_clearance: 0.0,
            depth_clearance: 0.0,
            pegs: false,
            connection: None,
            rib_count: 4,
            rib_spacing_mm: 15.0,
            rib_width_mm: 1.0,
            rib_thickness_mm: 1.0,
            rib_reach_mm: 10.0,
            rib_clearance_mm: 0.15,
            lip_mm: 0.8,
            rebate_width_mm: 1.2,
            rebate_clearance_mm: 0.1,
            peg_diameter: 3.0,
            peg_length: 2.0,
            peg_clearance: 0.15,
            peg_spacing: 15.0,
            base_color: None,
            only: None,
            max_painted_triangles: 250_000,
        }
    }
}

/// Wall thickness of a part, measured from its faces straight into the material.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Thickness {
    /// Thinnest spot, mm: the thickness that 2 % of the measured surface stay below (single
    /// sharp edges do not count as a spot).
    pub thinnest: f64,
    /// Surface (mm²) with less than [`LayerConfig::min_wall`] of material behind it.
    pub thin_area: f64,
    /// Surface the measurement covers, mm².
    pub measured_area: f64,
    /// Part of `thin_area` on the model's own surface where the model itself has less than
    /// [`LayerConfig::min_wall`] of material (a thin roof edge, a window bar): no layer depth makes
    /// that thicker. The rest of `thin_area` comes from the cut.
    pub model_thin_area: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayerPart {
    pub color: u32,
    /// The part that keeps everything no colour layer took.
    pub base: bool,
    pub piece: Piece,
    /// Separate solids in `piece`, largest first: volume in mm³.
    pub solid_volumes: Vec<f64>,
    pub volume: f64,
    /// Area of the original (outer) surface on this part, mm².
    pub outer_area: f64,
    pub thickness: Thickness,
}

/// One unpinned connected colour solid. Counts are rejected patches or grid sites,
/// not a count of physical islands. Measurements describe one representative site;
/// the full-footprint Boolean, not the centre ray, decides material eligibility.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PegDiagnostic {
    pub color: u32,
    pub island: usize,
    pub reason: &'static str,
    pub rejection_counts: BTreeMap<&'static str, usize>,
    pub position: Option<Vec3>,
    pub base_thickness_mm: Option<f64>,
    pub normal_deviation_deg: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayerSplit {
    pub base_color: u32,
    /// The base first, then the colours ascending. Colours whose layer left nothing are missing.
    pub parts: Vec<LayerPart>,
    pub input_volume: f64,
    /// Material deliberately removed from the base to give the colour layers room, mm³.
    pub clearance_volume: f64,
    /// Stable reason code when this object was returned entirely without pocket play.
    pub clearance_skipped: Option<&'static str>,
    pub pegs_placed: usize,
    pub pegs_islands_without: usize,
    pub pegs_skipped: Option<&'static str>,
    pub peg_diagnostics: Vec<PegDiagnostic>,
    pub rebates_placed: usize,
    pub ribs_placed: usize,
    pub ribs_islands_without: usize,
    pub added_volume: f64,
    pub removed_volume: f64,
    pub connection_by_island: Vec<IslandConnection>,
    pub connection_warnings: Vec<(&'static str, &'static str)>,
    /// Small solids that were given to a neighbour instead of becoming parts.
    pub merged_small: usize,
    /// Volume of those solids, mm³.
    pub merged_volume: f64,
    /// Painted triangles whose layer goes through the whole wall.
    pub through_triangles: usize,
    pub painted_triangles: usize,
}

/// Material below this volume (mm³) is numerical dust of a boolean cut, not a solid.
const DUST: f64 = 0.01;
/// The tool starts this far outside the surface, so its top never lies in the surface itself.
const OUTSIDE: f64 = 0.02;
/// Most faces the thickness is measured on, per part (the largest ones).
const THICKNESS_SAMPLES: usize = 6000;
/// Rays for the thickness end here, mm.
const THICKNESS_REACH: f64 = 60.0;
const MAX_LAYER_TIME: Duration = Duration::from_secs(180);
const MAX_POCKET_DIRECTIONS: usize = 1024;
const MAX_POCKET_FACES: usize = 32_768;
const MAX_POCKET_TIME: Duration = Duration::from_secs(90);
const SWEEP_BATCH: usize = 64;

#[derive(Clone, Copy)]
struct PocketLimits {
    directions: usize,
    faces: usize,
    time: Duration,
}

impl Default for PocketLimits {
    fn default() -> Self {
        Self {
            directions: MAX_POCKET_DIRECTIONS,
            faces: MAX_POCKET_FACES,
            time: MAX_POCKET_TIME,
        }
    }
}

/// A watchdog also reaches lazy C++ booleans; checking only Rust loops cannot stop a union.
struct LayerWork<'a> {
    cancel: &'a AtomicBool,
    started: Instant,
    budget: Duration,
    context: ExecutionContext,
}

impl LayerWork<'_> {
    fn check(&self) -> Result<(), KernelError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(KernelError::Cancelled);
        }
        if self.started.elapsed() >= self.budget {
            return Err(KernelError::ResourceLimit(format!(
                "colour layer exceeded {} seconds; simplify the model or split fewer colours",
                self.budget.as_secs()
            )));
        }
        Ok(())
    }

    fn eval(&self, m: Manifold) -> Result<Manifold, KernelError> {
        self.check()?;
        let m = m.with_context(&self.context);
        let status = m.status();
        self.check()?;
        status.map_err(failed)?;
        Ok(m)
    }

    fn union(&self, bodies: &[Manifold]) -> Result<Manifold, KernelError> {
        self.eval(Manifold::batch_union(bodies))
    }
}

struct DirectedTool {
    direction: Direction,
    body: Manifold,
}

struct LayerTool {
    body: Manifold,
    directions: Vec<DirectedTool>,
    skipped: Option<&'static str>,
}

/// Phase timing for performance work: set SPLITTER_TIMING=1 to see it on standard error.
pub fn phase(label: &str, since: &mut Instant) {
    if std::env::var_os("SPLITTER_TIMING").is_some() {
        static T0: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let t0 = T0.get_or_init(Instant::now);
        eprintln!("[timing] t={:6.2} {:?} {label}: {:.2}s", t0.elapsed().as_secs_f64(), std::thread::current().id(), since.elapsed().as_secs_f64());
    }
    *since = Instant::now();
}

fn failed(e: impl std::fmt::Display) -> KernelError {
    KernelError::Failed(format!("{e}"))
}

// Decompose separates surfaces, including inward shells. Composing those
// shells again performs a union and fills the cavities. Keep the original
// material, splitting off smaller outer shells first (an island can itself
// be inside a cavity). The common single-body case needs no boolean.
fn solid_components(m: &Manifold) -> Vec<(f64, Manifold)> {
    let mut shells: Vec<_> = m.decompose().into_iter().map(|s| (s.volume(), s)).collect();
    if shells.iter().any(|(v, _)| *v < 0.0) {
        shells.retain(|(v, _)| *v > 0.0);
        shells.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut rest = m.clone();
        for (i, (volume, shell)) in shells.iter_mut().enumerate().rev() {
            if i == 0 {
                *shell = rest.clone();
            } else {
                (*shell, rest) = rest.split(shell);
            }
            *volume = shell.volume();
        }
    }
    shells
}

fn solids(m: &Manifold) -> Vec<Manifold> {
    if m.is_empty() {
        return Vec::new();
    }
    let mut out = solid_components(m);
    out.retain(|(v, _)| v.is_finite() && *v > DUST);
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|(_, s)| s).collect()
}

fn compose(list: &[Manifold]) -> Manifold {
    match list {
        [] => Manifold::empty(),
        [one] => one.clone(),
        many => Manifold::compose(many),
    }
}

fn remove_pocket_dust(base: &Manifold, work: &LayerWork<'_>) -> Result<Manifold, KernelError> {
    work.check()?;
    let mut components = Vec::new();
    // Do not use solids(): even its sub-DUST omissions must count towards clearance_volume.
    for (volume, solid) in solid_components(base) {
        work.check()?;
        if !volume.is_finite() {
            return Err(failed("non-finite pocket component volume"));
        }
        components.push((volume, solid));
    }
    retain_pocket_components(&mut components);
    let kept: Vec<_> = components.into_iter().map(|(_, solid)| solid).collect();
    work.eval(compose(&kept))
}

/// Nearest hit of a ray from `origin` towards `direction` (unit), up to `reach` mm.
fn first_hit(m: &Manifold, origin: Vec3, direction: Vec3, reach: f64) -> Option<f64> {
    // The binding reports the distance as a share of the way from origin to end.
    m.ray_cast(origin, add(origin, scale(direction, reach)))
        .into_iter()
        .map(|h| h.distance * reach)
        .filter(|d| d.is_finite() && *d > 1e-6)
        .min_by(f64::total_cmp)
}

/// Wall thickness of part `m` (mesh `piece`), measured on its largest faces. `model` is the whole
/// model: a thin spot on the model's own surface where the model is just as thin there counts
/// into [`Thickness::model_thin_area`].
fn measure(
    m: &Manifold,
    piece: &Piece,
    model: &Manifold,
    min_wall: f64,
    work: &LayerWork<'_>,
) -> Result<Thickness, KernelError> {
    let mesh = &piece.mesh;
    let mut order: Vec<(f64, usize)> = (0..mesh.triangles.len())
        .map(|t| (mesh.triangle_area(t), t))
        .filter(|(a, _)| *a > 1e-4)
        .collect();
    order.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    order.truncate(THICKNESS_SAMPLES);
    let mut samples: Vec<(f64, f64)> = Vec::with_capacity(order.len());
    let mut model_thin_area = 0.0;
    for (area, t) in order {
        work.check()?;
        let [a, b, c] = mesh.corners(t);
        let n = normalize(cross(sub(b, a), sub(c, a)));
        if length(n) < 0.5 {
            continue;
        }
        let centre = scale(add(add(a, b), c), 1.0 / 3.0);
        let inside = sub(centre, scale(n, 1e-4));
        if let Some(d) = first_hit(m, inside, scale(n, -1.0), THICKNESS_REACH) {
            samples.push((d, area));
            if d < min_wall
                && piece.faces.get(t).is_some_and(|f| f.is_surface())
                && first_hit(model, inside, scale(n, -1.0), min_wall).is_some_and(|w| w < min_wall)
            {
                model_thin_area += area;
            }
        }
    }
    let measured_area: f64 = samples.iter().map(|s| s.1).sum();
    if samples.is_empty() || measured_area <= 0.0 {
        return Ok(Thickness::default());
    }
    samples.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut seen = 0.0;
    let mut thinnest = samples[samples.len() - 1].0;
    for (d, area) in &samples {
        seen += area;
        if seen >= 0.02 * measured_area {
            thinnest = *d;
            break;
        }
    }
    Ok(Thickness {
        thinnest,
        thin_area: samples
            .iter()
            .filter(|(d, _)| *d < min_wall)
            .map(|s| s.1)
            .sum(),
        measured_area,
        model_thin_area,
    })
}

/// The tool of one colour: the painted triangles, thickened into the body.
///
/// Every triangle becomes a prism from just outside the surface down to the layer depth. The
/// corners move along the smoothed normal of the painted area around them (lengthened so that
/// the layer keeps its depth under every adjoining face), so neighbouring prisms share their
/// side and bottom corners: no wedge of base material stays between them in a valley, and the
/// bottom of the layer is as coarse as the surface above it.
fn tool(
    model: &Manifold,
    mesh: &Mesh,
    triangles: &[u32],
    cfg: &LayerConfig,
    through: &mut usize,
    limits: PocketLimits,
    work: &LayerWork<'_>,
) -> Result<LayerTool, KernelError> {
    struct Corner {
        sum: Vec3,
        /// Smallest share of the smoothed normal along an adjoining face normal.
        lean: f64,
        depth: f64,
    }
    let limit = cfg.depth + cfg.min_wall;
    let mut normals = Vec::with_capacity(triangles.len());
    let mut depths = Vec::with_capacity(triangles.len());
    let mut corner: BTreeMap<u32, Corner> = BTreeMap::new();
    for &t in triangles {
        work.check()?;
        let corners = mesh.corners(t as usize);
        let weighted = cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
        let n = normalize(weighted);
        // Wall thickness under the triangle: too little to leave a rest, take the whole wall.
        let mut depth = cfg.depth;
        if length(n) >= 0.5 && cfg.min_wall > 0.0 {
            let centre = scale(add(add(corners[0], corners[1]), corners[2]), 1.0 / 3.0);
            if let Some(wall) = first_hit(
                model,
                sub(centre, scale(n, 1e-4)),
                scale(n, -1.0),
                limit + 0.01,
            ) {
                if wall <= limit {
                    depth = wall + 0.05;
                    *through += 1;
                }
            }
        }
        for &v in &mesh.triangles[t as usize] {
            let c = corner.entry(v).or_insert(Corner {
                sum: [0.0; 3],
                lean: 1.0,
                depth: 0.0,
            });
            c.sum = add(c.sum, weighted);
            c.depth = c.depth.max(depth);
        }
        normals.push(n);
        depths.push(depth);
    }
    for (&t, &n) in triangles.iter().zip(&normals) {
        work.check()?;
        if length(n) < 0.5 {
            continue;
        }
        for &v in &mesh.triangles[t as usize] {
            let c = corner.get_mut(&v).expect("corner of a painted triangle");
            c.lean = c.lean.min(dot(normalize(c.sum), n));
        }
    }
    let clearance = cfg.lateral_clearance > 0.0 || cfg.depth_clearance > 0.0;
    let mut bodies = Vec::with_capacity(triangles.len());
    let mut clusters = Vec::new();
    let mut groups: Vec<Vec<Manifold>> = Vec::new();
    let mut skipped = None;
    for ((&t, &n), &depth) in triangles.iter().zip(&normals).zip(&depths) {
        work.check()?;
        if length(n) < 0.5 {
            continue; // no area, nothing under it
        }
        let corners = mesh.corners(t as usize);
        let mut points: Vec<Vec3> = Vec::with_capacity(9);
        for (k, &p) in corners.iter().enumerate() {
            let c = &corner[&mesh.triangles[t as usize][k]];
            let smooth = normalize(c.sum);
            if c.lean > 0.35 {
                // Shared with the neighbours; 1 / lean keeps the depth under the steepest face.
                points.push(add(p, scale(smooth, OUTSIDE / c.lean)));
                points.push(sub(p, scale(smooth, c.depth / c.lean)));
            } else {
                // A fold too sharp for one direction: straight down from this face, and along
                // the smoothed normal where that still points into the body.
                points.push(add(p, scale(n, OUTSIDE)));
                points.push(sub(p, scale(n, depth)));
                if dot(smooth, n) > 0.2 {
                    points.push(sub(p, scale(smooth, depth)));
                }
            }
        }
        let body = Manifold::hull_pts(&points);
        if !body.is_empty() && body.volume() > 0.0 {
            if clearance && skipped.is_none() {
                match classify(
                    &mut clusters,
                    n,
                    normalize(sub(corners[1], corners[0])),
                    limits.directions,
                ) {
                    Some(i) => {
                        if groups.len() <= i {
                            groups.push(Vec::new());
                        }
                        groups[i].push(body.clone());
                    }
                    None => {
                        skipped = Some("direction_limit");
                        groups.clear();
                        clusters.clear();
                    }
                }
            }
            // Exactly the same nominal union with and without play.
            bodies.push(body);
        }
    }
    // Defer cluster unions to the separate, cancellable pocket budget.
    let directions = clusters
        .into_iter()
        .zip(groups)
        .map(|(direction, group)| DirectedTool {
            direction,
            body: Manifold::batch_union(&group),
        })
        .collect();
    let body = if bodies.is_empty() {
        Manifold::empty()
    } else {
        work.union(&bodies)?.as_original()
    };
    work.check()?;
    Ok(LayerTool {
        body,
        directions,
        skipped,
    })
}

/// Counts of one pocket build; the work, not its duration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PocketStats {
    directions: usize,
    /// Triangles that were swept: the convex hulls built, one boolean operand each.
    faces: usize,
    /// Manifold unions run (batches plus reduction steps plus the final one).
    unions: usize,
}

/// One triangle of a clipped colour surface, to be swept along its direction's play profile.
struct Sweep {
    corners: [Vec3; 3],
    direction: usize,
}

/// Dilation distributes over union: clip/sweep once per direction, not per source triangle.
/// No hull of a whole colour solid: that would fill its concave gaps and holes.
fn pocket(
    directions: &[DirectedTool],
    kept: &Manifold,
    base_surface: &SurfaceBounds,
    cfg: &LayerConfig,
    limits: PocketLimits,
    work: &LayerWork<'_>,
) -> Result<Manifold, KernelError> {
    pocket_with(
        directions,
        kept,
        base_surface,
        cfg,
        limits,
        work,
        union::worker_threads(),
    )
    .map(|(pocket, _)| pocket)
}

fn pocket_with(
    directions: &[DirectedTool],
    kept: &Manifold,
    base_surface: &SurfaceBounds,
    cfg: &LayerConfig,
    limits: PocketLimits,
    work: &LayerWork<'_>,
    threads: usize,
) -> Result<(Manifold, PocketStats), KernelError> {
    let mut stats = PocketStats {
        directions: directions.len(),
        ..Default::default()
    };
    let mut t0 = Instant::now();
    let mut sweeps: Vec<Sweep> = Vec::new();
    let mut offsets: Vec<Vec<Vec3>> = Vec::with_capacity(directions.len());
    for (index, group) in directions.iter().enumerate() {
        let clip = work.eval(kept.intersection(&group.body))?;
        // Simplify only the pocket, never the nominal colour. Manifold's Simplify contract
        // bounds surface movement by tolerance; the profile compensates in every direction.
        let clip = clip.as_original().simplify(0.0);
        work.check()?;
        let tolerance = if clip.num_tri() > 512 {
            [cfg.lateral_clearance, cfg.depth_clearance]
                .into_iter()
                .filter(|v| *v > 0.0)
                .fold(f64::INFINITY, f64::min)
                / 20.0
        } else {
            0.0
        };
        let clip = if tolerance > 0.0 {
            clip.simplify(tolerance)
        } else {
            clip
        };
        work.check()?;
        let group_offsets =
            group
                .direction
                .offsets(cfg.lateral_clearance, cfg.depth_clearance, tolerance);
        let offset_bounds = Bounds::points(&group_offsets);
        offsets.push(group_offsets);
        let piece = from_manifold(&clip, &Default::default())?;
        for t in 0..piece.mesh.triangles.len() {
            work.check()?;
            let corners = piece.mesh.corners(t);
            // Simplify retains original vertices, so each corner is on/in kept, outside
            // the base. If the swept box meets no base boundary it contains no base material.
            if !base_surface.overlaps(Bounds::points(&corners).swept(offset_bounds)) {
                continue;
            }
            stats.faces += 1;
            if stats.faces > limits.faces {
                return Err(KernelError::ResourceLimit("face_limit".into()));
            }
            sweeps.push(Sweep {
                corners,
                direction: index,
            });
        }
    }
    phase("pocket: clip+simplify+collect", &mut t0);
    // Sweeps of neighbouring triangles overlap each other: union them in spatial batches, whatever
    // direction they belong to (the union does not care), and independent batches in parallel.
    let centres: Vec<Vec3> = sweeps
        .iter()
        .map(|s| {
            scale(
                add(add(s.corners[0], s.corners[1]), s.corners[2]),
                1.0 / 3.0,
            )
        })
        .collect();
    let mut order = union::morton_order(&centres);
    // Batches of one direction share their offsets, so their hulls fit together more cheaply.
    order.sort_by_key(|&i| sweeps[i].direction);
    let batches: Vec<Vec<&Sweep>> = order
        .chunks(SWEEP_BATCH)
        .map(|chunk| chunk.iter().map(|&i| &sweeps[i]).collect())
        .collect();
    let mut level = union::par_map(&batches, threads, |batch| {
        let mut hulls = Vec::with_capacity(batch.len());
        for sweep in batch {
            work.check()?;
            let swept: Vec<Vec3> = sweep
                .corners
                .iter()
                .flat_map(|p| offsets[sweep.direction].iter().map(move |d| add(*p, *d)))
                .collect();
            let hull = Manifold::hull_pts(&swept);
            if !hull.is_empty() && hull.volume() > 0.0 {
                hull.status().map_err(failed)?;
                hulls.push(hull);
            }
        }
        Ok(work.union(&hulls)?.as_original().simplify(0.0))
    })?;
    stats.unions += level.len();
    phase(&format!("pocket: hull+batch union ({} sweeps, {} batches)", sweeps.len(), batches.len()), &mut t0);
    while level.len() > union::REDUCE_FAN_IN {
        let groups: Vec<&[Manifold]> = level.chunks(union::REDUCE_FAN_IN).collect();
        let next = union::par_map(&groups, threads, |group| {
            Ok(work.union(group)?.as_original().simplify(0.0))
        })?;
        stats.unions += next.len();
        level = next;
    }
    phase("pocket: reduce tree", &mut t0);
    level.insert(0, kept.clone());
    stats.unions += 1;
    let out = work.union(&level)?;
    phase("pocket: final union", &mut t0);
    Ok((out, stats))
}

fn finish(
    m: &Manifold,
    model: &Manifold,
    runs: &crate::manifold_kernel::RunMap,
    color: u32,
    base: bool,
    min_wall: f64,
    work: &LayerWork<'_>,
) -> Result<Option<LayerPart>, KernelError> {
    work.check()?;
    let list = solids(m);
    if list.is_empty() {
        return Ok(None);
    }
    let solid_volumes: Vec<f64> = list.iter().map(Manifold::volume).collect();
    let whole = compose(&list);
    let mut piece = from_manifold(&whole, runs)?;
    let mut outer_area = 0.0;
    for t in 0..piece.faces.len() {
        if piece.faces[t].is_surface() {
            outer_area += piece.mesh.triangle_area(t);
        } else {
            piece.mesh.tri_attr[t] = color;
        }
    }
    let thickness = measure(&whole, &piece, model, min_wall, work)?;
    Ok(Some(LayerPart {
        color,
        base,
        volume: solid_volumes.iter().sum(),
        solid_volumes,
        outer_area,
        thickness,
        piece,
    }))
}

/// Splits a closed, painted mesh (`tri_attr` = colour per triangle, no zeros) into its base and
/// one part per other colour.
pub fn split_color_layers(mesh: &Mesh, cfg: &LayerConfig) -> Result<LayerSplit, KernelError> {
    split_color_layers_cancellable(mesh, cfg, &AtomicBool::new(false))
}

/// The engine passes its live cancel flag, including cancellation on stdin EOF.
/// Per object: 180 s plus at most 90 s for pockets; C++ cancellation is cooperative.
pub fn split_color_layers_cancellable(
    mesh: &Mesh,
    cfg: &LayerConfig,
    cancel: &AtomicBool,
) -> Result<LayerSplit, KernelError> {
    split_with_limits(mesh, cfg, cancel, PocketLimits::default())
}

fn split_with_limits(
    mesh: &Mesh,
    cfg: &LayerConfig,
    cancel: &AtomicBool,
    limits: PocketLimits,
) -> Result<LayerSplit, KernelError> {
    let play = cfg.lateral_clearance > 0.0 || cfg.depth_clearance > 0.0;
    let budget = MAX_LAYER_TIME + if play { limits.time } else { Duration::ZERO };
    let (mut split, base, kept, model, runs, reserve) =
        with_layer_work(cancel, budget, |work| split_layers(mesh, cfg, limits, work))?;
    if let Some(connection) = cfg.connection {
        rebate::connect(
            &mut split, base, kept, &model, &runs, reserve, cfg, connection, cancel, limits,
        )?;
    } else if cfg.pegs {
        add_pegs(&mut split, &base, &kept, &model, &runs, cfg, cancel, limits)?;
    }
    Ok(split)
}

fn with_layer_work<T>(
    cancel: &AtomicBool,
    budget: Duration,
    run: impl FnOnce(&LayerWork<'_>) -> Result<T, KernelError>,
) -> Result<T, KernelError> {
    let work = LayerWork {
        cancel,
        started: Instant::now(),
        budget,
        context: ExecutionContext::new(),
    };
    work.check()?;
    std::thread::scope(|scope| {
        let work = &work;
        let (done, receiver) = mpsc::channel::<()>();
        scope.spawn(move || loop {
            if work.check().is_err() {
                work.context.cancel();
                break;
            }
            if !matches!(
                receiver.recv_timeout(Duration::from_millis(50)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                break;
            }
        });
        let result = run(work);
        let result = work.check().and(result);
        drop(done);
        result
    })
}

type NominalSplit = (
    LayerSplit,
    Manifold,
    Vec<(u32, Manifold)>,
    Manifold,
    crate::manifold_kernel::RunMap,
    Manifold,
);

fn split_layers(
    mesh: &Mesh,
    cfg: &LayerConfig,
    limits: PocketLimits,
    work: &LayerWork<'_>,
) -> Result<NominalSplit, KernelError> {
    let n = mesh.triangles.len();
    if mesh.tri_attr.len() != n || n == 0 {
        return Err(KernelError::Rejected("mesh without colours".into()));
    }
    if !(cfg.depth.is_finite() && cfg.depth > 0.0)
        || !(cfg.min_wall.is_finite() && cfg.min_wall >= 0.0)
        || !(cfg.min_volume.is_finite() && cfg.min_volume >= 0.0)
        || !pegs::valid(cfg)
        || !rebate::valid(cfg)
        || !ribs::valid(cfg)
        || !cfg.lateral_clearance.is_finite()
        || !(0.0..=1.0).contains(&cfg.lateral_clearance)
        || !cfg.depth_clearance.is_finite()
        || !(0.0..=1.0).contains(&cfg.depth_clearance)
    {
        return Err(KernelError::Rejected("invalid layer settings".into()));
    }
    let mut area: BTreeMap<u32, f64> = BTreeMap::new();
    let mut by_color: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for t in 0..n {
        work.check()?;
        *area.entry(mesh.tri_attr[t]).or_default() += mesh.triangle_area(t);
        by_color.entry(mesh.tri_attr[t]).or_default().push(t as u32);
    }
    let base_color = cfg
        .base_color
        .filter(|c| by_color.contains_key(c))
        .or_else(|| {
            area.iter()
                .max_by(|a, b| a.1.total_cmp(b.1).then(b.0.cmp(a.0)))
                .map(|(c, _)| *c)
        })
        .expect("at least one colour");
    by_color
        .retain(|c, _| *c == base_color || cfg.only.as_ref().is_none_or(|list| list.contains(c)));
    let painted: usize = by_color
        .iter()
        .filter(|(c, _)| **c != base_color)
        .map(|(_, t)| t.len())
        .sum();
    if painted > cfg.max_painted_triangles {
        return Err(KernelError::Rejected(format!(
            "{painted} painted triangles are more than the colour layers are built for"
        )));
    }
    let mut t1 = Instant::now();
    let mut runs = crate::manifold_kernel::RunMap::new();
    let model = to_manifold(&Piece::from_mesh(mesh.clone()), &mut runs)?;
    model.status().map_err(failed)?;
    let mut split = LayerSplit {
        base_color,
        input_volume: model.volume(),
        painted_triangles: painted,
        ..Default::default()
    };
    // Colour by colour out of what is left, so no material ends up in two parts.
    let mut rest = model.clone();
    let mut kept: Vec<(u32, Manifold)> = Vec::new();
    let mut tools = BTreeMap::new();
    for (&color, triangles) in by_color.iter().filter(|(c, _)| **c != base_color) {
        work.check()?;
        let tool = tool(
            &model,
            mesh,
            triangles,
            cfg,
            &mut split.through_triangles,
            limits,
            work,
        )?;
        if tool.body.is_empty() {
            continue;
        }
        let layer = work.eval(rest.intersection(&tool.body))?;
        let mut keep = Vec::new();
        for solid in solids(&layer) {
            let volume = solid.volume();
            if volume >= cfg.min_volume {
                keep.push(solid);
            } else {
                split.merged_small += 1;
                split.merged_volume += volume;
            }
        }
        if keep.is_empty() {
            continue;
        }
        let keep = compose(&keep);
        rest = work.eval(rest.difference(&keep))?;
        kept.push((color, keep));
        split.clearance_skipped = split.clearance_skipped.or(tool.skipped);
        tools.insert(color, tool.directions);
    }
    phase("nominal split (model+tools+layers)", &mut t1);
    // The base keeps its solids of a printable size and the small ones the model already had
    // (details that only touch the body along an edge); leftovers of the cut go to a colour.
    let mut original_small: Vec<f64> = solids(&model)
        .iter()
        .map(Manifold::volume)
        .filter(|v| *v < cfg.min_volume)
        .collect();
    let rest_solids = solids(&rest);
    let mut base_keep = Vec::new();
    let mut debris = Vec::new();
    for (i, solid) in rest_solids.iter().enumerate() {
        let volume = solid.volume();
        let original = original_small
            .iter()
            .position(|v| (v - volume).abs() <= 0.01 * volume.max(*v));
        if let Some(found) = original {
            original_small.swap_remove(found);
        }
        if volume >= cfg.min_volume || original.is_some() || (i == 0 && kept.is_empty()) {
            base_keep.push(solid.clone());
        } else {
            debris.push(solid.clone());
        }
    }
    let clearance = cfg.lateral_clearance > 0.0 || cfg.depth_clearance > 0.0;
    let original_base = rest.clone();
    let mut expanded_base = None;
    if clearance
        && split.clearance_skipped.is_none()
        && !original_base.is_empty()
        && !kept.is_empty()
    {
        // A separate context is essential: a timed-out pocket must not poison the nominal
        // geometry or its finishing measurements. Cancel still propagates, never falls back.
        let expanded = with_layer_work(work.cancel, limits.time, |pocket_work| {
            let mesh = from_manifold(&original_base, &Default::default())?.mesh;
            let mut boxes = Vec::with_capacity(mesh.triangles.len());
            for t in 0..mesh.triangles.len() {
                pocket_work.check()?;
                boxes.push(Bounds::points(&mesh.corners(t)));
            }
            let base_surface = SurfaceBounds::build(&mut boxes, &|| pocket_work.check())?;
            let mut base = original_base.clone();
            for (color, keep) in &kept {
                let mut t2 = Instant::now();
                let pocket = pocket(&tools[color], keep, &base_surface, cfg, limits, pocket_work)?;
                phase(&format!("pocket colour {color}"), &mut t2);
                base = pocket_work.eval(base.difference(&pocket))?;
                phase("base minus pocket", &mut t2);
            }
            remove_pocket_dust(&base, pocket_work)
        });
        match expanded {
            Ok(base) => {
                let removed = original_base.volume() - base.volume();
                if !removed.is_finite() || removed < -1e-6 || base.is_empty() {
                    split.clearance_skipped = Some("invalid_pocket");
                } else {
                    split.clearance_volume = removed.max(0.0);
                    split.removed_volume += removed.max(0.0);
                    expanded_base = Some(base);
                }
            }
            Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
            Err(KernelError::ResourceLimit(reason)) => {
                split.clearance_skipped = Some(if reason == "face_limit" {
                    "face_limit"
                } else {
                    "time_limit"
                });
            }
            Err(_) => split.clearance_skipped = Some("geometry_failed"),
        }
    }
    phase("pocket total (incl. dust, base surface)", &mut t1);
    // Successful play removes pocket dust and keeps larger base islands. On fallback restore
    // the complete no-play policy, including assigning debris to its nominal neighbour.
    if expanded_base.is_none() {
        if let (Some((_, first)), false) = (kept.first_mut(), debris.is_empty()) {
            let extra: f64 = debris.iter().map(Manifold::volume).sum();
            let joined = first.union(&compose(&debris)).with_context(&work.context);
            let status = joined.status();
            work.check()?;
            let expected = first.volume() + extra;
            if status.is_ok() && (joined.volume() - expected).abs() <= 1e-6 * expected + 1e-3 {
                *first = joined;
                split.merged_small += debris.len();
                split.merged_volume += extra;
            } else {
                base_keep.extend(debris);
            }
        } else {
            base_keep.extend(debris);
        }
    }
    let played = expanded_base.is_some();
    let base = expanded_base.unwrap_or_else(|| compose(&base_keep));
    if let Some(part) = finish(&base, &model, &runs, base_color, true, cfg.min_wall, work)? {
        split.parts.push(part);
    }
    for (color, keep) in &kept {
        if let Some(part) = finish(keep, &model, &runs, *color, false, cfg.min_wall, work)? {
            split.parts.push(part);
        }
    }
    // Keep the actual unplayed remainder for per-island reservations. On fallback,
    // debris may already have moved to colours, so only the finished base is available.
    phase("finish (solids, measure)", &mut t1);
    let reserve = if played { original_base } else { base.clone() };
    Ok((split, base, kept, model, runs, reserve))
}

fn add_pegs(
    split: &mut LayerSplit,
    base: &Manifold,
    kept: &[(u32, Manifold)],
    model: &Manifold,
    runs: &crate::manifold_kernel::RunMap,
    cfg: &LayerConfig,
    cancel: &AtomicBool,
    limits: PocketLimits,
) -> Result<(), KernelError> {
    // Complete the identical nominal/pocket result before starting the independent peg budget.
    if cfg.pegs {
        split.pegs_islands_without = kept.iter().map(|(_, m)| solids(m).len()).sum();
        let gap = if split.clearance_skipped.is_none() {
            cfg.depth_clearance
        } else {
            0.0
        };
        let built = with_layer_work(cancel, limits.time, |peg_work| {
            let (new_base, new_kept, placed, diagnostics) =
                pegs::build(base, kept, model, runs, cfg, gap, peg_work)?;
            let mut parts = Vec::new();
            if placed > 0 {
                if let Some(part) = finish(
                    &new_base,
                    &model,
                    &runs,
                    split.base_color,
                    true,
                    cfg.min_wall,
                    peg_work,
                )? {
                    parts.push(part);
                }
                for (color, keep) in &new_kept {
                    if let Some(part) =
                        finish(keep, &model, &runs, *color, false, cfg.min_wall, peg_work)?
                    {
                        parts.push(part);
                    }
                }
            }
            let removed = peg_work.eval(base.difference(&new_base))?.volume();
            let mut added = 0.0;
            let mut embedded = 0.0;
            for (color, body) in &new_kept {
                if let Some((_, previous)) = kept.iter().find(|(c, _)| c == color) {
                    let growth = peg_work.eval(body.difference(previous))?;
                    added += growth.volume();
                    embedded += peg_work.eval(growth.intersection(base))?.volume();
                }
            }
            Ok((
                parts,
                placed,
                diagnostics,
                added,
                removed,
                (removed - embedded).max(0.0),
            ))
        });
        match built {
            Ok((parts, placed, diagnostics, added, removed, clearance)) => {
                split.pegs_placed = placed;
                split.pegs_islands_without = diagnostics.len();
                split.peg_diagnostics = diagnostics;
                if placed > 0 {
                    split.parts = parts;
                    split.clearance_volume += clearance;
                    split.added_volume += added;
                    split.removed_volume += removed;
                }
            }
            Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
            Err(KernelError::ResourceLimit(_)) => split.pegs_skipped = Some("resource_limit"),
            Err(_) => split.pegs_skipped = Some("geometry_failed"),
        }
        if let Some(reason) = split.pegs_skipped {
            for (color, colour) in kept {
                for island in 0..solids(colour).len() {
                    split.peg_diagnostics.push(PegDiagnostic {
                        color: *color,
                        island,
                        reason,
                        rejection_counts: BTreeMap::from([(reason, 1)]),
                        ..Default::default()
                    });
                }
            }
        }
    }
    Ok(())
}

/// The separate solids of a part as pieces of their own, largest first (for "every island on its
/// own"). Faces keep their tags and colours.
pub fn separate_solids(piece: &Piece) -> Vec<Piece> {
    let comps = splitter_mesh::Topology::build(&piece.mesh).components();
    let mut shells: Vec<_> = comps
        .triangles_per_component()
        .into_iter()
        .map(|tris| {
            let mesh = splitter_mesh::submesh(&piece.mesh, &tris);
            let faces: Vec<FaceTag> = tris.iter().map(|&t| piece.faces[t as usize]).collect();
            (mesh.signed_volume(), Piece { mesh, faces })
        })
        .collect();
    // Export each cavity with its smallest enclosing solid, even when the
    // caller requests one file per island.
    shells.sort_by(|a, b| b.0.total_cmp(&a.0));
    let cavities = shells.split_off(shells.partition_point(|(v, _)| *v >= 0.0));
    for (volume, cavity) in cavities {
        let point = cavity.mesh.positions[0];
        let Some((v, outer)) = shells
            .iter_mut()
            .rev()
            .find(|(_, s)| splitter_mesh::contains_point(&s.mesh, point))
        else {
            // Never omit a surface if containment cannot be resolved.
            return vec![piece.clone()];
        };
        outer.mesh.append(&cavity.mesh);
        outer.faces.extend(cavity.faces);
        *v += volume;
    }
    shells.sort_by(|a, b| b.0.total_cmp(&a.0));
    shells.into_iter().map(|(_, p)| p).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Box `size` with its top face (z = size[2]) in colour 2, the rest colour 1; every face is a
    /// grid of `n × n` squares so the paint border lies inside faces as well.
    pub(super) fn painted_box(size: [f64; 3], n: usize, top_only: bool) -> Mesh {
        let mut positions: Vec<Vec3> = Vec::new();
        let mut index: BTreeMap<[i64; 3], u32> = BTreeMap::new();
        let mut vertex = |p: Vec3, positions: &mut Vec<Vec3>| -> u32 {
            let key = [0, 1, 2].map(|k| (p[k] * 1e6).round() as i64);
            *index.entry(key).or_insert_with(|| {
                positions.push(p);
                positions.len() as u32 - 1
            })
        };
        let mut triangles = Vec::new();
        let mut attr = Vec::new();
        // (origin, u, v) of the six faces, u × v pointing outwards.
        let [x, y, z] = size;
        let faces: [(Vec3, Vec3, Vec3); 6] = [
            ([0.0, 0.0, z], [x, 0.0, 0.0], [0.0, y, 0.0]),
            ([0.0, 0.0, 0.0], [0.0, y, 0.0], [x, 0.0, 0.0]),
            ([0.0, 0.0, 0.0], [x, 0.0, 0.0], [0.0, 0.0, z]),
            ([0.0, y, 0.0], [0.0, 0.0, z], [x, 0.0, 0.0]),
            ([0.0, 0.0, 0.0], [0.0, 0.0, z], [0.0, y, 0.0]),
            ([x, 0.0, 0.0], [0.0, y, 0.0], [0.0, 0.0, z]),
        ];
        for (f, (o, u, v)) in faces.iter().enumerate() {
            for i in 0..n {
                for j in 0..n {
                    let at = |a: usize, b: usize| {
                        add(
                            add(*o, scale(*u, a as f64 / n as f64)),
                            scale(*v, b as f64 / n as f64),
                        )
                    };
                    let q = [
                        vertex(at(i, j), &mut positions),
                        vertex(at(i + 1, j), &mut positions),
                        vertex(at(i + 1, j + 1), &mut positions),
                        vertex(at(i, j + 1), &mut positions),
                    ];
                    triangles.push([q[0], q[1], q[2]]);
                    triangles.push([q[0], q[2], q[3]]);
                    // Top face: all of it, or only the half with small x.
                    let painted = f == 0 && (top_only || i < n / 2);
                    attr.extend([if painted { 2 } else { 1 }; 2]);
                }
            }
        }
        Mesh {
            positions,
            triangles,
            tri_attr: attr,
        }
    }

    fn watertight(mesh: &Mesh) -> bool {
        let topo = splitter_mesh::Topology::build(mesh);
        topo.boundary_edges().is_empty() && topo.non_manifold_edges().is_empty()
    }

    #[test]
    fn closed_cavities_stay_with_their_solid() {
        let outer = Manifold::cube(40.0, 40.0, 10.0, false);
        let cavity = Manifold::cube(34.0, 34.0, 4.0, false).translate(3.0, 3.0, 3.0);
        let hollow = outer.difference(&cavity);
        let island = Manifold::cube(1.0, 1.0, 1.0, false).translate(5.0, 5.0, 5.0);
        let model = hollow.union(&island);
        let parts = solids(&model);
        assert_eq!(parts.len(), 2);
        assert!((parts[0].volume() - hollow.volume()).abs() < 1e-6);
        assert!((parts[1].volume() - 1.0).abs() < 1e-6);
        let piece = from_manifold(&model, &Default::default()).unwrap();
        let exported = separate_solids(&piece);
        assert_eq!(exported.len(), 2);
        assert!((exported[0].mesh.signed_volume() - hollow.volume()).abs() < 1e-6);
    }

    #[test]
    fn pocket_preserves_concave_notches_and_holes() {
        let mut mesh = painted_box([20.0, 20.0, 10.0], 10, true);
        // A hole and a notch connected to the outside, both much wider than the play.
        for t in 0..mesh.triangles.len() {
            let [a, b, c] = mesh.corners(t);
            let p = scale(add(add(a, b), c), 1.0 / 3.0);
            if (6.0..10.0).contains(&p[0]) && (6.0..10.0).contains(&p[1])
                || p[0] > 14.0 && (6.0..14.0).contains(&p[1])
            {
                mesh.tri_attr[t] = 1;
            }
        }
        let cfg = LayerConfig {
            min_volume: 0.0,
            ..Default::default()
        };
        let nominal = split_color_layers(&mesh, &cfg).unwrap();
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                lateral_clearance: 0.15,
                depth_clearance: 0.15,
                ..cfg
            },
        )
        .unwrap();
        assert!((nominal.parts[1].volume - split.parts[1].volume).abs() < 1e-4);
        assert_eq!(split.clearance_skipped, None);
        assert!(split.clearance_volume > 0.0);
        assert!(
            (split.parts.iter().map(|p| p.volume).sum::<f64>() + split.clearance_volume
                - split.input_volume)
                .abs()
                < 1e-3
        );
        assert!(split.parts.iter().all(|p| watertight(&p.piece.mesh)));
        let base = to_manifold(&split.parts[0].piece, &mut Default::default()).unwrap();
        for origin in [[8.0, 8.0, 11.0], [18.0, 10.0, 11.0]] {
            assert!((first_hit(&base, origin, [0.0, 0.0, -1.0], 5.0).unwrap() - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn pocket_work_limits_and_cancel_are_distinct() {
        let cancel = AtomicBool::new(false);
        let timeout = with_layer_work(&cancel, Duration::ZERO, |_| Ok(()));
        assert!(matches!(timeout, Err(KernelError::ResourceLimit(_))));

        // The watchdog must forward cancel even while the worker is outside a Rust loop.
        let result = with_layer_work(&cancel, MAX_LAYER_TIME, |work| {
            cancel.store(true, Ordering::Relaxed);
            let start = Instant::now();
            while !work.context.is_cancelled() && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(work.context.is_cancelled());
            work.check()
        });
        assert!(matches!(result, Err(KernelError::Cancelled)));

        cancel.store(false, Ordering::Relaxed);
        let result = with_layer_work(&cancel, Duration::from_millis(10), |work| {
            let start = Instant::now();
            while !work.context.is_cancelled() && start.elapsed() < Duration::from_secs(5) {
                std::thread::sleep(Duration::from_millis(1));
            }
            assert!(work.context.is_cancelled());
            work.check()
        });
        assert!(matches!(result, Err(KernelError::ResourceLimit(_))));

        let result = with_layer_work(&cancel, MAX_LAYER_TIME, |work| {
            let body = Manifold::sphere(10.0, 100);

            pocket(
                &[DirectedTool {
                    direction: Direction {
                        normal: [0.0, 0.0, 1.0],
                        tangent: [1.0, 0.0, 0.0],
                        angle: 0.0,
                    },
                    body: body.clone(),
                }],
                &body,
                &SurfaceBounds::build(&mut [Bounds::points(&[[-100.0; 3], [100.0; 3]])], &|| {
                    Ok::<_, KernelError>(())
                })
                .unwrap(),
                &LayerConfig {
                    lateral_clearance: 0.15,
                    ..Default::default()
                },
                PocketLimits {
                    faces: 0,
                    ..Default::default()
                },
                work,
            )
        });
        assert!(matches!(result, Err(KernelError::ResourceLimit(s)) if s == "face_limit"));
    }

    #[test]
    fn pocket_unions_are_counted_per_batch_and_do_not_depend_on_the_thread_count() {
        // Work, not time: the number of hulls follows the swept triangles and the number of
        // unions stays a small multiple of the batches (no union per triangle).
        let cancel = AtomicBool::new(false);
        let build = |threads: usize| {
            with_layer_work(&cancel, MAX_LAYER_TIME, |work| {
                let body = Manifold::sphere(10.0, 24);
                let direction = |normal: Vec3, tangent: Vec3| DirectedTool {
                    direction: Direction {
                        normal,
                        tangent,
                        angle: 0.0,
                    },
                    body: body.clone(),
                };
                let everywhere = SurfaceBounds::build(
                    &mut [Bounds::points(&[[-100.0; 3], [100.0; 3]])],
                    &|| Ok::<_, KernelError>(()),
                )
                .unwrap();
                pocket_with(
                    &[
                        direction([0.0, 0.0, 1.0], [1.0, 0.0, 0.0]),
                        direction([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
                    ],
                    &body,
                    &everywhere,
                    &LayerConfig {
                        lateral_clearance: 0.15,
                        depth_clearance: 0.15,
                        ..Default::default()
                    },
                    PocketLimits::default(),
                    work,
                    threads,
                )
            })
            .unwrap()
        };
        let (single, stats) = build(1);
        let (many, many_stats) = build(4);
        assert_eq!(stats, many_stats);
        assert_eq!(stats.directions, 2);
        assert!(stats.faces > 2 * SWEEP_BATCH, "{stats:?}");
        let batches = stats.faces.div_ceil(SWEEP_BATCH);
        assert!(stats.unions > batches, "{stats:?}");
        assert!(stats.unions <= 2 * batches + 2, "{stats:?}");
        assert!(single.volume() > Manifold::sphere(10.0, 24).volume());
        assert!((single.volume() - many.volume()).abs() <= 1e-6 * single.volume());
    }

    #[test]
    fn clustered_pocket_contains_the_requested_play_of_each_member_normal() {
        use crate::clearance::MAX_CLUSTER_ANGLE;
        let body = Manifold::cube(2.0, 3.0, 1.0, false);
        let direction = Direction {
            normal: [0.0, 0.0, 1.0],
            tangent: [1.0, 0.0, 0.0],
            angle: MAX_CLUSTER_ANGLE,
        };
        let all = SurfaceBounds::build(&mut [Bounds::points(&[[-100.0; 3], [100.0; 3]])], &|| {
            Ok::<_, KernelError>(())
        })
        .unwrap();
        for (lateral, depth) in [(0.15, 0.15), (0.15, 0.0), (0.0, 0.15)] {
            with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
                let expanded = pocket(
                    &[DirectedTool {
                        direction: direction.clone(),
                        body: body.clone(),
                    }],
                    &body,
                    &all,
                    &LayerConfig {
                        lateral_clearance: lateral,
                        depth_clearance: depth,
                        ..Default::default()
                    },
                    PocketLimits::default(),
                    work,
                )?;
                for tilt in [0.0, MAX_CLUSTER_ANGLE / 2.0, MAX_CLUSTER_ANGLE] {
                    let n = [tilt.sin(), 0.0, tilt.cos()];
                    let u = [tilt.cos(), 0.0, -tilt.sin()];
                    for i in 0..32 {
                        let a = std::f64::consts::TAU * i as f64 / 32.0;
                        let side = add(scale(u, lateral * a.cos()), [0.0, lateral * a.sin(), 0.0]);
                        for axial in [0.0, depth] {
                            let p = sub(side, scale(n, axial));
                            let missing =
                                work.eval(body.translate(p[0], p[1], p[2]).difference(&expanded))?;
                            assert!(
                                missing.volume().abs() < 1e-7,
                                "missing requested clearance at {p:?}"
                            );
                        }
                    }
                }
                Ok(())
            })
            .unwrap();
        }
    }

    #[test]
    fn pocket_limits_restore_the_complete_nominal_split() {
        let mesh = painted_box([20.0, 10.0, 10.0], 4, false);
        let cfg = LayerConfig {
            min_volume: 0.0,
            ..Default::default()
        };
        let nominal = split_color_layers(&mesh, &cfg).unwrap();
        for (limits, reason) in [
            (
                PocketLimits {
                    directions: 0,
                    ..Default::default()
                },
                "direction_limit",
            ),
            (
                PocketLimits {
                    faces: 0,
                    ..Default::default()
                },
                "face_limit",
            ),
            (
                PocketLimits {
                    time: Duration::ZERO,
                    ..Default::default()
                },
                "time_limit",
            ),
        ] {
            let split = split_with_limits(
                &mesh,
                &LayerConfig {
                    lateral_clearance: 0.15,
                    depth_clearance: 0.15,
                    ..cfg.clone()
                },
                &AtomicBool::new(false),
                limits,
            )
            .unwrap();
            assert_eq!(split.clearance_skipped, Some(reason));
            assert_eq!(split.clearance_volume, 0.0);
            assert_eq!(split.parts, nominal.parts);
            assert!(split.parts.iter().all(|p| watertight(&p.piece.mesh)));
        }
    }

    #[test]
    fn cancel_interrupts_prism_construction() {
        let mesh = painted_box([20.0, 20.0, 10.0], 100, true);
        let triangles: Vec<u32> = (0..20_000).collect();
        let model = Manifold::cube(20.0, 20.0, 10.0, false);
        let cancel = AtomicBool::new(false);
        let result = with_layer_work(&cancel, MAX_LAYER_TIME, |work| {
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    std::thread::sleep(Duration::from_millis(20));
                    cancel.store(true, Ordering::Relaxed);
                });
                tool(
                    &model,
                    &mesh,
                    &triangles,
                    &LayerConfig {
                        min_wall: 0.0,
                        lateral_clearance: 0.15,
                        ..Default::default()
                    },
                    &mut 0,
                    PocketLimits::default(),
                    work,
                )
            })
        });
        assert!(matches!(result, Err(KernelError::Cancelled)));
    }

    /// Full path, including prism generation, pocket subtraction and watertightness checks.
    /// Run with --features manifold --lib dense_wavy_layer_with_play -- --ignored --nocapture.
    #[test]
    #[ignore = "manual Manifold performance proof; 20,000 painted triangles, <60 s per debug run"]
    fn dense_wavy_layer_with_play() {
        let mut mesh = painted_box([40.0, 20.0, 10.0], 100, true);
        for p in &mut mesh.positions {
            p[2] += 0.3
                * (p[0] * std::f64::consts::TAU / 20.0).sin()
                * (p[1] * std::f64::consts::TAU / 17.0).cos();
        }
        assert!(mesh.tri_attr.iter().filter(|&&c| c == 2).count() >= 20_000);
        let distinct: std::collections::BTreeSet<_> = (0..mesh.triangles.len())
            .filter(|&t| mesh.tri_attr[t] == 2)
            .map(|t| {
                let [a, b, c] = mesh.corners(t);
                normalize(cross(sub(b, a), sub(c, a))).map(|v| (v * 1e9).round() as i64)
            })
            .collect();
        assert!(distinct.len() > 1024, "{} directions", distinct.len());
        let cfg = LayerConfig {
            min_volume: 0.0,
            ..Default::default()
        };
        let start = Instant::now();
        let nominal = split_color_layers(&mesh, &cfg).unwrap();
        let without_play = start.elapsed();
        let start = Instant::now();
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                lateral_clearance: 0.15,
                depth_clearance: 0.15,
                ..cfg
            },
        )
        .unwrap();
        let with_play = start.elapsed();
        eprintln!(
            "20,000 painted triangles: without play {without_play:?}, with play {with_play:?}"
        );
        assert!(with_play < Duration::from_secs(60), "{with_play:?}");
        assert_eq!(split.parts.len(), nominal.parts.len());
        assert!((split.parts[1].volume - nominal.parts[1].volume).abs() < 1e-3);
        assert_eq!(split.clearance_skipped, None);
        assert!(split.clearance_volume > 0.0);
        assert!(
            (split.parts.iter().map(|p| p.volume).sum::<f64>() + split.clearance_volume
                - split.input_volume)
                .abs()
                < 1e-3
        );
        assert!(split.parts.iter().all(|p| watertight(&p.piece.mesh)));
    }

    #[test]
    fn pocket_play_keeps_colour_size_and_accounts_for_removed_material() {
        // Half of the top: both a vertical pocket wall and a pocket floor.
        let mesh = painted_box([20.0, 10.0, 10.0], 4, false);
        for (side, depth) in [(0.0, 0.0), (0.2, 0.0), (0.0, 0.1), (0.2, 0.1), (1.0, 1.0)] {
            let split = split_color_layers(
                &mesh,
                &LayerConfig {
                    depth: 1.5,
                    min_volume: 0.0,
                    lateral_clearance: side,
                    depth_clearance: depth,
                    ..Default::default()
                },
            )
            .unwrap();
            assert_eq!(split.parts.len(), 2);
            let (base, colour) = (&split.parts[0], &split.parts[1]);
            assert!((colour.volume - 150.0).abs() < 1e-3);
            assert!((base.volume + colour.volume + split.clearance_volume - 2000.0).abs() < 1e-3);
            let min_removed = (10.0 + side) * 10.0 * (1.5 + depth) - 150.0;
            let max_removed =
                (10.0 + side / (std::f64::consts::PI / 16.0).cos()) * 10.0 * (1.5 + depth) - 150.0;
            assert!(
                split.clearance_volume >= min_removed - 1e-3
                    && split.clearance_volume <= max_removed + 1e-3,
                "{side}/{depth}: {}",
                split.clearance_volume
            );
            for part in &split.parts {
                assert!(watertight(&part.piece.mesh));
            }
            let mut runs = Default::default();
            let base_m = to_manifold(&base.piece, &mut runs).unwrap();
            let colour_m = to_manifold(&colour.piece, &mut runs).unwrap();
            assert!(base_m.intersection(&colour_m).volume().abs() < 1e-6);
            let floor = first_hit(&base_m, [5.0, 5.0, 10.0], [0.0, 0.0, -1.0], 10.0).unwrap();
            assert!((floor - 1.5 - depth).abs() < 1e-4);
            if side > 0.0 {
                let wall = first_hit(&base_m, [10.0, 5.0, 9.5], [1.0, 0.0, 0.0], 10.0).unwrap();
                assert!(wall >= side - 1e-4 && wall <= side * 1.02 + 1e-4);
            }
        }
    }

    #[test]
    fn pocket_play_removes_a_severed_burr_and_accounts_for_all_dust() {
        // The unpainted ledge joins the base just below the nominal pocket floor (z=8.8).
        // Play lowers that floor to 8.65 and severs the ledge's narrow neck at y=0.
        let body = Manifold::cube(20.0, 10.0, 10.0, false)
            .union(&Manifold::cube(0.3, 0.6, 0.2, false).translate(5.0, -0.5, 8.7));
        body.status().unwrap();
        let mut mesh = from_manifold(&body, &Default::default()).unwrap().mesh;
        for t in 0..mesh.triangles.len() {
            mesh.tri_attr[t] = if mesh.corners(t).iter().all(|p| (p[2] - 10.0).abs() < 1e-6) {
                2
            } else {
                1
            };
        }
        let cfg = LayerConfig {
            base_color: Some(1),
            ..Default::default()
        };
        let nominal = split_color_layers(&mesh, &cfg).unwrap();
        let played = split_color_layers(
            &mesh,
            &LayerConfig {
                lateral_clearance: 0.15,
                depth_clearance: 0.15,
                ..cfg
            },
        )
        .unwrap();
        assert_eq!(played.clearance_skipped, None);
        assert_eq!(nominal.parts.len(), 2);
        assert_eq!(played.parts.len(), nominal.parts.len());
        for (before, after) in nominal.parts.iter().zip(&played.parts) {
            assert_eq!(before.solid_volumes.len(), 1);
            assert_eq!(separate_solids(&after.piece).len(), 1);
            assert!(after.solid_volumes.iter().all(|v| *v >= 1.0));
            assert!(watertight(&after.piece.mesh));
        }
        assert_eq!(nominal.parts[1].piece, played.parts[1].piece);
        assert_eq!(nominal.merged_small, played.merged_small);
        assert!((played.parts[0].volume - 20.0 * 10.0 * 8.65).abs() < 1e-3);
        // All of the ledge (0.03 mm³), including the severed tip, is removed from the base.
        assert!((played.clearance_volume - (20.0 * 10.0 * 0.15 + 0.03)).abs() < 1e-3);
        assert!(
            (played.parts.iter().map(|p| p.volume).sum::<f64>() + played.clearance_volume
                - played.input_volume)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn pocket_dust_removal_keeps_larger_islands_and_counts_sub_dust_fragments() {
        let base = compose(&[
            Manifold::cube(20.0, 10.0, 10.0, false),
            Manifold::cube(2.0, 2.0, 2.0, false).translate(30.0, 0.0, 0.0),
            Manifold::cube(0.2, 0.2, 0.3, false).translate(40.0, 0.0, 0.0),
            Manifold::cube(0.1, 0.1, 0.5, false).translate(50.0, 0.0, 0.0),
        ]);
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            let filtered = remove_pocket_dust(&base, work)?;
            assert_eq!(filtered.decompose().len(), 2);
            assert!((filtered.volume() - 2008.0).abs() < 1e-6);
            assert!((base.volume() - filtered.volume() - 0.017).abs() < 1e-6);
            assert!(watertight(
                &from_manifold(&filtered, &Default::default())?.mesh
            ));
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn pocket_play_follows_a_rotated_painted_surface() {
        let mut mesh = painted_box([20.0, 10.0, 10.0], 4, false);
        let cfg = LayerConfig {
            min_volume: 0.0,
            lateral_clearance: 0.2,
            depth_clearance: 0.1,
            ..Default::default()
        };
        let before = split_color_layers(&mesh, &cfg).unwrap();
        let (s, c) = 0.73_f64.sin_cos();
        for p in &mut mesh.positions {
            *p = [
                p[0] * c - p[2] * s + 100.0,
                p[1] + 30.0,
                p[0] * s + p[2] * c + 20.0,
            ];
        }
        let after = split_color_layers(&mesh, &cfg).unwrap();
        assert!((before.clearance_volume - after.clearance_volume).abs() < 1e-3);
        for (a, b) in before.parts.iter().zip(&after.parts) {
            assert!((a.volume - b.volume).abs() < 1e-3);
            assert!(watertight(&b.piece.mesh));
        }
    }

    #[test]
    fn rejected_colour_crumbs_create_no_pockets() {
        let mesh = painted_box([20.0, 10.0, 10.0], 4, false);
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                min_volume: 500.0,
                lateral_clearance: 0.2,
                depth_clearance: 0.1,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(split.parts.len(), 1);
        assert_eq!(split.clearance_volume, 0.0);
        assert!((split.parts[0].volume - 2000.0).abs() < 1e-3);
    }

    #[test]
    fn pocket_play_rejects_nonfinite_negative_and_excessive_values() {
        let mesh = painted_box([20.0, 10.0, 10.0], 4, false);
        for bad in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
            for (lateral_clearance, depth_clearance) in [(bad, 0.0), (0.0, bad)] {
                assert!(split_color_layers(
                    &mesh,
                    &LayerConfig {
                        lateral_clearance,
                        depth_clearance,
                        ..Default::default()
                    }
                )
                .is_err());
            }
        }
    }

    #[test]
    fn pegs_bridge_depth_play_and_balance_volume_even_without_peg_clearance() {
        let mesh = painted_box([40.0, 40.0, 10.0], 4, true);
        for gap in [0.0, 0.15] {
            for play in [0.0, 0.15] {
                let cfg = LayerConfig {
                    depth_clearance: gap,
                    peg_clearance: play,
                    min_volume: 0.0,
                    base_color: Some(1),
                    ..Default::default()
                };
                let nominal = split_color_layers(&mesh, &cfg).unwrap();
                let pinned = split_color_layers(&mesh, &LayerConfig { pegs: true, ..cfg }).unwrap();
                assert_eq!(pinned.pegs_skipped, None);
                assert_eq!(pinned.pegs_placed, 9);
                assert_eq!(pinned.pegs_islands_without, 0);
                assert!(pinned.parts.iter().all(|p| watertight(&p.piece.mesh)));
                assert_eq!(separate_solids(&pinned.parts[1].piece).len(), 1);
                let area = 16.0 * 1.5_f64.powi(2) * (std::f64::consts::TAU / 32.0).sin();
                let added = pinned.parts[1].volume - nominal.parts[1].volume;
                assert!((added - 9.0 * area * (2.0 + gap)).abs() < 1e-3);
                let removed = nominal.parts[0].volume - pinned.parts[0].volume;
                assert!(
                    (pinned.removed_volume - nominal.removed_volume - removed).abs()
                        + (pinned.added_volume - added).abs()
                        < 1e-3
                );
                if play == 0.0 {
                    assert!((pinned.clearance_volume - nominal.clearance_volume).abs() < 1e-3);
                }
                assert!(
                    (pinned.parts.iter().map(|p| p.volume).sum::<f64>() + pinned.removed_volume
                        - pinned.input_volume
                        - pinned.added_volume)
                        .abs()
                        < 1e-3
                );
                let mut runs = Default::default();
                let base = to_manifold(&pinned.parts[0].piece, &mut runs).unwrap();
                let colour = to_manifold(&pinned.parts[1].piece, &mut runs).unwrap();
                assert!(base.intersection(&colour).volume().abs() < 1e-6);
            }
        }
    }

    #[test]
    fn pegs_follow_rotated_floors_and_never_join_separate_islands() {
        let mut mesh = painted_box([40.0, 40.0, 10.0], 4, true);
        for t in 0..mesh.triangles.len() {
            if mesh.corners(t).iter().all(|p| p[2].abs() < 1e-9) {
                mesh.tri_attr[t] = 2;
            }
        }
        let cfg = LayerConfig {
            pegs: true,
            base_color: Some(1),
            peg_spacing: 15.0,
            ..Default::default()
        };
        let before = split_color_layers(&mesh, &cfg).unwrap();
        assert_eq!(before.pegs_islands_without, 0);
        assert_eq!(before.parts[1].solid_volumes.len(), 2);
        let (sin, cos) = 0.7_f64.sin_cos();
        for p in &mut mesh.positions {
            *p = [cos * p[0] - sin * p[2], p[1], sin * p[0] + cos * p[2]];
        }
        let after = split_color_layers(&mesh, &cfg).unwrap();
        assert_eq!(after.pegs_islands_without, 0);
        assert_eq!(after.parts[1].solid_volumes.len(), 2);
        assert!(after.parts.iter().all(|p| watertight(&p.piece.mesh)));
        assert!(after.pegs_placed > 0);
    }

    #[test]
    fn pegs_count_small_and_thin_islands_without_piercing_the_base() {
        for gap in [0.0, 0.15] {
            for size in [[8.0, 8.0, 10.0], [20.0, 20.0, 3.5]] {
                let mesh = painted_box(size, 2, true);
                let cfg = LayerConfig {
                    pegs: true,
                    lateral_clearance: gap,
                    depth_clearance: gap,
                    min_volume: 0.0,
                    base_color: Some(1),
                    ..Default::default()
                };
                let split = split_color_layers(&mesh, &cfg).unwrap();
                assert_eq!(split.pegs_placed, 0);
                assert_eq!(split.pegs_islands_without, 1);
                assert_eq!(split.pegs_skipped, None);
                assert_eq!(split.peg_diagnostics.len(), 1);
                let d = &split.peg_diagnostics[0];
                assert_eq!(
                    d.reason,
                    if size[0] == 8.0 {
                        "too_small"
                    } else {
                        "base_too_thin"
                    }
                );
                assert!(d.rejection_counts[d.reason] > 0);
                assert!(d.position.is_some());
                assert!(d.normal_deviation_deg.unwrap() < 1e-6);
                if size[2] == 3.5 {
                    assert!((d.base_thickness_mm.unwrap() - (2.3 - gap)).abs() < 1e-4);
                }
                let nominal =
                    split_color_layers(&mesh, &LayerConfig { pegs: false, ..cfg }).unwrap();
                assert_eq!(split.parts, nominal.parts);
                assert_eq!(split.clearance_volume, nominal.clearance_volume);
                assert_eq!(split.clearance_skipped, nominal.clearance_skipped);
                assert_eq!(split.merged_small, nominal.merged_small);
                assert_eq!(split.merged_volume, nominal.merged_volume);
            }
        }
    }

    #[test]
    fn disabled_pegs_preserve_exact_vertices_triangles_and_part_metadata() {
        let mesh = painted_box([20.0, 20.0, 10.0], 4, true);
        let cfg = LayerConfig {
            lateral_clearance: 0.15,
            depth_clearance: 0.15,
            ..Default::default()
        };
        let before = split_color_layers(&mesh, &cfg).unwrap();
        let after = split_color_layers(
            &mesh,
            &LayerConfig {
                pegs: false,
                peg_diameter: 8.0,
                peg_length: 10.0,
                peg_spacing: 30.0,
                ..cfg
            },
        )
        .unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn pegs_follow_the_actual_floor_after_clearance_fallback() {
        let mesh = painted_box([20.0, 20.0, 10.0], 2, true);
        let cfg = LayerConfig {
            pegs: true,
            depth_clearance: 0.15,
            peg_clearance: 0.0,
            ..Default::default()
        };
        let split = split_with_limits(
            &mesh,
            &cfg,
            &AtomicBool::new(false),
            PocketLimits {
                faces: 0,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(split.clearance_skipped, Some("face_limit"));
        assert_eq!(split.pegs_skipped, None);
        assert!(split.pegs_placed > 0);
        assert!(split.clearance_volume.abs() < 1e-3);
        let nominal = split_color_layers(
            &mesh,
            &LayerConfig {
                depth_clearance: 0.0,
                ..cfg
            },
        )
        .unwrap();
        assert_eq!(split.parts, nominal.parts);
    }

    #[test]
    fn peg_failure_keeps_the_complete_unpinned_result() {
        let mesh = painted_box([20.0, 20.0, 10.0], 2, true);
        let nominal = split_color_layers(&mesh, &LayerConfig::default()).unwrap();
        let split = split_with_limits(
            &mesh,
            &LayerConfig {
                pegs: true,
                ..Default::default()
            },
            &AtomicBool::new(false),
            PocketLimits {
                time: Duration::ZERO,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(split.pegs_skipped, Some("resource_limit"));
        assert_eq!(split.peg_diagnostics.len(), split.pegs_islands_without);
        assert_eq!(split.peg_diagnostics[0].reason, "resource_limit");
        assert_eq!(split.peg_diagnostics[0].base_thickness_mm, None);
        assert_eq!(split.clearance_skipped, nominal.clearance_skipped);
        assert_eq!(split.merged_small, nominal.merged_small);
        assert_eq!(split.merged_volume, nominal.merged_volume);
        assert_eq!(split.pegs_placed, 0);
        assert_eq!(split.pegs_islands_without, 1);
        assert_eq!(split.parts, nominal.parts);
    }

    #[test]
    fn peg_parameters_reject_nonfinite_and_out_of_range_values() {
        let mesh = painted_box([20.0, 20.0, 10.0], 2, true);
        for field in 0..4 {
            for bad in [-0.01, 101.0, f64::NAN, f64::INFINITY] {
                let mut cfg = LayerConfig::default();
                match field {
                    0 => cfg.peg_diameter = bad,
                    1 => cfg.peg_length = bad,
                    2 => cfg.peg_clearance = bad,
                    _ => cfg.peg_spacing = bad,
                }
                assert!(split_color_layers(&mesh, &cfg).is_err());
            }
        }
    }

    #[test]
    fn painted_top_becomes_a_slab_of_the_layer_depth() {
        let mesh = painted_box([20.0, 10.0, 10.0], 4, true);
        let cfg = LayerConfig {
            depth: 1.5,
            min_wall: 0.8,
            min_volume: 1.0,
            ..Default::default()
        };
        let split = split_color_layers(&mesh, &cfg).unwrap();
        assert_eq!(split.parts.len(), 2);
        let (base, top) = (&split.parts[0], &split.parts[1]);
        assert!(base.base && base.color == 1 && !top.base && top.color == 2);
        // 20 × 10 × 1.5 on top, the rest below; nothing lost, nothing doubled.
        assert!((top.volume - 300.0).abs() < 0.5, "{}", top.volume);
        assert!((base.volume - 1700.0).abs() < 0.5, "{}", base.volume);
        assert!((top.volume + base.volume - split.input_volume).abs() < 1e-3);
        assert!(watertight(&top.piece.mesh) && watertight(&base.piece.mesh));
        assert!(
            (top.thickness.thinnest - 1.5).abs() < 0.05,
            "{:?}",
            top.thickness
        );
        assert!(top.thickness.thin_area < 1.0);
        // The painted surface is on the colour part, in its colour; inner faces carry it too.
        assert!((top.outer_area - (200.0 + 2.0 * (20.0 + 10.0) * 1.5)).abs() < 1.0);
        assert!(top.piece.mesh.tri_attr.iter().all(|&a| a == 2 || a == 1));
        assert!(top
            .piece
            .faces
            .iter()
            .zip(&top.piece.mesh.tri_attr)
            .all(|(f, a)| f.is_surface() || *a == 2));
        assert!(base
            .piece
            .faces
            .iter()
            .zip(&base.piece.mesh.tri_attr)
            .all(|(f, a)| f.is_surface() || *a == 1));
    }

    #[test]
    fn a_thin_plate_goes_to_the_colour_as_a_whole() {
        // 1.6 mm plate, painted on top: 1.2 mm of colour would leave a 0.4 mm skin.
        let mesh = painted_box([20.0, 10.0, 1.6], 4, false);
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                min_volume: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(split.parts.len(), 2);
        let (base, top) = (&split.parts[0], &split.parts[1]);
        // Half of the top is painted: that half of the plate is colour through and through.
        assert!(
            (top.volume - 10.0 * 10.0 * 1.6).abs() < 0.5,
            "{}",
            top.volume
        );
        assert!(
            (base.volume - 10.0 * 10.0 * 1.6).abs() < 0.5,
            "{}",
            base.volume
        );
        assert!(split.through_triangles > 0);
        assert!(
            (top.thickness.thinnest - 1.6).abs() < 0.05,
            "{:?}",
            top.thickness
        );
        assert!(watertight(&top.piece.mesh) && watertight(&base.piece.mesh));
    }

    #[test]
    fn crumbs_stay_with_the_base_and_thin_layers_are_reported() {
        let mut mesh = painted_box([20.0, 10.0, 10.0], 8, false);
        // Only one small square stays painted: 2.5 × 1.25 mm, 0.3 mm deep = under 1 mm³.
        let mut first = true;
        for t in 0..mesh.triangles.len() {
            if mesh.tri_attr[t] == 2 {
                let [a, b, c] = mesh.corners(t);
                let keep = [a, b, c]
                    .iter()
                    .all(|p| p[0] <= 2.5 + 1e-9 && p[1] <= 1.25 + 1e-9);
                if !keep {
                    mesh.tri_attr[t] = 1;
                } else {
                    first = false;
                }
            }
        }
        assert!(!first);
        let cfg = LayerConfig {
            depth: 0.3,
            min_wall: 0.8,
            min_volume: 5.0,
            ..Default::default()
        };
        let split = split_color_layers(&mesh, &cfg).unwrap();
        assert_eq!(split.parts.len(), 1, "the crumb is no part");
        assert!(split.parts[0].base);
        assert_eq!(split.merged_small, 1);
        assert!((split.parts[0].volume - 2000.0).abs() < 1e-3);
        // With a smaller limit the thin layer is a part, and the check names it.
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                min_volume: 0.5,
                ..cfg
            },
        )
        .unwrap();
        assert_eq!(split.parts.len(), 2);
        let layer = &split.parts[1];
        assert!(layer.thickness.thinnest < 0.35 && layer.thickness.thin_area > 3.0);
        // Thin because of the cut: the model is 10 mm thick there.
        assert!(
            layer.thickness.model_thin_area < 1e-6,
            "{:?}",
            layer.thickness
        );
    }

    #[test]
    fn thin_spots_of_the_model_itself_are_told_apart() {
        // A 0.5 mm plate, half of its top painted: the colour goes through, and it is thin
        // because the model is; no layer depth changes that.
        let mesh = painted_box([20.0, 10.0, 0.5], 4, false);
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                min_volume: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
        let top = split.parts.iter().find(|p| !p.base).unwrap();
        let t = top.thickness;
        assert!(t.thinnest < 0.55 && t.thin_area > 150.0, "{t:?}");
        assert!(t.model_thin_area > 0.9 * t.thin_area, "{t:?}");
    }

    #[test]
    fn two_colours_share_no_material() {
        let mut mesh = painted_box([20.0, 10.0, 10.0], 4, true);
        // Top in colour 2, the side x = 20 in colour 3: their layers meet along an edge.
        for t in 0..mesh.triangles.len() {
            let [a, b, c] = mesh.corners(t);
            if [a, b, c].iter().all(|p| (p[0] - 20.0).abs() < 1e-9) {
                mesh.tri_attr[t] = 3;
            }
        }
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                depth: 2.0,
                min_volume: 1.0,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            split.parts.iter().map(|p| p.color).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        let total: f64 = split.parts.iter().map(|p| p.volume).sum();
        assert!((total - 2000.0).abs() < 1e-3, "{total}");
        assert!(split.parts.iter().all(|p| watertight(&p.piece.mesh)));
        // Colour 2 was first and takes the whole top slab; colour 3 what is left of the side.
        assert!((split.parts[1].volume - 400.0).abs() < 1.0);
        assert!((split.parts[2].volume - 2.0 * 10.0 * 8.0).abs() < 1.0);
    }

    #[test]
    fn solids_of_a_part_come_apart() {
        let mut mesh = painted_box([20.0, 10.0, 10.0], 4, true);
        // Top and bottom painted: two slabs of colour 2 that do not touch.
        for t in 0..mesh.triangles.len() {
            let [a, b, c] = mesh.corners(t);
            if [a, b, c].iter().all(|p| p[2].abs() < 1e-9) {
                mesh.tri_attr[t] = 2;
            }
        }
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                depth: 1.0,
                min_volume: 1.0,
                // The base is the middle, although the painted area is larger than any side.
                base_color: Some(1),
                ..Default::default()
            },
        )
        .unwrap();
        let colour = split.parts.iter().find(|p| !p.base).unwrap();
        assert_eq!(colour.solid_volumes.len(), 2);
        let pieces = separate_solids(&colour.piece);
        assert_eq!(pieces.len(), 2);
        assert!(pieces
            .iter()
            .all(|p| (p.mesh.signed_volume() - 200.0).abs() < 0.5 && watertight(&p.mesh)));
    }
}
