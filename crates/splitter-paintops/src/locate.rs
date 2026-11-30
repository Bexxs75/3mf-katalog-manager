//! Nearest-triangle lookup for painting: turns a point picked on the surface into a start
//! triangle. A uniform grid is built once; triangles that the paint operations append later are
//! found by a short linear scan (the grid is rebuilt when that list grows long).

use crate::vec3::{dot, point_tri_dist2, tri_normal2, V3};
use splitter_mesh::Mesh;

/// Triangles whose box covers more cells than this are kept in a list that every query checks.
const BIG_CELLS: usize = 4096;
const MAX_AXIS_CELLS: usize = 96;

pub struct TriLocator {
    built: usize,
    lo: V3,
    cell: f64,
    dims: [usize; 3],
    cells: Vec<Vec<u32>>,
    big: Vec<u32>,
}

impl TriLocator {
    pub fn new(mesh: &Mesh) -> Self {
        let n = mesh.triangles.len();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &mesh.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if n == 0 || mesh.positions.is_empty() || lo.iter().chain(&hi).any(|v| !v.is_finite()) {
            return Self {
                built: n,
                lo: [0.0; 3],
                cell: 1.0,
                dims: [1; 3],
                cells: vec![Vec::new()],
                big: Vec::new(),
            };
        }
        let size = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        let longest = size.iter().cloned().fold(0.0, f64::max).max(1e-9);
        let per_axis = ((n as f64).cbrt() * 1.5).clamp(1.0, MAX_AXIS_CELLS as f64);
        let cell = longest / per_axis;
        let dims = [0, 1, 2].map(|k| ((size[k] / cell).floor() as usize + 1).min(MAX_AXIS_CELLS));
        let mut me = Self {
            built: n,
            lo,
            cell,
            dims,
            cells: vec![Vec::new(); dims[0] * dims[1] * dims[2]],
            big: Vec::new(),
        };
        for t in 0..n {
            let c = mesh.corners(t);
            let (a, b) = me.range(
                [0, 1, 2].map(|k| c[0][k].min(c[1][k]).min(c[2][k])),
                [0, 1, 2].map(|k| c[0][k].max(c[1][k]).max(c[2][k])),
            );
            let count = (b[0] - a[0] + 1) * (b[1] - a[1] + 1) * (b[2] - a[2] + 1);
            if count > BIG_CELLS {
                me.big.push(t as u32);
                continue;
            }
            for z in a[2]..=b[2] {
                for y in a[1]..=b[1] {
                    for x in a[0]..=b[0] {
                        let i = me.index([x, y, z]);
                        me.cells[i].push(t as u32);
                    }
                }
            }
        }
        me
    }

    fn index(&self, c: [usize; 3]) -> usize {
        (c[2] * self.dims[1] + c[1]) * self.dims[0] + c[0]
    }

    /// Cell range of a box (clamped to the grid).
    fn range(&self, lo: V3, hi: V3) -> ([usize; 3], [usize; 3]) {
        let f = |v: f64, k: usize| {
            (((v - self.lo[k]) / self.cell).floor().max(0.0) as usize).min(self.dims[k] - 1)
        };
        (
            [f(lo[0], 0), f(lo[1], 1), f(lo[2], 2)],
            [f(hi[0], 0), f(hi[1], 1), f(hi[2], 2)],
        )
    }

    /// The triangle nearest to `point` within `max_dist`, with its distance. With `normal`, a
    /// triangle facing that way (`dot > 0`) wins over a nearer one that faces away; without any
    /// facing triangle in range the nearest of all is taken.
    pub fn nearest(
        &mut self,
        mesh: &Mesh,
        point: V3,
        max_dist: f64,
        normal: Option<V3>,
    ) -> Option<(u32, f64)> {
        if mesh.triangles.len() - self.built.min(mesh.triangles.len())
            > (self.built / 4).max(20_000)
        {
            *self = Self::new(mesh);
        }
        if !max_dist.is_finite() || max_dist < 0.0 || point.iter().any(|v| !v.is_finite()) {
            return None;
        }
        let n = mesh.triangles.len();
        let mut best_any: Option<(u32, f64)> = None;
        let mut best_facing: Option<(u32, f64)> = None;
        let max2 = max_dist * max_dist;
        let mut consider = |t: u32| {
            let [a, b, c] = mesh.corners(t as usize);
            let d2 = point_tri_dist2(point, a, b, c);
            if d2 > max2 {
                return;
            }
            if best_any.is_none_or(|(_, d)| d2 < d) {
                best_any = Some((t, d2));
            }
            if let Some(nv) = normal {
                if dot(nv, tri_normal2(a, b, c)) > 0.0 && best_facing.is_none_or(|(_, d)| d2 < d) {
                    best_facing = Some((t, d2));
                }
            }
        };
        let (a, b) = self.range(
            [0, 1, 2].map(|k| point[k] - max_dist),
            [0, 1, 2].map(|k| point[k] + max_dist),
        );
        // A point far outside the grid clamps onto its border cells: harmless, the distance decides.
        for z in a[2]..=b[2] {
            for y in a[1]..=b[1] {
                for x in a[0]..=b[0] {
                    for &t in &self.cells[self.index([x, y, z])] {
                        if (t as usize) < n {
                            consider(t);
                        }
                    }
                }
            }
        }
        for &t in &self.big {
            if (t as usize) < n {
                consider(t);
            }
        }
        for t in self.built..n {
            consider(t as u32);
        }
        best_facing.or(best_any).map(|(t, d2)| (t, d2.sqrt()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::grid_box;

    #[test]
    fn finds_the_nearest_triangle_and_prefers_the_facing_one() {
        let mesh = grid_box([10.0, 10.0, 10.0], [4, 4, 4]);
        let mut loc = TriLocator::new(&mesh);
        let (t, d) = loc.nearest(&mesh, [5.0, 5.0, 10.2], 1.0, None).unwrap();
        assert!((d - 0.2).abs() < 1e-9);
        let [a, b, c] = mesh.corners(t as usize);
        assert!([a, b, c].iter().all(|p| (p[2] - 10.0).abs() < 1e-9));
        assert!(loc.nearest(&mesh, [5.0, 5.0, 12.0], 1.0, None).is_none());
        // near an edge both faces are in reach; the normal decides
        let (t, _) = loc
            .nearest(&mesh, [9.9, 5.0, 9.9], 1.0, Some([1.0, 0.0, 0.0]))
            .unwrap();
        let [a, b, c] = mesh.corners(t as usize);
        assert!([a, b, c].iter().all(|p| (p[0] - 10.0).abs() < 1e-9));
        let (t, _) = loc
            .nearest(&mesh, [9.9, 5.0, 9.9], 1.0, Some([0.0, 0.0, 1.0]))
            .unwrap();
        let [a, b, c] = mesh.corners(t as usize);
        assert!([a, b, c].iter().all(|p| (p[2] - 10.0).abs() < 1e-9));
    }
}
