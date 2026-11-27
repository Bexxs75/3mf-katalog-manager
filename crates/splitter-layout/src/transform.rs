//! Rigid and scaling transformations of a mesh: move, rotate, scale, mirror,
//! drop to bed, centre. Every operation returns the 4x4 matrix it applied and
//! the transformed mesh, so a UI can accumulate matrices or show the result.

use crate::math::{add, scale3, sub, Axis, Mat4, Quat, Vec3};
use crate::LayoutError;
use splitter_mesh::Mesh;

/// Result of a transformation: the matrix (original -> result) and the new mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Transformed {
    pub matrix: Mat4,
    pub mesh: Mesh,
}

impl Transformed {
    /// Wraps an untouched mesh.
    pub fn identity(mesh: Mesh) -> Self {
        Self {
            matrix: Mat4::IDENTITY,
            mesh,
        }
    }

    /// Chains a further transformation; the matrices are multiplied.
    pub fn then(self, f: impl FnOnce(&Mesh) -> Transformed) -> Transformed {
        let next = f(&self.mesh);
        Transformed {
            matrix: next.matrix.mul(&self.matrix),
            mesh: next.mesh,
        }
    }

    /// Fallible variant of [`Transformed::then`].
    pub fn try_then(
        self,
        f: impl FnOnce(&Mesh) -> Result<Transformed, LayoutError>,
    ) -> Result<Transformed, LayoutError> {
        let next = f(&self.mesh)?;
        Ok(Transformed {
            matrix: next.matrix.mul(&self.matrix),
            mesh: next.mesh,
        })
    }
}

/// Length with unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Mm(f64),
    Cm(f64),
}

impl Length {
    pub fn mm(self) -> f64 {
        match self {
            Length::Mm(v) => v,
            Length::Cm(v) => v * 10.0,
        }
    }
}

/// Rotation description.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rotation {
    /// Degrees, extrinsic X then Y then Z.
    EulerDeg(Vec3),
    AxisAngleDeg {
        axis: Vec3,
        deg: f64,
    },
    Quaternion(Quat),
}

impl Rotation {
    pub fn matrix(self) -> Mat4 {
        match self {
            Rotation::EulerDeg(e) => Mat4::rotation_euler_deg(e),
            Rotation::AxisAngleDeg { axis, deg } => Mat4::rotation_axis_angle_deg(axis, deg),
            Rotation::Quaternion(q) => Mat4::from_quat(q),
        }
    }
}

/// Point a rotation/scale/mirror is performed about.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pivot {
    Origin,
    /// Centre of the axis-aligned bounding box.
    BoxCenter,
    /// Centre of the bounding box floor (x/y centre, z minimum): the model stays on the bed when scaling.
    BoxBottomCenter,
    Point(Vec3),
}

impl Pivot {
    fn resolve(self, mesh: &Mesh) -> Vec3 {
        let (lo, hi) = mesh.bounding_box().unwrap_or(([0.0; 3], [0.0; 3]));
        let c = scale3(add(lo, hi), 0.5);
        match self {
            Pivot::Origin => [0.0; 3],
            Pivot::BoxCenter => c,
            Pivot::BoxBottomCenter => [c[0], c[1], lo[2]],
            Pivot::Point(p) => p,
        }
    }
}

/// Scale description.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scale {
    /// Factor, 1.0 = unchanged.
    Uniform(f64),
    PerAxis(Vec3),
    /// Percent, 100 = unchanged.
    PercentUniform(f64),
    PercentPerAxis(Vec3),
    /// Scale so the bounding box along `axis` becomes `size`; `uniform` keeps proportions.
    ToSize {
        axis: Axis,
        size: Length,
        uniform: bool,
    },
    /// Target dimensions per axis; `None` keeps that axis unchanged (non-uniform).
    ToDimensions([Option<Length>; 3]),
    /// Largest uniform scale so the box fits in `[x, y, z]` (e.g. the build volume).
    FitInto([Length; 3]),
}

