//! Axis-aligned bounding volume hierarchy over triangles (median split).
//! Used for nearest-point queries, ray casting and overlap (self-intersection) queries.

use crate::geom::*;
use splitter_mesh::Mesh;

const LEAF: usize = 4;

#[derive(Clone, Copy)]
struct Node {
    lo: V3,
    hi: V3,
    /// Leaf: first index into `order`; inner: index of the left child (right = left + 1).
    first: u32,
    /// Leaf: number of triangles (> 0); inner: 0.
    count: u32,
}

pub struct Bvh {
    nodes: Vec<Node>,
    order: Vec<u32>,
    pub tris: Vec<[V3; 3]>,
}

#[inline]
fn box_dist2(p: V3, lo: V3, hi: V3) -> f64 {
    let mut d = 0.0;
    for k in 0..3 {
        let v = if p[k] < lo[k] {
            lo[k] - p[k]
        } else if p[k] > hi[k] {
            p[k] - hi[k]
        } else {
            0.0
        };
        d += v * v;
    }
    d
}

#[inline]
fn boxes_overlap(alo: V3, ahi: V3, blo: V3, bhi: V3) -> bool {
    (0..3).all(|k| alo[k] <= bhi[k] && blo[k] <= ahi[k])
}

pub fn tri_box(t: &[V3; 3]) -> (V3, V3) {
    let mut lo = t[0];
    let mut hi = t[0];
    for p in &t[1..] {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

impl Bvh {
    pub fn from_mesh(mesh: &Mesh) -> Self {
        Self::build((0..mesh.triangles.len()).map(|t| mesh.corners(t)).collect())
    }

    pub fn build(tris: Vec<[V3; 3]>) -> Self {
        let n = tris.len();
        let mut order: Vec<u32> = (0..n as u32).collect();
        let cents: Vec<V3> = tris.iter().map(centroid).collect();
        let boxes: Vec<(V3, V3)> = tris.iter().map(tri_box).collect();
        let mut nodes: Vec<Node> = Vec::with_capacity(2 * n / LEAF + 1);
        nodes.push(Node {
            lo: [0.0; 3],
            hi: [0.0; 3],
            first: 0,
            count: 0,
        });
        let mut stack = vec![(0usize, 0usize, n)];
        while let Some((ni, s, e)) = stack.pop() {
            let mut lo = [f64::INFINITY; 3];
            let mut hi = [f64::NEG_INFINITY; 3];
            let mut clo = [f64::INFINITY; 3];
            let mut chi = [f64::NEG_INFINITY; 3];
            for &t in &order[s..e] {
                let (bl, bh) = boxes[t as usize];
                let c = cents[t as usize];
                for k in 0..3 {
                    lo[k] = lo[k].min(bl[k]);
                    hi[k] = hi[k].max(bh[k]);
                    clo[k] = clo[k].min(c[k]);
                    chi[k] = chi[k].max(c[k]);
                }
            }
            nodes[ni].lo = lo;
            nodes[ni].hi = hi;
            if e - s <= LEAF {
                nodes[ni].first = s as u32;
                nodes[ni].count = (e - s) as u32;
                continue;
            }
            let ext = [chi[0] - clo[0], chi[1] - clo[1], chi[2] - clo[2]];
            let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] {
                0
            } else if ext[1] >= ext[2] {
                1
            } else {
                2
            };
            let mid = s + (e - s) / 2;
            order[s..e].select_nth_unstable_by(mid - s, |&a, &b| {
                cents[a as usize][axis]
                    .total_cmp(&cents[b as usize][axis])
                    .then(a.cmp(&b))
            });
            let left = nodes.len();
            nodes.push(Node {
                lo: [0.0; 3],
                hi: [0.0; 3],
                first: 0,
                count: 0,
            });
            nodes.push(Node {
                lo: [0.0; 3],
                hi: [0.0; 3],
                first: 0,
                count: 0,
            });
            nodes[ni].first = left as u32;
            nodes[ni].count = 0;
            stack.push((left, s, mid));
            stack.push((left + 1, mid, e));
        }
        if n == 0 {
            nodes[0].lo = [f64::INFINITY; 3];
            nodes[0].hi = [f64::NEG_INFINITY; 3];
        }
        Bvh { nodes, order, tris }
    }

    /// Nearest triangle to `p` within squared distance `max_d2`: `(dist², triangle, closest point)`.
    pub fn nearest(&self, p: V3, max_d2: f64) -> Option<(f64, u32, V3)> {
        if self.tris.is_empty() {
            return None;
        }
        let mut best: Option<(f64, u32, V3)> = None;
        let mut best_d2 = max_d2;
        let mut stack: Vec<(f64, u32)> = Vec::with_capacity(64);
        stack.push((box_dist2(p, self.nodes[0].lo, self.nodes[0].hi), 0));
        while let Some((bd, ni)) = stack.pop() {
            if bd > best_d2 {
                continue;
            }
            let node = self.nodes[ni as usize];
            if node.count > 0 {
                for &t in &self.order[node.first as usize..(node.first + node.count) as usize] {
                    let tr = &self.tris[t as usize];
                    let q = closest_point_triangle(p, tr[0], tr[1], tr[2]);
                    let d = dist2(p, q);
                    if d < best_d2 || (d == best_d2 && best.is_some_and(|b| t < b.1)) {
                        best_d2 = d;
                        best = Some((d, t, q));
                    }
                }
            } else {
                let l = node.first;
                let dl = box_dist2(p, self.nodes[l as usize].lo, self.nodes[l as usize].hi);
                let dr = box_dist2(
                    p,
                    self.nodes[l as usize + 1].lo,
                    self.nodes[l as usize + 1].hi,
                );
                // Push the farther child first so the nearer one is popped next.
                if dl <= dr {
                    stack.push((dr, l + 1));
                    stack.push((dl, l));
                } else {
                    stack.push((dl, l));
                    stack.push((dr, l + 1));
                }
            }
        }
        best
    }

    /// Calls `f(triangle)` for every triangle whose box overlaps `[lo, hi]`.
    pub fn query_box(&self, lo: V3, hi: V3, mut f: impl FnMut(u32)) {
        if self.tris.is_empty() {
            return;
        }
        let mut stack = vec![0u32];
        while let Some(ni) = stack.pop() {
            let node = self.nodes[ni as usize];
            if !boxes_overlap(lo, hi, node.lo, node.hi) {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.first as usize..(node.first + node.count) as usize] {
                    let (bl, bh) = tri_box(&self.tris[t as usize]);
                    if boxes_overlap(lo, hi, bl, bh) {
                        f(t);
                    }
                }
            } else {
                stack.push(node.first);
                stack.push(node.first + 1);
            }
        }
    }

    /// Calls `f(triangle, t)` for every triangle hit by the ray `o + t·d`, `t > 0`.
    pub fn ray_hits(&self, o: V3, d: V3, mut f: impl FnMut(u32, f64)) {
        if self.tris.is_empty() {
            return;
        }
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut stack = vec![0u32];
        while let Some(ni) = stack.pop() {
            let node = self.nodes[ni as usize];
            // Slab test.
            let mut t0 = 0.0f64;
            let mut t1 = f64::INFINITY;
            let mut miss = false;
            for k in 0..3 {
                let a = (node.lo[k] - o[k]) * inv[k];
                let b = (node.hi[k] - o[k]) * inv[k];
                let (a, b) = if a <= b { (a, b) } else { (b, a) };
                if a.is_nan() || b.is_nan() {
                    // d[k] == 0 and o on a slab plane: inside iff within slab.
                    if o[k] < node.lo[k] || o[k] > node.hi[k] {
                        miss = true;
                        break;
                    }
                    continue;
                }
                t0 = t0.max(a);
                t1 = t1.min(b);
                if t0 > t1 {
                    miss = true;
                    break;
                }
            }
            if miss {
                continue;
            }
            if node.count > 0 {
                for &t in &self.order[node.first as usize..(node.first + node.count) as usize] {
                    let tr = &self.tris[t as usize];
                    if let Some(tt) = ray_triangle(o, d, tr[0], tr[1], tr[2], 0.0) {
                        if tt > 0.0 {
                            f(t, tt);
                        }
                    }
                }
            } else {
                stack.push(node.first);
                stack.push(node.first + 1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_matches_brute_force() {
        let mut tris = Vec::new();
        for i in 0..200 {
            let f = i as f64;
            tris.push([
                [f, 0.0, (f * 0.37).sin()],
                [f + 1.0, 0.5, 0.0],
                [f, 1.0, (f * 0.11).cos()],
            ]);
        }
        let bvh = Bvh::build(tris.clone());
        for k in 0..50 {
            let p = [k as f64 * 3.7 % 200.0, 2.0 + (k as f64).sin(), 1.5];
            let (d, _, _) = bvh.nearest(p, f64::INFINITY).unwrap();
            let brute = tris
                .iter()
                .map(|t| dist2(p, closest_point_triangle(p, t[0], t[1], t[2])))
                .fold(f64::INFINITY, f64::min);
            assert!((d - brute).abs() < 1e-12);
        }
    }
}
