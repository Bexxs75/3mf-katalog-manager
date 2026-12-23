//! 2D geometry helpers (convex hull, point/segment/triangle tests, distances).

pub type P2 = [f64; 2];

fn cross(o: P2, a: P2, b: P2) -> f64 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Convex hull (Andrew's monotone chain), counter-clockwise, no collinear points.
pub fn convex_hull(points: &[P2]) -> Vec<P2> {
    let mut p: Vec<P2> = points
        .iter()
        .copied()
        .filter(|q| q[0].is_finite() && q[1].is_finite())
        .collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let mut h: Vec<P2> = Vec::with_capacity(2 * p.len());
    for &q in &p {
        while h.len() >= 2 && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
            h.pop();
        }
        h.push(q);
    }
    let lower = h.len() + 1;
    for &q in p.iter().rev().skip(1) {
        while h.len() >= lower && cross(h[h.len() - 2], h[h.len() - 1], q) <= 0.0 {
            h.pop();
        }
        h.push(q);
    }
    h.pop();
    h
}

/// Signed area (positive for counter-clockwise).
pub fn polygon_area(poly: &[P2]) -> f64 {
    let n = poly.len();
    (0..n)
        .map(|i| poly[i][0] * poly[(i + 1) % n][1] - poly[(i + 1) % n][0] * poly[i][1])
        .sum::<f64>()
        * 0.5
}

/// Point inside a convex counter-clockwise polygon (boundary counts, with tolerance `eps`).
pub fn point_in_convex(poly: &[P2], q: P2, eps: f64) -> bool {
    if poly.len() < 3 {
        return false;
    }
    let n = poly.len();
    (0..n).all(|i| {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let len = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2))
            .sqrt()
            .max(1e-300);
        cross(a, b, q) / len >= -eps
    })
}

/// Even-odd point-in-polygon test for an arbitrary simple polygon.
pub fn point_in_polygon(poly: &[P2], q: P2) -> bool {
    let n = poly.len();
    let mut inside = false;
    let mut j = n.wrapping_sub(1);
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > q[1]) != (b[1] > q[1])
            && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Separating-axis test: does the closed convex polygon `poly` (given by its vertices,
/// any order for a triangle/segment) intersect the closed box `[lo, hi]`?
/// `edges` are the polygon's edge vectors whose normals are tested.
fn convex_overlaps_box(poly: &[P2], lo: P2, hi: P2) -> bool {
    // Box axes.
    for k in 0..2 {
        let mn = poly.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
        let mx = poly.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max);
        if mn > hi[k] || mx < lo[k] {
            return false;
        }
    }
    let n = poly.len();
    let corners = [lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]];
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let ax = [-(b[1] - a[1]), b[0] - a[0]];
        if ax[0] == 0.0 && ax[1] == 0.0 {
            continue;
        }
        let proj = |p: P2| p[0] * ax[0] + p[1] * ax[1];
        let (pmn, pmx) = poly
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &p| {
                (a.min(proj(p)), b.max(proj(p)))
            });
        let (bmn, bmx) = corners
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &p| {
                (a.min(proj(p)), b.max(proj(p)))
            });
        // Small relative slack keeps the test conservative under rounding.
        let slack = 1e-12 * (pmx.abs() + bmx.abs() + 1.0);
        if pmn > bmx + slack || pmx < bmn - slack {
            return false;
        }
    }
    true
}

pub fn triangle_overlaps_box(t: [P2; 3], lo: P2, hi: P2) -> bool {
    convex_overlaps_box(&t, lo, hi)
}

pub fn segment_overlaps_box(a: P2, b: P2, lo: P2, hi: P2) -> bool {
    convex_overlaps_box(&[a, b], lo, hi)
}

fn seg_point_dist2(a: P2, b: P2, p: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = [a[0] + t * d[0], a[1] + t * d[1]];
    (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)
}

fn segments_intersect(a: P2, b: P2, c: P2, d: P2) -> bool {
    // Rounding can give collinear segments alternating signs below; disjoint boxes never cross.
    if (0..2).any(|k| a[k].max(b[k]) < c[k].min(d[k]) || c[k].max(d[k]) < a[k].min(b[k])) {
        return false;
    }
    let d1 = cross(c, d, a);
    let d2 = cross(c, d, b);
    let d3 = cross(a, b, c);
    let d4 = cross(a, b, d);
    ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
}

/// Distance between two closed segments.
pub fn segment_distance(a: P2, b: P2, c: P2, d: P2) -> f64 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    seg_point_dist2(a, b, c)
        .min(seg_point_dist2(a, b, d))
        .min(seg_point_dist2(c, d, a))
        .min(seg_point_dist2(c, d, b))
        .sqrt()
}