fn scale_factors(mesh: &Mesh, s: Scale) -> Result<Vec3, LayoutError> {
    let size = || -> Result<Vec3, LayoutError> {
        let (lo, hi) = mesh.bounding_box().ok_or(LayoutError::EmptyMesh)?;
        Ok(sub(hi, lo))
    };
    let target = |cur: f64, want: f64| -> Result<f64, LayoutError> {
        if cur <= 1e-12 {
            return Err(LayoutError::DegenerateExtent);
        }
        Ok(want / cur)
    };
    let f = match s {
        Scale::Uniform(f) => [f; 3],
        Scale::PerAxis(f) => f,
        Scale::PercentUniform(p) => [p / 100.0; 3],
        Scale::PercentPerAxis(p) => scale3(p, 0.01),
        Scale::ToSize {
            axis,
            size: len,
            uniform,
        } => {
            let cur = size()?;
            let k = target(cur[axis.index()], len.mm())?;
            if uniform {
                [k; 3]
            } else {
                let mut f = [1.0; 3];
                f[axis.index()] = k;
                f
            }
        }
        Scale::ToDimensions(d) => {
            let cur = size()?;
            let mut f = [1.0; 3];
            for k in 0..3 {
                if let Some(l) = d[k] {
                    f[k] = target(cur[k], l.mm())?;
                }
            }
            f
        }
        Scale::FitInto(b) => {
            let cur = size()?;
            let mut k = f64::INFINITY;
            for i in 0..3 {
                if cur[i] > 1e-12 {
                    k = k.min(b[i].mm() / cur[i]);
                }
            }
            if !k.is_finite() {
                return Err(LayoutError::DegenerateExtent);
            }
            [k; 3]
        }
    };
    if f.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err(LayoutError::InvalidScale(f));
    }
    Ok(f)
}

/// Applies an affine matrix to a mesh. Triangle winding is flipped for
/// orientation-reversing matrices (mirror), so normals stay outward.
pub fn apply(mesh: &Mesh, m: &Mat4) -> Mesh {
    let positions = mesh
        .positions
        .iter()
        .map(|&p| m.transform_point(p))
        .collect();
    let triangles = if m.det3() < 0.0 {
        mesh.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect()
    } else {
        mesh.triangles.clone()
    };
    Mesh {
        positions,
        triangles,
        tri_attr: mesh.tri_attr.clone(),
    }
}

fn wrap(mesh: &Mesh, matrix: Mat4) -> Transformed {
    Transformed {
        mesh: apply(mesh, &matrix),
        matrix,
    }
}

pub fn translate(mesh: &Mesh, offset: Vec3) -> Transformed {
    wrap(mesh, Mat4::translation(offset))
}

pub fn rotate_matrix(mesh: &Mesh, r: Rotation, pivot: Pivot) -> Mat4 {
    r.matrix().about(pivot.resolve(mesh))
}

pub fn rotate(mesh: &Mesh, r: Rotation, pivot: Pivot) -> Transformed {
    wrap(mesh, rotate_matrix(mesh, r, pivot))
}

pub fn scale_matrix(mesh: &Mesh, s: Scale, pivot: Pivot) -> Result<Mat4, LayoutError> {
    Ok(Mat4::scaling(scale_factors(mesh, s)?).about(pivot.resolve(mesh)))
}

pub fn scale(mesh: &Mesh, s: Scale, pivot: Pivot) -> Result<Transformed, LayoutError> {
    Ok(wrap(mesh, scale_matrix(mesh, s, pivot)?))
}

/// Mirrors across the plane through `pivot` perpendicular to `axis`.
pub fn mirror(mesh: &Mesh, axis: Axis, pivot: Pivot) -> Transformed {
    wrap(mesh, Mat4::mirror(axis).about(pivot.resolve(mesh)))
}

