//! Small linear-algebra helpers: 3D vectors, 4x4 affine matrices and quaternions.

pub type Vec3 = [f64; 3];

pub fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale3(a: Vec3, s: f64) -> Vec3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
pub fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
pub fn norm(a: Vec3) -> f64 {
    dot(a, a).sqrt()
}
/// Unit vector, or `None` for a (near) zero vector.
pub fn normalize(a: Vec3) -> Option<Vec3> {
    let n = norm(a);
    (n > 1e-300 && n.is_finite()).then(|| scale3(a, 1.0 / n))
}

/// Coordinate axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Axis {
    X,
    Y,
    Z,
}

impl Axis {
    pub fn index(self) -> usize {
        match self {
            Axis::X => 0,
            Axis::Y => 1,
            Axis::Z => 2,
        }
    }
    pub fn unit(self) -> Vec3 {
        let mut v = [0.0; 3];
        v[self.index()] = 1.0;
        v
    }
}

/// Unit quaternion `w + xi + yj + zk`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Quat {
    pub w: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Quat {
    pub const IDENTITY: Quat = Quat {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub fn from_axis_angle_deg(axis: Vec3, deg: f64) -> Option<Quat> {
        let a = normalize(axis)?;
        let h = deg.to_radians() * 0.5;
        let s = h.sin();
        Some(Quat {
            w: h.cos(),
            x: a[0] * s,
            y: a[1] * s,
            z: a[2] * s,
        })
    }

    pub fn normalized(self) -> Option<Quat> {
        let n = (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt();
        (n > 1e-300 && n.is_finite()).then_some(Quat {
            w: self.w / n,
            x: self.x / n,
            y: self.y / n,
            z: self.z / n,
        })
    }
}

/// Affine 4x4 matrix, row-major, acting on column vectors: `p' = M * p`.
/// The bottom row is always `[0, 0, 0, 1]` for matrices built by this crate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4(pub [[f64; 4]; 4]);

impl Default for Mat4 {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Mat4 {
    pub const IDENTITY: Mat4 = Mat4([
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]);

    pub fn translation(t: Vec3) -> Mat4 {
        let mut m = Self::IDENTITY;
        m.0[0][3] = t[0];
        m.0[1][3] = t[1];
        m.0[2][3] = t[2];
        m
    }

    pub fn scaling(s: Vec3) -> Mat4 {
        let mut m = Self::IDENTITY;
        m.0[0][0] = s[0];
        m.0[1][1] = s[1];
        m.0[2][2] = s[2];
        m
    }

    /// Linear part from a 3x3 matrix (row-major).
    pub fn from_linear(r: [[f64; 3]; 3]) -> Mat4 {
        let mut m = Self::IDENTITY;
        for (i, row) in r.iter().enumerate() {
            m.0[i][..3].copy_from_slice(row);
        }
        m
    }

    pub fn from_quat(q: Quat) -> Mat4 {
        let Quat { w, x, y, z } = q.normalized().unwrap_or(Quat::IDENTITY);
        Self::from_linear([
            [
                1.0 - 2.0 * (y * y + z * z),
                2.0 * (x * y - w * z),
                2.0 * (x * z + w * y),
            ],
            [
                2.0 * (x * y + w * z),
                1.0 - 2.0 * (x * x + z * z),
                2.0 * (y * z - w * x),
            ],
            [
                2.0 * (x * z - w * y),
                2.0 * (y * z + w * x),
                1.0 - 2.0 * (x * x + y * y),
            ],
        ])
    }

    /// Rotation about an axis through the origin (right-hand rule). Zero axis gives identity.
    pub fn rotation_axis_angle_deg(axis: Vec3, deg: f64) -> Mat4 {
        Quat::from_axis_angle_deg(axis, deg)
            .map(Self::from_quat)
            .unwrap_or(Self::IDENTITY)
    }

    /// Euler angles in degrees, extrinsic X then Y then Z (`R = Rz * Ry * Rx`),
    /// the convention used by most slicers' rotation fields.
    pub fn rotation_euler_deg(xyz: Vec3) -> Mat4 {
        let rx = Self::rotation_axis_angle_deg([1.0, 0.0, 0.0], xyz[0]);
        let ry = Self::rotation_axis_angle_deg([0.0, 1.0, 0.0], xyz[1]);
        let rz = Self::rotation_axis_angle_deg([0.0, 0.0, 1.0], xyz[2]);
        rz.mul(&ry).mul(&rx)
    }

    /// Mirror across the plane through the origin perpendicular to `axis`.
    pub fn mirror(axis: Axis) -> Mat4 {
        let mut s = [1.0; 3];
        s[axis.index()] = -1.0;
        Self::scaling(s)
    }

    /// `self * other` (apply `other` first, then `self`).
    pub fn mul(&self, other: &Mat4) -> Mat4 {
        let mut r = [[0.0; 4]; 4];
        for (i, row) in r.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = (0..4).map(|k| self.0[i][k] * other.0[k][j]).sum();
            }
        }
        Mat4(r)
    }

    /// Conjugate by a pivot: `T(p) * self * T(-p)`.
    pub fn about(&self, pivot: Vec3) -> Mat4 {
        Mat4::translation(pivot)
            .mul(self)
            .mul(&Mat4::translation(scale3(pivot, -1.0)))
    }

    pub fn transform_point(&self, p: Vec3) -> Vec3 {
        let m = &self.0;
        [
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
        ]
    }

    pub fn transform_vector(&self, v: Vec3) -> Vec3 {
        let m = &self.0;
        [
            m[0][0] * v[0] + m[0][1] * v[1] + m[0][2] * v[2],
            m[1][0] * v[0] + m[1][1] * v[1] + m[1][2] * v[2],
            m[2][0] * v[0] + m[2][1] * v[1] + m[2][2] * v[2],
        ]
    }

    /// Determinant of the linear 3x3 part (volume scale factor, negative if mirroring).
    pub fn det3(&self) -> f64 {
        let m = &self.0;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }

    /// Column-major flat array (glTF / three.js `Matrix4.fromArray` order).
    pub fn to_column_major(&self) -> [f64; 16] {
        let mut out = [0.0; 16];
        for c in 0..4 {
            for r in 0..4 {
                out[c * 4 + r] = self.0[r][c];
            }
        }
        out
    }

    /// 3MF `transform` attribute order: 12 values, `m00 m01 m02 m10 ... m32` of the
    /// row-vector convention, i.e. the transposed linear part followed by the translation.
    pub fn to_3mf(&self) -> [f64; 12] {
        let m = &self.0;
        [
            m[0][0], m[1][0], m[2][0], m[0][1], m[1][1], m[2][1], m[0][2], m[1][2], m[2][2],
            m[0][3], m[1][3], m[2][3],
        ]
    }

    pub fn approx_eq(&self, other: &Mat4, eps: f64) -> bool {
        (0..4).all(|i| (0..4).all(|j| (self.0[i][j] - other.0[i][j]).abs() <= eps))
    }

    pub fn is_finite(&self) -> bool {
        self.0.iter().flatten().all(|v| v.is_finite())
    }
}

/// Same layout and convention as `splitter_mesh::Mat4` (row-major, column vectors).
impl From<splitter_mesh::Mat4> for Mat4 {
    fn from(m: splitter_mesh::Mat4) -> Self {
        Mat4(m.0)
    }
}

impl From<Mat4> for splitter_mesh::Mat4 {
    fn from(m: Mat4) -> Self {
        splitter_mesh::Mat4(m.0)
    }
}

/// Rotation (shortest arc) mapping unit vector `from` onto unit vector `to`.
pub fn rotation_between(from: Vec3, to: Vec3) -> Mat4 {
    let (Some(f), Some(t)) = (normalize(from), normalize(to)) else {
        return Mat4::IDENTITY;
    };
    let c = dot(f, t).clamp(-1.0, 1.0);
    if c > 1.0 - 1e-15 {
        return Mat4::IDENTITY;
    }
    if c < -1.0 + 1e-12 {
        // Opposite: rotate 180° about any axis perpendicular to `f`.
        let helper = if f[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let axis = cross(f, helper);
        return Mat4::rotation_axis_angle_deg(axis, 180.0);
    }
    let axis = cross(f, t);
    Mat4::rotation_axis_angle_deg(axis, c.acos().to_degrees())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: Vec3, b: Vec3) -> bool {
        (0..3).all(|k| (a[k] - b[k]).abs() < 1e-9)
    }

    #[test]
    fn euler_z90_maps_x_to_y() {
        let m = Mat4::rotation_euler_deg([0.0, 0.0, 90.0]);
        assert!(close(m.transform_point([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]));
    }

    #[test]
    fn euler_order_is_x_then_z() {
        // X 90 maps Y to Z, then Z 90 leaves Z.
        let m = Mat4::rotation_euler_deg([90.0, 0.0, 90.0]);
        assert!(close(m.transform_point([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]));
        // X 90 maps Z to -Y, then Z 90 maps -Y to X.
        assert!(close(m.transform_point([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]));
    }

    #[test]
    fn quat_matches_axis_angle() {
        let q = Quat::from_axis_angle_deg([1.0, 2.0, 3.0], 37.0).unwrap();
        let a = Mat4::from_quat(q);
        let b = Mat4::rotation_axis_angle_deg([1.0, 2.0, 3.0], 37.0);
        assert!(a.approx_eq(&b, 1e-12));
        assert!((a.det3() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn rotation_between_handles_opposite() {
        for from in [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.3, -0.4, 0.5]] {
            for to in [[0.0, 0.0, -1.0], [0.0, 0.0, 1.0], [-0.3, 0.4, -0.5]] {
                let m = rotation_between(from, to);
                let r = m.transform_vector(normalize(from).unwrap());
                assert!(
                    close(r, normalize(to).unwrap()),
                    "{from:?} -> {to:?} gave {r:?}"
                );
            }
        }
    }

    #[test]
    fn about_pivot_keeps_pivot() {
        let m = Mat4::rotation_euler_deg([10.0, 20.0, 30.0]).about([5.0, 6.0, 7.0]);
        assert!(close(m.transform_point([5.0, 6.0, 7.0]), [5.0, 6.0, 7.0]));
    }

    #[test]
    fn three_mf_order() {
        let m = Mat4::translation([1.0, 2.0, 3.0]);
        assert_eq!(
            m.to_3mf(),
            [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0, 2.0, 3.0]
        );
    }
}
