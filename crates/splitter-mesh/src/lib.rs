//! Core triangle-mesh type shared by all splitter crates, plus topology, validation, repair
//! helpers (weld, orientation), mass properties, transformations and STL/OBJ I/O.
//!
//! Pure Rust, no dependencies, no `unsafe`. Everything is deterministic: the same input always
//! gives bit-identical output.

#![forbid(unsafe_code)]

mod hash;
pub mod io;
pub mod mass;
pub mod math;
pub mod orient;
pub mod split;
pub mod topology;
pub mod validate;
pub mod weld;

pub use mass::{mass_properties, MassProperties};
pub use math::{Mat4, Vec3};
pub use orient::{contains_point, orient_outward, winding_number, OrientResult};
pub use split::{merge, split_by_attr, split_components, submesh};
pub use topology::{BoundaryLoop, Components, EdgeKind, Topology};
pub use validate::{analyze, analyze_with, MeshReport, ReportOptions};
pub use weld::{weld, weld_vertices, WeldOptions, WeldResult};

/// Indexed triangle mesh. Units are millimetres, right-handed, Z up.
/// Triangles are counter-clockwise seen from outside (outward normals).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Per-triangle attribute (colour/filament index, 0 = default). Empty, or exactly `triangles.len()` long.
    pub tri_attr: Vec<u32>,
}

impl Mesh {
    pub fn new(positions: Vec<[f64; 3]>, triangles: Vec<[u32; 3]>) -> Self {
        Self {
            positions,
            triangles,
            tri_attr: Vec::new(),
        }
    }

    pub fn attr(&self, tri: usize) -> u32 {
        self.tri_attr.get(tri).copied().unwrap_or(0)
    }

    pub fn corners(&self, tri: usize) -> [[f64; 3]; 3] {
        let t = self.triangles[tri];
        [
            self.positions[t[0] as usize],
            self.positions[t[1] as usize],
            self.positions[t[2] as usize],
        ]
    }

    /// Axis-aligned bounding box `(min, max)`, or `None` for an empty mesh.
    pub fn bounding_box(&self) -> Option<([f64; 3], [f64; 3])> {
        let first = *self.positions.first()?;
        let mut lo = first;
        let mut hi = first;
        for p in &self.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Some((lo, hi))
    }

