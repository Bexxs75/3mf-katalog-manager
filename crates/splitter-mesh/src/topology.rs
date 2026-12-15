//! Edge / half-edge adjacency, triangle neighbours, connected components, boundary loops and
//! singular ("self-touching") vertices.
//!
//! Half-edge `h = 3 * t + k` runs from `triangles[t][k]` to `triangles[t][(k + 1) % 3]`.
//! Every undirected vertex pair used by at least one half-edge is an *edge*. An edge with one
//! half-edge is a boundary (open) edge, with two a manifold edge, with more a non-manifold edge.
//! All results are deterministic (sorted by index, no hash iteration order involved).

use crate::Mesh;

/// Marker for "no edge / no element".
pub const NONE: u32 = u32::MAX;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeKind {
    /// Exactly one adjacent triangle side.
    Boundary,
    /// Exactly two adjacent triangle sides.
    Manifold,
    /// Three or more adjacent triangle sides.
    NonManifold,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundaryLoop {
    /// Vertices in half-edge direction (`v[i] -> v[i+1]` is a boundary half-edge).
    pub vertices: Vec<u32>,
    /// The boundary half-edges in walking order.
    pub half_edges: Vec<u32>,
    /// `false` if the walk could not be closed (open chain, e.g. at non-manifold vertices).
    pub closed: bool,
    /// `false` if some half-edge had to be walked against its direction (neighbouring triangles
    /// of the hole are inconsistently oriented); `vertices` then follow the walk, not the
    /// half-edges.
    pub consistent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Components {
    /// Component id per triangle (ids ordered by their smallest triangle index).
    pub labels: Vec<u32>,
    pub count: usize,
}

impl Components {
    /// Triangle indices per component.
    pub fn triangles_per_component(&self) -> Vec<Vec<u32>> {
        let mut out = vec![Vec::new(); self.count];
        for (t, &c) in self.labels.iter().enumerate() {
            if c != NONE {
                out[c as usize].push(t as u32);
            }
        }
        out
    }
}

#[derive(Debug, Clone)]
pub struct Topology {
    vertex_count: usize,
    triangles: Vec<[u32; 3]>,
    /// Edge id per half-edge (`NONE` for triangles with out-of-range indices).
    he_edge: Vec<u32>,
    /// `(lo, hi)` vertex pair per edge, sorted lexicographically by edge id.
    edges: Vec<[u32; 2]>,
    edge_offsets: Vec<u32>,
    edge_he: Vec<u32>,
    vert_offsets: Vec<u32>,
    vert_tris: Vec<u32>,
}

impl Topology {
    /// Builds the adjacency. Triangles with out-of-range vertex indices are ignored (their
    /// half-edges map to [`NONE`]); this never panics.
    pub fn build(mesh: &Mesh) -> Self {
        let nv = mesh.positions.len();
        let nt = mesh.triangles.len();
        let valid = |t: &[u32; 3]| t.iter().all(|&i| (i as usize) < nv);
        let mut keys: Vec<(u64, u32)> = Vec::with_capacity(nt * 3);
        for (ti, t) in mesh.triangles.iter().enumerate() {
            if !valid(t) {
                continue;
            }
            for k in 0..3 {
                let a = t[k];
                let b = t[(k + 1) % 3];
                let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
                keys.push((((lo as u64) << 32) | hi as u64, (3 * ti + k) as u32));
            }
        }
        keys.sort_unstable();
        let mut he_edge = vec![NONE; nt * 3];
        let mut edges = Vec::new();
        let mut edge_offsets = Vec::new();
        let mut edge_he = Vec::with_capacity(keys.len());
        let mut last = u64::MAX;
        for &(key, h) in &keys {
            if key != last {
                edge_offsets.push(edge_he.len() as u32);
                edges.push([(key >> 32) as u32, key as u32]);
                last = key;
            }
            he_edge[h as usize] = (edges.len() - 1) as u32;
            edge_he.push(h);
        }
        edge_offsets.push(edge_he.len() as u32);

        // vertex -> triangles (CSR); a triangle is listed once per distinct corner vertex
        let mut counts = vec![0u32; nv + 1];
        for t in mesh.triangles.iter().filter(|t| valid(t)) {
            for (k, &v) in t.iter().enumerate() {
                if !t[..k].contains(&v) {
                    counts[v as usize + 1] += 1;
                }
            }
        }
        for i in 0..nv {
            counts[i + 1] += counts[i];
        }
        let vert_offsets = counts.clone();
        let mut fill = counts;
        let mut vert_tris = vec![0u32; *vert_offsets.last().unwrap_or(&0) as usize];
        for (ti, t) in mesh.triangles.iter().enumerate() {
            if !valid(t) {
                continue;
            }
            for (k, &v) in t.iter().enumerate() {
                if !t[..k].contains(&v) {
                    vert_tris[fill[v as usize] as usize] = ti as u32;
                    fill[v as usize] += 1;
                }
            }
        }

        Topology {
            vertex_count: nv,
            triangles: mesh.triangles.clone(),
            he_edge,
            edges,
            edge_offsets,
            edge_he,
            vert_offsets,
            vert_tris,
        }
    }

    pub fn vertex_count(&self) -> usize {
        self.vertex_count
    }
    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }
    pub fn edges(&self) -> &[[u32; 2]] {
        &self.edges
    }
    /// Edge id of half-edge `h` (or [`NONE`]).
    pub fn half_edge_edge(&self, h: u32) -> u32 {
        self.he_edge[h as usize]
    }
    /// `(from, to)` vertices of half-edge `h`.
    pub fn half_edge_vertices(&self, h: u32) -> (u32, u32) {
        let t = self.triangles[(h / 3) as usize];
        let k = (h % 3) as usize;
        (t[k], t[(k + 1) % 3])
    }
    /// All half-edges lying on edge `e`, ascending.
    pub fn edge_half_edges(&self, e: u32) -> &[u32] {
        let a = self.edge_offsets[e as usize] as usize;
        let b = self.edge_offsets[e as usize + 1] as usize;
        &self.edge_he[a..b]
    }
    pub fn edge_valence(&self, e: u32) -> usize {
        self.edge_half_edges(e).len()
    }
    pub fn edge_kind(&self, e: u32) -> EdgeKind {
        match self.edge_valence(e) {
            1 => EdgeKind::Boundary,
            2 => EdgeKind::Manifold,
            _ => EdgeKind::NonManifold,
        }
    }
    /// Edge id between vertices `a` and `b`, if any (binary search).
    pub fn find_edge(&self, a: u32, b: u32) -> Option<u32> {
        let key = if a <= b { [a, b] } else { [b, a] };
        self.edges.binary_search(&key).ok().map(|e| e as u32)
    }
    /// Opposite half-edge across a manifold edge.
    pub fn twin(&self, h: u32) -> Option<u32> {
        let e = self.he_edge[h as usize];
        if e == NONE {
            return None;
        }
        match self.edge_half_edges(e) {
            [x, y] => Some(if *x == h { *y } else { *x }),
            _ => None,
        }
    }
    /// Neighbour triangle across each side `k` (side `k` = half-edge `3t+k`), manifold edges only.
    pub fn triangle_neighbors(&self, t: u32) -> [Option<u32>; 3] {
        [0, 1, 2].map(|k| self.twin(3 * t + k).map(|h| h / 3))
    }
    /// Manifold edge whose two half-edges run in the same direction (orientation flip).
    pub fn is_inconsistent(&self, e: u32) -> bool {
        match self.edge_half_edges(e) {
            [x, y] => self.half_edge_vertices(*x) == self.half_edge_vertices(*y),
            _ => false,
        }
    }
    /// Triangles incident to vertex `v` (ascending, each once).
    pub fn vertex_triangles(&self, v: u32) -> &[u32] {
        let a = self.vert_offsets[v as usize] as usize;
        let b = self.vert_offsets[v as usize + 1] as usize;
        &self.vert_tris[a..b]
    }
    pub fn is_vertex_referenced(&self, v: u32) -> bool {
        !self.vertex_triangles(v).is_empty()
    }

    pub fn boundary_edges(&self) -> Vec<u32> {
        (0..self.edges.len() as u32)
            .filter(|&e| self.edge_valence(e) == 1)
            .collect()
    }
    pub fn non_manifold_edges(&self) -> Vec<u32> {
        (0..self.edges.len() as u32)
            .filter(|&e| self.edge_valence(e) > 2)
            .collect()
    }
    pub fn inconsistent_edges(&self) -> Vec<u32> {
        (0..self.edges.len() as u32)
            .filter(|&e| self.is_inconsistent(e))
            .collect()
    }

    /// Edge-connected components (triangles sharing any edge, manifold or not, are connected).
    pub fn components(&self) -> Components {
        let nt = self.triangles.len();
        let mut uf = UnionFind::new(nt);
        for e in 0..self.edges.len() as u32 {
            let hs = self.edge_half_edges(e);
            for w in hs.windows(2) {
                uf.union(w[0] / 3, w[1] / 3);
            }
        }
        let valid: Vec<bool> = (0..nt).map(|t| self.he_edge[3 * t] != NONE).collect();
        label(&mut uf, &valid)
    }

    /// Vertex-connected components (triangles sharing a vertex are connected).
    pub fn vertex_components(&self) -> Components {
        let nt = self.triangles.len();
        let mut uf = UnionFind::new(nt);
        for v in 0..self.vertex_count as u32 {
            let ts = self.vertex_triangles(v);
            for w in ts.windows(2) {
                uf.union(w[0], w[1]);
            }
        }
        let valid: Vec<bool> = (0..nt).map(|t| self.he_edge[3 * t] != NONE).collect();
        label(&mut uf, &valid)
    }

    /// Boundary loops (holes). Walks boundary half-edges in their direction; at vertices with
    /// several outgoing boundary half-edges the smallest unused one is taken. If no outgoing one
    /// is left, an unused incoming one is walked backwards (orientation defect at the hole).
    pub fn boundary_loops(&self) -> Vec<BoundaryLoop> {
        // boundary half-edges indexed by start and by end vertex
        let mut by_from: Vec<(u32, u32)> = Vec::new(); // (from, half-edge)
        let mut by_to: Vec<(u32, u32)> = Vec::new(); // (to, half-edge)
        for e in 0..self.edges.len() as u32 {
            if let [h] = self.edge_half_edges(e) {
                let (a, b) = self.half_edge_vertices(*h);
                by_from.push((a, *h));
                by_to.push((b, *h));
            }
        }
        by_from.sort_unstable();
        by_to.sort_unstable();
        let mut used: Vec<bool> = vec![false; self.triangles.len() * 3];
        // A selected half-edge is consumed immediately. Keep separate cursors
        // for each direction, skipping edges already walked from the other end.
        fn cursors(
            list: &[(u32, u32)],
        ) -> std::collections::HashMap<u32, std::slice::Iter<'_, (u32, u32)>> {
            list.chunk_by(|a, b| a.0 == b.0)
                .map(|run| (run[0].0, run.iter()))
                .collect()
        }
        let mut outgoing = cursors(&by_from);
        let mut incoming = cursors(&by_to);
        let mut order: Vec<u32> = by_from.iter().map(|&(_, h)| h).collect();
        order.sort_unstable();
        let mut loops = Vec::new();
        for &first in &order {
            if used[first as usize] {
                continue;
            }
            let start_v = self.half_edge_vertices(first).0;
            let mut verts = Vec::new();
            let mut hes = Vec::new();
            let mut consistent = true;
            let mut cur = first;
            let mut at = start_v; // vertex where `cur` is entered
            let closed = loop {
                used[cur as usize] = true;
                let (a, b) = self.half_edge_vertices(cur);
                let next_v = if a == at { b } else { a };
                verts.push(at);
                hes.push(cur);
                if next_v == start_v {
                    break true;
                }
                at = next_v;
                let unused = |&(_, h): &(u32, u32)| (!used[h as usize]).then_some(h);
                if let Some(n) = outgoing.get_mut(&at).and_then(|it| it.find_map(unused)) {
                    cur = n;
                } else if let Some(n) = incoming.get_mut(&at).and_then(|it| it.find_map(unused)) {
                    consistent = false; // walk against the half-edge direction
                    cur = n;
                } else {
                    break false;
                }
            };
            loops.push(BoundaryLoop {
                vertices: verts,
                half_edges: hes,
                closed,
                consistent,
            });
        }
        loops
    }

    /// Number of triangle fans around vertex `v`: incident triangles joined across manifold edges
    /// `(v, w)` (0 for unreferenced vertices). More than one fan means the surface touches itself
    /// at `v` (also at both ends of a non-manifold edge).
    pub fn vertex_fan_count(&self, v: u32) -> usize {
        let ts = self.vertex_triangles(v);
        if ts.len() <= 1 {
            return ts.len();
        }
        let mut pairs: Vec<(u32, u32)> = Vec::with_capacity(ts.len() * 2);
        for (li, &t) in ts.iter().enumerate() {
            for &w in &self.triangles[t as usize] {
                if w != v {
                    pairs.push((w, li as u32));
                }
            }
        }
        pairs.sort_unstable();
        pairs.dedup();
        // join two triangles only across a manifold edge (v, w): exactly two triangles use it
        let mut uf = UnionFind::new(ts.len());
        let mut i = 0;
        while i < pairs.len() {
            let mut j = i + 1;
            while j < pairs.len() && pairs[j].0 == pairs[i].0 {
                j += 1;
            }
            if j - i == 2 {
                uf.union(pairs[i].1, pairs[i + 1].1);
            }
            i = j;
        }
        (0..ts.len() as u32).filter(|&i| uf.find(i) == i).count()
    }

    /// Vertices where the surface touches itself (more than one triangle fan).
    pub fn singular_vertices(&self) -> Vec<u32> {
        (0..self.vertex_count as u32)
            .filter(|&v| self.vertex_fan_count(v) > 1)
            .collect()
    }
}

