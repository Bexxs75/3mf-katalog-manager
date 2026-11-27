//! Minimal hole filling so that Manifold accepts meshes with open edges. This is a stop-gap
//! until the repair crate (`splitter-repair`) offers the full repair stage; it only closes
//! clean boundary loops (closed and consistently oriented) and leaves everything else alone.
//!
//! Each loop is projected onto its best-fit plane (Newell normal) and triangulated with a
//! constrained Delaunay triangulation. If the projection folds over (conflicts), the loop is
//! closed with a fan around its centroid instead. The fill triangles take the attribute that
//! occurs most often (by edge length) along the loop.

use std::collections::BTreeMap;

use splitter_mesh::math::{cross, dot, length, sub, Vec3};
use splitter_mesh::{Mesh, Topology};

use crate::cap::triangulate_boundary;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HoleFillReport {
    /// Loops closed with a constrained Delaunay triangulation.
    pub filled_cdt: usize,
    /// Loops closed with a centroid fan (non-planar or folding loops).
    pub filled_fan: usize,
    /// Loops left open (not closed or inconsistently oriented, e.g. at non-manifold vertices).
    pub skipped: usize,
    /// Triangles added.
    pub added_triangles: usize,
}

impl HoleFillReport {
    pub fn filled(&self) -> usize {
        self.filled_cdt + self.filled_fan
    }
}

/// Closes the holes of `mesh` in place (see module docs). `tri_attr` must be empty or complete;
/// it is completed with `0` if empty.
pub fn fill_holes(mesh: &mut Mesh) -> HoleFillReport {
    let mut rep = HoleFillReport::default();
    let n = mesh.triangles.len();
    if mesh.tri_attr.len() != n {
        mesh.tri_attr.resize(n, 0);
    }
    let topo = Topology::build(mesh);
    let loops = topo.boundary_loops();
    for lp in loops {
        if !lp.closed || !lp.consistent || lp.vertices.len() < 3 {
            rep.skipped += 1;
            continue;
        }
        let vs = &lp.vertices;
        let k = vs.len();
        // attribute: majority by edge length of the triangles along the loop
        let mut votes: BTreeMap<u32, f64> = BTreeMap::new();
        for &h in &lp.half_edges {
            let t = (h / 3) as usize;
            let (a, b) = topo.half_edge_vertices(h);
            let l = length(sub(mesh.positions[a as usize], mesh.positions[b as usize]));
            *votes
                .entry(mesh.tri_attr.get(t).copied().unwrap_or(0))
                .or_insert(0.0) += l;
        }
        let attr = votes
            .iter()
            .fold(
                (0u32, -1.0f64),
                |best, (&a, &w)| if w > best.1 { (a, w) } else { best },
            )
            .0;
        // Newell normal of the fill (loop walked backwards, since the fill contains v[i+1]->v[i])
        let mut nn = [0.0; 3];
        for i in 0..k {
            let p = mesh.positions[vs[(i + 1) % k] as usize];
            let q = mesh.positions[vs[i] as usize];
            nn[0] += (p[1] - q[1]) * (p[2] + q[2]);
            nn[1] += (p[2] - q[2]) * (p[0] + q[0]);
            nn[2] += (p[0] - q[0]) * (p[1] + q[1]);
        }
        let l = length(nn);
        let mut tris: Vec<[u32; 3]> = Vec::new();
        if l > 1e-300 && l.is_finite() {
            let nrm = [nn[0] / l, nn[1] / l, nn[2] / l];
            let (e1, e2) = basis(nrm);
            let mut bnd: Vec<(u32, u32)> = (0..k).map(|i| (vs[i], vs[(i + 1) % k])).collect();
            bnd.sort_unstable();
            let pos = &mesh.positions;
            let (t, conf) = triangulate_boundary(&bnd, |v| {
                let p = pos[v as usize];
                (dot(p, e1), dot(p, e2))
            });
            if conf == 0 && t.len() == k - 2 {
                tris = t;
                rep.filled_cdt += 1;
            }
        }
        if tris.is_empty() {
            let mut c = [0.0; 3];
            for &v in vs {
                let p = mesh.positions[v as usize];
                for j in 0..3 {
                    c[j] += p[j] / k as f64;
                }
            }
            mesh.positions.push(c);
            let ci = (mesh.positions.len() - 1) as u32;
            for i in 0..k {
                tris.push([vs[(i + 1) % k], vs[i], ci]);
            }
            rep.filled_fan += 1;
        }
        rep.added_triangles += tris.len();
        for t in tris {
            mesh.triangles.push(t);
            mesh.tri_attr.push(attr);
        }
    }
    rep
}

fn basis(n: Vec3) -> (Vec3, Vec3) {
    let a = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let c = cross(n, a);
    let l = length(c);
    let e1 = [c[0] / l, c[1] / l, c[2] / l];
    (e1, cross(n, e1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use splitter_testkit::{assert_watertight, broken, models};

    #[test]
    fn closes_test_holes() {
        for mut m in [broken::with_hole(), broken::with_holes(3)] {
            let r = fill_holes(&mut m);
            assert_eq!(r.skipped, 0);
            assert!(r.filled() >= 1);
            assert_watertight(&m);
        }
    }

    #[test]
    fn closes_open_cylinder_top() {
        let mut m = models::cylinder(5.0, 10.0, 32);
        let (_, hi) = m.bounding_box().unwrap();
        // remove the top cap
        let keep: Vec<usize> = (0..m.triangles.len())
            .filter(|&t| !m.corners(t).iter().all(|p| p[2] == hi[2]))
            .collect();
        m.triangles = keep.iter().map(|&t| m.triangles[t]).collect();
        m.tri_attr.clear();
        let r = fill_holes(&mut m);
        assert_eq!((r.filled_cdt, r.filled_fan), (1, 0));
        assert_eq!(r.added_triangles, 30);
        let rep = assert_watertight(&m);
        let want = models::cylinder_volume(5.0, 10.0, 32);
        assert!((rep.volume - want).abs() < 1e-9 * want);
    }
}
