//! Colour boundaries as polylines over mesh vertices.

use crate::topo::{Topology, NONE};
use splitter_mesh::Mesh;

/// One boundary line between the colours `lo < hi`. Seen from outside and
/// walking along `verts`, the colour `lo` lies on the left.
///
/// A line ends where more than two lines or colours meet, at an open mesh
/// border, or nowhere (`closed`; the first vertex is not repeated).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chain {
    pub lo: u32,
    pub hi: u32,
    pub verts: Vec<u32>,
    pub closed: bool,
}

impl Chain {
    /// The mesh edges of the line.
    pub fn edges(&self) -> Vec<(u32, u32)> {
        let n = self.verts.len();
        let count = if self.closed { n } else { n.saturating_sub(1) };
        (0..count)
            .map(|i| (self.verts[i], self.verts[(i + 1) % n]))
            .collect()
    }
}

/// Extracts all colour boundaries. The result is ordered and reproducible:
/// open lines by their start vertex, then closed lines by their lowest
/// vertex.
pub fn extract_chains(mesh: &Mesh, topo: &Topology) -> Vec<Chain> {
    let nv = mesh.positions.len();
    // Directed boundary edges, colour `lo` on the left: (from, lo, hi, to).
    let mut edges: Vec<(u32, u32, u32, u32)> = Vec::new();
    let mut border = vec![false; nv];
    for (t, tri) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let n = topo.neighbors[t][k];
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            if n == NONE {
                border[a as usize] = true;
                border[b as usize] = true;
            } else if mesh.attr(t) < mesh.attr(n as usize) {
                edges.push((a, mesh.attr(t), mesh.attr(n as usize), b));
            }
        }
    }
    edges.sort_unstable();
    // Per vertex: range of outgoing edges, in-degree, single colour pair.
    let mut first = vec![NONE; nv];
    let mut out_deg = vec![0u32; nv];
    let mut in_deg = vec![0u32; nv];
    let mut pair: Vec<(u32, u32)> = vec![(NONE, NONE); nv];
    let mut mixed = vec![false; nv];
    for (i, &(a, lo, hi, b)) in edges.iter().enumerate() {
        if first[a as usize] == NONE {
            first[a as usize] = i as u32;
        }
        out_deg[a as usize] += 1;
        in_deg[b as usize] += 1;
        for v in [a, b] {
            if pair[v as usize] == (NONE, NONE) {
                pair[v as usize] = (lo, hi);
            } else if pair[v as usize] != (lo, hi) {
                mixed[v as usize] = true;
            }
        }
    }
    let regular = |v: u32| {
        let v = v as usize;
        out_deg[v] == 1 && in_deg[v] == 1 && !mixed[v] && !border[v]
    };
    let mut used = vec![false; edges.len()];
    let mut chains = Vec::new();
    let follow = |start: usize, used: &mut Vec<bool>| -> Chain {
        let (a, lo, hi, mut b) = edges[start];
        used[start] = true;
        let mut verts = vec![a, b];
        let mut closed = false;
        while regular(b) {
            let e = first[b as usize] as usize;
            if used[e] {
                // Back at the start of a closed line.
                closed = true;
                verts.pop();
                break;
            }
            used[e] = true;
            b = edges[e].3;
            verts.push(b);
        }
        Chain {
            lo,
            hi,
            verts,
            closed,
        }
    };
    for i in 0..edges.len() {
        if !used[i] && !regular(edges[i].0) {
            chains.push(follow(i, &mut used));
        }
    }
    for i in 0..edges.len() {
        if !used[i] {
            chains.push(follow(i, &mut used));
        }
    }
    chains
}
