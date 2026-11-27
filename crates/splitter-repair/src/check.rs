//! Mesh check: counts and positions of the usual printability problems.

use crate::bvh::{tri_box, Bvh};
use crate::geom::*;
use crate::topo::{self, NONE};
use rayon::prelude::*;
use splitter_mesh::Mesh;
use std::collections::HashMap;

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CheckOptions {
    /// Vertices closer than this (mm) count as the same point; `0` merges exact
    /// duplicates only, a negative value uses the mesh's own vertex indices.
    pub weld_tolerance: f64,
    /// Triangles with an area below this (mm²) count as zero-area.
    pub min_area: f64,
    /// Triangles with quality (see [`crate::geom::tri_quality`]) below this count as needles.
    pub needle_quality: f64,
    /// Run the (coarse, BVH-based) self-intersection test.
    pub self_intersections: bool,
    /// Maximum number of positions listed per finding.
    pub max_positions: usize,
}

impl Default for CheckOptions {
    fn default() -> Self {
        CheckOptions {
            weld_tolerance: 1e-5,
            min_area: 1e-10,
            needle_quality: 0.01,
            self_intersections: true,
            max_positions: 200,
        }
    }
}

/// A counted problem with sample positions (mm) for highlighting in the viewer.
#[derive(Debug, Clone, Default, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Finding {
    pub count: usize,
    pub positions: Vec<[f64; 3]>,
}

