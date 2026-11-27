//! Vertex welding (merging coincident / nearly coincident vertices).
//!
//! Deterministic: vertices are processed in index order; each vertex is merged into the
//! *earliest* already chosen representative within `tolerance` (Euclidean distance), otherwise it
//! becomes a new representative. Representatives keep their original position (no averaging), so
//! welding never moves a vertex by more than `tolerance`. Note that "within tolerance" is not
//! transitive: a chain of points each `0.9 * tol` apart is merged greedily against the
//! representatives, not collapsed into one point.

use crate::hash::{fx_map_with_capacity, FxMap};
use crate::math::{dot, sub};
use crate::Mesh;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeldOptions {
    /// Maximum distance (mm) between two vertices that are merged. `0.0` merges only bitwise equal
    /// coordinates (with `-0.0 == 0.0`).
    pub tolerance: f64,
    /// Drop triangles that end up with a repeated vertex index after welding.
    pub drop_collapsed: bool,
    /// Remove vertices no longer referenced by any triangle (compacting indices, order kept).
    pub drop_unused: bool,
}

impl Default for WeldOptions {
    fn default() -> Self {
        Self {
            tolerance: 0.0,
            drop_collapsed: true,
            drop_unused: true,
        }
    }
}

impl WeldOptions {
    pub fn with_tolerance(tolerance: f64) -> Self {
        Self {
            tolerance,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WeldResult {
    pub mesh: Mesh,
    /// For every input vertex its index in the output mesh (`u32::MAX` if the vertex was unused
    /// and dropped).
    pub vertex_map: Vec<u32>,
    /// For every output triangle the index of the input triangle it came from.
    pub triangle_source: Vec<u32>,
    /// Number of input vertices that were merged into an earlier one.
    pub merged_vertices: usize,
    /// Number of triangles removed because they collapsed.
    pub collapsed_triangles: usize,
}

/// Welds `mesh` with the given options. Triangles with out-of-range indices are dropped
/// (counted as collapsed) instead of panicking.
pub fn weld(mesh: &Mesh, opts: &WeldOptions) -> WeldResult {
    let n = mesh.positions.len();
    let tol = if opts.tolerance.is_finite() && opts.tolerance > 0.0 {
        opts.tolerance
    } else {
        0.0
    };
    // rep_of[i] = representative vertex index (an input index) for vertex i
    let rep_of: Vec<u32> = if tol == 0.0 {
        exact_reps(&mesh.positions)
    } else {
        tolerant_reps(&mesh.positions, tol)
    };
    let merged_vertices = rep_of
        .iter()
        .enumerate()
        .filter(|(i, &r)| r as usize != *i)
        .count();

    let mut triangles = Vec::with_capacity(mesh.triangles.len());
    let mut triangle_source = Vec::with_capacity(mesh.triangles.len());
    let mut collapsed = 0usize;
    for (ti, t) in mesh.triangles.iter().enumerate() {
        if t.iter().any(|&i| i as usize >= n) {
            collapsed += 1;
            continue;
        }
        let r = [
            rep_of[t[0] as usize],
            rep_of[t[1] as usize],
            rep_of[t[2] as usize],
        ];
        if opts.drop_collapsed && (r[0] == r[1] || r[1] == r[2] || r[0] == r[2]) {
            collapsed += 1;
            continue;
        }
        triangles.push(r);
        triangle_source.push(ti as u32);
    }

    // Build the output vertex set: representatives (optionally only referenced ones), in order.
    let mut keep = vec![false; n];
    if opts.drop_unused {
        for t in &triangles {
            for &i in t {
                keep[i as usize] = true;
            }
        }
    } else {
        for (i, &r) in rep_of.iter().enumerate() {
            if r as usize == i {
                keep[i] = true;
            }
        }
    }
    let mut new_index = vec![u32::MAX; n];
    let mut positions = Vec::new();
    for i in 0..n {
        if keep[i] {
            new_index[i] = positions.len() as u32;
            positions.push(mesh.positions[i]);
        }
    }
    for t in triangles.iter_mut() {
        for i in t.iter_mut() {
            *i = new_index[*i as usize];
        }
    }
    let vertex_map: Vec<u32> = rep_of.iter().map(|&r| new_index[r as usize]).collect();
    let tri_attr = if mesh.tri_attr.len() == mesh.triangles.len() && !mesh.tri_attr.is_empty() {
        triangle_source
            .iter()
            .map(|&s| mesh.tri_attr[s as usize])
            .collect()
    } else {
        Vec::new()
    };
    WeldResult {
        mesh: Mesh {
            positions,
            triangles,
            tri_attr,
        },
        vertex_map,
        triangle_source,
        merged_vertices,
        collapsed_triangles: collapsed,
    }
}

/// Convenience: weld with `tolerance`, dropping collapsed triangles and unused vertices.
pub fn weld_vertices(mesh: &Mesh, tolerance: f64) -> Mesh {
    weld(mesh, &WeldOptions::with_tolerance(tolerance)).mesh
}

#[inline]
fn norm_bits(x: f64) -> u64 {
    if x == 0.0 {
        0
    } else {
        x.to_bits()
    }
}

fn exact_reps(pos: &[[f64; 3]]) -> Vec<u32> {
    let mut map: FxMap<[u64; 3], u32> = fx_map_with_capacity(pos.len() / 2 + 16);
    let mut rep = Vec::with_capacity(pos.len());
    for (i, p) in pos.iter().enumerate() {
        let key = [norm_bits(p[0]), norm_bits(p[1]), norm_bits(p[2])];
        if p.iter().any(|c| c.is_nan()) {
            rep.push(i as u32); // NaN never equals anything
            continue;
        }
        let r = *map.entry(key).or_insert(i as u32);
        rep.push(r);
    }
    rep
}

fn tolerant_reps(pos: &[[f64; 3]], tol: f64) -> Vec<u32> {
    // Cell edge 2*tol: a point's tol-ball touches exactly 2 cells per axis -> 8 cells.
    let cell = 2.0 * tol;
    let inv = 1.0 / cell;
    let tol2 = tol * tol;
    let mut head: FxMap<[i64; 3], u32> = fx_map_with_capacity(pos.len() / 2 + 16);
    let mut next: Vec<u32> = vec![u32::MAX; pos.len()]; // linked list of reps inside a cell
    let mut rep = Vec::with_capacity(pos.len());
    for (i, p) in pos.iter().enumerate() {
        if p.iter().any(|c| !c.is_finite()) {
            rep.push(i as u32);
            continue;
        }
        let f = [p[0] * inv, p[1] * inv, p[2] * inv];
        let c = [
            f[0].floor() as i64,
            f[1].floor() as i64,
            f[2].floor() as i64,
        ];
        // neighbour direction per axis: towards the closer cell face
        let d = [0, 1, 2].map(|k| {
            if f[k] - (c[k] as f64) < 0.5 {
                -1i64
            } else {
                1i64
            }
        });
        let mut best = u32::MAX;
        for mask in 0..8u32 {
            let key = [
                c[0] + if mask & 1 != 0 { d[0] } else { 0 },
                c[1] + if mask & 2 != 0 { d[1] } else { 0 },
                c[2] + if mask & 4 != 0 { d[2] } else { 0 },
            ];
            let mut it = head.get(&key).copied().unwrap_or(u32::MAX);
            while it != u32::MAX {
                if it < best {
                    let q = pos[it as usize];
                    let dv = sub(*p, q);
                    if dot(dv, dv) <= tol2 {
                        best = it;
                    }
                }
                it = next[it as usize];
            }
        }
        if best != u32::MAX {
            rep.push(best);
        } else {
            rep.push(i as u32);
            let h = head.entry(c).or_insert(u32::MAX);
            next[i] = *h;
            *h = i as u32;
        }
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn soup_quad() -> Mesh {
        // two triangles of a unit square, unshared vertices, one corner jittered
        Mesh::new(
            vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [1.0, 1.0, 0.0],
                [0.0, 0.0, 0.0],
                [1.0, 1.0, 1e-7],
                [0.0, 1.0, 0.0],
            ],
            vec![[0, 1, 2], [3, 4, 5]],
        )
    }

    #[test]
    fn exact_and_tolerant() {
        let m = soup_quad();
        let r0 = weld(&m, &WeldOptions::default());
        assert_eq!(r0.mesh.positions.len(), 5);
        assert_eq!(r0.merged_vertices, 1);
        let r1 = weld(&m, &WeldOptions::with_tolerance(1e-6));
        assert_eq!(r1.mesh.positions.len(), 4);
        assert_eq!(r1.mesh.triangles, vec![[0, 1, 2], [0, 2, 3]]);
        assert_eq!(r1.vertex_map, vec![0, 1, 2, 0, 2, 3]);
    }

    #[test]
    fn collapsed_and_attr() {
        let mut m = Mesh::new(
            vec![[0.0; 3], [1e-9, 0.0, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
            vec![[0, 1, 2], [0, 3, 2], [0, 9, 1]],
        );
        m.tri_attr = vec![5, 6, 7];
        let r = weld(&m, &WeldOptions::with_tolerance(1e-6));
        assert_eq!(r.collapsed_triangles, 2);
        assert_eq!(r.mesh.triangles.len(), 1);
        assert_eq!(r.mesh.tri_attr, vec![6]);
        assert_eq!(r.triangle_source, vec![1]);
    }

    #[test]
    fn negative_zero_and_nan() {
        let m = Mesh::new(
            vec![[0.0, 0.0, 0.0], [-0.0, 0.0, 0.0], [f64::NAN, 0.0, 0.0]],
            vec![],
        );
        let r = weld(
            &m,
            &WeldOptions {
                drop_unused: false,
                ..WeldOptions::default()
            },
        );
        assert_eq!(r.vertex_map, vec![0, 0, 1]);
    }
}
