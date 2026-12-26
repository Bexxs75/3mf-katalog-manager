//! Separation into one closed solid per colour.
//!
//! The mesh is taken apart group by group ("peeling"): the triangles of one group (a colour,
//! an island or a selection) are cut out along their border loops, the loops are spanned
//! with new faces, and the same faces, reversed, close the remainder. The remainder is again
//! a closed painted mesh and the next group is peeled from it. The new faces of the
//! remainder are given to the groups they border on, so a later cut runs through them.
//!
//! Consequences: every cut face exists twice with opposite orientation (the parts fit, their
//! signed volumes add up to the original exactly), every original triangle ends up in
//! exactly one part, and no boolean operation is needed. What is *not* guaranteed is that a
//! cut face stays inside the solid when the border loop is far from flat; see
//! [`CutFace::planarity`] and [`crate::sample_winding`].

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;

use splitter_mesh::math::{add, cross, dist, dot, length, scale, sub, Vec3};
use splitter_mesh::{Mesh, Topology};

use crate::cap::{
    add_key, fan_cap, fan_folds, group_loops, inner_point, loop_geom, planar_cap, simple_loops,
    sunk_cap, Frame, LoopGeom,
};
use crate::islands::{IslandId, Islands};
use crate::loops::{border_loops, components, local_adjacency};
use crate::NONE;

/// What becomes a part of its own.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Grouping {
    /// All areas of one colour together (they may still fall apart into several solids).
    #[default]
    ByColor,
    /// Every island on its own.
    ByIsland,
    /// Only the given islands are cut out; everything else stays one multi-colour part.
    Selected(Vec<IslandId>),
}

/// How a border loop is spanned.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CapStyle {
    /// Triangulate in the best-fitting plane (nested loops as outline plus holes); fan where
    /// that is not possible.
    #[default]
    Planar,
    /// Always a fan around the loop's centre.
    Fan,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InterlockConfig {
    /// Height of the key in mm.
    pub key_height: f64,
    /// Key radius as a share of the distance from the key centre to the outline (0..1).
    pub key_fraction: f64,
    /// No key below this radius (mm); the face is then a plain patch.
    pub min_key_radius: f64,
    pub max_key_radius: f64,
    /// Corners of the key (3 = triangle, 4 = square, many = round).
    pub sides: u32,
    /// Play in mm: the key is made smaller by this amount on every side and at its top; the
    /// socket keeps the nominal size. `0.0` gives faces that match exactly.
    pub clearance: f64,
}

