//! Small 3D vector helpers on `[f64; 3]`.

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
pub fn dist(a: V3, b: V3) -> f64 {
    norm(sub(a, b))
}

#[inline]
pub fn dist2(a: V3, b: V3) -> f64 {
    norm2(sub(a, b))
}

/// Unit vector, or the zero vector when `a` is (almost) zero.
#[inline]
pub fn normalize(a: V3) -> V3 {
    let n = norm(a);
    if n > 1e-300 {
        scale(a, 1.0 / n)
    } else {
        [0.0; 3]
    }
}

#[inline]
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Area-weighted normal of a triangle (length = twice the area).
#[inline]
pub fn tri_normal2(a: V3, b: V3, c: V3) -> V3 {
    cross(sub(b, a), sub(c, a))
}

#[inline]
pub fn tri_area(a: V3, b: V3, c: V3) -> f64 {
    0.5 * norm(tri_normal2(a, b, c))
}

/// Interior angle at `a` of the triangle `a, b, c` in radians.
#[inline]
pub fn angle_at(a: V3, b: V3, c: V3) -> f64 {
    let u = sub(b, a);
    let v = sub(c, a);
    norm(cross(u, v)).atan2(dot(u, v))
}

/// Closest point on the segment `a..b`: parameter in `[0, 1]` and the point.
#[inline]
pub fn closest_on_segment(p: V3, a: V3, b: V3) -> (f64, V3) {
    let ab = sub(b, a);
    let l2 = norm2(ab);
    if l2 <= 0.0 {
        return (0.0, a);
    }
    let t = (dot(sub(p, a), ab) / l2).clamp(0.0, 1.0);
    (t, lerp(a, b, t))
}

/// Squared distance from `p` to the triangle `a, b, c` (Ericson, Real-Time
/// Collision Detection, closest point on triangle).
pub fn point_tri_dist2(p: V3, a: V3, b: V3, c: V3) -> f64 {
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    if d1 <= 0.0 && d2 <= 0.0 {
        return norm2(ap);
    }
    let bp = sub(p, b);
    let d3 = dot(ab, bp);
    let d4 = dot(ac, bp);
    if d3 >= 0.0 && d4 <= d3 {
        return norm2(bp);
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        let v = d1 / (d1 - d3);
        return dist2(p, add(a, scale(ab, v)));
    }
    let cp = sub(p, c);
    let d5 = dot(ab, cp);
    let d6 = dot(ac, cp);
    if d6 >= 0.0 && d5 <= d6 {
        return norm2(cp);
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        let w = d2 / (d2 - d6);
        return dist2(p, add(a, scale(ac, w)));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
        return dist2(p, add(b, scale(sub(c, b), w)));
    }
    let denom = va + vb + vc;
    if denom == 0.0 {
        return norm2(ap);
    }
    let v = vb / denom;
    let w = vc / denom;
    dist2(p, add(a, add(scale(ab, v), scale(ac, w))))
}

/// Distance from `p` to a polyline given by its points (one point = a point).
pub fn dist_to_path(p: V3, path: &[V3]) -> f64 {
    match path {
        [] => f64::INFINITY,
        [q] => dist(p, *q),
        _ => path
            .windows(2)
            .map(|w| dist2(p, closest_on_segment(p, w[0], w[1]).1))
            .fold(f64::INFINITY, f64::min)
            .sqrt(),
    }
}
