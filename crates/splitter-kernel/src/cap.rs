//! Triangulation of planar boundary loops (caps, hole fills) with a constrained Delaunay
//! triangulation (`spade`). Inside faces are found by flooding from the boundary edge
//! directions, so holes and nested loops come out right without any loop classification.

use spade::{ConstrainedDelaunayTriangulation, Point2, Triangulation};
use std::collections::{HashMap, HashSet};

/// Triangulates the region bounded by the directed edges `bnd`. Every `u -> v` in `bnd` is an
/// edge of the existing surface, so the fill must contain `v -> u`. `to2d` projects a vertex
/// into the plane such that counter-clockwise means the wanted fill normal.
///
/// Returns the triangles (indices of the input vertices) and the number of conflicts
/// (crossing/overlapping constraint edges, duplicate 2D points). `bnd` should be sorted so the
/// result is deterministic.
pub(crate) fn triangulate_boundary(
    bnd: &[(u32, u32)],
    to2d: impl Fn(u32) -> (f64, f64),
) -> (Vec<[u32; 3]>, usize) {
    if bnd.is_empty() {
        return (Vec::new(), 0);
    }
    let mut vid: HashMap<u32, usize> = HashMap::with_capacity(bnd.len());
    let mut verts: Vec<Point2<f64>> = Vec::with_capacity(bnd.len());
    let mut back: Vec<u32> = Vec::with_capacity(bnd.len());
    let mut edges = Vec::with_capacity(bnd.len());
    for &(u, v) in bnd {
        let mut idx = [0usize; 2];
        for (k, w) in [u, v].into_iter().enumerate() {
            idx[k] = *vid.entry(w).or_insert_with(|| {
                let (x, y) = to2d(w);
                verts.push(Point2::new(x, y));
                back.push(w);
                verts.len() - 1
            });
        }
        edges.push(idx);
    }
    if verts.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
        return (Vec::new(), bnd.len());
    }
    let nin = verts.len();
    let mut by_pos: HashMap<(u64, u64), u32> = HashMap::with_capacity(nin);
    for (i, p) in verts.iter().enumerate() {
        by_pos
            .entry(((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits()))
            .or_insert(back[i]);
    }
    let mut conflicts = 0usize;
    let cdt = match ConstrainedDelaunayTriangulation::<Point2<f64>>::try_bulk_load_cdt(
        verts,
        edges,
        |_| conflicts += 1,
    ) {
        Ok(c) => c,
        Err(_) => return (Vec::new(), bnd.len().max(1)),
    };
    conflicts += nin.saturating_sub(cdt.num_vertices());
    let mesh_of = |p: Point2<f64>| {
        by_pos
            .get(&((p.x + 0.0).to_bits(), (p.y + 0.0).to_bits()))
            .copied()
    };
    let bset: HashSet<(u32, u32)> = bnd.iter().copied().collect();
    let mut inside = vec![false; cdt.num_all_faces()];
    let mut stack = Vec::new();
    for e in cdt.directed_edges() {
        let (Some(a), Some(b)) = (mesh_of(e.from().position()), mesh_of(e.to().position())) else {
            continue;
        };
        // the face left of a->b is inside if b->a is a boundary edge of the surface
        if bset.contains(&(b, a)) {
            if let Some(f) = e.face().as_inner() {
                let i = f.fix().index();
                if !inside[i] {
                    inside[i] = true;
                    stack.push(f);
                }
            }
        }
    }
    while let Some(f) = stack.pop() {
        for e in f.adjacent_edges() {
            if e.is_constraint_edge() {
                continue;
            }
            if let Some(g) = e.rev().face().as_inner() {
                let gi = g.fix().index();
                if !inside[gi] {
                    inside[gi] = true;
                    stack.push(g);
                }
            }
        }
    }
    let mut out = Vec::new();
    for f in cdt.inner_faces() {
        if !inside[f.fix().index()] {
            continue;
        }
        let vs = f.vertices();
        match (
            mesh_of(vs[0].position()),
            mesh_of(vs[1].position()),
            mesh_of(vs[2].position()),
        ) {
            (Some(a), Some(b), Some(c)) if a != b && b != c && a != c => out.push([a, b, c]),
            _ => conflicts += 1,
        }
    }
    (out, conflicts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_with_hole() {
        // outer square 0..3 (ccw seen from +z) as surface edges, i.e. fill edges are reversed
        let p: Vec<(f64, f64)> = vec![
            (0.0, 0.0),
            (4.0, 0.0),
            (4.0, 4.0),
            (0.0, 4.0),
            (1.0, 1.0),
            (3.0, 1.0),
            (3.0, 3.0),
            (1.0, 3.0),
        ];
        // the fill must be ccw on the outer loop: fill edges 0->1->2->3, so surface edges reversed
        let mut bnd = vec![(1, 0), (2, 1), (3, 2), (0, 3)];
        // hole: fill runs clockwise around it: 4->7->6->5, surface edges reversed
        bnd.extend([(7, 4), (6, 7), (5, 6), (4, 5)]);
        bnd.sort();
        let (t, c) = triangulate_boundary(&bnd, |v| p[v as usize]);
        assert_eq!(c, 0);
        assert_eq!(t.len(), 8);
        let area: f64 = t
            .iter()
            .map(|t| {
                let (a, b, c) = (p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]);
                0.5 * ((b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0))
            })
            .sum();
        assert!((area - 12.0).abs() < 1e-12, "{area}");
    }
}
