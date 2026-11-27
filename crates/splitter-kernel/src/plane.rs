//! Cutting plane `n·x = d` with a unit normal, and the exact side classification used by the
//! own cut.

use splitter_mesh::math::{cross, dot, length, Vec3};

/// Plane `normal · x = offset`. `normal` has unit length. Axis-aligned normals are kept
/// exactly (`(0, 0, 1)` etc.) so that cuts on axis planes stay exact.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub normal: Vec3,
    pub offset: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaneError {
    /// Normal of (near) zero length or with non-finite components.
    BadNormal,
    /// Non-finite point or offset.
    BadPoint,
}

impl std::fmt::Display for PlaneError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlaneError::BadNormal => write!(f, "plane normal must be finite and non-zero"),
            PlaneError::BadPoint => write!(f, "plane point must be finite"),
        }
    }
}

impl std::error::Error for PlaneError {}

impl Plane {
    /// Plane through `point` with normal direction `normal` (normalised here).
    pub fn from_point_normal(point: Vec3, normal: Vec3) -> Result<Plane, PlaneError> {
        if !point.iter().all(|c| c.is_finite()) {
            return Err(PlaneError::BadPoint);
        }
        let n = normalize_exact(normal)?;
        Ok(Plane {
            normal: n,
            offset: dot(n, point),
        })
    }

    /// Plane `normal · x = offset` (normal normalised, offset scaled accordingly).
    pub fn new(normal: Vec3, offset: f64) -> Result<Plane, PlaneError> {
        if !offset.is_finite() {
            return Err(PlaneError::BadPoint);
        }
        let l = length(normal);
        let n = normalize_exact(normal)?;
        Ok(Plane {
            normal: n,
            offset: offset / l,
        })
    }

    /// Axis plane `x[axis] = value`, normal `+axis`.
    pub fn axis(axis: usize, value: f64) -> Plane {
        let mut n = [0.0; 3];
        n[axis] = 1.0;
        Plane {
            normal: n,
            offset: value,
        }
    }

    /// Signed distance (positive on the [`Side::Above`](crate::Side::Above) side).
    pub fn distance(&self, p: Vec3) -> f64 {
        dot(self.normal, p) - self.offset
    }

    /// Same plane, opposite orientation.
    pub fn flipped(&self) -> Plane {
        Plane {
            normal: [-self.normal[0], -self.normal[1], -self.normal[2]],
            offset: -self.offset,
        }
    }

    /// Index of the axis if the normal is exactly `±e_k`.
    pub fn axis_index(&self) -> Option<usize> {
        let n = self.normal;
        (0..3).find(|&k| n[k].abs() == 1.0 && (0..3).all(|j| j == k || n[j] == 0.0))
    }

    /// Orthonormal in-plane basis `(e1, e2)` with `e1 × e2 = n`.
    pub fn basis(&self) -> (Vec3, Vec3) {
        let n = self.normal;
        let a = if n[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let c = cross(n, a);
        let l = length(c);
        let e1 = [c[0] / l, c[1] / l, c[2] / l];
        let e2 = cross(n, e1);
        (e1, e2)
    }
}

fn normalize_exact(n: Vec3) -> Result<Vec3, PlaneError> {
    if !n.iter().all(|c| c.is_finite()) {
        return Err(PlaneError::BadNormal);
    }
    let l = length(n);
    if l.is_nan() || l <= 1e-300 {
        return Err(PlaneError::BadNormal);
    }
    // keep exact axis normals exact
    let nz: Vec<usize> = (0..3).filter(|&k| n[k] != 0.0).collect();
    if nz.len() == 1 {
        let mut e = [0.0; 3];
        e[nz[0]] = n[nz[0]].signum();
        return Ok(e);
    }
    Ok([n[0] / l, n[1] / l, n[2] / l])
}

/// Classifies points against a plane: points within `eps` of the plane snap onto it, all others
/// are decided by an exact orientation predicate (so the classification of two points sharing an
/// edge is always consistent with the order along the normal).
pub(crate) struct Classifier {
    plane: Plane,
    axis: Option<usize>,
    pts: [[f64; 3]; 3],
    flip: f64,
    e1: Vec3,
    e2: Vec3,
}

impl Classifier {
    pub(crate) fn new(plane: Plane) -> Self {
        let n = plane.normal;
        let axis = plane.axis_index();
        let (e1, e2) = plane.basis();
        let p0 = [
            n[0] * plane.offset,
            n[1] * plane.offset,
            n[2] * plane.offset,
        ];
        let p1 = [p0[0] + e1[0], p0[1] + e1[1], p0[2] + e1[2]];
        let p2 = [p0[0] + e2[0], p0[1] + e2[1], p0[2] + e2[2]];
        let mut c = Classifier {
            plane,
            axis,
            pts: [p0, p1, p2],
            flip: 1.0,
            e1,
            e2,
        };
        let test = [p0[0] + n[0], p0[1] + n[1], p0[2] + n[2]];
        if c.raw(test) < 0.0 {
            c.flip = -1.0;
        }
        c
    }