/// Matrix moving the lowest point to Z = 0.
pub fn drop_to_bed_matrix(mesh: &Mesh) -> Mat4 {
    let z = mesh.bounding_box().map(|(lo, _)| lo[2]).unwrap_or(0.0);
    Mat4::translation([0.0, 0.0, -z])
}

/// Moves the mesh so its lowest point lies on Z = 0.
pub fn drop_to_bed(mesh: &Mesh) -> Transformed {
    wrap(mesh, drop_to_bed_matrix(mesh))
}

/// Moves the bounding-box centre (x/y) to `target`; Z is unchanged.
pub fn center_xy(mesh: &Mesh, target: [f64; 2]) -> Transformed {
    let (lo, hi) = mesh.bounding_box().unwrap_or(([0.0; 3], [0.0; 3]));
    let c = scale3(add(lo, hi), 0.5);
    wrap(
        mesh,
        Mat4::translation([target[0] - c[0], target[1] - c[1], 0.0]),
    )
}

/// Centres on `target` (x/y) and drops to the bed in one step.
pub fn center_on_bed(mesh: &Mesh, target: [f64; 2]) -> Transformed {
    center_xy(mesh, target).then(drop_to_bed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testshapes::cuboid;

    #[test]
    fn scale_to_size_cm() {
        let m = cuboid([0.0; 3], [10.0, 20.0, 5.0]);
        let t = scale(
            &m,
            Scale::ToSize {
                axis: Axis::Y,
                size: Length::Cm(5.0),
                uniform: true,
            },
            Pivot::Origin,
        )
        .unwrap();
        let (lo, hi) = t.mesh.bounding_box().unwrap();
        assert!((hi[1] - lo[1] - 50.0).abs() < 1e-9);
        assert!((hi[0] - lo[0] - 25.0).abs() < 1e-9);
        assert!((t.mesh.signed_volume() - 1000.0 * 2.5f64.powi(3)).abs() < 1e-6);
    }

    #[test]
    fn mirror_keeps_volume_positive() {
        let m = cuboid([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]);
        let t = mirror(&m, Axis::X, Pivot::BoxCenter);
        assert!((t.mesh.signed_volume() - m.signed_volume()).abs() < 1e-9);
        assert_eq!(t.mesh.bounding_box(), m.bounding_box());
    }

    #[test]
    fn bottom_center_pivot_stays_on_bed() {
        let m = cuboid([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        let t = scale(&m, Scale::PercentUniform(250.0), Pivot::BoxBottomCenter).unwrap();
        let (lo, _) = t.mesh.bounding_box().unwrap();
        assert!(lo[2].abs() < 1e-12);
    }

    #[test]
    fn fit_into_volume() {
        let m = cuboid([0.0; 3], [100.0, 400.0, 50.0]);
        let t = scale(&m, Scale::FitInto([Length::Mm(256.0); 3]), Pivot::Origin).unwrap();
        let (lo, hi) = t.mesh.bounding_box().unwrap();
        assert!((hi[1] - lo[1] - 256.0).abs() < 1e-9);
    }

    #[test]
    fn invalid_scale_rejected() {
        let m = cuboid([0.0; 3], [1.0; 3]);
        assert!(scale(&m, Scale::Uniform(0.0), Pivot::Origin).is_err());
        assert!(scale(&m, Scale::PerAxis([1.0, -1.0, 1.0]), Pivot::Origin).is_err());
    }

    #[test]
    fn chain_accumulates_matrix() {
        let m = cuboid([0.0; 3], [2.0, 3.0, 4.0]);
        let t = Transformed::identity(m.clone())
            .then(|x| rotate(x, Rotation::EulerDeg([30.0, 40.0, 50.0]), Pivot::BoxCenter))
            .then(|x| center_on_bed(x, [100.0, 100.0]));
        let direct = apply(&m, &t.matrix);
        for (a, b) in direct.positions.iter().zip(&t.mesh.positions) {
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9));
        }
        assert!(t.mesh.bounding_box().unwrap().0[2].abs() < 1e-9);
    }
}
