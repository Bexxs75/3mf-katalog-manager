//! Small vector helpers and triangle predicates (f64, no external crates).

pub type V3 = [f64; 3];

#[inline]
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[inline]
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
#[inline]
pub fn norm2(a: V3) -> f64 {
    dot(a, a)
}
#[inline]
pub fn norm(a: V3) -> f64 {
    norm2(a).sqrt()
}
#[inline]
pub fn dist2(a: V3, b: V3) -> f64 {
    norm2(sub(a, b))
}
#[inline]
pub fn normalize(a: V3) -> V3 {
    let n = norm(a);
    if n > 0.0 {
        scale(a, 1.0 / n)
    } else {
        [0.0; 3]
    }
}
#[inline]
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, scale(sub(b, a), t))
}

/// Un-normalised normal (length = twice the triangle area).
#[inline]
pub fn tri_normal(a: V3, b: V3, c: V3) -> V3 {
    cross(sub(b, a), sub(c, a))
}

#[inline]
pub fn tri_area(a: V3, b: V3, c: V3) -> f64 {
    0.5 * norm(tri_normal(a, b, c))
}

#[inline]
pub fn centroid(t: &[V3; 3]) -> V3 {
    scale(add(add(t[0], t[1]), t[2]), 1.0 / 3.0)
}

/// Quality in [0, 1]: 1 for equilateral, 0 for degenerate (4·√3·area / Σ edge²).
pub fn tri_quality(a: V3, b: V3, c: V3) -> f64 {
    let s = dist2(a, b) + dist2(b, c) + dist2(c, a);
    if s <= 0.0 {
        return 0.0;
    }
    (4.0 * 3f64.sqrt() * tri_area(a, b, c) / s).clamp(0.0, 1.0)
}

/// Closest point on triangle `abc` to `p` (Ericson, Real-Time Collision Detection 5.1.5).
pub fn closest_point_triangle(p: V3, a: V3, b: V3, c: V3) -> V3 {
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
        let v = d1 / (d1 - d3);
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
        let w = d2 / (d2 - d6);
        return add(a, scale(ac, w));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return add(b, scale(sub(c, b), w));
    }
    let denom = 1.0 / (va + vb + vc);
    let v = vb * denom;
    let w = vc * denom;
    add(a, add(scale(ab, v), scale(ac, w)))
}

/// Ray/segment against triangle (Möller–Trumbore). Returns the ray parameter `t`
/// if the hit lies strictly inside the triangle (barycentric margin `eps`).
pub fn ray_triangle(o: V3, d: V3, a: V3, b: V3, c: V3, eps: f64) -> Option<f64> {
    let e1 = sub(b, a);
    let e2 = sub(c, a);
    let pv = cross(d, e2);
    let det = dot(e1, pv);
    if det.abs() < 1e-300 {
        return None;
    }
    let inv = 1.0 / det;
    let tv = sub(o, a);
    let u = dot(tv, pv) * inv;
    if u < eps || u > 1.0 - eps {
        return None;
    }
    let qv = cross(tv, e1);
    let v = dot(d, qv) * inv;
    if v < eps || u + v > 1.0 - eps {
        return None;
    }
    Some(dot(e2, qv) * inv)
}