    /// Signed volume (positive for outward-oriented closed meshes) in mm³.
    pub fn signed_volume(&self) -> f64 {
        let mut v = 0.0;
        for t in 0..self.triangles.len() {
            let [a, b, c] = self.corners(t);
            v += a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
        v / 6.0
    }

    pub fn is_valid_indexing(&self) -> bool {
        let n = self.positions.len() as u32;
        (self.tri_attr.is_empty() || self.tri_attr.len() == self.triangles.len())
            && self.triangles.iter().all(|t| t.iter().all(|&i| i < n))
    }

    // ---- additions by the mesh-core crate (additive only) ----

    pub fn vertex_count(&self) -> usize {
        self.positions.len()
    }

    pub fn triangle_count(&self) -> usize {
        self.triangles.len()
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    /// `true` if `tri_attr` holds one value per triangle (and there is at least one triangle).
    pub fn has_attr(&self) -> bool {
        !self.tri_attr.is_empty() && self.tri_attr.len() == self.triangles.len()
    }

    /// Area of triangle `tri` in mm².
    pub fn triangle_area(&self, tri: usize) -> f64 {
        let [a, b, c] = self.corners(tri);
        0.5 * math::length(math::triangle_cross(a, b, c))
    }

    /// Unit normal of triangle `tri` (`[0,0,0]` for degenerate triangles).
    pub fn triangle_normal(&self, tri: usize) -> Vec3 {
        let [a, b, c] = self.corners(tri);
        math::normalize(math::triangle_cross(a, b, c))
    }

    /// Unit normals of all triangles.
    pub fn face_normals(&self) -> Vec<Vec3> {
        (0..self.triangles.len())
            .map(|t| self.triangle_normal(t))
            .collect()
    }

    /// Area-weighted unit vertex normals (`[0,0,0]` for unused vertices).
    pub fn vertex_normals(&self) -> Vec<Vec3> {
        let mut n = vec![[0.0; 3]; self.positions.len()];
        for (ti, t) in self.triangles.iter().enumerate() {
            let [a, b, c] = self.corners(ti);
            let cr = math::triangle_cross(a, b, c);
            for &v in t {
                n[v as usize] = math::add(n[v as usize], cr);
            }
        }
        n.into_iter().map(math::normalize).collect()
    }

    /// Total surface area in mm².
    pub fn surface_area(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| self.triangle_area(t))
            .sum()
    }

    /// Area-weighted centroid of the surface; `None` for an empty mesh.
    pub fn surface_centroid(&self) -> Option<Vec3> {
        if self.triangles.is_empty() {
            return None;
        }
        Some(mass::mass_properties(self).surface_centroid)
    }

    /// Centre of volume (closed meshes); see [`mass_properties`].
    pub fn centroid(&self) -> Option<Vec3> {
        if self.triangles.is_empty() {
            return None;
        }
        Some(mass::mass_properties(self).centroid)
    }

    /// Applies `m` to all positions. A mirroring transform (negative determinant) also reverses
    /// every triangle so normals stay outward.
    pub fn transform(&mut self, m: &Mat4) {
        for p in self.positions.iter_mut() {
            *p = m.transform_point(*p);
        }
        if m.linear_determinant() < 0.0 {
            self.flip_orientation();
        }
    }

    /// Transformed copy, see [`Mesh::transform`].
    pub fn transformed(&self, m: &Mat4) -> Mesh {
        let mut c = self.clone();
        c.transform(m);
        c
    }

    pub fn translate(&mut self, t: Vec3) {
        for p in self.positions.iter_mut() {
            *p = math::add(*p, t);
        }
    }

    /// Reverses the winding of every triangle (turns normals around).
    pub fn flip_orientation(&mut self) {
        for t in self.triangles.iter_mut() {
            t.swap(1, 2);
        }
    }

    /// Full validation report, see [`validate::analyze`].
    pub fn report(&self) -> MeshReport {
        validate::analyze(self)
    }

    /// Builds the edge/half-edge topology, see [`Topology`].
    pub fn topology(&self) -> Topology {
        Topology::build(self)
    }
}

#[cfg(test)]
pub(crate) mod test_util {
    use super::Mesh;

    pub(crate) fn unit_cube() -> Mesh {
        let p = vec![
            [0., 0., 0.],
            [1., 0., 0.],
            [1., 1., 0.],
            [0., 1., 0.],
            [0., 0., 1.],
            [1., 0., 1.],
            [1., 1., 1.],
            [0., 1., 1.],
        ];
        let t = vec![
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [1, 2, 6],
            [1, 6, 5],
            [2, 3, 7],
            [2, 7, 6],
            [3, 0, 4],
            [3, 4, 7],
        ];
        Mesh::new(p, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use test_util::unit_cube;

    #[test]
    fn cube_volume_and_bbox() {
        let m = unit_cube();
        assert!(m.is_valid_indexing());
        assert!((m.signed_volume() - 1.0).abs() < 1e-12);
        assert_eq!(m.bounding_box(), Some(([0., 0., 0.], [1., 1., 1.])));
    }

    #[test]
    fn mirror_keeps_outward() {
        let mut m = unit_cube();
        m.transform(&Mat4::scaling([-1.0, 1.0, 1.0]));
        assert!((m.signed_volume() - 1.0).abs() < 1e-12);
        assert!((m.surface_area() - 6.0).abs() < 1e-12);
        let n = m.vertex_normals();
        assert!(math::dot(n[0], [1.0, -1.0, -1.0]) > 0.0);
    }
}