fn label(uf: &mut UnionFind, valid: &[bool]) -> Components {
    let n = valid.len();
    let mut map = vec![NONE; n];
    let mut labels = vec![NONE; n];
    let mut count = 0u32;
    for t in 0..n {
        if !valid[t] {
            continue;
        }
        let r = uf.find(t as u32) as usize;
        if map[r] == NONE {
            map[r] = count;
            count += 1;
        }
        labels[t] = map[r];
    }
    Components {
        labels,
        count: count as usize,
    }
}

/// Union-find with path halving and union by index (deterministic).
pub(crate) struct UnionFind {
    parent: Vec<u32>,
}

impl UnionFind {
    pub(crate) fn new(n: usize) -> Self {
        Self {
            parent: (0..n as u32).collect(),
        }
    }
    pub(crate) fn find(&mut self, mut x: u32) -> u32 {
        while self.parent[x as usize] != x {
            let p = self.parent[x as usize];
            self.parent[x as usize] = self.parent[p as usize];
            x = p;
        }
        x
    }
    pub(crate) fn union(&mut self, a: u32, b: u32) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
            self.parent[hi as usize] = lo;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::unit_cube;

    #[test]
    fn many_boundaries_through_one_vertex() {
        let n = 50_000;
        let hub = 2 * n;
        let mesh = Mesh::new(
            vec![[0.; 3]; hub as usize + 1],
            (0..n).map(|i| [2 * i, hub, 2 * i + 1]).collect(),
        );
        let loops = Topology::build(&mesh).boundary_loops();
        assert_eq!(loops.len(), n as usize);
        for (i, l) in (0..n).zip(loops) {
            assert_eq!(l.vertices, [2 * i, hub, 2 * i + 1]);
            assert_eq!(l.half_edges, [3 * i, 3 * i + 1, 3 * i + 2]);
            assert!(l.closed && l.consistent);
        }
    }

