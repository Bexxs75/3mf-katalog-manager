//! Small vector/matrix helpers and the cutting [`Plane`].

use serde::{Deserialize, Serialize};

/// 3D point or vector in millimetres.
pub type V3 = [f64; 3];
/// Row-major 3x3 matrix; `apply(m, p)` computes `m * p`.
pub type Mat3 = [[f64; 3]; 3];

pub const IDENTITY: Mat3 = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn norm(a: V3) -> f64 {
    dot(a, a).sqrt()
}
/// Unit vector; the zero vector stays zero.
pub fn normalize(a: V3) -> V3 {
    let n = norm(a);
    if n > 0.0 {
        scale(a, 1.0 / n)
    } else {
        a
    }
}
pub fn lerp(a: V3, b: V3, t: f64) -> V3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn apply(m: &Mat3, p: V3) -> V3 {
    [dot(m[0], p), dot(m[1], p), dot(m[2], p)]
}
pub fn transpose(m: &Mat3) -> Mat3 {
    let mut t = [[0.0; 3]; 3];
    for (i, row) in m.iter().enumerate() {
        for (j, v) in row.iter().enumerate() {
            t[j][i] = *v;
        }
    }
    t
}
pub fn mul(a: &Mat3, b: &Mat3) -> Mat3 {
    let mut r = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    r
}

/// Rotation about +Z by `angle` radians.
pub fn rot_z(angle: f64) -> Mat3 {
    let (s, c) = angle.sin_cos();
    [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]]
}

/// Rotation that maps the unit vector `from` onto the unit vector `to` (Rodrigues).
/// For opposite vectors it turns 180 degrees about a deterministic perpendicular axis.
pub fn rotation_between(from: V3, to: V3) -> Mat3 {
    let f = normalize(from);
    let t = normalize(to);
    let c = dot(f, t);
    if c > 1.0 - 1e-12 {
        return IDENTITY;
    }
    if c < -1.0 + 1e-12 {
        let (u, _) = basis(f);
        // 180 degrees about u: R = 2 u u^T - I
        let mut r = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                r[i][j] = 2.0 * u[i] * u[j] - if i == j { 1.0 } else { 0.0 };
            }
        }
        return r;
    }
    let v = cross(f, t);
    let k = 1.0 / (1.0 + c);
    let vx: Mat3 = [[0.0, -v[2], v[1]], [v[2], 0.0, -v[0]], [-v[1], v[0], 0.0]];
    let vx2 = mul(&vx, &vx);
    let mut r = IDENTITY;
    for i in 0..3 {
        for j in 0..3 {
            r[i][j] += vx[i][j] + vx2[i][j] * k;
        }
    }
    r
}

/// Deterministic orthonormal basis `(u, v)` of the plane perpendicular to the unit vector `n`,
/// with `u x v = n`.
pub fn basis(n: V3) -> (V3, V3) {
    let a = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(a, n));
    let v = cross(n, u);
    (u, v)
}

/// A cutting plane: all points `p` with `dot(normal, p - point) = 0`.
/// The *negative* side (behind the normal) becomes side "A", the positive side "B".
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Plane {
    pub point: V3,
    /// Unit normal.
    pub normal: V3,
}

impl Plane {
    /// Plane through `point`; `normal` is normalised.
    pub fn new(point: V3, normal: V3) -> Self {
        Self {
            point,
            normal: normalize(normal),
        }
    }
    pub fn signed_distance(&self, p: V3) -> f64 {
        dot(self.normal, sub(p, self.point))
    }
    /// The plane after the rotation `m` (about the origin).
    pub fn transformed(&self, m: &Mat3) -> Plane {
        Plane {
            point: apply(m, self.point),
            normal: normalize(apply(m, self.normal)),
        }
    }
}

