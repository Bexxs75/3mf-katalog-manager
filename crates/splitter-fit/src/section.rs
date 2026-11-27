//! Plane sections of a closed mesh: oriented segments, closed loops, regions with
//! area/perimeter/thickness. Shared by the area profile, the thin-feature check and the
//! reference slicer.
//!
//! Sign rule: a vertex is on the positive side iff `signed_distance > 0`; zero counts as
//! negative. Cut points are keyed by the mesh edge `(min, max)` and interpolated from the
//! lower to the higher vertex index, so both triangles of an edge produce the identical point.

use crate::geom::{basis, cross, dot, lerp, norm, sub, Plane, V3};
use splitter_mesh::Mesh;
use std::collections::HashMap;

pub type EdgeKey = (u32, u32);

fn ek(a: u32, b: u32) -> EdgeKey {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Point where the plane crosses edge `key`, interpolated canonically.
pub fn edge_point(m: &Mesh, d: &[f64], key: EdgeKey) -> V3 {
    let (a, b) = key;
    let (da, db) = (d[a as usize], d[b as usize]);
    let t = da / (da - db);
    lerp(m.positions[a as usize], m.positions[b as usize], t)
}

/// For a triangle `t` with mixed signs, returns the directed cap segment `(from, to)` of the
/// **negative** part's cap (outward normal = plane normal). The positive cap uses the reverse.
#[inline]
pub fn tri_segment(t: [u32; 3], pos: impl Fn(u32) -> bool) -> Option<(EdgeKey, EdgeKey)> {
    let s = [pos(t[0]), pos(t[1]), pos(t[2])];
    if s[0] == s[1] && s[1] == s[2] {
        return None;
    }
    // Walking a->b->c: P = crossing neg->pos, Q = crossing pos->neg.
    // The negative piece contains the directed edge P->Q, so its cap needs Q->P.
    let mut p = None;
    let mut q = None;
    for k in 0..3 {
        let (x, y) = (t[k], t[(k + 1) % 3]);
        if s[k] != s[(k + 1) % 3] {
            if s[k] {
                q = Some(ek(x, y));
            } else {
                p = Some(ek(x, y));
            }
        }
    }
    Some((q?, p?))
}

/// Signed distances of all vertices.
pub fn distances(m: &Mesh, plane: &Plane) -> Vec<f64> {
    m.positions
        .iter()
        .map(|&p| plane.signed_distance(p))
        .collect()
}

/// Section area (holes subtract) and perimeter, without building loops.
pub fn area_perimeter(m: &Mesh, plane: &Plane) -> (f64, f64) {
    let d = distances(m, plane);
    let mut area = 0.0;
    let mut per = 0.0;
    for &t in &m.triangles {
        if let Some((q, p)) = tri_segment(t, |v| d[v as usize] > 0.0) {
            let a = edge_point(m, &d, q);
            let b = edge_point(m, &d, p);
            area += 0.5
                * dot(
                    cross(sub(a, plane.point), sub(b, plane.point)),
                    plane.normal,
                );
            per += norm(sub(b, a));
        }
    }
    (area, per)
}

/// One closed section loop, oriented as the boundary of the negative part's cap
/// (outer loops counter-clockwise seen from the normal, holes clockwise).
#[derive(Debug, Clone)]
pub struct SectionLoop {
    pub keys: Vec<EdgeKey>,
    pub points: Vec<V3>,
    /// Signed area about the plane normal (positive = outer boundary).
    pub area: f64,
    pub perimeter: f64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SectionError {
    /// A cut point had no unique successor: the mesh is not closed/manifold along the plane.
    OpenSection,
}

/// Chains the section into closed loops. Loop order and start points follow triangle order,
/// so the result is deterministic.
pub fn loops(m: &Mesh, plane: &Plane) -> Result<Vec<SectionLoop>, SectionError> {
    let d = distances(m, plane);
    loops_with(m, plane, &d)
}

pub fn loops_with(m: &Mesh, plane: &Plane, d: &[f64]) -> Result<Vec<SectionLoop>, SectionError> {
    let mut segs: Vec<(EdgeKey, EdgeKey)> = Vec::new();
    for &t in &m.triangles {
        if let Some(s) = tri_segment(t, |v| d[v as usize] > 0.0) {
            segs.push(s);
        }
    }
    let mut next: HashMap<EdgeKey, usize> = HashMap::with_capacity(segs.len());
    for (i, s) in segs.iter().enumerate() {
        if next.insert(s.0, i).is_some() {
            return Err(SectionError::OpenSection);
        }
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        let mut keys = Vec::new();
        let mut cur = start;
        loop {
            if used[cur] {
                if cur == start {
                    break;
                }
                return Err(SectionError::OpenSection);
            }
            used[cur] = true;
            keys.push(segs[cur].0);
            match next.get(&segs[cur].1) {
                Some(&n) => cur = n,
                None => return Err(SectionError::OpenSection),
            }
        }
        let points: Vec<V3> = keys.iter().map(|&k| edge_point(m, d, k)).collect();
        let n = points.len();
        let mut area = 0.0;
        let mut per = 0.0;
        for i in 0..n {
            let (a, b) = (points[i], points[(i + 1) % n]);
            area += 0.5
                * dot(
                    cross(sub(a, plane.point), sub(b, plane.point)),
                    plane.normal,
                );
            per += norm(sub(b, a));
        }
        out.push(SectionLoop {
            keys,
            points,
            area,
            perimeter: per,
        });
    }
    Ok(out)
}

/// Loop points in plane coordinates `(u, v)` (see [`crate::geom::basis`]).
pub fn to_2d(plane: &Plane, pts: &[V3]) -> Vec<[f64; 2]> {
    let (u, v) = basis(plane.normal);
    pts.iter()
        .map(|&p| {
            let r = sub(p, plane.point);
            [dot(r, u), dot(r, v)]
        })
        .collect()
}

pub fn point_in_polygon(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn seg_dist(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let ab = [b[0] - a[0], b[1] - a[1]];
    let ap = [p[0] - a[0], p[1] - a[1]];
    let l2 = ab[0] * ab[0] + ab[1] * ab[1];
    let t = if l2 > 0.0 {
        ((ap[0] * ab[0] + ap[1] * ab[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = ap[0] - t * ab[0];
    let dy = ap[1] - t * ab[1];
    (dx * dx + dy * dy).sqrt()
}

/// A connected cross-section region: one outer loop and its holes.
#[derive(Debug, Clone)]
pub struct Region {
    pub outer: usize,
    pub holes: Vec<usize>,
    /// Net area (outer minus holes), mm².
    pub area: f64,
    pub perimeter: f64,
    /// Estimated minimum material thickness across the region, mm (see [`regions`]).
    pub thickness: f64,
    /// Area centroid of the outer loop in 3D.
    pub centroid: V3,
}

/// Groups loops into regions (holes go to the smallest outer loop containing them) and
/// estimates each region's thickness as `max(2·A/P, 2·r)`, where `r` is the largest distance
/// to the boundary found on a 24x24 sample grid. `2A/P` is exact for thin strips and
/// conservative (half the width) for compact shapes; the grid term fixes compact shapes.
pub fn regions(plane: &Plane, loops: &[SectionLoop]) -> Vec<Region> {
    let pts2: Vec<Vec<[f64; 2]>> = loops.iter().map(|l| to_2d(plane, &l.points)).collect();
    let mut outers: Vec<usize> = (0..loops.len()).filter(|&i| loops[i].area > 0.0).collect();
    outers.sort_by(|&a, &b| {
        loops[a]
            .area
            .partial_cmp(&loops[b].area)
            .unwrap()
            .then(a.cmp(&b))
    });
    let mut holes_of: Vec<Vec<usize>> = vec![Vec::new(); loops.len()];
    for h in (0..loops.len()).filter(|&i| loops[i].area <= 0.0) {
        if let Some(&o) = outers
            .iter()
            .find(|&&o| point_in_polygon(pts2[h][0], &pts2[o]))
        {
            holes_of[o].push(h);
        }
    }
    let mut outers_sorted: Vec<usize> = (0..loops.len()).filter(|&i| loops[i].area > 0.0).collect();
    outers_sorted.sort();
    outers_sorted
        .into_iter()
        .map(|o| {
            let holes = holes_of[o].clone();
            let area = loops[o].area + holes.iter().map(|&h| loops[h].area).sum::<f64>();
            let perimeter =
                loops[o].perimeter + holes.iter().map(|&h| loops[h].perimeter).sum::<f64>();
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for p in &pts2[o] {
                for k in 0..2 {
                    lo[k] = lo[k].min(p[k]);
                    hi[k] = hi[k].max(p[k]);
                }
            }
            const G: usize = 24;
            let mut rmax: f64 = 0.0;
            for i in 0..G {
                for j in 0..G {
                    let p = [
                        lo[0] + (hi[0] - lo[0]) * (i as f64 + 0.5) / G as f64,
                        lo[1] + (hi[1] - lo[1]) * (j as f64 + 0.5) / G as f64,
                    ];
                    if !point_in_polygon(p, &pts2[o])
                        || holes.iter().any(|&h| point_in_polygon(p, &pts2[h]))
                    {
                        continue;
                    }
                    let mut dmin = f64::INFINITY;
                    for &l in std::iter::once(&o).chain(holes.iter()) {
                        let poly = &pts2[l];
                        for k in 0..poly.len() {
                            dmin = dmin.min(seg_dist(p, poly[k], poly[(k + 1) % poly.len()]));
                            if dmin <= rmax {
                                break;
                            }
                        }
                    }
                    rmax = rmax.max(dmin);
                }
            }
            let thickness = if perimeter > 0.0 {
                (2.0 * area / perimeter).max(2.0 * rmax)
            } else {
                0.0
            };
            // Polygon centroid of the outer loop.
            let poly = &pts2[o];
            let (mut cx, mut cy, mut a2) = (0.0, 0.0, 0.0);
            for k in 0..poly.len() {
                let (p, q) = (poly[k], poly[(k + 1) % poly.len()]);
                let c = p[0] * q[1] - q[0] * p[1];
                a2 += c;
                cx += (p[0] + q[0]) * c;
                cy += (p[1] + q[1]) * c;
            }
            let (u, v) = basis(plane.normal);
            let (cx, cy) = if a2.abs() > 0.0 {
                (cx / (3.0 * a2), cy / (3.0 * a2))
            } else {
                (poly[0][0], poly[0][1])
            };
            let centroid = [
                plane.point[0] + u[0] * cx + v[0] * cy,
                plane.point[1] + u[1] * cx + v[1] * cy,
                plane.point[2] + u[2] * cx + v[2] * cy,
            ];
            Region {
                outer: o,
                holes,
                area,
                perimeter,
                thickness,
                centroid,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testmodels::{cuboid, revolve_cylinder};

    #[test]
    fn cube_section_is_ccw_unit_square() {
        let m = cuboid([0.0; 3], [1.0, 2.0, 3.0]);
        let pl = Plane::new([0.0, 0.0, 1.3], [0.0, 0.0, 1.0]);
        let (a, p) = area_perimeter(&m, &pl);
        assert!((a - 2.0).abs() < 1e-12, "area {a}");
        assert!((p - 6.0).abs() < 1e-12);
        let l = loops(&m, &pl).unwrap();
        assert_eq!(l.len(), 1);
        assert!((l[0].area - 2.0).abs() < 1e-12);
        let r = regions(&pl, &l);
        assert_eq!(r.len(), 1);
        // 1 x 2 rectangle: true minimum width 1.0; estimate is within the grid error.
        assert!(
            r[0].thickness > 0.9 && r[0].thickness <= 1.0 + 1e-9,
            "{}",
            r[0].thickness
        );
        assert!(norm(sub(r[0].centroid, [0.5, 1.0, 1.3])) < 1e-9);
    }

    #[test]
    fn tube_section_has_hole() {
        // Two coaxial cylinders, inner one inverted -> tube.
        let outer = revolve_cylinder(10.0, 0.0, 20.0, 64);
        let mut inner = revolve_cylinder(8.0, 0.0, 20.0, 64);
        for t in &mut inner.triangles {
            t.swap(1, 2);
        }
        let base = outer.positions.len() as u32;
        let mut m = outer.clone();
        m.positions.extend(inner.positions);
        m.triangles
            .extend(inner.triangles.iter().map(|t| t.map(|v| v + base)));
        let pl = Plane::new([0.0, 0.0, 7.0], [0.0, 0.0, 1.0]);
        let l = loops(&m, &pl).unwrap();
        assert_eq!(l.len(), 2);
        let r = regions(&pl, &l);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].holes.len(), 1);
        assert!(
            (r[0].thickness - 2.0).abs() < 0.1,
            "wall {}",
            r[0].thickness
        );
    }
}
