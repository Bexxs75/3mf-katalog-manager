//! Convex solids as plane sets: triangle overlap tests against a mesh.

use crate::check::is_watertight;
use crate::v3::{cross, dot, norm, normalize, sub, V3};
use splitter_mesh::Mesh;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConvexError {
    /// The mesh is not a closed, outward oriented surface.
    NotWatertight,
    /// A vertex lies outside one of the face planes.
    NotConvex,
}

/// Convex solid given by its bounding planes `n · x <= d` (unit normals pointing outward).
#[derive(Debug, Clone, PartialEq)]
pub struct ConvexSolid {
    planes: Vec<(V3, f64)>,
    lo: V3,
    hi: V3,
}

impl ConvexSolid {
    /// Builds the plane set of a closed convex mesh and verifies convexity (tolerance 1e-7 mm).
    pub fn from_mesh(mesh: &Mesh) -> Result<Self, ConvexError> {
        if !is_watertight(mesh) {
            return Err(ConvexError::NotWatertight);
        }
        let mut planes: Vec<(V3, f64)> = Vec::new();
        for t in 0..mesh.triangles.len() {
            let [a, b, c] = mesh.corners(t);
            let Some(n) = normalize(cross(sub(b, a), sub(c, a))) else {
                continue;
            };
            let d = dot(n, a);
            if !planes
                .iter()
                .any(|(m, e)| dot(*m, n) > 1.0 - 1e-12 && (d - e).abs() < 1e-9)
            {
                planes.push((n, d));
            }
        }
        if planes
            .iter()
            .any(|(n, d)| mesh.positions.iter().any(|p| dot(*n, *p) - d > 1e-7))
        {
            return Err(ConvexError::NotConvex);
        }
        let (lo, hi) = mesh.bounding_box().ok_or(ConvexError::NotWatertight)?;
        Ok(Self { planes, lo, hi })
    }

    pub fn planes(&self) -> &[(V3, f64)] {
        &self.planes
    }

    /// Largest plane residual `n · p - d`: negative inside, and then its magnitude is the
    /// distance to the nearest bounding plane.
    pub fn max_plane_residual(&self, p: V3) -> f64 {
        self.planes
            .iter()
            .map(|(n, d)| dot(*n, p) - d)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// Whether the triangle overlaps the solid shrunk by `eps` with positive area
    /// (touching the surface from outside does not count).
    pub fn hits_triangle(&self, tri: [V3; 3], eps: f64) -> bool {
        for (k, (lo, hi)) in self.lo.iter().zip(&self.hi).enumerate() {
            let (mn, mx) = (
                tri[0][k].min(tri[1][k]).min(tri[2][k]),
                tri[0][k].max(tri[1][k]).max(tri[2][k]),
            );
            if mn > hi - eps || mx < lo + eps {
                return false;
            }
        }
        let mut poly: Vec<V3> = tri.to_vec();
        let mut next: Vec<V3> = Vec::with_capacity(8);
        for (n, d) in &self.planes {
            next.clear();
            let m = poly.len();
            for i in 0..m {
                let (p, q) = (poly[i], poly[(i + 1) % m]);
                let (sp, sq) = (dot(*n, p) - d + eps, dot(*n, q) - d + eps);
                if sp <= 0.0 {
                    next.push(p);
                }
                if (sp < 0.0 && sq > 0.0) || (sp > 0.0 && sq < 0.0) {
                    let t = sp / (sp - sq);
                    next.push([
                        p[0] + t * (q[0] - p[0]),
                        p[1] + t * (q[1] - p[1]),
                        p[2] + t * (q[2] - p[2]),
                    ]);
                }
            }
            std::mem::swap(&mut poly, &mut next);
            if poly.len() < 3 {
                return false;
            }
        }
        let area2: f64 = (1..poly.len() - 1)
            .map(|i| norm(cross(sub(poly[i], poly[0]), sub(poly[i + 1], poly[0]))))
            .sum();
        area2 > 1e-12
    }

    /// Whether any triangle of `mesh` overlaps the solid, see [`Self::hits_triangle`].
    pub fn hits_mesh(&self, mesh: &Mesh, eps: f64) -> bool {
        (0..mesh.triangles.len()).any(|t| self.hits_triangle(mesh.corners(t), eps))
    }
}
