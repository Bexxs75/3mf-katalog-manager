//! Reference plane slicer and procedural reference models.
//!
//! This is **test infrastructure**, not the product slicer: it exists so that the assembler can be
//! verified against parts with known ground truth (cut -> scatter -> reassemble). It handles generic
//! plane positions only (no special treatment of faces lying exactly in the cut plane).

use crate::math::{add, dot, normalize, plane_basis, scale, sub, Transform, V3};
use splitter_mesh::Mesh;
use std::collections::HashMap;

type P2 = [f64; 2];

fn cross2(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

pub(crate) fn signed_area2(p: &[P2]) -> f64 {
    let n = p.len();
    0.5 * (0..n)
        .map(|i| p[i][0] * p[(i + 1) % n][1] - p[(i + 1) % n][0] * p[i][1])
        .sum::<f64>()
}

fn point_in_polygon(p: P2, poly: &[P2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            inside = !inside;
        }
    }
    inside
}

fn in_triangle(p: P2, a: P2, b: P2, c: P2, eps: f64) -> bool {
    cross2(a, b, p) >= -eps && cross2(b, c, p) >= -eps && cross2(c, a, p) >= -eps
}

/// Ear-clipping triangulation of a polygon with holes. `loops[0]` is the outer loop (counter-clockwise),
/// further loops are holes (clockwise). Returned indices address the concatenation of all loops.
pub fn triangulate(loops: &[Vec<P2>]) -> Vec<[usize; 3]> {
    let pts: Vec<P2> = loops.iter().flatten().copied().collect();
    let mut ring: Vec<usize> = (0..loops[0].len()).collect();
    // Bridge holes into the outer ring, right-most hole first.
    let mut offs = Vec::new();
    let mut o = loops[0].len();
    for h in &loops[1..] {
        offs.push(o);
        o += h.len();
    }
    let mut holes: Vec<(usize, usize)> = (1..loops.len())
        .filter(|&h| !loops[h].is_empty())
        .map(|h| (offs[h - 1], loops[h].len()))
        .collect();
    let max_x = |&(s, n): &(usize, usize)| {
        (s..s + n)
            .map(|i| pts[i][0])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    holes.sort_by(|a, b| max_x(b).total_cmp(&max_x(a)));
    for (s, n) in holes {
        let m = (s..s + n)
            .max_by(|&i, &j| pts[i][0].total_cmp(&pts[j][0]))
            .unwrap();
        let pm = pts[m];
        // Nearest intersection of the +x ray from M with the ring.
        let mut best: Option<(f64, usize)> = None;
        for i in 0..ring.len() {
            let (a, b) = (pts[ring[i]], pts[ring[(i + 1) % ring.len()]]);
            if (a[1] > pm[1]) == (b[1] > pm[1]) {
                continue;
            }
            let x = a[0] + (pm[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if x >= pm[0] && best.is_none_or(|(bx, _)| x < bx) {
                best = Some((x, if a[0] > b[0] { i } else { (i + 1) % ring.len() }));
            }
        }
        let Some((ix, mut p)) = best else { continue };
        let (pi, pp) = ([ix, pm[1]], pts[ring[p]]);
        let mut best_tan = f64::INFINITY;
        for (i, &r) in ring.iter().enumerate() {
            let q = pts[r];
            if q == pp || q[0] < pm[0] {
                continue;
            }
            let inside = if pp[1] > pm[1] {
                in_triangle(q, pm, pi, pp, 0.0)
            } else {
                in_triangle(q, pm, pp, pi, 0.0)
            };
            if inside {
                let tan = (q[1] - pm[1]).abs() / (q[0] - pm[0]).max(1e-300);
                if tan < best_tan {
                    best_tan = tan;
                    p = i;
                }
            }
        }
        let mut new_ring = Vec::with_capacity(ring.len() + n + 2);
        new_ring.extend_from_slice(&ring[..=p]);
        for k in 0..=n {
            new_ring.push(s + (m - s + k) % n);
        }
        new_ring.extend_from_slice(&ring[p..]);
        ring = new_ring;
    }
    // Ear clipping.
    let mut out = Vec::with_capacity(ring.len());
    let scale2 = pts
        .iter()
        .fold(0.0f64, |m, p| m.max(p[0].abs()).max(p[1].abs()))
        .max(1e-300);
    let eps = 1e-14 * scale2 * scale2;
    let mut i = 0;
    while ring.len() > 3 {
        let n = ring.len();
        let mut clipped = false;
        let mut collinear = None;
        for step in 0..n {
            let j = (i + step) % n;
            let (ia, ib, ic) = (ring[(j + n - 1) % n], ring[j], ring[(j + 1) % n]);
            let (a, b, c) = (pts[ia], pts[ib], pts[ic]);
            let cr = cross2(a, b, c);
            if cr.abs() <= eps {
                collinear.get_or_insert(j);
                continue;
            }
            if cr < 0.0 {
                continue;
            }
            // Use the same collinearity bound on the ear boundary. Otherwise a
            // rounded point on the diagonal can be stranded in a zero-area ring.
            let blocked = ring.iter().any(|&r| {
                let q = pts[r];
                q != a && q != b && q != c && in_triangle(q, a, b, c, eps)
            });
            if !blocked {
                out.push([ia, ib, ic]);
                ring.remove(j);
                i = if j == 0 { 0 } else { j - 1 };
                clipped = true;
                break;
            }
        }
        if !clipped {
            // Degenerate input: clip a collinear vertex (zero-area triangle keeps the mesh closed).
            let j = collinear.unwrap_or(0);
            out.push([ring[(j + n - 1) % n], ring[j], ring[(j + 1) % n]]);
            ring.remove(j);
            i = if j == 0 { 0 } else { j - 1 };
        }
    }
    if ring.len() == 3 {
        out.push([ring[0], ring[1], ring[2]]);
    }
    out
}

/// Cuts a closed mesh with the plane through `point` with normal `normal` and closes both halves
/// with caps. Returns `(below, above)`; `above` is the side the normal points to. Either half may
/// be empty. Cap triangles get attribute 0.
pub fn cut_plane(mesh: &Mesh, point: V3, normal: V3) -> (Mesh, Mesh) {
    let n = normalize(normal);
    let d: Vec<f64> = mesh
        .positions
        .iter()
        .map(|&p| dot(sub(p, point), n))
        .collect();
    let above = |v: u32| d[v as usize] >= 0.0;
    let mut pool = mesh.positions.clone();
    let mut cache: HashMap<(u32, u32), u32> = HashMap::new();
    let mut cut_point = |a: u32, b: u32, pool: &mut Vec<V3>| -> u32 {
        let (lo, hi) = (a.min(b), a.max(b));
        *cache.entry((lo, hi)).or_insert_with(|| {
            let (dl, dh) = (d[lo as usize], d[hi as usize]);
            let t = dl / (dl - dh);
            if t <= 0.0 {
                return lo;
            }
            if t >= 1.0 {
                return hi;
            }
            let (pl, ph) = (pool[lo as usize], pool[hi as usize]);
            pool.push(add(pl, scale(sub(ph, pl), t)));
            (pool.len() - 1) as u32
        })
    };
    // sides[0] = below, sides[1] = above
    let mut tris: [Vec<[u32; 3]>; 2] = [Vec::new(), Vec::new()];
    let mut attrs: [Vec<u32>; 2] = [Vec::new(), Vec::new()];
    let mut segs: Vec<(u32, u32)> = Vec::new(); // boundary of the below-cap, counter-clockwise about n
    let has_attr = !mesh.tri_attr.is_empty();
    for (ti, t) in mesh.triangles.iter().enumerate() {
        let s = [above(t[0]), above(t[1]), above(t[2])];
        let cnt = s.iter().filter(|x| **x).count();
        let attr = mesh.attr(ti);
        let mut emit = |side: usize, tri: [u32; 3]| {
            if tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0] {
                tris[side].push(tri);
                if has_attr {
                    attrs[side].push(attr);
                }
            }
        };
        if cnt == 0 || cnt == 3 {
            emit(cnt / 3, *t);
            continue;
        }
        let lone_above = cnt == 1;
        let k = (0..3).find(|&k| s[k] == lone_above).unwrap();
        let (v0, v1, v2) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        let p01 = cut_point(v0, v1, &mut pool);
        let p02 = cut_point(v0, v2, &mut pool);
        let (lone, other) = if lone_above { (1, 0) } else { (0, 1) };
        emit(lone, [v0, p01, p02]);
        emit(other, [p01, v1, v2]);
        emit(other, [p01, v2, p02]);
        if p01 != p02 {
            segs.push(if lone_above { (p01, p02) } else { (p02, p01) });
        }
    }
    // Chain segments into loops.
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(a, b) in &segs {
        next.entry(a).or_default().push(b);
    }
    let mut loops: Vec<Vec<u32>> = Vec::new();
    for &(start, _) in &segs {
        let mut lp = Vec::new();
        let mut cur = start;
        while let Some(nx) = next.get_mut(&cur).and_then(|v| v.pop()) {
            lp.push(cur);
            cur = nx;
            if cur == start {
                break;
            }
        }
        if lp.len() >= 3 && cur == start {
            loops.push(lp);
        }
    }
    let (u, v) = plane_basis(n);
    let to2 = |i: u32| -> P2 {
        let p = sub(pool[i as usize], point);
        [dot(p, u), dot(p, v)]
    };
    let loops2: Vec<Vec<P2>> = loops
        .iter()
        .map(|l| l.iter().map(|&i| to2(i)).collect())
        .collect();
    let areas: Vec<f64> = loops2.iter().map(|l| signed_area2(l)).collect();
    let outers: Vec<usize> = (0..loops.len()).filter(|&i| areas[i] > 0.0).collect();
    let mut groups: HashMap<usize, Vec<usize>> = outers.iter().map(|&o| (o, vec![o])).collect();
    for h in (0..loops.len()).filter(|&i| areas[i] < 0.0) {
        let host = outers
            .iter()
            .copied()
            .filter(|&o| point_in_polygon(loops2[h][0], &loops2[o]))
            .min_by(|&a, &b| areas[a].total_cmp(&areas[b]));
        if let Some(o) = host {
            groups.get_mut(&o).unwrap().push(h);
        }
    }
    for o in &outers {
        let g = &groups[o];
        let l2: Vec<Vec<P2>> = g.iter().map(|&i| loops2[i].clone()).collect();
        let ids: Vec<u32> = g.iter().flat_map(|&i| loops[i].iter().copied()).collect();
        for t in triangulate(&l2) {
            let tri = [ids[t[0]], ids[t[1]], ids[t[2]]];
            if tri[0] == tri[1] || tri[1] == tri[2] || tri[2] == tri[0] {
                continue;
            }
            tris[0].push(tri);
            tris[1].push([tri[0], tri[2], tri[1]]);
            if has_attr {
                attrs[0].push(0);
                attrs[1].push(0);
            }
        }
    }
    let [tb, ta] = tris;
    let [ab, aa] = attrs;
    (compact(&pool, tb, ab), compact(&pool, ta, aa))
}

fn compact(pool: &[V3], tris: Vec<[u32; 3]>, attr: Vec<u32>) -> Mesh {
    let mut map: HashMap<u32, u32> = HashMap::new();
    let mut positions = Vec::new();
    let triangles = tris
        .iter()
        .map(|t| {
            t.map(|i| {
                *map.entry(i).or_insert_with(|| {
                    positions.push(pool[i as usize]);
                    (positions.len() - 1) as u32
                })
            })
        })
        .collect();
    Mesh {
        positions,
        triangles,
        tri_attr: attr,
    }
}

/// Applies a transform to a mesh; triangle winding is flipped for mirroring transforms so the
/// result stays outward-oriented.
pub fn transformed(mesh: &Mesh, t: &Transform) -> Mesh {
    let flip = t.mirrors();
    Mesh {
        positions: mesh.positions.iter().map(|&p| t.apply(p)).collect(),
        triangles: mesh
            .triangles
            .iter()
            .map(|&[a, b, c]| if flip { [a, c, b] } else { [a, b, c] })
            .collect(),
        tri_attr: mesh.tri_attr.clone(),
    }
}

/// Procedural closed reference models (outward-oriented).
pub mod models {
    use super::*;

    pub fn cuboid(lo: V3, hi: V3) -> Mesh {
        let p = (0..8)
            .map(|i| {
                [
                    if i & 1 == 0 { lo[0] } else { hi[0] },
                    if i & 2 == 0 { lo[1] } else { hi[1] },
                    if i & 4 == 0 { lo[2] } else { hi[2] },
                ]
            })
            .collect();
        let t = vec![
            [0, 2, 3],
            [0, 3, 1],
            [4, 5, 7],
            [4, 7, 6],
            [0, 1, 5],
            [0, 5, 4],
            [2, 6, 7],
            [2, 7, 3],
            [0, 4, 6],
            [0, 6, 2],
            [1, 3, 7],
            [1, 7, 5],
        ];
        Mesh::new(p, t)
    }

    pub fn icosphere(radius: f64, subdivisions: u32) -> Mesh {
        let phi = (1.0 + 5.0f64.sqrt()) / 2.0;
        let mut p: Vec<V3> = vec![
            [-1.0, phi, 0.0],
            [1.0, phi, 0.0],
            [-1.0, -phi, 0.0],
            [1.0, -phi, 0.0],
            [0.0, -1.0, phi],
            [0.0, 1.0, phi],
            [0.0, -1.0, -phi],
            [0.0, 1.0, -phi],
            [phi, 0.0, -1.0],
            [phi, 0.0, 1.0],
            [-phi, 0.0, -1.0],
            [-phi, 0.0, 1.0],
        ];
        for q in &mut p {
            *q = normalize(*q);
        }
        let mut t: Vec<[u32; 3]> = vec![
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        for _ in 0..subdivisions {
            let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
            let mut nt = Vec::with_capacity(t.len() * 4);
            for &[a, b, c] in &t {
                let mut m = |x: u32, y: u32| {
                    *mid.entry((x.min(y), x.max(y))).or_insert_with(|| {
                        p.push(normalize(add(p[x as usize], p[y as usize])));
                        (p.len() - 1) as u32
                    })
                };
                let (ab, bc, ca) = (m(a, b), m(b, c), m(c, a));
                nt.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
            }
            t = nt;
        }
        for q in &mut p {
            *q = scale(*q, radius);
        }
        Mesh::new(p, t)
    }

    /// Asymmetric star-shaped body (deformed sphere): no rotational or mirror symmetry.
    pub fn blob(radius: f64, subdivisions: u32) -> Mesh {
        let mut m = icosphere(1.0, subdivisions);
        for p in &mut m.positions {
            let [x, y, z] = *p;
            let f = 1.0
                + 0.22 * (2.1 * x + 0.3).sin() * (1.7 * y).cos()
                + 0.15 * (3.3 * z + 1.1).sin()
                + 0.1 * x * y
                + 0.08 * (4.0 * x * z).cos();
            *p = scale(*p, radius * f);
        }
        m
    }

    pub fn torus(major: f64, minor: f64, nu: u32, nv: u32) -> Mesh {
        let tau = std::f64::consts::TAU;
        let mut p = Vec::new();
        let mut t = Vec::new();
        for i in 0..nu {
            let a = tau * i as f64 / nu as f64;
            for j in 0..nv {
                let b = tau * j as f64 / nv as f64;
                let r = major + minor * b.cos();
                p.push([r * a.cos(), r * a.sin(), minor * b.sin()]);
                let (i1, j1) = ((i + 1) % nu, (j + 1) % nv);
                let (q00, q10, q11, q01) = (i * nv + j, i1 * nv + j, i1 * nv + j1, i * nv + j1);
                t.push([q00, q10, q11]);
                t.push([q00, q11, q01]);
            }
        }
        Mesh::new(p, t)
    }

    /// Prism over a simple counter-clockwise polygon in the XY plane.
    pub fn extrude(poly: &[[f64; 2]], z0: f64, z1: f64) -> Mesh {
        let n = poly.len() as u32;
        let mut p: Vec<V3> = poly.iter().map(|q| [q[0], q[1], z0]).collect();
        p.extend(poly.iter().map(|q| [q[0], q[1], z1]));
        let mut t = Vec::new();
        for tri in triangulate(&[poly.to_vec()]) {
            let [a, b, c] = tri.map(|i| i as u32);
            t.push([a, c, b]);
            t.push([a + n, b + n, c + n]);
        }
        for i in 0..n {
            let j = (i + 1) % n;
            t.push([i, j, j + n]);
            t.push([i, j + n, i + n]);
        }
        Mesh::new(p, t)
    }

    /// L-shaped bracket (non-convex), 40 x 30 x 12 mm.
    pub fn l_bracket() -> Mesh {
        extrude(
            &[
                [0.0, 0.0],
                [40.0, 0.0],
                [40.0, 11.0],
                [13.0, 11.0],
                [13.0, 30.0],
                [0.0, 30.0],
            ],
            0.0,
            12.0,
        )
    }

    /// Box with a box-shaped cavity (two shells; the inner one is inward-oriented).
    pub fn hollow_box() -> Mesh {
        let outer = cuboid([0.0; 3], [30.0, 24.0, 20.0]);
        let mut inner = cuboid([4.0, 5.0, 3.0], [25.0, 18.0, 16.0]);
        for t in &mut inner.triangles {
            t.swap(1, 2);
        }
        merge(&[outer, inner])
    }

    pub fn merge(meshes: &[Mesh]) -> Mesh {
        let mut out = Mesh::default();
        let any_attr = meshes.iter().any(|m| !m.tri_attr.is_empty());
        for m in meshes {
            let o = out.positions.len() as u32;
            out.positions.extend_from_slice(&m.positions);
            out.triangles
                .extend(m.triangles.iter().map(|t| [t[0] + o, t[1] + o, t[2] + o]));
            if any_attr {
                out.tri_attr
                    .extend((0..m.triangles.len()).map(|i| m.attr(i)));
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topo::{mesh_topology, surface_area};

    fn check_cut(m: &Mesh, point: V3, normal: V3) {
        assert!(mesh_topology(m, 1e-9).is_watertight());
        let (a, b) = cut_plane(m, point, normal);
        for part in [&a, &b] {
            assert!(part.is_valid_indexing());
            assert!(
                mesh_topology(part, 1e-9).is_watertight(),
                "{:?}",
                mesh_topology(part, 1e-9)
            );
        }
        let v = m.signed_volume();
        assert!(
            (a.signed_volume() + b.signed_volume() - v).abs() < 1e-9 * v.abs().max(1.0),
            "volume"
        );
        assert!(a.signed_volume() > 0.0 && b.signed_volume() > 0.0);
        assert!(surface_area(&a) + surface_area(&b) > surface_area(m));
    }

    #[test]
    fn models_are_closed_and_cuts_conserve_volume() {
        let n = [0.31, -0.2, 0.93];
        check_cut(
            &models::cuboid([0.0; 3], [10.0, 20.0, 30.0]),
            [5.1, 9.7, 14.3],
            n,
        );
        check_cut(&models::icosphere(10.0, 3), [0.7, 0.2, 1.3], n);
        check_cut(&models::blob(10.0, 3), [0.7, 0.2, -2.3], n);
        check_cut(
            &models::torus(20.0, 5.0, 40, 16),
            [0.3, 0.1, 0.2],
            [0.9, 0.3, 0.1],
        );
        check_cut(
            &models::torus(20.0, 5.0, 40, 16),
            [0.3, 0.1, 0.7],
            [0.02, 0.01, 1.0],
        );
        check_cut(&models::l_bracket(), [12.2, 9.1, 5.3], [0.2, 0.9, 0.1]);
        check_cut(&models::hollow_box(), [14.2, 11.1, 9.3], [0.7, 0.1, 0.3]);
        let v = models::hollow_box().signed_volume();
        assert!((v - (30.0 * 24.0 * 20.0 - 21.0 * 13.0 * 13.0)).abs() < 1e-9);
    }

    #[test]
    fn mirrored_copy_stays_outward() {
        let m = models::blob(10.0, 2);
        let t = Transform::mirror([1.0, 2.0, 3.0], [0.0, 1.0, 0.0]);
        let r = transformed(&m, &t);
        assert!((r.signed_volume() - m.signed_volume()).abs() < 1e-9);
    }
}