/// Coarse triangle/triangle intersection test: true if an edge of one triangle
/// pierces the interior of the other. Coplanar overlaps and pure touching are ignored.
pub fn tri_tri_intersect(t1: &[V3; 3], t2: &[V3; 3]) -> bool {
    fn edges_pierce(e: &[V3; 3], f: &[V3; 3]) -> bool {
        let n = tri_normal(f[0], f[1], f[2]);
        let nn = norm(n);
        if nn == 0.0 {
            return false;
        }
        // Quick reject: all corners strictly on one side of the plane.
        let s = e.map(|p| dot(n, sub(p, f[0])) / nn);
        let scale_len = (dist2(f[0], f[1])
            .max(dist2(f[1], f[2]))
            .max(dist2(f[2], f[0])))
        .sqrt();
        let tol = 1e-9 * scale_len.max(1e-12);
        if s.iter().all(|&x| x > tol) || s.iter().all(|&x| x < -tol) {
            return false;
        }
        if s.iter().all(|&x| x.abs() <= tol) {
            return false; // coplanar: ignored (coarse test)
        }
        for i in 0..3 {
            let p = e[i];
            let q = e[(i + 1) % 3];
            let (si, sj) = (s[i], s[(i + 1) % 3]);
            if (si > tol && sj < -tol) || (si < -tol && sj > tol) {
                // Inclusive barycentric test: an edge through another triangle's edge counts.
                if let Some(t) = ray_triangle(p, sub(q, p), f[0], f[1], f[2], 0.0) {
                    if t > 0.0 && t < 1.0 {
                        return true;
                    }
                }
            }
        }
        false
    }
    edges_pierce(t1, t2) || edges_pierce(t2, t1)
}

/// Solve a symmetric 3x3 system `A x = b`; `None` if (nearly) singular.
pub fn solve3(a: [[f64; 3]; 3], b: V3) -> Option<V3> {
    let det = a[0][0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]);
    let scale_a: f64 = a
        .iter()
        .flat_map(|r| r.iter())
        .map(|x| x.abs())
        .fold(0.0, f64::max);
    if scale_a == 0.0 || det.abs() < 1e-12 * scale_a * scale_a * scale_a {
        return None;
    }
    let inv = 1.0 / det;
    let x = (b[0] * (a[1][1] * a[2][2] - a[1][2] * a[2][1])
        - a[0][1] * (b[1] * a[2][2] - a[1][2] * b[2])
        + a[0][2] * (b[1] * a[2][1] - a[1][1] * b[2]))
        * inv;
    let y = (a[0][0] * (b[1] * a[2][2] - a[1][2] * b[2])
        - b[0] * (a[1][0] * a[2][2] - a[1][2] * a[2][0])
        + a[0][2] * (a[1][0] * b[2] - b[1] * a[2][0]))
        * inv;
    let z = (a[0][0] * (a[1][1] * b[2] - b[1] * a[2][1])
        - a[0][1] * (a[1][0] * b[2] - b[1] * a[2][0])
        + b[0] * (a[1][0] * a[2][1] - a[1][1] * a[2][0]))
        * inv;
    Some([x, y, z])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_point_regions() {
        let (a, b, c) = ([0., 0., 0.], [1., 0., 0.], [0., 1., 0.]);
        assert!(
            dist2(
                closest_point_triangle([0.2, 0.2, 1.0], a, b, c),
                [0.2, 0.2, 0.0]
            ) < 1e-24
        );
        assert_eq!(closest_point_triangle([-1., -1., 0.], a, b, c), a);
        let p = closest_point_triangle([1., 1., 0.], a, b, c);
        assert!((p[0] - 0.5).abs() < 1e-12 && (p[1] - 0.5).abs() < 1e-12);
    }

    #[test]
    fn tri_tri() {
        let t1 = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];
        let t2 = [[0.5, 0.5, -1.], [0.5, 0.5, 1.], [1.5, 0.2, 0.]];
        assert!(tri_tri_intersect(&t1, &t2));
        let t3 = [[0., 0., 1.], [2., 0., 1.], [0., 2., 1.]];
        assert!(!tri_tri_intersect(&t1, &t3));
    }

    #[test]
    fn solve() {
        let x = solve3([[2., 0., 0.], [0., 3., 0.], [0., 0., 4.]], [2., 3., 4.]).unwrap();
        assert_eq!(x, [1., 1., 1.]);
        assert!(solve3([[1., 0., 0.], [0., 0., 0.], [0., 0., 0.]], [1., 0., 0.]).is_none());
    }
}
