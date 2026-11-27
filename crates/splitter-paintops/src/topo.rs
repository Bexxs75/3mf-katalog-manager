//! Edge neighbourhood of a triangle mesh and the manifold check.

use crate::hash::ekey;
use splitter_mesh::Mesh;

/// "No neighbour" marker.
pub const NONE: u32 = u32::MAX;

/// Edge neighbourhood. Edge `k` of triangle `t` runs from corner `k` to
/// corner `(k + 1) % 3`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Topology {
    /// Triangle across each edge, [`NONE`] at open or non-manifold edges.
    pub neighbors: Vec<[u32; 3]>,
    /// Edges with only one triangle.
    pub boundary_edges: usize,
    /// Edges with more than two triangles.
    pub nonmanifold_edges: usize,
    /// Edges whose two triangles run through them in the same direction.
    pub inconsistent_edges: usize,
    /// Triangles that use a vertex twice.
    pub degenerate_triangles: usize,
}

impl Topology {
    pub fn build(mesh: &Mesh) -> Self {
        let n = mesh.triangles.len();
        // (edge key, triangle, edge number, forward)
        let mut entries: Vec<(u64, u32, u8, bool)> = Vec::with_capacity(3 * n);
        let mut degenerate = 0;
        for (t, tri) in mesh.triangles.iter().enumerate() {
            if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
                degenerate += 1;
                continue;
            }
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                entries.push((ekey(a, b), t as u32, k as u8, a < b));
            }
        }
        entries.sort_unstable();
        let mut topo = Topology {
            neighbors: vec![[NONE; 3]; n],
            degenerate_triangles: degenerate,
            ..Default::default()
        };
        let mut i = 0;
        while i < entries.len() {
            let mut j = i + 1;
            while j < entries.len() && entries[j].0 == entries[i].0 {
                j += 1;
            }
            match j - i {
                1 => topo.boundary_edges += 1,
                2 => {
                    let (a, b) = (entries[i], entries[i + 1]);
                    topo.neighbors[a.1 as usize][a.2 as usize] = b.1;
                    topo.neighbors[b.1 as usize][b.2 as usize] = a.1;
                    if a.3 == b.3 {
                        topo.inconsistent_edges += 1;
                    }
                }
                _ => topo.nonmanifold_edges += 1,
            }
            i = j;
        }
        topo
    }

    /// Closed, manifold and consistently oriented.
    pub fn is_watertight(&self) -> bool {
        self.boundary_edges == 0
            && self.nonmanifold_edges == 0
            && self.inconsistent_edges == 0
            && self.degenerate_triangles == 0
    }
}
