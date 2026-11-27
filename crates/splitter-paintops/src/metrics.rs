//! Measures for the property tests and reports: area per colour, length and
//! jaggedness of the colour boundaries.

use crate::topo::{Topology, NONE};
use crate::vec3::{angle_at, dist, tri_area};
use splitter_mesh::Mesh;
use std::collections::BTreeMap;
use std::f64::consts::PI;

/// Surface area per colour in mm².
pub fn area_by_color(mesh: &Mesh) -> BTreeMap<u32, f64> {
    let mut areas = BTreeMap::new();
    for t in 0..mesh.triangles.len() {
        let [a, b, c] = mesh.corners(t);
        *areas.entry(mesh.attr(t)).or_insert(0.0) += tri_area(a, b, c);
    }
    areas
}

/// Whole surface area in mm².
pub fn total_area(mesh: &Mesh) -> f64 {
    (0..mesh.triangles.len())
        .map(|t| {
            let [a, b, c] = mesh.corners(t);
            tri_area(a, b, c)
        })
        .sum()
}

/// Length and jaggedness of all colour boundaries of a mesh.
///
/// **Jaggedness** (`turning_rad`) is the total absolute turning of the
/// boundary lines measured inside the surface: at every boundary vertex where
/// exactly two colours meet, the surface angle `θ` on the side of the lower
/// colour is compared with a straight continuation, `|π − θ · 2π / Θ|`, `Θ`
/// being the whole angle around the vertex (2π on a flat spot, so folds of
/// the surface itself do not count). A boundary that runs straight over the
/// surface has 0, a smooth closed curve on a plane has 2π, every zigzag tooth
/// adds about twice its tooth angle. The measure does not depend on how
/// finely a line is sampled, which makes meshes before and after a
/// re-triangulation comparable.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BoundaryStats {
    /// Edges between triangles of different colour.
    pub edges: usize,
    /// Their total length in mm.
    pub length_mm: f64,
    /// Total absolute in-surface turning in radians (the jaggedness).
    pub turning_rad: f64,
    /// Largest turning at one vertex in radians.
    pub max_turning_rad: f64,
    /// Vertices that went into `turning_rad`.
    pub regular_vertices: usize,
    /// Boundary vertices where more than two lines or colours meet, or that
    /// lie on an open mesh border (not part of `turning_rad`).
    pub junction_vertices: usize,
}

impl BoundaryStats {
    /// Jaggedness per mm of boundary (rad/mm).
    pub fn turning_per_mm(&self) -> f64 {
        if self.length_mm > 0.0 {
            self.turning_rad / self.length_mm
        } else {
            0.0
        }
    }
}

#[derive(Clone, Copy, Default)]
struct VInfo {
    degree: u32,
    lo: u32,
    hi: u32,
    mixed: bool,
    theta_total: f64,
    theta_lo: f64,
}

pub fn boundary_stats(mesh: &Mesh, topo: &Topology) -> BoundaryStats {
    let mut stats = BoundaryStats::default();
    let mut slot = vec![NONE; mesh.positions.len()];
    let mut info: Vec<VInfo> = Vec::new();
    let mut border = vec![false; mesh.positions.len()];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let n = topo.neighbors[t][k];
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            if n == NONE {
                border[a as usize] = true;
                border[b as usize] = true;
                continue;
            }
            let (ct, cn) = (mesh.attr(t), mesh.attr(n as usize));
            if ct == cn || (t as u32) > n {
                continue;
            }
            stats.edges += 1;
            stats.length_mm += dist(mesh.positions[a as usize], mesh.positions[b as usize]);
            let (lo, hi) = (ct.min(cn), ct.max(cn));
            for v in [a, b] {
                if slot[v as usize] == NONE {
                    slot[v as usize] = info.len() as u32;
                    info.push(VInfo {
                        lo,
                        hi,
                        ..Default::default()
                    });
                }
                let i = &mut info[slot[v as usize] as usize];
                i.degree += 1;
                i.mixed |= i.lo != lo || i.hi != hi;
            }
        }
    }
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let s = slot[tri[k] as usize];
            if s == NONE {
                continue;
            }
            let i = &mut info[s as usize];
            let p = |j: usize| mesh.positions[tri[j % 3] as usize];
            let angle = angle_at(p(k), p(k + 1), p(k + 2));
            i.theta_total += angle;
            if mesh.attr(t) == i.lo {
                i.theta_lo += angle;
            }
        }
    }
    for (v, &s) in slot.iter().enumerate() {
        if s == NONE {
            continue;
        }
        let i = &info[s as usize];
        if i.degree != 2 || i.mixed || border[v] || i.theta_total <= 0.0 {
            stats.junction_vertices += 1;
            continue;
        }
        let turning = (PI - i.theta_lo * 2.0 * PI / i.theta_total).abs();
        stats.turning_rad += turning;
        stats.max_turning_rad = stats.max_turning_rad.max(turning);
        stats.regular_vertices += 1;
    }
    stats
}

/// Everything the property tests compare, in one go.
#[derive(Debug, Clone, PartialEq)]
pub struct Measures {
    pub triangles: usize,
    pub vertices: usize,
    pub area_by_color: BTreeMap<u32, f64>,
    pub total_area: f64,
    pub signed_volume: f64,
    pub boundary: BoundaryStats,
    pub watertight: bool,
    pub boundary_edges: usize,
    pub nonmanifold_edges: usize,
    pub inconsistent_edges: usize,
    pub degenerate_triangles: usize,
}

pub fn measure(mesh: &Mesh) -> Measures {
    let topo = Topology::build(mesh);
    let area_by_color = area_by_color(mesh);
    Measures {
        triangles: mesh.triangles.len(),
        vertices: mesh.positions.len(),
        total_area: area_by_color.values().sum(),
        area_by_color,
        signed_volume: mesh.signed_volume(),
        boundary: boundary_stats(mesh, &topo),
        watertight: topo.is_watertight(),
        boundary_edges: topo.boundary_edges,
        nonmanifold_edges: topo.nonmanifold_edges,
        inconsistent_edges: topo.inconsistent_edges,
        degenerate_triangles: topo.degenerate_triangles,
    }
}
