//! Hole filling: triangulation of a boundary loop.
//!
//! Small loops use a minimum-area dynamic-programming triangulation (O(n³)) with a
//! penalty for triangles facing against the loop normal; big loops fall back to a
//! fan around the loop centroid. Each result carries a simple quality verdict.

use crate::geom::*;

/// Largest loop (edges) triangulated with the O(n³) dynamic program.
pub const DP_LIMIT: usize = 160;

pub struct Patch {
    /// Triangles over loop-local indices; index `n` (== loop length) is the optional centre vertex.
    pub tris: Vec<[u32; 3]>,
    pub center: Option<V3>,
    /// Triangles that face against the loop normal (folds) — 0 for a clean patch.
    pub folded: usize,
    /// Patch diagonals that duplicate an existing mesh edge (non-manifold) — 0 if clean.
    pub duplicate_edges: usize,
    /// Smallest triangle quality in the patch (0 = degenerate, 1 = equilateral).
    pub min_quality: f64,
    /// Largest deviation from the loop's best-fit plane, relative to the loop size.
    pub non_planarity: f64,
}

/// Newell normal (un-normalised) of a closed polygon.
fn newell(pts: &[V3]) -> V3 {
    let mut n = [0.0; 3];
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

/// Triangulates polygon `pts` (in the orientation the patch must have).
#[cfg(test)]
pub fn triangulate(pts: &[V3]) -> Patch {
    triangulate_with(pts, |_, _| false)
}

/// Like [`triangulate`]; `exists(i, j)` tells whether loop vertices `i` and `j` are already
/// joined by a mesh edge. Such diagonals are avoided (they would create non-manifold edges).
pub fn triangulate_with(pts: &[V3], exists: impl Fn(usize, usize) -> bool) -> Patch {
    build(pts, exists, false)
}

/// Fan around the loop centroid (adds one vertex, never adds loop diagonals).
pub fn fan(pts: &[V3]) -> Patch {
    build(pts, |_, _| false, true)
}

fn build(pts: &[V3], exists: impl Fn(usize, usize) -> bool, force_fan: bool) -> Patch {
    let n = pts.len();
    assert!(n >= 3);
    let nrm = normalize(newell(pts));
    let cen = scale(pts.iter().fold([0.0; 3], |s, p| add(s, *p)), 1.0 / n as f64);
    let size = pts
        .iter()
        .map(|p| norm(sub(*p, cen)))
        .fold(0.0, f64::max)
        .max(1e-12);
    let non_planarity = pts
        .iter()
        .map(|p| dot(sub(*p, cen), nrm).abs())
        .fold(0.0, f64::max)
        / size;

    let mut tris: Vec<[u32; 3]> = Vec::with_capacity(n);
    let mut center = None;
    if n == 3 && !force_fan {
        tris.push([0, 1, 2]);
    } else if n <= DP_LIMIT && !force_fan {
        // w(i,k,j) = area + heavy penalty if the triangle faces against the loop normal.
        let weight = |i: usize, k: usize, j: usize| -> f64 {
            let nn = tri_normal(pts[i], pts[k], pts[j]);
            let a = 0.5 * norm(nn);
            let mut w = a;
            if dot(nn, nrm) < 0.0 {
                w += 1e3 * (a + size * size);
            }
            // Diagonal i–j (if not the closing loop edge) already present in the mesh.
            if !(i == 0 && j == n - 1) && j > i + 1 && exists(i, j) {
                w += 1e6 * (a + size * size);
            }
            w
        };
        let idx = |i: usize, j: usize| i * n + j;
        let mut cost = vec![0.0f64; n * n];
        let mut best = vec![0u32; n * n];
        for len in 2..n {
            for i in 0..n - len {
                let j = i + len;
                let mut bc = f64::INFINITY;
                let mut bk = i + 1;
                for k in i + 1..j {
                    let c = cost[idx(i, k)] + cost[idx(k, j)] + weight(i, k, j);
                    if c < bc {
                        bc = c;
                        bk = k;
                    }
                }
                cost[idx(i, j)] = bc;
                best[idx(i, j)] = bk as u32;
            }
        }
        let mut stack = vec![(0usize, n - 1)];
        while let Some((i, j)) = stack.pop() {
            if j < i + 2 {
                continue;
            }
            let k = best[idx(i, j)] as usize;
            tris.push([i as u32, k as u32, j as u32]);
            stack.push((i, k));
            stack.push((k, j));
        }
    } else {
        center = Some(cen);
        for i in 0..n {
            tris.push([i as u32, ((i + 1) % n) as u32, n as u32]);
        }
    }
    let at = |i: u32| {
        if i as usize == n {
            cen
        } else {
            pts[i as usize]
        }
    };
    let mut folded = 0;
    let mut min_quality: f64 = 1.0;
    for t in &tris {
        let (a, b, c) = (at(t[0]), at(t[1]), at(t[2]));
        if dot(tri_normal(a, b, c), nrm) < 0.0 {
            folded += 1;
        }
        min_quality = min_quality.min(tri_quality(a, b, c));
    }
    let mut duplicate_edges = 0;
    if center.is_none() {
        for t in &tris {
            let (i, j) = (t[0] as usize, t[2] as usize);
            if !(i == 0 && j == n - 1) && j > i + 1 && exists(i, j) {
                duplicate_edges += 1;
            }
        }
    }
    Patch {
        tris,
        center,
        folded,
        duplicate_edges,
        min_quality,
        non_planarity,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn square_and_circle() {
        let sq = [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]];
        let p = triangulate(&sq);
        assert_eq!(p.tris.len(), 2);
        assert_eq!(p.folded, 0);
        let area: f64 = p
            .tris
            .iter()
            .map(|t| tri_area(sq[t[0] as usize], sq[t[1] as usize], sq[t[2] as usize]))
            .sum();
        assert!((area - 1.0).abs() < 1e-12);
        let circle: Vec<V3> = (0..40)
            .map(|i| {
                let a = i as f64 / 40.0 * std::f64::consts::TAU;
                [a.cos(), a.sin(), 0.0]
            })
            .collect();
        let p = triangulate(&circle);
        assert_eq!(p.tris.len(), 38);
        assert_eq!(p.folded, 0);
    }

    #[test]
    fn concave_polygon_has_no_folds() {
        // L-shape
        let l = [
            [0., 0., 0.],
            [2., 0., 0.],
            [2., 1., 0.],
            [1., 1., 0.],
            [1., 2., 0.],
            [0., 2., 0.],
        ];
        let p = triangulate(&l);
        assert_eq!(p.folded, 0);
        let area: f64 = p
            .tris
            .iter()
            .map(|t| tri_area(l[t[0] as usize], l[t[1] as usize], l[t[2] as usize]))
            .sum();
        assert!((area - 3.0).abs() < 1e-12, "{area}");
    }
}