/// Eigen-decomposition of a symmetric 3x3 matrix (cyclic Jacobi).
/// Returns eigenvalues descending and the matching unit eigenvectors, made deterministic:
/// the largest-magnitude component of each vector is positive and `e3 = e1 x e2`.
pub fn sym_eigen(m: Mat3) -> ([f64; 3], [V3; 3]) {
    let mut a = m;
    let mut v = IDENTITY;
    for _ in 0..64 {
        let off = a[0][1].abs() + a[0][2].abs() + a[1][2].abs();
        if off < 1e-15 * (a[0][0].abs() + a[1][1].abs() + a[2][2].abs() + 1e-300) {
            break;
        }
        for (p, q) in [(0usize, 1usize), (0, 2), (1, 2)] {
            if a[p][q].abs() < 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            let mut j = IDENTITY;
            j[p][p] = c;
            j[q][q] = c;
            j[p][q] = s;
            j[q][p] = -s;
            // a = J^T a J ; v = v J
            a = mul(&transpose(&j), &mul(&a, &j));
            v = mul(&v, &j);
        }
    }
    let mut idx = [0usize, 1, 2];
    idx.sort_by(|&x, &y| {
        a[y][y]
            .partial_cmp(&a[x][x])
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(x.cmp(&y))
    });
    let vals = [a[idx[0]][idx[0]], a[idx[1]][idx[1]], a[idx[2]][idx[2]]];
    let mut vecs = [[0.0; 3]; 3];
    for (k, &i) in idx.iter().enumerate() {
        let mut e = [v[0][i], v[1][i], v[2][i]];
        let big = (0..3)
            .max_by(|&x, &y| e[x].abs().partial_cmp(&e[y].abs()).unwrap().then(y.cmp(&x)))
            .unwrap();
        if e[big] < 0.0 {
            e = scale(e, -1.0);
        }
        vecs[k] = normalize(e);
    }
    vecs[2] = normalize(cross(vecs[0], vecs[1]));
    (vals, vecs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: V3, b: V3) -> bool {
        norm(sub(a, b)) < 1e-9
    }

    #[test]
    fn rotation_between_maps_vectors() {
        for (f, t) in [
            ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]),
            ([0.0, 0.0, -1.0], [0.0, 0.0, 1.0]),
            ([0.3, -0.4, 0.5], [0.0, 1.0, 0.0]),
            ([0.0, 0.0, 1.0], [0.0, 0.0, 1.0]),
        ] {
            let r = rotation_between(f, t);
            assert!(
                close(apply(&r, normalize(f)), normalize(t)),
                "{f:?} -> {t:?}"
            );
            let rt = mul(&r, &transpose(&r));
            for (i, row) in rt.iter().enumerate() {
                for (j, x) in row.iter().enumerate() {
                    assert!((x - if i == j { 1.0 } else { 0.0 }).abs() < 1e-9);
                }
            }
        }
    }

    #[test]
    fn basis_is_right_handed() {
        for n in [
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            normalize([1.0, 2.0, -3.0]),
        ] {
            let (u, v) = basis(n);
            assert!(close(cross(u, v), n));
        }
    }

    #[test]
    fn eigen_of_diagonal_and_rotated() {
        let (vals, vecs) = sym_eigen([[1.0, 0.0, 0.0], [0.0, 5.0, 0.0], [0.0, 0.0, 3.0]]);
        assert_eq!(vals, [5.0, 3.0, 1.0]);
        assert!(close(vecs[0], [0.0, 1.0, 0.0]));
        let r = rot_z(0.5);
        let m = mul(
            &r,
            &mul(
                &[[4.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 2.0]],
                &transpose(&r),
            ),
        );
        let (vals, vecs) = sym_eigen(m);
        assert!((vals[0] - 4.0).abs() < 1e-9 && (vals[2] - 1.0).abs() < 1e-9);
        let e = apply(&r, [1.0, 0.0, 0.0]);
        assert!((dot(vecs[0], e).abs() - 1.0).abs() < 1e-9);
    }
}
