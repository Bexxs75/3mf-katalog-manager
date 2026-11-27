//! Minimal closed-mesh checks used by this crate and its tests.
//! (Local stand-in until `splitter-mesh` ships its topology module.)

use crate::v3::{cross, norm, sub};
use splitter_mesh::Mesh;
use std::collections::HashMap;

/// Result of [`topology`]. A watertight, consistently oriented mesh has all counters at zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Topology {
    /// Directed edges whose opposite edge is missing (open boundary or flipped neighbour).
    pub open_edges: usize,
    /// Directed edges used by more than one triangle (non-manifold or duplicate faces).
    pub nonmanifold_edges: usize,
    /// Triangles with repeated indices or (almost) zero area.
    pub degenerate_triangles: usize,
}

pub fn topology(mesh: &Mesh) -> Topology {
    let mut t = Topology::default();
    let mut edges: HashMap<(u32, u32), u32> = HashMap::with_capacity(mesh.triangles.len() * 3);
    for (i, tri) in mesh.triangles.iter().enumerate() {
        let [a, b, c] = mesh.corners(i);
        if tri[0] == tri[1]
            || tri[1] == tri[2]
            || tri[2] == tri[0]
            || norm(cross(sub(b, a), sub(c, a))) <= 1e-12
        {
            t.degenerate_triangles += 1;
        }
        for k in 0..3 {
            *edges.entry((tri[k], tri[(k + 1) % 3])).or_insert(0) += 1;
        }
    }
    for (&(a, b), &count) in &edges {
        if count > 1 {
            t.nonmanifold_edges += 1;
        }
        if !edges.contains_key(&(b, a)) {
            t.open_edges += 1;
        }
    }
    t
}

/// Closed, edge-manifold, consistently outward oriented (positive volume), no degenerate triangles.
pub fn is_watertight(mesh: &Mesh) -> bool {
    !mesh.triangles.is_empty()
        && mesh.is_valid_indexing()
        && topology(mesh) == Topology::default()
        && mesh.signed_volume() > 0.0
}