    fn raw(&self, p: Vec3) -> f64 {
        let co = |q: Vec3| robust::Coord3D {
            x: q[0],
            y: q[1],
            z: q[2],
        };
        robust::orient3d(co(self.pts[0]), co(self.pts[1]), co(self.pts[2]), co(p)) * self.flip
    }

    pub(crate) fn axis(&self) -> Option<usize> {
        self.axis
    }

    /// -1, 0 or +1.
    pub(crate) fn sign(&self, p: Vec3, eps: f64) -> i8 {
        if self.plane.distance(p).abs() <= eps {
            return 0;
        }
        if let Some(k) = self.axis {
            let v = p[k] * self.plane.normal[k];
            let d = self.plane.offset;
            return if v > d {
                1
            } else if v < d {
                -1
            } else {
                0
            };
        }
        let r = self.raw(p);
        if r > 0.0 {
            1
        } else if r < 0.0 {
            -1
        } else {
            0
        }
    }

    /// Moves a point onto the plane (exact for axis planes).
    pub(crate) fn project(&self, p: Vec3) -> Vec3 {
        if let Some(k) = self.axis {
            let mut q = p;
            q[k] = self.plane.offset * self.plane.normal[k];
            q
        } else {
            let d = self.plane.distance(p);
            let n = self.plane.normal;
            [p[0] - d * n[0], p[1] - d * n[1], p[2] - d * n[2]]
        }
    }

    /// 2D coordinates in the plane; counter-clockwise means normal `+n` (`-n` if `mirror`).
    pub(crate) fn to2d(&self, p: Vec3, mirror: bool) -> (f64, f64) {
        let (x, y) = if let Some(k) = self.axis {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            if self.plane.normal[k] > 0.0 {
                (p[i], p[j])
            } else {
                (p[j], p[i])
            }
        } else {
            (dot(p, self.e1), dot(p, self.e2))
        };
        if mirror {
            (x, -y)
        } else {
            (x, y)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn construction() {
        let p = Plane::from_point_normal([0.0, 0.0, 5.0], [0.0, 0.0, 2.0]).unwrap();
        assert_eq!(p.normal, [0.0, 0.0, 1.0]);
        assert_eq!(p.offset, 5.0);
        assert_eq!(p.axis_index(), Some(2));
        let q = Plane::new([0.0, -3.0, 0.0], 6.0).unwrap();
        assert_eq!(q.normal, [0.0, -1.0, 0.0]);
        assert_eq!(q.offset, 2.0);
        assert!(Plane::from_point_normal([0.0; 3], [0.0; 3]).is_err());
        assert!(Plane::from_point_normal([f64::NAN, 0.0, 0.0], [1.0, 0.0, 0.0]).is_err());
        let s = Plane::from_point_normal([1.0, 1.0, 1.0], [1.0, 1.0, 1.0]).unwrap();
        assert!((s.distance([0.0; 3]) + 3f64.sqrt()).abs() < 1e-12);
        let (e1, e2) = s.basis();
        let c = cross(e1, e2);
        assert!((dot(c, s.normal) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn classifier_consistent() {
        let p = Plane::from_point_normal([0.3, 0.1, 0.2], [1.0, 1.1, 0.9]).unwrap();
        let c = Classifier::new(p);
        for i in 0..50 {
            let t = i as f64 * 0.1 - 2.5;
            let q = [
                0.3 + t * p.normal[0],
                0.1 + t * p.normal[1],
                0.2 + t * p.normal[2],
            ];
            let s = c.sign(q, 1e-9);
            let want = if t.abs() < 1e-9 {
                0
            } else if t > 0.0 {
                1
            } else {
                -1
            };
            assert_eq!(s, want, "t={t}");
        }
        let a = Classifier::new(Plane::axis(2, 1.0).flipped());
        assert_eq!(a.sign([0.0, 0.0, 2.0], 0.0), -1);
        assert_eq!(a.project([3.0, 4.0, 7.0]), [3.0, 4.0, 1.0]);
    }
}
