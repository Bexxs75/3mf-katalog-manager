//! Axis-aligned bounding-volume hierarchy over triangles: closest point and inside test.

use crate::math::{add, cross, dot, scale, sub, V3};
use splitter_mesh::Mesh;

#[derive(Clone, Copy)]
struct Node {
    lo: V3,
    hi: V3,
    /// Inner node: index of left child (right = left + 1). Leaf: first triangle slot.
    a: u32,
    /// Leaf: number of triangles; inner: 0.
    count: u32,
}

/// Static BVH. Triangle indices returned by queries refer to the source mesh.
pub struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<[V3; 3]>,
    order: Vec<u32>,
}

/// Result of a closest-point query.
#[derive(Debug, Clone, Copy)]
pub struct Closest {
    pub dist: f64,
    pub tri: u32,
    pub point: V3,
}

const LEAF: usize = 4;

impl Bvh {
    pub fn build(mesh: &Mesh) -> Self {
        let n = mesh.triangles.len();
        let all: Vec<[V3; 3]> = (0..n).map(|t| mesh.corners(t)).collect();
        let cent: Vec<V3> = all
            .iter()
            .map(|t| scale(add(add(t[0], t[1]), t[2]), 1.0 / 3.0))
            .collect();
        let mut order: Vec<u32> = (0..n as u32).collect();
        let mut nodes = Vec::with_capacity(2 * n / LEAF + 2);
        if n > 0 {
            nodes.push(Node {
                lo: [0.0; 3],
                hi: [0.0; 3],
                a: 0,
                count: 0,
            });
            // Explicit stack: (node index, start, end).
            let mut stack = vec![(0usize, 0usize, n)];
            while let Some((ni, s, e)) = stack.pop() {
                let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
                let (mut clo, mut chi) = (lo, hi);
                for &t in &order[s..e] {
                    for p in &all[t as usize] {
                        for k in 0..3 {
                            lo[k] = lo[k].min(p[k]);
                            hi[k] = hi[k].max(p[k]);
                        }
                    }
                    let c = cent[t as usize];
                    for k in 0..3 {
                        clo[k] = clo[k].min(c[k]);
                        chi[k] = chi[k].max(c[k]);
                    }
                }
                nodes[ni].lo = lo;
                nodes[ni].hi = hi;
                if e - s <= LEAF {
                    nodes[ni].a = s as u32;
                    nodes[ni].count = (e - s) as u32;
                    continue;
                }
                let ext = sub(chi, clo);
                let axis = if ext[0] >= ext[1] && ext[0] >= ext[2] {
                    0
                } else if ext[1] >= ext[2] {
                    1
                } else {
                    2
                };
                let mid = (e - s) / 2;
                order[s..e].select_nth_unstable_by(mid, |&x, &y| {
                    cent[x as usize][axis].total_cmp(&cent[y as usize][axis])
                });
                let left = nodes.len();
                nodes.push(Node {
                    lo: [0.0; 3],
                    hi: [0.0; 3],
                    a: 0,
                    count: 0,
                });
                nodes.push(Node {
                    lo: [0.0; 3],
                    hi: [0.0; 3],
                    a: 0,
                    count: 0,
                });
                nodes[ni].a = left as u32;
                stack.push((left, s, s + mid));
                stack.push((left + 1, s + mid, e));
            }
        }
        let tris = order.iter().map(|&t| all[t as usize]).collect();
        Self { nodes, tris, order }
    }

    pub fn is_empty(&self) -> bool {
        self.tris.is_empty()
    }

