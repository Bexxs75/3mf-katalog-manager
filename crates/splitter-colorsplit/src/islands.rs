//! Colour islands: connected areas of one colour.
//!
//! Two triangles belong to the same island when they share an edge and have the same colour;
//! touching in a single vertex does not connect. Islands are per mesh: colour areas that
//! continue on another part of the same object have to be joined by the layer above.

use splitter_mesh::math::dist;
use splitter_mesh::{Mesh, Topology};

use crate::NONE;

pub type IslandId = u32;

/// Replaces colour 0 ("unpainted") by the filament of the part. Unpainted is not a colour of
/// its own: without this step the border painted/unpainted would split areas that print in
/// the same filament. Gives the mesh a full `tri_attr` if it had none.
pub fn resolve_unpainted(mesh: &mut Mesh, extruder: u32) {
    if mesh.tri_attr.len() != mesh.triangles.len() {
        mesh.tri_attr = vec![0; mesh.triangles.len()];
    }
    for c in &mut mesh.tri_attr {
        if *c == 0 {
            *c = extruder;
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IslandConfig {
    /// Islands smaller than this (mm²) are crumbs. `0.0` keeps every island.
    pub min_island_area: f64,
    /// Recolour crumbs to the neighbour they share the longest border with. If `false`,
    /// crumbs stay islands and are only counted.
    pub merge_crumbs: bool,
    /// Upper bound for merge rounds (a round merges every crumb once).
    pub max_merge_passes: usize,
}

impl Default for IslandConfig {
    fn default() -> Self {
        Self {
            min_island_area: 1.0,
            merge_crumbs: true,
            max_merge_passes: 32,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IslandNeighbor {
    pub island: IslandId,
    pub color: u32,
    /// Length of the common border in mm.
    pub shared_length: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Island {
    pub id: IslandId,
    pub color: u32,
    pub triangles: usize,
    /// Surface area in mm².
    pub area: f64,
    /// Length of the border to other colours in mm (open mesh edges do not count).
    pub border_length: f64,
    /// Lowest and highest Z of the island.
    pub z_range: [f64; 2],
    /// Neighbouring islands, ascending by id.
    pub neighbors: Vec<IslandNeighbor>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Islands {
    /// Colour per triangle after crumb merging. This, not the input `tri_attr`, is what the
    /// split works with.
    pub colors: Vec<u32>,
    /// Island per triangle ([`NONE`] for triangles with invalid vertex numbers).
    pub island_of: Vec<IslandId>,
    /// Ordered by their first triangle.
    pub islands: Vec<Island>,
    /// Crumb islands that were recoloured.
    pub merged_crumbs: usize,
    /// Area (mm²) whose colour changed by crumb merging.
    pub merged_area: f64,
    /// Islands found before any merging.
    pub raw_island_count: usize,
    /// Crumbs (islands below the minimum area) before any merging.
    pub raw_crumb_count: usize,
    /// Area of those crumbs in mm².
    pub raw_crumb_area: f64,
    /// Edges used by exactly one triangle.
    pub open_edges: usize,
    /// Edges used by more than two triangles.
    pub non_manifold_edges: usize,
    /// Total length of all colour borders in mm (after merging).
    pub border_length: f64,
    /// Total surface area in mm².
    pub total_area: f64,
}

impl Islands {
    /// The island under a clicked triangle.
    pub fn island_at(&self, triangle: u32) -> Option<IslandId> {
        self.island_of
            .get(triangle as usize)
            .copied()
            .filter(|&i| i != NONE)
    }

    /// All triangles of an island, ascending.
    pub fn triangles_of(&self, island: IslandId) -> Vec<u32> {
        (0..self.island_of.len() as u32)
            .filter(|&t| self.island_of[t as usize] == island)
            .collect()
    }

    /// The whole connected area under a clicked triangle.
    pub fn select(&self, triangle: u32) -> Option<(IslandId, Vec<u32>)> {
        let id = self.island_at(triangle)?;
        Some((id, self.triangles_of(id)))
    }

    /// Islands of one colour, ascending.
    pub fn islands_of_color(&self, color: u32) -> Vec<IslandId> {
        self.islands
            .iter()
            .filter(|i| i.color == color)
            .map(|i| i.id)
            .collect()
    }

    /// `(colour, area in mm², number of islands)`, ascending by colour.
    pub fn color_summary(&self) -> Vec<(u32, f64, usize)> {
        let mut out: Vec<(u32, f64, usize)> = Vec::new();
        for i in &self.islands {
            match out.iter_mut().find(|e| e.0 == i.color) {
                Some(e) => {
                    e.1 += i.area;
                    e.2 += 1;
                }
                None => out.push((i.color, i.area, 1)),
            }
        }
        out.sort_by_key(|e| e.0);
        out
    }

    /// Copy of `mesh` with the merged colours as `tri_attr`.
    pub fn painted_mesh(&self, mesh: &Mesh) -> Mesh {
        Mesh {
            positions: mesh.positions.clone(),
            triangles: mesh.triangles.clone(),
            tri_attr: self.colors.clone(),
        }
    }
}

pub(crate) struct UnionFind(Vec<u32>);

impl UnionFind {
    pub(crate) fn new(n: usize) -> Self {
        Self((0..n as u32).collect())
    }
    pub(crate) fn find(&mut self, mut i: u32) -> u32 {
        while self.0[i as usize] != i {
            self.0[i as usize] = self.0[self.0[i as usize] as usize];
            i = self.0[i as usize];
        }
        i
    }
    /// The smaller index becomes the root, so labels do not depend on the union order.
    pub(crate) fn union(&mut self, a: u32, b: u32) {
        let (x, y) = (self.find(a), self.find(b));
        if x != y {
            self.0[x.max(y) as usize] = x.min(y);
        }
    }
}

struct Labeled {
    island_of: Vec<u32>,
    islands: Vec<Island>,
    border_length: f64,
}

fn label(mesh: &Mesh, topo: &Topology, colors: &[u32], areas: &[f64]) -> Labeled {
    let nt = mesh.triangles.len();
    let mut uf = UnionFind::new(nt);
    for e in 0..topo.edge_count() as u32 {
        let hs = topo.edge_half_edges(e);
        match hs {
            [_] => {}
            [a, b] => {
                if colors[(a / 3) as usize] == colors[(b / 3) as usize] {
                    uf.union(a / 3, b / 3);
                }
            }
            _ => {
                // Non-manifold edge: every pair of equally coloured triangles is connected.
                for (i, a) in hs.iter().enumerate() {
                    for b in &hs[i + 1..] {
                        if colors[(a / 3) as usize] == colors[(b / 3) as usize] {
                            uf.union(a / 3, b / 3);
                        }
                    }
                }
            }
        }
    }
    let mut island_of = vec![NONE; nt];
    let mut root_id = vec![NONE; nt];
    let mut islands: Vec<Island> = Vec::new();
    for t in 0..nt {
        if topo.half_edge_edge(3 * t as u32) == NONE {
            continue; // invalid vertex numbers
        }
        let root = uf.find(t as u32) as usize;
        if root_id[root] == NONE {
            root_id[root] = islands.len() as u32;
            islands.push(Island {
                id: islands.len() as u32,
                color: colors[t],
                triangles: 0,
                area: 0.0,
                border_length: 0.0,
                z_range: [f64::INFINITY, f64::NEG_INFINITY],
                neighbors: Vec::new(),
            });
        }
        let id = root_id[root];
        island_of[t] = id;
        let island = &mut islands[id as usize];
        island.triangles += 1;
        island.area += areas[t];
        for &v in &mesh.triangles[t] {
            let z = mesh.positions[v as usize][2];
            island.z_range[0] = island.z_range[0].min(z);
            island.z_range[1] = island.z_range[1].max(z);
        }
    }
    // Borders between islands.
    let mut pairs: Vec<(u32, u32, f64)> = Vec::new();
    let mut border_length = 0.0;
    for (e, ends) in topo.edges().iter().enumerate() {
        let hs = topo.edge_half_edges(e as u32);
        if hs.len() < 2 {
            continue;
        }
        let len = dist(
            mesh.positions[ends[0] as usize],
            mesh.positions[ends[1] as usize],
        );
        let mut counted = false;
        for (i, a) in hs.iter().enumerate() {
            for b in &hs[i + 1..] {
                let (x, y) = (island_of[(a / 3) as usize], island_of[(b / 3) as usize]);
                if x != y {
                    pairs.push((x.min(y), x.max(y), len));
                    counted = true;
                }
            }
        }
        if counted {
            border_length += len;
        }
    }
    pairs.sort_by_key(|p| (p.0, p.1));
    let mut i = 0;
    while i < pairs.len() {
        let (a, b, _) = pairs[i];
        let mut len = 0.0;
        while i < pairs.len() && pairs[i].0 == a && pairs[i].1 == b {
            len += pairs[i].2;
            i += 1;
        }
        let (ca, cb) = (islands[a as usize].color, islands[b as usize].color);
        islands[a as usize].neighbors.push(IslandNeighbor {
            island: b,
            color: cb,
            shared_length: len,
        });
        islands[a as usize].border_length += len;
        islands[b as usize].neighbors.push(IslandNeighbor {
            island: a,
            color: ca,
            shared_length: len,
        });
        islands[b as usize].border_length += len;
    }
    for island in &mut islands {
        island.neighbors.sort_by_key(|n| n.island);
    }
    Labeled {
        island_of,
        islands,
        border_length,
    }
}

/// Finds the colour islands of `mesh` (colour = `tri_attr`, all 0 if absent) and merges
/// crumbs according to `cfg`.
pub fn find_islands(mesh: &Mesh, cfg: &IslandConfig) -> Islands {
    let nt = mesh.triangles.len();
    let topo = Topology::build(mesh);
    let nv = mesh.positions.len() as u32;
    let areas: Vec<f64> = (0..nt)
        .map(|t| {
            if mesh.triangles[t].iter().all(|&v| v < nv) {
                mesh.triangle_area(t)
            } else {
                0.0
            }
        })
        .collect();
    let original: Vec<u32> = (0..nt).map(|t| mesh.attr(t)).collect();
    let mut colors = original.clone();
    let mut out = Islands::default();
    for e in 0..topo.edge_count() as u32 {
        match topo.edge_valence(e) {
            1 => out.open_edges += 1,
            2 => {}
            _ => out.non_manifold_edges += 1,
        }
    }
    let mut labeled = label(mesh, &topo, &colors, &areas);
    out.raw_island_count = labeled.islands.len();
    let is_crumb = |i: &Island| i.area < cfg.min_island_area;
    for i in labeled.islands.iter().filter(|i| is_crumb(i)) {
        out.raw_crumb_count += 1;
        out.raw_crumb_area += i.area;
    }
    if cfg.merge_crumbs && cfg.min_island_area > 0.0 {
        for _ in 0..cfg.max_merge_passes {
            let mut crumbs: Vec<u32> = labeled
                .islands
                .iter()
                .filter(|i| is_crumb(i) && !i.neighbors.is_empty())
                .map(|i| i.id)
                .collect();
            if crumbs.is_empty() {
                break;
            }
            crumbs.sort_by(|&a, &b| {
                let (x, y) = (&labeled.islands[a as usize], &labeled.islands[b as usize]);
                x.area.total_cmp(&y.area).then(a.cmp(&b))
            });
            let mut target = vec![NONE; labeled.islands.len()];
            let mut changed = vec![false; labeled.islands.len()];
            let mut any = false;
            for &c in &crumbs {
                let island = &labeled.islands[c as usize];
                // Longest common border wins; ties go to the larger, then the earlier island.
                let best = island.neighbors.iter().max_by(|a, b| {
                    a.shared_length
                        .total_cmp(&b.shared_length)
                        .then(
                            labeled.islands[a.island as usize]
                                .area
                                .total_cmp(&labeled.islands[b.island as usize].area),
                        )
                        .then(b.island.cmp(&a.island))
                });
                let Some(best) = best else { continue };
                if changed[best.island as usize] {
                    continue; // its colour is changing in this round, decide next round
                }
                target[c as usize] = best.color;
                changed[c as usize] = true;
                out.merged_crumbs += 1;
                any = true;
            }
            if !any {
                break;
            }
            for t in 0..nt {
                let i = labeled.island_of[t];
                if i != NONE && target[i as usize] != NONE {
                    colors[t] = target[i as usize];
                }
            }
            labeled = label(mesh, &topo, &colors, &areas);
        }
    }
    out.merged_area = (0..nt)
        .filter(|&t| colors[t] != original[t])
        .map(|t| areas[t])
        .sum();
    out.total_area = areas.iter().sum();
    out.colors = colors;
    out.island_of = labeled.island_of;
    out.islands = labeled.islands;
    out.border_length = labeled.border_length;
    out
}