impl Finding {
    fn push(&mut self, p: [f64; 3], cap: usize) {
        self.count += 1;
        if self.positions.len() < cap {
            self.positions.push(p);
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct HoleInfo {
    /// Number of boundary edges in the loop.
    pub edges: usize,
    /// Loop length in mm.
    pub length: f64,
    pub center: [f64; 3],
    /// False for open chains (boundary that does not close, e.g. around non-manifold spots).
    pub closed: bool,
    /// Loop vertex positions (capped to `max_positions`).
    pub outline: Vec<[f64; 3]>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct PartInfo {
    pub triangles: usize,
    /// Absolute enclosed volume in mm³ (only meaningful when `closed`).
    pub volume: f64,
    pub area: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    pub closed: bool,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CheckReport {
    pub vertices: usize,
    pub triangles: usize,
    /// Vertices merged by welding with `weld_tolerance`.
    pub duplicate_vertices: usize,
    pub area: f64,
    pub signed_volume: f64,
    pub bbox_min: [f64; 3],
    pub bbox_max: [f64; 3],
    /// Triangles with repeated corners or (near) zero area.
    pub degenerate: Finding,
    /// Very thin triangles (not zero-area).
    pub needles: Finding,
    /// Triangles with the same three corners as an earlier one.
    pub duplicate_faces: Finding,
    /// Edges used by only one triangle.
    pub open_edges: Finding,
    pub holes: Vec<HoleInfo>,
    /// Edges used by more than two triangles.
    pub nonmanifold_edges: Finding,
    /// Vertices whose triangles form several fans.
    pub nonmanifold_vertices: Finding,
    /// Neighbouring triangles with contradicting orientation.
    pub orientation_conflicts: Finding,
    /// Triangles whose orientation disagrees with a consistent outward orientation.
    pub flipped_faces: Finding,
    /// Closed parts that are inside-out (negative volume, not nested in another part).
    pub inverted_parts: usize,
    /// Non-orientable spots (Möbius-like); cannot be fixed by flipping.
    pub non_orientable: usize,
    pub parts: Vec<PartInfo>,
    /// Pairs of non-adjacent triangles that pierce each other (`None` if not tested).
    pub self_intersections: Option<Finding>,
    /// Closed, manifold and consistently oriented (self-intersections are reported separately).
    pub watertight: bool,
}

impl CheckReport {
    pub fn hole_count(&self) -> usize {
        self.holes.len()
    }
    /// True if nothing at all was found (watertight, no defects, no self-intersections).
    pub fn is_clean(&self) -> bool {
        self.watertight
            && self.degenerate.count == 0
            && self.duplicate_faces.count == 0
            && self.inverted_parts == 0
            && self
                .self_intersections
                .as_ref()
                .is_none_or(|f| f.count == 0)
    }
}

/// Checks a mesh. The input is not modified.
pub fn check(mesh: &Mesh, opt: &CheckOptions) -> CheckReport {
    let cap = opt.max_positions;
    let (m, merged) = if opt.weld_tolerance < 0.0 {
        (mesh.clone(), 0)
    } else {
        let (m, merged, _) = topo::weld(mesh, opt.weld_tolerance);
        (m, merged)
    };
    let nt = m.triangles.len();
    let (bbox_min, bbox_max) = m.bounding_box().unwrap_or(([0.0; 3], [0.0; 3]));

    // Per-triangle geometry.
    let mut degenerate = Finding::default();
    let mut needles = Finding::default();
    let mut area = 0.0;
    for t in 0..nt {
        let tri = m.triangles[t];
        let [a, b, c] = m.corners(t);
        let ar = tri_area(a, b, c);
        area += ar;
        let cen = centroid(&[a, b, c]);
        if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] || ar < opt.min_area {
            degenerate.push(cen, cap);
        } else if tri_quality(a, b, c) < opt.needle_quality {
            needles.push(cen, cap);
        }
    }

    // Duplicate faces (same corner set).
    let mut duplicate_faces = Finding::default();
    {
        let mut seen: HashMap<[u32; 3], u32> = HashMap::with_capacity(nt);
        for t in 0..nt {
            let mut k = m.triangles[t];
            k.sort_unstable();
            if k[0] == k[1] || k[1] == k[2] {
                continue;
            }
            if seen.insert(k, t as u32).is_some() {
                duplicate_faces.push(centroid(&m.corners(t)), cap);
            }
        }
    }

    let adj = topo::adjacency(&m);
    let mut open_edges = Finding::default();
    for (h, &o) in adj.opp.iter().enumerate() {
        let (a, b) = (topo::he_from(&m, h as u32), topo::he_to(&m, h as u32));
        if o == NONE && a != b {
            open_edges.push(
                lerp(m.positions[a as usize], m.positions[b as usize], 0.5),
                cap,
            );
        }
    }
    let mut nonmanifold_edges = Finding::default();
    for &(a, b, _) in &adj.nonmanifold {
        nonmanifold_edges.push(
            lerp(m.positions[a as usize], m.positions[b as usize], 0.5),
            cap,
        );
    }
    let mut nonmanifold_vertices = Finding::default();
    for v in topo::nonmanifold_vertices(&m, &adj.opp) {
        nonmanifold_vertices.push(m.positions[v as usize], cap);
    }
    let mut orientation_conflicts = Finding::default();
    for (h, &o) in adj.opp.iter().enumerate() {
        if o != NONE && (h as u32) < o && topo::he_from(&m, h as u32) == topo::he_from(&m, o) {
            let (a, b) = (topo::he_from(&m, h as u32), topo::he_to(&m, h as u32));
            orientation_conflicts.push(
                lerp(m.positions[a as usize], m.positions[b as usize], 0.5),
                cap,
            );
        }
    }

    // Holes (undirected chains so mis-oriented meshes are reported too).
    let holes: Vec<HoleInfo> = topo::boundary_chains(&m, &adj.opp)
        .into_iter()
        .map(|(chain, closed)| {
            let n = chain.len();
            let pts: Vec<V3> = chain.iter().map(|&v| m.positions[v as usize]).collect();
            let edges = if closed { n } else { n - 1 };
            let mut length = 0.0;
            for k in 0..edges {
                length += norm(sub(pts[(k + 1) % n], pts[k]));
            }
            let center = scale(pts.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / n as f64);
            HoleInfo {
                edges,
                length,
                center,
                closed,
                outline: pts.into_iter().take(cap).collect(),
            }
        })
        .collect();

    // Orientation and parts.
    let (comp, ncomp) = topo::components(&m, &adj.opp);
    let (flip, non_orientable) = topo::orientation_flips(&m, &adj.opp);
    let mut oriented = m.clone();
    for (t, &f) in flip.iter().enumerate() {
        if f {
            topo::flip_triangle(&mut oriented.triangles[t]);
        }
    }
    let vols = topo::component_volumes(&oriented, &comp, ncomp);
    let mut comp_open = vec![false; ncomp];
    for (h, &o) in adj.opp.iter().enumerate() {
        if o == NONE {
            comp_open[comp[h / 3] as usize] = true;
        }
    }
    let mut comp_nm = vec![false; ncomp];
    {
        // A component touching a non-manifold edge is not watertight.
        let nm: std::collections::HashSet<(u32, u32)> =
            adj.nonmanifold.iter().map(|&(a, b, _)| (a, b)).collect();
        if !nm.is_empty() {
            for t in 0..nt {
                let tr = m.triangles[t];
                for i in 0..3 {
                    let (a, b) = (tr[i], tr[(i + 1) % 3]);
                    if nm.contains(&(a.min(b), a.max(b))) {
                        comp_nm[comp[t] as usize] = true;
                    }
                }
            }
        }
    }
    let containers = nesting(&oriented, &comp, ncomp, &comp_open);
    let inv = inverted_parts(&vols, &containers);
    // Desired sign: positive for even nesting depth, negative for odd (hollows).
    let mut flipped_faces = Finding::default();
    let mut inverted_parts = 0;
    let mut comp_wrong = vec![false; ncomp];
    for c in 0..ncomp {
        if inv[c] {
            comp_wrong[c] = true;
            if !comp_open[c] {
                inverted_parts += 1;
            }
        }
    }
    for t in 0..nt {
        let wrong = flip[t] ^ comp_wrong[comp[t] as usize];
        if wrong {
            flipped_faces.push(centroid(&m.corners(t)), cap);
        }
    }

    let mut parts: Vec<PartInfo> = (0..ncomp)
        .map(|c| PartInfo {
            triangles: 0,
            volume: vols[c].abs(),
            area: 0.0,
            bbox_min: [f64::INFINITY; 3],
            bbox_max: [f64::NEG_INFINITY; 3],
            closed: !comp_open[c] && !comp_nm[c],
        })
        .collect();
    for t in 0..nt {
        let p = &mut parts[comp[t] as usize];
        p.triangles += 1;
        let tri = m.corners(t);
        p.area += tri_area(tri[0], tri[1], tri[2]);
        let (lo, hi) = tri_box(&tri);
        for k in 0..3 {
            p.bbox_min[k] = p.bbox_min[k].min(lo[k]);
            p.bbox_max[k] = p.bbox_max[k].max(hi[k]);
        }
    }

    let self_intersections = opt.self_intersections.then(|| self_intersections(&m, cap));
    let watertight = nt > 0
        && open_edges.count == 0
        && adj.nonmanifold.is_empty()
        && nonmanifold_vertices.count == 0
        && orientation_conflicts.count == 0
        && non_orientable == 0;

    CheckReport {
        vertices: m.positions.len(),
        triangles: nt,
        duplicate_vertices: merged,
        area,
        signed_volume: m.signed_volume(),
        bbox_min,
        bbox_max,
        degenerate,
        needles,
        duplicate_faces,
        open_edges,
        holes,
        nonmanifold_edges,
        nonmanifold_vertices,
        orientation_conflicts,
        flipped_faces,
        inverted_parts,
        non_orientable,
        parts,
        self_intersections,
        watertight,
    }
}

/// Ray-parity nesting depth of every closed component inside the other closed components.
pub(crate) fn nesting(m: &Mesh, comp: &[u32], ncomp: usize, comp_open: &[bool]) -> Vec<Vec<u32>> {
    let mut depth: Vec<Vec<u32>> = vec![Vec::new(); ncomp];
    if ncomp < 2 {
        return depth;
    }
    let bvh = Bvh::from_mesh(m);
    // Up to four sample triangles per component (largest + spread over the list); a part
    // counts as nested in another only if all samples are inside it, so parts that merely
    // overlap are not treated as nested.
    let mut tris_of: Vec<Vec<u32>> = vec![Vec::new(); ncomp];
    for t in 0..m.triangles.len() {
        tris_of[comp[t] as usize].push(t as u32);
    }
    let dir = normalize([1.0, 0.000_123_7, 0.000_271_3]);
    depth.par_iter_mut().enumerate().for_each(|(c, d)| {
        let list = &tris_of[c];
        if list.is_empty() {
            return;
        }
        let largest = *list
            .iter()
            .max_by(|&&x, &&y| {
                let ax = m.corners(x as usize);
                let ay = m.corners(y as usize);
                tri_area(ax[0], ax[1], ax[2])
                    .total_cmp(&tri_area(ay[0], ay[1], ay[2]))
                    .then(y.cmp(&x))
            })
            .unwrap();
        let mut samples = vec![largest];
        for k in 1..4 {
            let t = list[k * (list.len() - 1) / 3];
            if !samples.contains(&t) {
                samples.push(t);
            }
        }
        let mut inside: Option<Vec<u32>> = None;
        for &t in &samples {
            let p = centroid(&m.corners(t as usize));
            let mut hits: HashMap<u32, u32> = HashMap::new();
            bvh.ray_hits(p, dir, |u, _| {
                let cu = comp[u as usize];
                if cu as usize != c && !comp_open[cu as usize] {
                    *hits.entry(cu).or_insert(0) += 1;
                }
            });
            let odd: Vec<u32> = hits
                .into_iter()
                .filter(|x| x.1 % 2 == 1)
                .map(|x| x.0)
                .collect();
            inside = Some(match inside {
                None => odd,
                Some(prev) => prev.into_iter().filter(|x| odd.contains(x)).collect(),
            });
        }
        *d = inside.unwrap_or_default();
    });
    depth
}

/// Which parts are inside-out. Top-level parts: negative volume. Nested parts follow
/// their innermost container: they are flipped together with it, otherwise left alone
/// (a positive part inside another may be an intended solid or a mis-oriented void).
pub(crate) fn inverted_parts(vols: &[f64], containers: &[Vec<u32>]) -> Vec<bool> {
    let n = vols.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by_key(|&c| (containers[c].len(), c));
    let mut flip = vec![false; n];
    for c in order {
        let cont = &containers[c];
        flip[c] = if cont.is_empty() {
            vols[c] < 0.0
        } else {
            // Innermost container = the one that itself has the most containers.
            let inner = *cont
                .iter()
                .max_by_key(|&&k| (containers[k as usize].len(), k))
                .unwrap();
            flip[inner as usize]
        };
    }
    flip
}

/// Coarse self-intersection test over all non-adjacent triangle pairs (parallel).
pub(crate) fn self_intersections(m: &Mesh, cap: usize) -> Finding {
    let bvh = Bvh::from_mesh(m);
    let per_tri: Vec<(usize, Option<V3>)> = (0..m.triangles.len())
        .into_par_iter()
        .map(|t| {
            let tri = m.triangles[t];
            if tri[0] == tri[1] || tri[1] == tri[2] || tri[0] == tri[2] {
                return (0, None);
            }
            let ct = bvh.tris[t];
            let (lo, hi) = tri_box(&ct);
            let mut n = 0;
            bvh.query_box(lo, hi, |u| {
                if (u as usize) <= t {
                    return;
                }
                let tu = m.triangles[u as usize];
                if tu.iter().any(|v| tri.contains(v)) {
                    return;
                }
                if tri_tri_intersect(&ct, &bvh.tris[u as usize]) {
                    n += 1;
                }
            });
            (n, (n > 0).then(|| centroid(&ct)))
        })
        .collect();
    let mut f = Finding::default();
    for (n, p) in per_tri {
        f.count += n;
        if let Some(p) = p {
            if f.positions.len() < cap {
                f.positions.push(p);
            }
        }
    }
    f
}