    /// Closest surface point within `max_dist` (use `f64::INFINITY` for unbounded).
    pub fn closest(&self, p: V3, max_dist: f64) -> Option<Closest> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut best2 = if max_dist.is_finite() {
            max_dist * max_dist
        } else {
            f64::INFINITY
        };
        let mut best: Option<(usize, V3)> = None;
        let mut stack = [0u32; 96];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            if box_dist2(node, p) > best2 {
                continue;
            }
            if node.count > 0 {
                for (i, tri) in self
                    .tris
                    .iter()
                    .enumerate()
                    .skip(node.a as usize)
                    .take(node.count as usize)
                {
                    let q = closest_on_triangle(p, tri);
                    let d = sub(p, q);
                    let d2 = dot(d, d);
                    if d2 <= best2 {
                        best2 = d2;
                        best = Some((i, q));
                    }
                }
            } else {
                let (l, r) = (node.a, node.a + 1);
                let dl = box_dist2(&self.nodes[l as usize], p);
                let dr = box_dist2(&self.nodes[r as usize], p);
                // Push the farther child first so the nearer one is visited first.
                let (near, far) = if dl <= dr { (l, r) } else { (r, l) };
                stack[sp] = far;
                stack[sp + 1] = near;
                sp += 2;
            }
        }
        best.map(|(i, q)| Closest {
            dist: best2.sqrt(),
            tri: self.order[i],
            point: q,
        })
    }

    /// Number of triangles hit by the ray `o + t*d`, `t > 0`.
    fn ray_hits(&self, o: V3, d: V3) -> u32 {
        if self.nodes.is_empty() {
            return 0;
        }
        let inv = [1.0 / d[0], 1.0 / d[1], 1.0 / d[2]];
        let mut hits = 0;
        let mut stack = [0u32; 96];
        let mut sp = 1;
        while sp > 0 {
            sp -= 1;
            let node = &self.nodes[stack[sp] as usize];
            let (mut t0, mut t1) = (0.0f64, f64::INFINITY);
            for k in 0..3 {
                let a = (node.lo[k] - o[k]) * inv[k];
                let b = (node.hi[k] - o[k]) * inv[k];
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
            if t0 > t1 {
                continue;
            }
            if node.count > 0 {
                for tri in &self.tris[node.a as usize..(node.a + node.count) as usize] {
                    if ray_triangle(o, d, tri) {
                        hits += 1;
                    }
                }
            } else {
                stack[sp] = node.a;
                stack[sp + 1] = node.a + 1;
                sp += 2;
            }
        }
        hits
    }

    /// Point-in-solid test by ray parity (majority of three rays). Only meaningful for closed meshes
    /// and for points that are not on the surface.
    pub fn inside(&self, p: V3) -> bool {
        // These are arbitrary ray directions, not approximations of mathematical constants.
        #[allow(clippy::approx_constant)]
        const DIRS: [V3; 3] = [
            [0.318_31, 0.577_22, 0.751_06],
            [-0.612_37, 0.262_87, -0.745_60],
            [0.141_42, -0.866_03, 0.479_43],
        ];
        let votes = DIRS
            .iter()
            .filter(|d| self.ray_hits(p, **d) % 2 == 1)
            .count();
        votes >= 2
    }
}

fn box_dist2(n: &Node, p: V3) -> f64 {
    let mut d2 = 0.0;
    for (k, &pk) in p.iter().enumerate() {
        let d = (n.lo[k] - pk).max(pk - n.hi[k]).max(0.0);
        d2 += d * d;
    }
    d2
}

fn ray_triangle(o: V3, d: V3, t: &[V3; 3]) -> bool {
    let e1 = sub(t[1], t[0]);
    let e2 = sub(t[2], t[0]);
    let h = cross(d, e2);
    let a = dot(e1, h);
    if a.abs() < 1e-300 {
        return false;
    }
    let f = 1.0 / a;
    let s = sub(o, t[0]);
    let u = f * dot(s, h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let q = cross(s, e1);
    let v = f * dot(d, q);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    f * dot(e2, q) > 0.0
}

/// Closest point on a triangle (Ericson, Real-Time Collision Detection, 5.1.5).
pub fn closest_on_triangle(p: V3, t: &[V3; 3]) -> V3 {
    let (a, b, c) = (t[0], t[1], t[2]);
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = if d1 - d3 != 0.0 { d1 / (d1 - d3) } else { 0.0 };
        return add(a, scale(ab, v));
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = if d2 - d6 != 0.0 { d2 / (d2 - d6) } else { 0.0 };
        return add(a, scale(ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let den = (d4 - d3) + (d5 - d6);
        let w = if den != 0.0 { (d4 - d3) / den } else { 0.0 };
        return add(b, scale(sub(c, b), w));
    }
    let sum = va + vb + vc;
    if sum == 0.0 {
        return a;
    }
    let v = vb / sum;
    let w = vc / sum;
    add(a, add(scale(ab, v), scale(ac, w)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refslice::models;

    #[test]
    fn closest_and_inside_on_box() {
        let m = models::cuboid([0.0, 0.0, 0.0], [10.0, 20.0, 30.0]);
        let b = Bvh::build(&m);
        let c = b.closest([5.0, 10.0, 33.0], f64::INFINITY).unwrap();
        assert!((c.dist - 3.0).abs() < 1e-12);
        assert!(b.closest([5.0, 10.0, 33.0], 1.0).is_none());
        assert!(b.inside([5.0, 10.0, 15.0]));
        assert!(!b.inside([5.0, 10.0, 31.0]));
        assert!(!b.inside([-1.0, 10.0, 15.0]));
    }

    #[test]
    fn inside_matches_analytic_sphere() {
        let m = models::icosphere(10.0, 3);
        let b = Bvh::build(&m);
        let mut s = 12345u64;
        let mut rnd = || {
            s = s
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((s >> 11) as f64 / (1u64 << 53) as f64) * 24.0 - 12.0
        };
        for _ in 0..2000 {
            let p = [rnd(), rnd(), rnd()];
            let r = crate::math::norm(p);
            if (r - 10.0).abs() < 0.2 {
                continue;
            }
            assert_eq!(b.inside(p), r < 10.0, "{p:?}");
            let c = b.closest(p, f64::INFINITY).unwrap();
            assert!((c.dist - (r - 10.0).abs()).abs() < 0.15);
        }
    }
}