    #[test]
    fn cube_topology() {
        let m = unit_cube();
        let t = Topology::build(&m);
        assert_eq!(t.edge_count(), 18);
        assert!(t.boundary_edges().is_empty());
        assert!(t.non_manifold_edges().is_empty());
        assert!(t.inconsistent_edges().is_empty());
        assert_eq!(t.components().count, 1);
        assert!(t.singular_vertices().is_empty());
        for tri in 0..12 {
            assert!(t.triangle_neighbors(tri).iter().all(|n| n.is_some()));
        }
        assert!(t.find_edge(0, 1).is_some());
        assert!(t.find_edge(0, 6).is_none());
    }

    #[test]
    fn hole_loop() {
        let mut m = unit_cube();
        m.triangles.truncate(10); // removes the two triangles of one side -> square hole
        let t = Topology::build(&m);
        assert_eq!(t.boundary_edges().len(), 4);
        let loops = t.boundary_loops();
        assert_eq!(loops.len(), 1);
        assert!(loops[0].closed);
        assert_eq!(loops[0].vertices.len(), 4);
    }

    #[test]
    fn invalid_indices_do_not_panic() {
        let m = Mesh::new(vec![[0.0; 3]; 3], vec![[0, 1, 2], [0, 1, 7]]);
        let t = Topology::build(&m);
        assert_eq!(t.edge_count(), 3);
        assert_eq!(t.components().count, 1);
        assert_eq!(t.components().labels[1], NONE);
    }

    #[test]
    fn bowtie_vertex() {
        // two triangles touching only at vertex 0
        let m = Mesh::new(
            vec![
                [0.0; 3],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [-1.0, 0.0, 0.0],
                [0.0, -1.0, 0.0],
            ],
            vec![[0, 1, 2], [0, 3, 4]],
        );
        let t = Topology::build(&m);
        assert_eq!(t.singular_vertices(), vec![0]);
        assert_eq!(t.components().count, 2);
        assert_eq!(t.vertex_components().count, 1);
    }
}
