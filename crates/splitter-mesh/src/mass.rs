//! Volume, area, centroids and inertia (unit density) of closed triangle meshes.

use crate::math::{add, cross, dot, length, scale, sub, symmetric_eigen3, Vec3};
use crate::Mesh;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MassProperties {
    /// Signed volume (mm³).
    pub volume: f64,
    /// Surface area (mm²).
    pub area: f64,
    /// Centre of volume (falls back to the surface centroid if |volume| is ~0).
    pub centroid: Vec3,
    /// Area-weighted centroid of the surface.
    pub surface_centroid: Vec3,
    /// Inertia tensor about `centroid` for density 1 (mm⁵), symmetric.
    pub inertia: [[f64; 3]; 3],
    /// Eigenvalues of `inertia`, ascending.
    pub principal_moments: [f64; 3],
    /// Unit principal axes matching `principal_moments`.
    pub principal_axes: [Vec3; 3],
}

/// Computes mass properties by summing signed tetrahedra against the bounding-box centre
/// (keeps the sums well conditioned far from the origin). Invalid triangles are skipped.
pub fn mass_properties(mesh: &Mesh) -> MassProperties {
    let n = mesh.positions.len();
    let r0 = mesh
        .bounding_box()
        .map(|(lo, hi)| scale(add(lo, hi), 0.5))
        .unwrap_or([0.0; 3]);
    let mut vol6 = 0.0; // 6 * volume
    let mut c_acc = [0.0; 3]; // sum det * (a+b+c)
    let mut cov = [[0.0f64; 3]; 3]; // sum det * A C A^T (without the 1/120)
    let mut area = 0.0;
    let mut s_acc = [0.0; 3];
    for t in &mesh.triangles {
        if t.iter().any(|&i| i as usize >= n) {
            continue;
        }
        let a = sub(mesh.positions[t[0] as usize], r0);
        let b = sub(mesh.positions[t[1] as usize], r0);
        let c = sub(mesh.positions[t[2] as usize], r0);
        let det = dot(a, cross(b, c));
        vol6 += det;
        let sum = add(add(a, b), c);
        c_acc = add(c_acc, scale(sum, det));
        // integral of x x^T over tetra (0,a,b,c) = det/120 * (sum_i v_i v_i^T + s s^T)
        for i in 0..3 {
            for j in 0..3 {
                cov[i][j] += det * (a[i] * a[j] + b[i] * b[j] + c[i] * c[j] + sum[i] * sum[j]);
            }
        }
        let ar = 0.5 * length(cross(sub(b, a), sub(c, a)));
        area += ar;
        s_acc = add(s_acc, scale(sum, ar / 3.0));
    }
    let volume = vol6 / 6.0;
    let surface_rel = if area > 0.0 {
        scale(s_acc, 1.0 / area)
    } else {
        [0.0; 3]
    };
    let scale_ref = mesh
        .bounding_box()
        .map(|(lo, hi)| length(sub(hi, lo)))
        .unwrap_or(0.0);
    let vol_ok = volume.abs() > 1e-12 * scale_ref.powi(3).max(f64::MIN_POSITIVE);
    let centroid_rel = if vol_ok {
        scale(c_acc, 1.0 / (24.0 * volume))
    } else {
        surface_rel
    };
    let mut inertia = [[0.0; 3]; 3];
    if vol_ok {
        let mut c2 = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                c2[i][j] = cov[i][j] / 120.0 - volume * centroid_rel[i] * centroid_rel[j];
            }
        }
        let tr = c2[0][0] + c2[1][1] + c2[2][2];
        for i in 0..3 {
            for j in 0..3 {
                inertia[i][j] = if i == j { tr } else { 0.0 } - c2[i][j];
            }
        }
    }
    let (principal_moments, principal_axes) = symmetric_eigen3(inertia);
    MassProperties {
        volume,
        area,
        centroid: add(centroid_rel, r0),
        surface_centroid: add(surface_rel, r0),
        inertia,
        principal_moments,
        principal_axes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Mat4;
    use crate::test_util::unit_cube;

    #[test]
    fn cube_inertia() {
        let mut m = unit_cube();
        m.transform(&(Mat4::translation([100.0, -50.0, 7.0]) * Mat4::scaling([2.0, 1.0, 1.0])));
        let p = mass_properties(&m);
        assert!((p.volume - 2.0).abs() < 1e-9);
        assert!((p.area - 10.0).abs() < 1e-9);
        assert!(crate::math::dist(p.centroid, [101.0, -49.5, 7.5]) < 1e-9);
        // box a=2,b=1,c=1, mass 2: Ixx = m(b²+c²)/12 = 1/3, Iyy = Izz = m(a²+c²)/12 = 5/6
        assert!(
            (p.inertia[0][0] - 1.0 / 3.0).abs() < 1e-9,
            "{:?}",
            p.inertia
        );
        assert!((p.inertia[1][1] - 5.0 / 6.0).abs() < 1e-9);
        assert!(p.inertia[0][1].abs() < 1e-9);
        assert!((p.principal_moments[0] - 1.0 / 3.0).abs() < 1e-9);
    }
}