fn point_in_triangle(t: [P2; 3], p: P2) -> bool {
    let area2 = cross(t[0], t[1], t[2]);
    let scale = (0..3)
        .map(|i| (t[i][0] - t[(i + 1) % 3][0]).abs() + (t[i][1] - t[(i + 1) % 3][1]).abs())
        .sum::<f64>();
    if area2.abs() <= 1e-14 * scale * scale {
        // Degenerate (segment or point): the sign test would accept the whole line.
        return (0..3).any(|i| seg_point_dist2(t[i], t[(i + 1) % 3], p) <= 1e-24);
    }
    let c1 = cross(t[0], t[1], p);
    let c2 = cross(t[1], t[2], p);
    let c3 = cross(t[2], t[0], p);
    (c1 >= 0.0 && c2 >= 0.0 && c3 >= 0.0) || (c1 <= 0.0 && c2 <= 0.0 && c3 <= 0.0)
}

/// Distance between two closed triangles (0 if they overlap).
pub fn triangle_distance(s: [P2; 3], t: [P2; 3]) -> f64 {
    if s.iter().any(|&p| point_in_triangle(t, p)) || t.iter().any(|&p| point_in_triangle(s, p)) {
        return 0.0;
    }
    let mut best = f64::INFINITY;
    for i in 0..3 {
        for j in 0..3 {
            best = best.min(segment_distance(s[i], s[(i + 1) % 3], t[j], t[(j + 1) % 3]));
        }
    }
    best
}

/// Distance from a closed triangle to a closed simple polygon (0 if they overlap).
pub fn triangle_polygon_distance(t: [P2; 3], poly: &[P2]) -> f64 {
    if t.iter().any(|&p| point_in_polygon(poly, p)) || poly.iter().any(|&p| point_in_triangle(t, p))
    {
        return 0.0;
    }
    let n = poly.len();
    let mut best = f64::INFINITY;
    for i in 0..3 {
        for j in 0..n {
            best = best.min(segment_distance(
                t[i],
                t[(i + 1) % 3],
                poly[j],
                poly[(j + 1) % n],
            ));
        }
    }
    best
}

/// Ear-clipping triangulation of a simple polygon (either orientation).
/// Returns index triples in counter-clockwise order.
pub fn triangulate(poly: &[P2]) -> Vec<[usize; 3]> {
    let n = poly.len();
    if n < 3 {
        return Vec::new();
    }
    let ccw = polygon_area(poly) > 0.0;
    let mut idx: Vec<usize> = if ccw {
        (0..n).collect()
    } else {
        (0..n).rev().collect()
    };
    let mut out = Vec::with_capacity(n - 2);
    let mut guard = 0;
    while idx.len() > 3 && guard < 10 * n * n {
        guard += 1;
        let m = idx.len();
        let mut clipped = false;
        for i in 0..m {
            let (a, b, c) = (idx[(i + m - 1) % m], idx[i], idx[(i + 1) % m]);
            if cross(poly[a], poly[b], poly[c]) <= 0.0 {
                continue;
            }
            let tri = [poly[a], poly[b], poly[c]];
            let blocked = idx
                .iter()
                .any(|&k| k != a && k != b && k != c && point_in_triangle(tri, poly[k]));
            if !blocked {
                out.push([a, b, c]);
                idx.remove(i);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hull_square_with_inner_points() {
        let pts = [
            [0.0, 0.0],
            [1.0, 0.0],
            [1.0, 1.0],
            [0.0, 1.0],
            [0.5, 0.5],
            [0.5, 0.0],
        ];
        let h = convex_hull(&pts);
        assert_eq!(h.len(), 4);
        assert!((polygon_area(&h) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn triangle_box_sat() {
        let t = [[0.0, 0.0], [4.0, 0.0], [0.0, 4.0]];
        assert!(triangle_overlaps_box(t, [1.0, 1.0], [2.0, 2.0]));
        assert!(triangle_overlaps_box(t, [2.0, 2.0], [3.0, 3.0])); // touches hypotenuse corner
        assert!(!triangle_overlaps_box(t, [2.1, 2.1], [3.0, 3.0]));
    }

    #[test]
    fn distances() {
        let a = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let b = [[3.0, 0.0], [4.0, 0.0], [3.0, 1.0]];
        assert!((triangle_distance(a, b) - 2.0).abs() < 1e-12);
        assert_eq!(triangle_distance(a, a), 0.0);
        // degenerate triangle (vertical face) collinear with a far point
        let seg = [[0.0, 0.0], [1.0, 0.0], [1.0, 0.0]];
        let far = [[5.0, 0.0], [6.0, 1.0], [6.0, -1.0]];
        assert!((triangle_distance(seg, far) - 4.0).abs() < 1e-12);
    }

    #[test]
    fn triangulate_l_shape() {
        let l = [
            [0.0, 0.0],
            [2.0, 0.0],
            [2.0, 1.0],
            [1.0, 1.0],
            [1.0, 2.0],
            [0.0, 2.0],
        ];
        let tris = triangulate(&l);
        assert_eq!(tris.len(), 4);
        let area: f64 = tris
            .iter()
            .map(|t| polygon_area(&[l[t[0]], l[t[1]], l[t[2]]]))
            .sum();
        assert!((area - 3.0).abs() < 1e-12);
    }
}
