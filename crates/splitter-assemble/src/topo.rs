//! Vertex welding and edge-manifold statistics.

use crate::math::{cross, dist, norm, sub, V3};
use splitter_mesh::Mesh;
use std::collections::HashMap;

/// Spatial-hash welder: every inserted point is mapped to a representative within `tol`.
pub struct Welder {
    tol: f64,
    cell: f64,
    heads: HashMap<[i64; 3], u32>,
    next: Vec<u32>,
    pub points: Vec<V3>,
    owner: Vec<u32>,
}

const NONE: u32 = u32::MAX;

impl Welder {
    pub fn new(tol: f64) -> Self {
        let tol = tol.max(1e-12);
        Self {
            tol,
            cell: tol * 2.0,
            heads: HashMap::new(),
            next: Vec::new(),
            points: Vec::new(),
            owner: Vec::new(),
        }
    }

    fn key(&self, p: V3) -> [i64; 3] {
        [
            (p[0] / self.cell).floor() as i64,
            (p[1] / self.cell).floor() as i64,
            (p[2] / self.cell).floor() as i64,
        ]
    }

    /// Finds a representative within `tol`. With `not_owner = Some(o)` representatives inserted
    /// with owner `o` are skipped (used to weld only *across* parts).
    pub fn find(&self, p: V3, not_owner: Option<u32>) -> Option<u32> {
        let mut seen = [[i64::MAX; 3]; 8];
        let mut ns = 0;
        let mut best: Option<(f64, u32)> = None;
        for corner in 0..8 {
            let q = [
                p[0] + if corner & 1 == 0 { -self.tol } else { self.tol },
                p[1] + if corner & 2 == 0 { -self.tol } else { self.tol },
                p[2] + if corner & 4 == 0 { -self.tol } else { self.tol },
            ];
            let k = self.key(q);
            if seen[..ns].contains(&k) {
                continue;
            }
            seen[ns] = k;
            ns += 1;
            let mut i = self.heads.get(&k).copied().unwrap_or(NONE);
            while i != NONE {
                if not_owner != Some(self.owner[i as usize]) {
                    let d = dist(self.points[i as usize], p);
                    if d <= self.tol && best.is_none_or(|(bd, _)| d < bd) {
                        best = Some((d, i));
                    }
                }
                i = self.next[i as usize];
            }
        }
        best.map(|b| b.1)
    }

    /// Adds a new representative unconditionally.
    pub fn push(&mut self, p: V3, owner: u32) -> u32 {
        let id = self.points.len() as u32;
        let k = self.key(p);
        let head = self.heads.insert(k, id).unwrap_or(NONE);
        self.next.push(head);
        self.points.push(p);
        self.owner.push(owner);
        id
    }

    pub fn insert(&mut self, p: V3) -> u32 {
        match self.find(p, None) {
            Some(i) => i,
            None => self.push(p, 0),
        }
    }
}

/// Welded copy of the index buffer: `(vertex map old -> new, welded positions)`.
pub fn weld(positions: &[V3], tol: f64) -> (Vec<u32>, Vec<V3>) {
    let mut w = Welder::new(tol);
    let map = positions.iter().map(|&p| w.insert(p)).collect();
    (map, w.points)
}

/// Edge statistics of an index buffer (vertices must already be welded).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Topology {
    /// Edges used by exactly one triangle.
    pub boundary_edges: usize,
    /// Edges used by more than two triangles.
    pub nonmanifold_edges: usize,
    /// Edges used by two triangles with the same direction (inconsistent winding).
    pub flipped_edges: usize,
    /// Triangles with two identical vertex indices (ignored for the edge counts).
    pub degenerate_triangles: usize,
}

impl Topology {
    /// Closed, 2-manifold in the edge sense and consistently oriented.
    pub fn is_watertight(&self) -> bool {
        self.boundary_edges == 0 && self.nonmanifold_edges == 0 && self.flipped_edges == 0
    }
}

pub fn topology(triangles: &[[u32; 3]]) -> Topology {
    let mut out = Topology::default();
    let mut edges: Vec<(u32, u32, bool)> = Vec::with_capacity(triangles.len() * 3);
    for t in triangles {
        if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
            out.degenerate_triangles += 1;
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            edges.push((a.min(b), a.max(b), a < b));
        }
    }
    edges.sort_unstable();
    let mut i = 0;
    while i < edges.len() {
        let mut j = i + 1;
        while j < edges.len() && edges[j].0 == edges[i].0 && edges[j].1 == edges[i].1 {
            j += 1;
        }
        match j - i {
            1 => out.boundary_edges += 1,
            2 => {
                if edges[i].2 == edges[i + 1].2 {
                    out.flipped_edges += 1;
                }
            }
            _ => out.nonmanifold_edges += 1,
        }
        i = j;
    }
    out
}

/// Topology of a mesh after welding coincident vertices within `tol`.
pub fn mesh_topology(mesh: &Mesh, tol: f64) -> Topology {
    let (map, _) = weld(&mesh.positions, tol);
    let tris: Vec<[u32; 3]> = mesh
        .triangles
        .iter()
        .map(|t| [map[t[0] as usize], map[t[1] as usize], map[t[2] as usize]])
        .collect();
    topology(&tris)
}

/// Total surface area in mm².
pub fn surface_area(mesh: &Mesh) -> f64 {
    (0..mesh.triangles.len())
        .map(|t| {
            let c = mesh.corners(t);
            0.5 * norm(cross(sub(c[1], c[0]), sub(c[2], c[0])))
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refslice::models;

    #[test]
    fn cube_is_watertight_and_open_cube_is_not() {
        let mut m = models::cuboid([0.0; 3], [1.0, 2.0, 3.0]);
        assert!(mesh_topology(&m, 1e-9).is_watertight());
        assert!((surface_area(&m) - 22.0).abs() < 1e-12);
        m.triangles.pop();
        let t = mesh_topology(&m, 1e-9);
        assert_eq!(t.boundary_edges, 3);
        let last = m.triangles.len() - 1;
        m.triangles[last].swap(0, 1);
        assert!(mesh_topology(&m, 1e-9).flipped_edges > 0);
    }

    #[test]
    fn weld_merges_within_tolerance_only() {
        let pts = [
            [0.0, 0.0, 0.0],
            [0.000_05, 0.0, 0.0],
            [0.01, 0.0, 0.0],
            [-0.000_05, 0.0, 0.0],
        ];
        let (map, out) = weld(&pts, 1e-4);
        assert_eq!(map, vec![0, 0, 1, 0]);
        assert_eq!(out.len(), 2);
    }
}