impl Default for InterlockConfig {
    fn default() -> Self {
        Self {
            key_height: 2.0,
            key_fraction: 0.5,
            min_key_radius: 1.5,
            max_key_radius: 8.0,
            sides: 6,
            clearance: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum CutMethod {
    /// Close the cut with a face along the colour border.
    #[default]
    Patch,
    /// Like patch, with a key on one part and the matching socket in the other wherever the
    /// face is large enough and borders on a single other part.
    Interlock(InterlockConfig),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplitConfig {
    pub grouping: Grouping,
    pub method: CutMethod,
    pub cap_style: CapStyle,
    /// Depth in mm by which the cut face is sunk into the body where a colour area would
    /// otherwise get no thickness (a painted area on a flat or slightly curved surface with
    /// a single border). `0.0` switches this off; such areas then become flat shells.
    pub inlay_depth: f64,
    /// Budget for the "is this point inside the model" tests that guard inlays and keys, in
    /// triangle visits. When it is used up, inlays and keys are built without the test and
    /// counted in [`SplitReport::unverified_cuts`].
    pub inside_check_budget: f64,
    /// Join the islands of inverted parts ([`ColorPart::inverted`]) to their neighbour and
    /// split again, so that no part has a cut face outside the body.
    pub merge_inverted: bool,
}

impl Default for SplitConfig {
    fn default() -> Self {
        Self {
            grouping: Grouping::ByColor,
            method: CutMethod::Patch,
            cap_style: CapStyle::Planar,
            inlay_depth: 0.0,
            inside_check_budget: 2.0e9,
            merge_inverted: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CapKind {
    /// Triangulated in the loop's plane.
    Planar,
    /// Fan around the loop's centre.
    Fan,
    /// Sunk into the body ([`SplitConfig::inlay_depth`]).
    Inlay,
    /// Planar with key and socket.
    Interlock,
}

/// One cut: the face(s) spanning an outline and its holes.
#[derive(Debug, Clone, PartialEq)]
pub struct CutFace {
    pub id: u32,
    pub kind: CapKind,
    /// Largest distance of the outline from its best-fitting plane, relative to its
    /// diameter. Near 0 = flat cut; large values mean the face may leave the solid.
    pub planarity: f64,
    /// Length of the outline and its holes in mm.
    pub length: f64,
    /// `true` for a fan that overlaps itself (strongly non-convex outline).
    pub folded: bool,
    /// Volume in mm³ lost to the play of the key ([`InterlockConfig::clearance`]).
    pub clearance_volume: f64,
    /// Index into [`SplitResult::parts`] of the part that was cut out here.
    pub part_a: usize,
    /// The parts on the other side of the face.
    pub parts_b: Vec<usize>,
}

/// Closed curve on a part where its outer surface meets a cut face.
#[derive(Debug, Clone, PartialEq)]
pub struct BoundaryLoop {
    /// Vertex numbers of the part's mesh, in the direction of the outer surface's border
    /// (surface to the left, seen from outside).
    pub vertices: Vec<u32>,
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ColorPart {
    /// Colour of the part (for a multi-colour part the one with the largest area).
    pub color: u32,
    /// The solid. Triangles `0..outer_triangles` are original surface with their colour in
    /// `tri_attr`; the rest are cut faces with the part colour.
    pub mesh: Mesh,
    pub island_ids: Vec<IslandId>,
    pub boundary_loops: Vec<BoundaryLoop>,
    pub outer_triangles: usize,
    /// Triangle of the input mesh per outer triangle.
    pub source_triangles: Vec<u32>,
    /// Cut ([`CutFace::id`]) per cut-face triangle.
    pub cut_ids: Vec<u32>,
    /// Parts that share a cut with this one.
    pub neighbors: Vec<usize>,
    /// Signed volume in mm³.
    pub volume: f64,
    pub outer_area: f64,
    pub cut_area: f64,
    /// Every edge is shared by exactly two triangles in opposite directions.
    pub watertight: bool,
    /// More than one colour on the outer surface.
    pub mixed: bool,
    /// Passed through without cutting because this piece of the input is not a closed
    /// manifold surface.
    pub unsplit: bool,
    /// Clearly negative volume: a cut face lies outside the body, typically over a painted
    /// recess (engraved lettering) whose cut spans the opening. Topologically fine, but the
    /// part is not printable as it is; a larger [`SplitConfig::inlay_depth`] or keeping the
    /// area with its neighbour helps. See [`SplitWarning::InvertedParts`].
    pub inverted: bool,
}

/// Volumes within this of zero count as flat (`area` = whole surface of the part, mm²).
pub(crate) fn flat_tolerance(area: f64) -> f64 {
    1e-6 * area.powf(1.5)
}

impl ColorPart {
    /// Rough thickness in mm: twice the volume over the whole surface (exact for a wide
    /// plate).
    pub fn mean_thickness(&self) -> f64 {
        let a = self.outer_area + self.cut_area;
        if a > 0.0 {
            2.0 * self.volume.abs() / a
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum SplitWarning {
    /// A connected piece of the input is open or non-manifold and was passed through whole.
    UnsplitComponent {
        triangles: usize,
        first_triangle: u32,
    },
    /// Nested loops could not be triangulated as outline with holes and were capped one by
    /// one; the faces overlap.
    NestedLoopsCappedSeparately { loops: usize },
    /// An enclosed void could not be assigned to a surrounding solid.
    LooseCavity { part: usize },
    /// Parts without volume (flat shells); consider [`SplitConfig::inlay_depth`].
    FlatParts { count: usize },
    /// Parts with clearly negative volume ([`ColorPart::inverted`]), by index.
    InvertedParts { parts: Vec<usize> },
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SplitReport {
    /// Signed volume of the input that took part in the split.
    pub input_volume: f64,
    /// Sum of the signed volumes of the split parts.
    pub parts_volume: f64,
    /// Volume given up for the play of keys; `input_volume = parts_volume + clearance_volume`.
    pub clearance_volume: f64,
    pub planar_cuts: usize,
    pub fan_cuts: usize,
    pub inlay_cuts: usize,
    pub interlock_cuts: usize,
    /// Cuts where a key was wanted but did not fit.
    pub interlock_refused: usize,
    /// Places where an inlay was called for but would have left the body.
    pub inlay_refused: usize,
    /// Inlays and keys built without the inside test (budget used up).
    pub unverified_cuts: usize,
    pub folded_fans: usize,
    /// Zero-area triangles in cut faces (vertices in a straight line on an outline).
    pub zero_area_cut_triangles: usize,
    /// Cuts whose outline is clearly not flat (`planarity > 0.1`).
    pub nonplanar_cuts: usize,
    /// Islands joined to a neighbour because their part came out inverted
    /// ([`SplitConfig::merge_inverted`]), ascending.
    pub merged_islands: Vec<IslandId>,
    /// Re-splits that took.
    pub merge_rounds: usize,
    pub warnings: Vec<SplitWarning>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SplitResult {
    /// Ascending by colour, then by first source triangle.
    pub parts: Vec<ColorPart>,
    pub cuts: Vec<CutFace>,
    pub report: SplitReport,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SplitError {
    /// Vertex numbers out of range or `tri_attr` of the wrong length.
    InvalidMesh,
    /// The islands were not computed for this mesh.
    IslandsMismatch,
    /// A selected island does not exist.
    UnknownIsland(IslandId),
    /// An internal consistency check failed; the input is returned untouched.
    Internal(&'static str),
}

impl fmt::Display for SplitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SplitError::InvalidMesh => write!(f, "mesh has invalid vertex numbers or attributes"),
            SplitError::IslandsMismatch => write!(f, "islands do not belong to this mesh"),
            SplitError::UnknownIsland(i) => write!(f, "island {i} does not exist"),
            SplitError::Internal(what) => write!(f, "internal error: {what}"),
        }
    }
}

impl std::error::Error for SplitError {}

/// Generalised winding number of `p` with respect to the given triangles.
pub(crate) fn winding(pos: &[Vec3], tris: impl Iterator<Item = [u32; 3]>, p: Vec3) -> f64 {
    let mut s = 0.0;
    for t in tris {
        let a = sub(pos[t[0] as usize], p);
        let b = sub(pos[t[1] as usize], p);
        let c = sub(pos[t[2] as usize], p);
        let (la, lb, lc) = (length(a), length(b), length(c));
        let num = dot(a, cross(b, c));
        let den = la * lb * lc + dot(a, b) * lc + dot(b, c) * la + dot(c, a) * lb;
        s += 2.0 * num.atan2(den);
    }
    s / (4.0 * std::f64::consts::PI)
}

fn tri_volume6(pos: &[Vec3], t: [u32; 3]) -> f64 {
    dot(
        pos[t[0] as usize],
        cross(pos[t[1] as usize], pos[t[2] as usize]),
    )
}

fn tri_area(pos: &[Vec3], t: [u32; 3]) -> f64 {
    0.5 * length(cross(
        sub(pos[t[1] as usize], pos[t[0] as usize]),
        sub(pos[t[2] as usize], pos[t[0] as usize]),
    ))
}

#[derive(Clone, Copy)]
struct PartTri {
    v: [u32; 3],
    src: u32,
    cut: u32,
}

struct Built {
    region: Vec<[u32; 3]>,
    /// Faces of the other side, already reversed.
    rest: Vec<[u32; 3]>,
    kind: CapKind,
    folded: bool,
    clearance_volume: f64,
}

struct State<'a> {
    mesh: &'a Mesh,
    topo: Topology,
    cfg: &'a SplitConfig,
    pos: Vec<Vec3>,
    tris: Vec<[u32; 3]>,
    group: Vec<u32>,
    src: Vec<u32>,
    cut: Vec<u32>,
    /// Latest cut-face triangle per directed edge.
    cap_dir: HashMap<(u32, u32), u32>,
    budget: f64,
    report: SplitReport,
    cuts: Vec<CutFace>,
}

impl State<'_> {
    /// The live triangle that holds the directed edge `a -> b`.
    fn holder(&self, a: u32, b: u32) -> Option<u32> {
        if let Some(&t) = self.cap_dir.get(&(a, b)) {
            return Some(t);
        }
        let nv = self.topo.vertex_count() as u32;
        if a >= nv || b >= nv {
            return None;
        }
        let e = self.topo.find_edge(a, b)?;
        self.topo
            .edge_half_edges(e)
            .iter()
            .copied()
            .find(|&h| self.topo.half_edge_vertices(h) == (a, b))
            .map(|h| h / 3)
    }

    /// `true` if no edge of the new face (other than the loop edges) exists already; such a
    /// face would make an edge with four triangles.
    fn chords_free(&self, tris: &[[u32; 3]], rings: &[&[u32]]) -> bool {
        let mut ring_edges: HashSet<(u32, u32)> = HashSet::new();
        for ring in rings {
            for i in 0..ring.len() {
                let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                ring_edges.insert((a.min(b), a.max(b)));
            }
        }
        let nv = self.topo.vertex_count() as u32;
        for t in tris {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                if ring_edges.contains(&(a.min(b), a.max(b))) {
                    continue;
                }
                if a < nv && b < nv && self.topo.find_edge(a, b).is_some() {
                    return false;
                }
                if self.cap_dir.contains_key(&(a, b)) || self.cap_dir.contains_key(&(b, a)) {
                    return false;
                }
            }
        }
        true
    }

    /// Inside test against the input mesh. `None` when the budget is used up.
    fn inside(&mut self, points: &[Vec3]) -> Option<bool> {
        let cost = self.mesh.triangles.len() as f64 * points.len() as f64;
        if self.budget < cost {
            return None;
        }
        self.budget -= cost;
        Some(
            points.iter().all(|&p| {
                winding(&self.mesh.positions, self.mesh.triangles.iter().copied(), p) > 0.5
            }),
        )
    }

    /// Spans one outline (with holes). `heights` gives the lowest and highest point of the
    /// region piece relative to the outline plane if an inlay may be used here.
    fn build_cut(
        &mut self,
        rings: &[&[u32]],
        geom: &LoopGeom,
        heights: Option<(f64, f64)>,
        single_neighbor: bool,
    ) -> Option<Built> {
        let frame = Frame::new(geom.centroid, geom.normal);
        let mut flat: Option<Vec<[u32; 3]>> = None;
        if self.cfg.cap_style == CapStyle::Planar && geom.area > 0.0 {
            if let Some(cap) = planar_cap(&self.pos, &frame, rings, 0) {
                if self.chords_free(&cap.tris, rings) {
                    self.report.zero_area_cut_triangles += cap.filled;
                    flat = Some(cap.tris);
                }
            }
        }
        let planar = flat.is_some();
        let (flat, folded) = match flat {
            Some(f) => (f, false),
            None => {
                if rings.len() > 1 {
                    return None; // caller caps the loops one by one
                }
                let folded = fan_folds(&self.pos, rings[0], geom);
                (fan_cap(&mut self.pos, rings[0]), folded)
            }
        };
        let reversed = |tris: &[[u32; 3]]| tris.iter().map(|t| [t[0], t[2], t[1]]).collect();

        // Inlay: the region is flat on its outline, give the part some depth.
        let depth = self.cfg.inlay_depth;
        if let (true, Some((lowest, highest))) = (depth > 0.0 && geom.area > 0.0, heights) {
            if highest < depth {
                let offset = scale(frame.n, -(depth - lowest.min(0.0)));
                let mut probes: Vec<Vec3> = vec![add(geom.centroid, offset)];
                let ring = rings[0];
                for k in 0..4.min(ring.len()) {
                    let v = ring[k * ring.len() / 4.min(ring.len())];
                    // Slightly towards the centre, the wall itself lies on the surface side.
                    let p = self.pos[v as usize];
                    let inwards = add(p, scale(sub(geom.centroid, p), 0.05));
                    probes.push(add(inwards, offset));
                }
                // The centre of a ring-shaped outline lies in its hole.
                if rings.len() > 1 {
                    probes.remove(0);
                }
                let ok = self.inside(&probes);
                if ok == Some(false) {
                    self.report.inlay_refused += 1;
                } else {
                    if ok.is_none() {
                        self.report.unverified_cuts += 1;
                    }
                    let region = sunk_cap(&mut self.pos, &flat, rings, offset);
                    return Some(Built {
                        rest: reversed(&region),
                        region,
                        kind: CapKind::Inlay,
                        folded,
                        clearance_volume: 0.0,
                    });
                }
            }
        }

        if let (CutMethod::Interlock(key), true, true) = (&self.cfg.method, planar, single_neighbor)
        {
            let key = key.clone();
            match self.build_interlock(rings, &frame, &flat, &key) {
                Some(built) => return Some(built),
                None => self.report.interlock_refused += 1,
            }
        }

        Some(Built {
            rest: reversed(&flat),
            region: flat,
            kind: if planar {
                CapKind::Planar
            } else {
                CapKind::Fan
            },
            folded,
            clearance_volume: 0.0,
        })
    }

    fn build_interlock(
        &mut self,
        rings: &[&[u32]],
        frame: &Frame,
        flat: &[[u32; 3]],
        key: &InterlockConfig,
    ) -> Option<Built> {
        let sides = key.sides.clamp(3, 64) as usize;
        let rings2: Vec<Vec<[f64; 2]>> = rings
            .iter()
            .map(|r| r.iter().map(|&v| frame.to2(self.pos[v as usize])).collect())
            .collect();
        let mut candidates: Vec<[f64; 2]> = flat
            .iter()
            .map(|t| {
                let p: Vec<[f64; 2]> = t.iter().map(|&v| frame.to2(self.pos[v as usize])).collect();
                [
                    (p[0][0] + p[1][0] + p[2][0]) / 3.0,
                    (p[0][1] + p[1][1] + p[2][1]) / 3.0,
                ]
            })
            .collect();
        // Centroids of ear-clipped triangles hug the outline; a grid finds the middle.
        let (mut lo, mut hi) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &rings2[0] {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        const GRID: usize = 24;
        for i in 0..=GRID {
            for j in 0..=GRID {
                let (fx, fy) = (i as f64 / GRID as f64, j as f64 / GRID as f64);
                candidates.push([lo[0] + fx * (hi[0] - lo[0]), lo[1] + fy * (hi[1] - lo[1])]);
            }
        }
        let (centre, room) = inner_point(&rings2, &candidates)?;
        let radius = (room * key.key_fraction.clamp(0.05, 0.9)).min(key.max_key_radius);
        let play = key.clearance.max(0.0);
        if radius < key.min_key_radius || key.key_height <= play || radius <= 2.0 * play {
            return None;
        }
        let polygon = |r: f64| -> Vec<Vec3> {
            (0..sides)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / sides as f64;
                    frame.to3([centre[0] + r * a.cos(), centre[1] + r * a.sin()])
                })
                .collect()
        };
        // Into the remainder first (the cut-out part gets the key), else the other way.
        let mut direction = None;
        let mut verified = true;
        for sign in [-1.0, 1.0] {
            let off = scale(frame.n, sign * key.key_height);
            let mut probes: Vec<Vec3> = polygon(radius).into_iter().map(|p| add(p, off)).collect();
            probes.push(add(frame.to3(centre), off));
            match self.inside(&probes) {
                Some(true) => {
                    direction = Some(sign);
                    break;
                }
                Some(false) => {}
                None => {
                    verified = false;
                    direction = Some(sign);
                    break;
                }
            }
        }
        let sign = direction?;
        let first_new = self.pos.len();
        let face = |state: &mut Self, r: f64, h: f64| -> Option<Vec<[u32; 3]>> {
            let start = state.pos.len() as u32;
            state.pos.extend(polygon(r));
            let ring: Vec<u32> = (start..start + sides as u32).collect();
            let mut all: Vec<&[u32]> = rings.to_vec();
            all.push(&ring);
            let cap = planar_cap(&state.pos, frame, &all, 1)?;
            if !state.chords_free(&cap.tris, &all) {
                return None;
            }
            let mut tris = cap.tris;
            add_key(&mut state.pos, &mut tris, &ring, scale(frame.n, sign * h));
            Some(tris)
        };
        // sign < 0: the key grows out of the cut-out part, which is then the smaller one.
        let (region_size, rest_size) = if play == 0.0 {
            ((radius, key.key_height), (radius, key.key_height))
        } else if sign < 0.0 {
            (
                (radius - play, key.key_height - play),
                (radius, key.key_height),
            )
        } else {
            (
                (radius, key.key_height),
                (radius - play, key.key_height - play),
            )
        };
        let region = face(self, region_size.0, region_size.1);
        let rest = match &region {
            None => None,
            Some(region) if play == 0.0 => Some(region.clone()),
            Some(_) => face(self, rest_size.0, rest_size.1),
        };
        let (Some(region), Some(rest)) = (region, rest) else {
            self.pos.truncate(first_new);
            return None;
        };
        let rest: Vec<[u32; 3]> = rest.iter().map(|t| [t[0], t[2], t[1]]).collect();
        if !verified {
            self.report.unverified_cuts += 1;
        }
        // Exact gap between the two faces: both span the same border, so together they close
        // the void. On a slightly bent outline the two triangulations differ around the key,
        // so the prism formula alone would be off.
        let clearance_volume = if play == 0.0 {
            0.0
        } else {
            let v6: f64 = region
                .iter()
                .chain(rest.iter())
                .map(|&t| tri_volume6(&self.pos, t))
                .sum();
            -v6 / 6.0
        };
        Some(Built {
            region,
            rest,
            kind: CapKind::Interlock,
            folded: false,
            clearance_volume,
        })
    }
}

struct GroupInfo {
    color: u32,
}

struct RawPart {
    color: u32,
    tris: Vec<PartTri>,
    watertight: bool,
    unsplit: bool,
    volume: f64,
}

/// Splits `mesh` along its colour borders. `islands` must come from [`crate::find_islands`]
/// for the same mesh; its (crumb-merged) colours are the ones that count.
///
/// With [`SplitConfig::merge_inverted`] a part that comes out inverted has its islands
/// joined to the neighbour island with the longest common border and the split is redone
/// (at most [`MERGE_ROUNDS`] times); the joined areas keep their colour on a multi-colour
/// part ([`ColorPart::mixed`]) and are listed in [`SplitReport::merged_islands`].
pub fn split_by_color(
    mesh: &Mesh,
    islands: &Islands,
    cfg: &SplitConfig,
) -> Result<SplitResult, SplitError> {
    let mut host: Vec<IslandId> = (0..islands.islands.len() as u32).collect();
    let mut merged: Vec<IslandId> = Vec::new();
    let mut round = 0;
    loop {
        let mut result = split_with_hosts(mesh, islands, cfg, &host)?;
        let inverted: Vec<usize> = (0..result.parts.len())
            .filter(|&i| result.parts[i].inverted)
            .collect();
        let changed = cfg.merge_inverted
            && round < MERGE_ROUNDS
            && !inverted.is_empty()
            && join_to_neighbors(&result, &inverted, islands, &mut host, &mut merged);
        if !changed {
            merged.sort_unstable();
            merged.dedup();
            result.report.merged_islands = merged;
            result.report.merge_rounds = round;
            return Ok(result);
        }
        round += 1;
    }
}

fn resolve_host(host: &[IslandId], mut i: IslandId) -> IslandId {
    while host[i as usize] != i {
        i = host[i as usize];
    }
    i
}

/// Joins the islands of the given parts to the neighbour with the longest common border.
/// `false` if nothing could be joined.
fn join_to_neighbors(
    result: &SplitResult,
    parts: &[usize],
    islands: &Islands,
    host: &mut [IslandId],
    merged: &mut Vec<IslandId>,
) -> bool {
    let mut changed = false;
    for &p in parts {
        for &isl in &result.parts[p].island_ids {
            if isl as usize >= host.len() {
                continue;
            }
            let own = resolve_host(host, isl);
            let mut best: Option<(f64, IslandId)> = None;
            for nb in &islands.islands[isl as usize].neighbors {
                let target = resolve_host(host, nb.island);
                if target == own {
                    continue;
                }
                let better = best.is_none_or(|(l, t)| {
                    nb.shared_length > l || (nb.shared_length == l && target < t)
                });
                if better {
                    best = Some((nb.shared_length, target));
                }
            }
            if let Some((_, target)) = best {
                host[own as usize] = target;
                merged.push(isl);
                changed = true;
            }
        }
    }
    changed
}

/// Upper bound for the re-splits of [`split_by_color`] with [`SplitConfig::merge_inverted`].
pub const MERGE_ROUNDS: usize = 4;

/// The split, with island `i` treated as part of island `host[i]` (chains allowed).
fn split_with_hosts(
    mesh: &Mesh,
    islands: &Islands,
    cfg: &SplitConfig,
    host: &[IslandId],
) -> Result<SplitResult, SplitError> {
    let nt = mesh.triangles.len();
    if !mesh.is_valid_indexing() || mesh.positions.iter().flatten().any(|c| !c.is_finite()) {
        return Err(SplitError::InvalidMesh);
    }
    if islands.colors.len() != nt || islands.island_of.len() != nt {
        return Err(SplitError::IslandsMismatch);
    }
    let topo = Topology::build(mesh);

    // Pieces of the input that are not closed manifold surfaces cannot be cut and closed.
    let comps = topo.components();
    let mut comp_bad = vec![false; comps.count];
    for e in 0..topo.edge_count() as u32 {
        if topo.edge_valence(e) != 2 || topo.is_inconsistent(e) {
            for &h in topo.edge_half_edges(e) {
                comp_bad[comps.labels[(h / 3) as usize] as usize] = true;
            }
        }
    }
    for (t, tri) in mesh.triangles.iter().enumerate() {
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
            comp_bad[comps.labels[t] as usize] = true;
        }
    }
    let splittable: Vec<bool> = (0..nt)
        .map(|t| !comp_bad[comps.labels[t] as usize])
        .collect();
    let areas: Vec<f64> = (0..nt).map(|t| mesh.triangle_area(t)).collect();

    // Group key per triangle.
    let rest_key = u32::MAX - 1;
    let mut key_of = vec![NONE; nt];
    // The island a triangle's area joins (itself unless merged).
    let host_of = |t: usize| -> Option<IslandId> {
        let i = *islands.island_of.get(t)?;
        if i as usize >= host.len() {
            return None;
        }
        Some(resolve_host(host, i))
    };
    match &cfg.grouping {
        Grouping::ByColor => {
            for t in 0..nt {
                key_of[t] =
                    host_of(t).map_or(islands.colors[t], |i| islands.islands[i as usize].color);
            }
        }
        Grouping::ByIsland => {
            for t in 0..nt {
                key_of[t] = host_of(t).unwrap_or(islands.island_of[t]);
            }
        }
        Grouping::Selected(sel) => {
            if let Some(&bad) = sel.iter().find(|&&i| i as usize >= islands.islands.len()) {
                return Err(SplitError::UnknownIsland(bad));
            }
            let chosen: HashSet<u32> = sel.iter().copied().collect();
            for t in 0..nt {
                let i = host_of(t).unwrap_or(islands.island_of[t]);
                key_of[t] = if chosen.contains(&i) { i } else { rest_key };
            }
        }
    }
    // Peel small groups first, the largest one is what remains at the end.
    let mut key_area: HashMap<u32, (f64, HashMap<u32, f64>)> = HashMap::new();
    for t in 0..nt {
        if splittable[t] {
            let e = key_area.entry(key_of[t]).or_default();
            e.0 += areas[t];
            *e.1.entry(islands.colors[t]).or_default() += areas[t];
        }
    }
    let mut keys: Vec<u32> = key_area.keys().copied().collect();
    let selected_mode = matches!(cfg.grouping, Grouping::Selected(_));
    keys.sort_by(|a, b| {
        let last = |k: &u32| selected_mode && *k == rest_key;
        last(a)
            .cmp(&last(b))
            .then(key_area[a].0.total_cmp(&key_area[b].0))
            .then(a.cmp(b))
    });
    let rank: HashMap<u32, u32> = keys
        .iter()
        .enumerate()
        .map(|(i, &k)| (k, i as u32))
        .collect();
    let dominant = |colors: &HashMap<u32, f64>| -> u32 {
        let mut best = (0u32, f64::NEG_INFINITY);
        let mut list: Vec<(&u32, &f64)> = colors.iter().collect();
        list.sort_by_key(|e| *e.0);
        for (&c, &a) in list {
            if a > best.1 {
                best = (c, a);
            }
        }
        best.0
    };
    let groups: Vec<GroupInfo> = keys
        .iter()
        .map(|k| GroupInfo {
            color: dominant(&key_area[k].1),
        })
        .collect();

    let mut st = State {
        mesh,
        topo,
        cfg,
        pos: mesh.positions.clone(),
        tris: mesh.triangles.clone(),
        group: (0..nt)
            .map(|t| {
                if splittable[t] {
                    rank[&key_of[t]]
                } else {
                    NONE
                }
            })
            .collect(),
        src: (0..nt as u32).collect(),
        cut: vec![NONE; nt],
        cap_dir: HashMap::new(),
        budget: cfg.inside_check_budget,
        report: SplitReport::default(),
        cuts: Vec::new(),
    };
    let mut lists: Vec<Vec<u32>> = vec![Vec::new(); groups.len()];
    for t in 0..nt {
        if st.group[t] != NONE {
            lists[st.group[t] as usize].push(t as u32);
            st.report.input_volume += tri_volume6(&st.pos, st.tris[t]) / 6.0;
        }
    }

    let mut raw: Vec<RawPart> = Vec::new();
    // (cut id, raw part index) for both sides.
    let mut cut_side_a: Vec<(u32, u32)> = Vec::new();

    for g in 0..groups.len() {
        let list = std::mem::take(&mut lists[g]);
        if list.is_empty() {
            continue;
        }
        let local: Vec<[u32; 3]> = list.iter().map(|&t| st.tris[t as usize]).collect();
        let adj = local_adjacency(&local);
        if adj.defects > 0 {
            return Err(SplitError::Internal("region is not manifold"));
        }
        let (comp_of, comp_count) = components(local.len(), &adj);
        let mut part_tris: Vec<PartTri> = list
            .iter()
            .map(|&t| PartTri {
                v: st.tris[t as usize],
                src: st.src[t as usize],
                cut: st.cut[t as usize],
            })
            .collect();
        let first_cut_of_group = st.cuts.len() as u32;

        // Border loops as simple loops, each with the region piece it belongs to.
        let mut loops: Vec<Vec<u32>> = Vec::new();
        let mut loop_comp: Vec<u32> = Vec::new();
        for walk in border_loops(&local, &adj) {
            if !walk.closed {
                return Err(SplitError::Internal("border loop does not close"));
            }
            for l in simple_loops(&walk.verts) {
                if l.len() < 3 {
                    return Err(SplitError::Internal("border loop with two vertices"));
                }
                loops.push(l);
                loop_comp.push(comp_of[walk.tri as usize]);
            }
        }
        if !loops.is_empty() {
            let geoms: Vec<LoopGeom> = loops.iter().map(|l| loop_geom(&st.pos, l)).collect();
            let cap_groups = if cfg.cap_style == CapStyle::Planar {
                group_loops(&st.pos, &loops, &geoms)
            } else {
                (0..loops.len())
                    .map(|i| crate::cap::CapGroup {
                        outer: i,
                        holes: Vec::new(),
                    })
                    .collect()
            };
            let mut loops_per_comp = vec![0usize; comp_count];
            for &c in &loop_comp {
                loops_per_comp[c as usize] += 1;
            }
            // Work list: an outline with holes may fall back to its loops one by one.
            let mut work: VecDeque<Vec<usize>> = cap_groups
                .into_iter()
                .map(|cg| {
                    let mut v = vec![cg.outer];
                    v.extend(cg.holes);
                    v
                })
                .collect();
            while let Some(members) = work.pop_front() {
                let rings: Vec<&[u32]> = members.iter().map(|&i| loops[i].as_slice()).collect();
                let geom = &geoms[members[0]];
                // Neighbouring groups along the outline, by length.
                let mut seeds: HashMap<(u32, u32), u32> = HashMap::new();
                let mut neighbor_groups: Vec<u32> = Vec::new();
                for ring in &rings {
                    for i in 0..ring.len() {
                        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                        let holder = st
                            .holder(b, a)
                            .ok_or(SplitError::Internal("no triangle across the border"))?;
                        let ng = st.group[holder as usize];
                        if ng == NONE || ng as usize <= g {
                            return Err(SplitError::Internal("border to a finished group"));
                        }
                        seeds.insert((a, b), ng);
                        if !neighbor_groups.contains(&ng) {
                            neighbor_groups.push(ng);
                        }
                    }
                }
                // An inlay needs a region piece whose whole border is this outline.
                let comp = loop_comp[members[0]];
                let whole_border = members.iter().all(|&i| loop_comp[i] == comp)
                    && loops_per_comp[comp as usize] == members.len();
                let heights = if cfg.inlay_depth > 0.0 && whole_border && geom.area > 0.0 {
                    let frame = Frame::new(geom.centroid, geom.normal);
                    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
                    for (i, t) in local.iter().enumerate() {
                        if comp_of[i] == comp {
                            for &v in t {
                                let h = frame.height(st.pos[v as usize]);
                                lo = lo.min(h);
                                hi = hi.max(h);
                            }
                        }
                    }
                    Some((lo, hi))
                } else {
                    None
                };
                let Some(built) = st.build_cut(&rings, geom, heights, neighbor_groups.len() == 1)
                else {
                    st.report
                        .warnings
                        .push(SplitWarning::NestedLoopsCappedSeparately {
                            loops: members.len(),
                        });
                    for &i in &members {
                        work.push_back(vec![i]);
                    }
                    continue;
                };
                let id = st.cuts.len() as u32;
                let planarity = if geom.diameter > 0.0 {
                    geom.deviation / geom.diameter
                } else {
                    0.0
                };
                match built.kind {
                    CapKind::Planar => st.report.planar_cuts += 1,
                    CapKind::Fan => st.report.fan_cuts += 1,
                    CapKind::Inlay => st.report.inlay_cuts += 1,
                    CapKind::Interlock => st.report.interlock_cuts += 1,
                }
                if built.folded {
                    st.report.folded_fans += 1;
                }
                if planarity > 0.1 {
                    st.report.nonplanar_cuts += 1;
                }
                st.report.clearance_volume += built.clearance_volume;
                st.cuts.push(CutFace {
                    id,
                    kind: built.kind,
                    planarity,
                    length: members.iter().map(|&i| geoms[i].length).sum(),
                    folded: built.folded,
                    clearance_volume: built.clearance_volume,
                    part_a: usize::MAX,
                    parts_b: Vec::new(),
                });
                part_tris.extend(built.region.iter().map(|&v| PartTri {
                    v,
                    src: NONE,
                    cut: id,
                }));

                // Give the faces of the remainder to the groups they touch.
                let rest = built.rest;
                let radj = local_adjacency(&rest);
                let mut assigned = vec![NONE; rest.len()];
                let mut queue: VecDeque<u32> = VecDeque::new();
                for (i, t) in rest.iter().enumerate() {
                    let mut best: Option<(f64, u32)> = None;
                    for k in 0..3 {
                        let (a, b) = (t[k], t[(k + 1) % 3]);
                        if let Some(&ng) = seeds.get(&(a, b)) {
                            let len = dist(st.pos[a as usize], st.pos[b as usize]);
                            if best.is_none_or(|(l, og)| len > l || (len == l && ng < og)) {
                                best = Some((len, ng));
                            }
                        }
                    }
                    if let Some((_, ng)) = best {
                        assigned[i] = ng;
                        queue.push_back(i as u32);
                    }
                }
                while let Some(i) = queue.pop_front() {
                    for k in 0..3 {
                        let tw = radj.twin[3 * i as usize + k];
                        if tw != NONE && assigned[(tw / 3) as usize] == NONE {
                            assigned[(tw / 3) as usize] = assigned[i as usize];
                            queue.push_back(tw / 3);
                        }
                    }
                }
                let fallback = neighbor_groups[0];
                for (i, t) in rest.iter().enumerate() {
                    let ng = if assigned[i] == NONE {
                        fallback
                    } else {
                        assigned[i]
                    };
                    let idx = st.tris.len() as u32;
                    st.tris.push(*t);
                    st.group.push(ng);
                    st.src.push(NONE);
                    st.cut.push(id);
                    lists[ng as usize].push(idx);
                    for k in 0..3 {
                        st.cap_dir.insert((t[k], t[(k + 1) % 3]), idx);
                    }
                }
            }
        }

        // The group's triangles plus its new faces: closed solids.
        let ptris: Vec<[u32; 3]> = part_tris.iter().map(|t| t.v).collect();
        let padj = local_adjacency(&ptris);
        let closed = padj.defects == 0 && padj.twin.iter().all(|&t| t != NONE);
        let (label, count) = components(ptris.len(), &padj);
        let mut comp_tris: Vec<Vec<PartTri>> = vec![Vec::new(); count];
        let mut comp_vol = vec![0.0; count];
        let mut comp_area = vec![0.0; count];
        for (i, t) in part_tris.iter().enumerate() {
            comp_tris[label[i] as usize].push(*t);
            comp_vol[label[i] as usize] += tri_volume6(&st.pos, t.v) / 6.0;
            comp_area[label[i] as usize] += tri_area(&st.pos, t.v);
        }
        // A void has clearly negative volume; flat shells are around zero.
        let is_void = |c: usize| comp_vol[c] < -1e-9 * comp_area[c].powf(1.5);
        // Enclosed voids (negative volume) belong to the solid around them.
        let mut home: Vec<usize> = (0..count).collect();
        if count > 1 {
            for c in 0..count {
                if !is_void(c) {
                    continue;
                }
                let p = st.pos[comp_tris[c][0].v[0] as usize];
                let mut best: Option<(f64, usize)> = None;
                for d in 0..count {
                    if d == c || comp_vol[d] <= 0.0 {
                        continue;
                    }
                    if best.is_some_and(|(v, _)| comp_vol[d] >= v) {
                        continue;
                    }
                    if winding(&st.pos, comp_tris[d].iter().map(|t| t.v), p) > 0.5 {
                        best = Some((comp_vol[d], d));
                    }
                }
                if let Some((_, d)) = best {
                    home[c] = d;
                }
            }
        }
        let mut index_of: Vec<Option<usize>> = vec![None; count];
        for c in 0..count {
            if home[c] == c {
                index_of[c] = Some(raw.len());
                raw.push(RawPart {
                    color: groups[g].color,
                    tris: Vec::new(),
                    watertight: closed,
                    unsplit: false,
                    volume: 0.0,
                });
            }
        }
        for c in 0..count {
            let Some(target) = index_of[home[c]] else {
                continue;
            };
            raw[target].volume += comp_vol[c];
            st.report.parts_volume += comp_vol[c];
            raw[target].tris.append(&mut comp_tris[c]);
        }
        for c in 0..count {
            if home[c] == c && is_void(c) {
                st.report.warnings.push(SplitWarning::LooseCavity {
                    part: index_of[c].unwrap_or(0),
                });
            }
        }
        // Which raw part holds the cut-out side of each cut of this group.
        for part in index_of.iter().flatten() {
            let mut seen: HashSet<u32> = HashSet::new();
            for t in &raw[*part].tris {
                if t.cut != NONE && t.cut >= first_cut_of_group && seen.insert(t.cut) {
                    cut_side_a.push((t.cut, *part as u32));
                }
            }
        }
    }

    // Pieces that could not be split.
    let bad_lists = if comp_bad.iter().any(|&b| b) {
        comps.triangles_per_component()
    } else {
        Vec::new()
    };
    for (c, bad) in comp_bad.iter().enumerate() {
        if !bad {
            continue;
        }
        let tris: Vec<PartTri> = bad_lists[c]
            .iter()
            .map(|&t| PartTri {
                v: mesh.triangles[t as usize],
                src: t,
                cut: NONE,
            })
            .collect();
        if tris.is_empty() {
            continue;
        }
        st.report.warnings.push(SplitWarning::UnsplitComponent {
            triangles: tris.len(),
            first_triangle: tris[0].src,
        });
        let mut by_color: HashMap<u32, f64> = HashMap::new();
        for t in &tris {
            *by_color.entry(islands.colors[t.src as usize]).or_default() += areas[t.src as usize];
        }
        raw.push(RawPart {
            color: dominant(&by_color),
            volume: tris.iter().map(|t| tri_volume6(&st.pos, t.v) / 6.0).sum(),
            tris,
            watertight: false,
            unsplit: true,
        });
    }

    // Final order and meshes.
    let first_src = |p: &RawPart| p.tris.iter().map(|t| t.src).min().unwrap_or(NONE);
    let mut order: Vec<usize> = (0..raw.len()).collect();
    order.sort_by_key(|&i| (raw[i].color, first_src(&raw[i]), i));
    let mut new_index = vec![0usize; raw.len()];
    for (new, &old) in order.iter().enumerate() {
        new_index[old] = new;
    }
    for &(cut, part) in &cut_side_a {
        st.cuts[cut as usize].part_a = new_index[part as usize];
    }
    let mut parts: Vec<ColorPart> = Vec::with_capacity(raw.len());
    let mut vmap: HashMap<u32, u32> = HashMap::new();
    let mut flat_parts = 0;
    let mut inverted: Vec<usize> = Vec::new();
    for (new, &old) in order.iter().enumerate() {
        let rp = &mut raw[old];
        // Outer triangles in input order, then the cut faces in the order they were made.
        rp.tris.sort_by_key(|t| (t.src == NONE, t.src));
        vmap.clear();
        let mut m = Mesh::default();
        let mut part = ColorPart {
            color: rp.color,
            mesh: Mesh::default(),
            island_ids: Vec::new(),
            boundary_loops: Vec::new(),
            outer_triangles: 0,
            source_triangles: Vec::new(),
            cut_ids: Vec::new(),
            neighbors: Vec::new(),
            volume: rp.volume,
            outer_area: 0.0,
            cut_area: 0.0,
            watertight: rp.watertight,
            mixed: false,
            unsplit: rp.unsplit,
            inverted: false,
        };
        for t in &rp.tris {
            let mut nt3 = [0u32; 3];
            for k in 0..3 {
                nt3[k] = *vmap.entry(t.v[k]).or_insert_with(|| {
                    m.positions.push(st.pos[t.v[k] as usize]);
                    (m.positions.len() - 1) as u32
                });
            }
            m.triangles.push(nt3);
            let a = tri_area(&st.pos, t.v);
            if t.src != NONE {
                let c = islands.colors[t.src as usize];
                m.tri_attr.push(c);
                part.mixed |= c != rp.color;
                part.outer_triangles += 1;
                part.source_triangles.push(t.src);
                part.island_ids.push(islands.island_of[t.src as usize]);
                part.outer_area += a;
            } else {
                m.tri_attr.push(rp.color);
                part.cut_ids.push(t.cut);
                part.cut_area += a;
            }
        }
        part.island_ids.sort_unstable();
        part.island_ids.dedup();
        // Where the outer surface meets cut faces.
        if !part.cut_ids.is_empty() && part.outer_triangles > 0 {
            let outer = &m.triangles[..part.outer_triangles];
            let oadj = local_adjacency(outer);
            for walk in border_loops(outer, &oadj) {
                for l in simple_loops(&walk.verts) {
                    let length = (0..l.len())
                        .map(|i| {
                            dist(
                                m.positions[l[i] as usize],
                                m.positions[l[(i + 1) % l.len()] as usize],
                            )
                        })
                        .sum();
                    part.boundary_loops.push(BoundaryLoop {
                        vertices: l,
                        length,
                    });
                }
            }
        }
        let mut cut_set: Vec<u32> = part.cut_ids.clone();
        cut_set.sort_unstable();
        cut_set.dedup();
        for c in cut_set {
            let cf = &mut st.cuts[c as usize];
            if cf.part_a != new && !cf.parts_b.contains(&new) {
                cf.parts_b.push(new);
            }
        }
        let area = part.outer_area + part.cut_area;
        let tol = flat_tolerance(area);
        if !part.unsplit && (m.triangles.len() < 4 || part.volume.abs() <= tol) {
            // World-coordinate cancellation can give a doubled face positive
            // volume. Recheck near the part before discarding anything: a very
            // thin solid can also fall below the flatness threshold.
            let origin = m.positions.first().copied().unwrap_or_default();
            part.volume = (0..m.triangles.len())
                .map(|t| {
                    let [a, b, c] = m.corners(t).map(|p| sub(p, origin));
                    dot(a, cross(b, c))
                })
                .sum::<f64>()
                / 6.0;
            // Even locally, different triangulations of a tilted plane leave residue.
            if m.triangles.len() < 4 || part.volume.abs() <= 1e-9 * area.powf(1.5) {
                part.volume = 0.0;
                flat_parts += 1;
            }
        }
        // Without cut faces the part is a closed piece of the input as it was (an inside-out
        // shell in the input stays one; that is not the split's doing).
        if !part.unsplit && !part.cut_ids.is_empty() && part.volume < -tol {
            part.inverted = true;
            inverted.push(new);
        }
        part.mesh = m;
        parts.push(part);
    }
    if flat_parts > 0 {
        st.report
            .warnings
            .push(SplitWarning::FlatParts { count: flat_parts });
    }
    if !inverted.is_empty() {
        st.report
            .warnings
            .push(SplitWarning::InvertedParts { parts: inverted });
    }
    for cf in &st.cuts {
        if cf.part_a == usize::MAX {
            return Err(SplitError::Internal("cut without a part"));
        }
        for &b in &cf.parts_b {
            if !parts[cf.part_a].neighbors.contains(&b) {
                parts[cf.part_a].neighbors.push(b);
            }
            if !parts[b].neighbors.contains(&cf.part_a) {
                parts[b].neighbors.push(cf.part_a);
            }
        }
    }
    for p in &mut parts {
        p.neighbors.sort_unstable();
    }
    Ok(SplitResult {
        parts,
        cuts: st.cuts,
        report: st.report,
    })
}
