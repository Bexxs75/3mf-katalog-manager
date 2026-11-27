//! Small self-contained vector / affine-transform helpers (f64, millimetres).

pub type V3 = [f64; 3];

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
pub fn dist(a: V3, b: V3) -> f64 {
    norm(sub(a, b))
}
/// Unit vector, or zero for a (near) zero input.
pub fn normalize(a: V3) -> V3 {
    let n = norm(a);
    if n > 1e-300 {
        scale(a, 1.0 / n)
    } else {
        [0.0; 3]
    }
}
/// Non-normalised triangle normal (length = 2 * area).
pub fn tri_normal2(t: &[V3; 3]) -> V3 {
    cross(sub(t[1], t[0]), sub(t[2], t[0]))
}
/// Two unit vectors `u`, `v` with `u x v = n` for a unit normal `n` (deterministic).
pub fn plane_basis(n: V3) -> (V3, V3) {
    let k = if n[0].abs() <= n[1].abs() && n[0].abs() <= n[2].abs() {
        [1.0, 0.0, 0.0]
    } else if n[1].abs() <= n[2].abs() {
        [0.0, 1.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };
    let u = normalize(cross(k, n));
    let v = cross(n, u);
    (u, v)
}

/// Affine transform `p -> m * p + t` (rows of `m`). Rigid for all transforms this crate produces,
/// except mirrored placements (determinant -1), which are always reported.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Transform {
    pub m: [[f64; 3]; 3],
    pub t: V3,
}

impl Default for Transform {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Transform {
    pub const IDENTITY: Transform = Transform {
        m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        t: [0.0; 3],
    };

    /// From 12 numbers, row-major 3x4: `[m00 m01 m02 tx, m10 m11 m12 ty, m20 m21 m22 tz]`.
    pub fn from_rows12(a: [f64; 12]) -> Self {
        Self {
            m: [[a[0], a[1], a[2]], [a[4], a[5], a[6]], [a[8], a[9], a[10]]],
            t: [a[3], a[7], a[11]],
        }
    }
    pub fn to_rows12(&self) -> [f64; 12] {
        let m = &self.m;
        [
            m[0][0], m[0][1], m[0][2], self.t[0], m[1][0], m[1][1], m[1][2], self.t[1], m[2][0],
            m[2][1], m[2][2], self.t[2],
        ]
    }
    pub fn translation(t: V3) -> Self {
        Self {
            t,
            ..Self::IDENTITY
        }
    }
    /// Rotation by `angle` (radians, right-handed) about the unit `axis` through the origin.
    pub fn rotation(axis: V3, angle: f64) -> Self {
        let a = normalize(axis);
        let (s, c) = angle.sin_cos();
        let k = 1.0 - c;
        let m = [
            [
                c + a[0] * a[0] * k,
                a[0] * a[1] * k - a[2] * s,
                a[0] * a[2] * k + a[1] * s,
            ],
            [
                a[1] * a[0] * k + a[2] * s,
                c + a[1] * a[1] * k,
                a[1] * a[2] * k - a[0] * s,
            ],
            [
                a[2] * a[0] * k - a[1] * s,
                a[2] * a[1] * k + a[0] * s,
                c + a[2] * a[2] * k,
            ],
        ];
        Self { m, t: [0.0; 3] }
    }
    /// Rotation about an axis through `point`.
    pub fn rotation_about(point: V3, axis: V3, angle: f64) -> Self {
        let r = Self::rotation(axis, angle);
        let t = sub(point, r.apply_vec(point));
        Self { m: r.m, t }
    }
    /// Mirror at the plane through `point` with unit normal `n`.
    pub fn mirror(point: V3, n: V3) -> Self {
        let n = normalize(n);
        let mut m = Self::IDENTITY.m;
        for (i, row) in m.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x -= 2.0 * n[i] * n[j];
            }
        }
        let lin = Self { m, t: [0.0; 3] };
        let t = sub(point, lin.apply_vec(point));
        Self { m, t }
    }
    pub fn apply_vec(&self, v: V3) -> V3 {
        [dot(self.m[0], v), dot(self.m[1], v), dot(self.m[2], v)]
    }
    pub fn apply(&self, p: V3) -> V3 {
        add(self.apply_vec(p), self.t)
    }
    /// `self` after `first`: `p -> self(first(p))`.
    pub fn after(&self, first: &Transform) -> Transform {
        let mut m = [[0.0; 3]; 3];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x = (0..3).map(|k| self.m[i][k] * first.m[k][j]).sum();
            }
        }
        Transform {
            m,
            t: self.apply(first.t),
        }
    }
    pub fn det(&self) -> f64 {
        dot(self.m[0], cross(self.m[1], self.m[2]))
    }
    /// Inverse of a general affine transform; `None` if singular.
    pub fn inverse(&self) -> Option<Transform> {
        let d = self.det();
        if !d.is_finite() || d.abs() < 1e-12 {
            return None;
        }
        let r = &self.m;
        let c0 = cross(r[1], r[2]);
        let c1 = cross(r[2], r[0]);
        let c2 = cross(r[0], r[1]);
        // inverse = adjugate / det; adjugate columns are the cross products of the rows.
        let m = [
            [c0[0] / d, c1[0] / d, c2[0] / d],
            [c0[1] / d, c1[1] / d, c2[1] / d],
            [c0[2] / d, c1[2] / d, c2[2] / d],
        ];
        let lin = Transform { m, t: [0.0; 3] };
        Some(Transform {
            m,
            t: scale(lin.apply_vec(self.t), -1.0),
        })
    }
    /// Largest deviation of `m^T m` from the identity (0 for rotations and mirrors).
    pub fn orthonormal_error(&self) -> f64 {
        let mut e: f64 = 0.0;
        for i in 0..3 {
            for j in 0..3 {
                let v: f64 = (0..3).map(|k| self.m[k][i] * self.m[k][j]).sum();
                e = e.max((v - if i == j { 1.0 } else { 0.0 }).abs());
            }
        }
        e
    }
    pub fn is_finite(&self) -> bool {
        self.m
            .iter()
            .flatten()
            .chain(self.t.iter())
            .all(|x| x.is_finite())
    }
    /// True if the transform flips orientation (mirror).
    pub fn mirrors(&self) -> bool {
        self.det() < 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inverse_and_compose() {
        let a = Transform::rotation_about([1.0, 2.0, 3.0], [0.3, -0.5, 0.8], 1.1);
        let b = Transform::translation([4.0, -1.0, 0.5]).after(&a);
        let i = b.inverse().unwrap().after(&b);
        for p in [[0.0, 0.0, 0.0], [5.0, -3.0, 2.0]] {
            assert!(dist(i.apply(p), p) < 1e-12);
        }
        assert!(b.orthonormal_error() < 1e-12 && !b.mirrors());
        let m = Transform::mirror([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(m.mirrors());
        assert!(dist(m.apply([3.0, 1.0, 1.0]), [-1.0, 1.0, 1.0]) < 1e-12);
        assert_eq!(Transform::from_rows12(b.to_rows12()), b);
    }

    #[test]
    fn basis_is_right_handed() {
        for n in [
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            normalize([0.3, -0.7, 0.2]),
        ] {
            let (u, v) = plane_basis(n);
            assert!(dist(cross(u, v), n) < 1e-12);
        }
    }
}
