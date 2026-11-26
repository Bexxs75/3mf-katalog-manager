//! Mesh validation: one pass that counts every common defect.
//!
//! The report describes the mesh *as given*; weld first (`weld_vertices`) if the mesh comes from
//! a triangle soup such as STL, otherwise every edge is reported as open.

use crate::math::{length, triangle_cross};
use crate::orient::plan_orientation;
use crate::topology::{Topology, NONE};
use crate::Mesh;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReportOptions {
    /// Triangles with area at or below this value (mm²) count as degenerate.
    pub degenerate_area: f64,
}

impl Default for ReportOptions {
    fn default() -> Self {
        Self {
            degenerate_area: 1e-12,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeshReport {
    pub vertices: usize,
    pub triangles: usize,
    pub edges: usize,
    /// Vertices not used by any (valid) triangle.
    pub unreferenced_vertices: usize,
    /// Vertices with NaN or infinite coordinates.
    pub non_finite_vertices: usize,
    /// Triangles with an out-of-range vertex index (ignored by all other counts).
    pub invalid_triangles: usize,
    /// `tri_attr` is neither empty nor one entry per triangle.
    pub attr_length_mismatch: bool,
    /// Edges with exactly one adjacent triangle ("open edges").
    pub boundary_edges: usize,
    /// Boundary loops (holes); a loop that could not be closed still counts.
    pub holes: usize,
    /// Edges shared by more than two triangles.
    pub non_manifold_edges: usize,
    /// Manifold edges whose two triangles disagree on orientation.
    pub inconsistent_edges: usize,
    /// Triangles that `orient_outward` would reverse (wrongly turned faces, inverted shells).
    pub flipped_triangles: usize,
    /// Contradictions met while orienting (non-orientable surfaces).
    pub orientation_conflicts: usize,
    /// Zero-area triangles (including repeated vertex indices).
    pub degenerate_triangles: usize,
    /// Triangles that use the same three vertices as an earlier triangle (any order).
    pub duplicate_triangles: usize,
    /// Edge-connected components.
    pub components: usize,
    /// Components without boundary edges.
    pub closed_components: usize,
    /// Components with boundary edges (loose sheets, stray triangles, parts with holes).
    pub open_components: usize,
    /// Vertices where the surface touches itself (more than one triangle fan).
    pub singular_vertices: usize,
    /// V - E + F over referenced vertices and valid triangles (2 per closed sphere-like shell).
    pub euler_characteristic: i64,
    /// Signed volume in mm³ (meaningful for watertight meshes).
    pub volume: f64,
    /// Surface area in mm².
    pub area: f64,
    pub bounding_box: Option<([f64; 3], [f64; 3])>,
}

impl MeshReport {
    /// Closed, edge-manifold and consistently oriented: no open, non-manifold or
    /// inconsistent edges, no invalid indices, at least one triangle.
    pub fn is_watertight(&self) -> bool {
        self.triangles > self.invalid_triangles
            && self.invalid_triangles == 0
            && self.boundary_edges == 0
            && self.non_manifold_edges == 0
            && self.inconsistent_edges == 0
    }

    /// Edge- and vertex-manifold.
    pub fn is_manifold(&self) -> bool {
        self.non_manifold_edges == 0 && self.singular_vertices == 0
    }

    /// Watertight, manifold, outward oriented, no degenerate/duplicate faces, finite.
    pub fn is_clean(&self) -> bool {
        self.is_watertight()
            && self.is_manifold()
            && self.flipped_triangles == 0
            && self.degenerate_triangles == 0
            && self.duplicate_triangles == 0
            && self.non_finite_vertices == 0
            && !self.attr_length_mismatch
    }

    /// Genus of a single closed orientable shell (`(2 - χ) / 2`), `None` otherwise.
    pub fn genus(&self) -> Option<i64> {
        if self.is_watertight() && self.components == 1 && self.singular_vertices == 0 {
            Some((2 - self.euler_characteristic) / 2)
        } else {
            None
        }
    }
}

/// Analyses `mesh` with default options.
pub fn analyze(mesh: &Mesh) -> MeshReport {
    analyze_with(mesh, &ReportOptions::default())
}

pub fn analyze_with(mesh: &Mesh, opts: &ReportOptions) -> MeshReport {
    let topo = Topology::build(mesh);
    analyze_topology(mesh, &topo, opts)
}

/// Same as [`analyze_with`] reusing an already built topology.
pub fn analyze_topology(mesh: &Mesh, topo: &Topology, opts: &ReportOptions) -> MeshReport {
    let nv = mesh.positions.len();
    let nt = mesh.triangles.len();
    let is_valid = |t: &[u32; 3]| t.iter().all(|&i| (i as usize) < nv);
    let invalid_triangles = mesh.triangles.iter().filter(|t| !is_valid(t)).count();

    let mut boundary_edges = 0;
    let mut non_manifold_edges = 0;
    let mut inconsistent_edges = 0;
    for e in 0..topo.edge_count() as u32 {
        match topo.edge_valence(e) {
            1 => boundary_edges += 1,
            2 => {
                if topo.is_inconsistent(e) {
                    inconsistent_edges += 1
                }
            }
            _ => non_manifold_edges += 1,
        }
    }
    let holes = if boundary_edges > 0 {
        topo.boundary_loops().len()
    } else {
        0
    };

    let mut degenerate = 0;
    let mut area = 0.0;
    let mut volume = 0.0;
    let mut keys: Vec<[u32; 3]> = Vec::with_capacity(nt);
    for (ti, t) in mesh.triangles.iter().enumerate() {
        if !is_valid(t) {
            continue;
        }
        let [a, b, c] = mesh.corners(ti);
        let cr = triangle_cross(a, b, c);
        let ar = 0.5 * length(cr);
        area += ar;
        volume += crate::math::dot(a, cr); // a·((b-a)×(c-a)) = a·(b×c)
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] || ar.is_nan() || ar <= opts.degenerate_area
        {
            degenerate += 1;
        }
        let mut k = *t;
        k.sort_unstable();
        keys.push(k);
    }
    keys.sort_unstable();
    let duplicate_triangles = keys.windows(2).filter(|w| w[0] == w[1]).count();

    let comps = topo.components();
    let mut comp_open = vec![false; comps.count];
    for e in 0..topo.edge_count() as u32 {
        if let [h] = topo.edge_half_edges(e) {
            let c = comps.labels[(h / 3) as usize];
            if c != NONE {
                comp_open[c as usize] = true;
            }
        }
    }
    let open_components = comp_open.iter().filter(|&&o| o).count();

    let referenced = (0..nv as u32)
        .filter(|&v| topo.is_vertex_referenced(v))
        .count();
    let singular_vertices = topo.singular_vertices().len();
    let (_, orient) = plan_orientation(mesh, topo);
    let euler = referenced as i64 - topo.edge_count() as i64 + (nt - invalid_triangles) as i64;

    MeshReport {
        vertices: nv,
        triangles: nt,
        edges: topo.edge_count(),
        unreferenced_vertices: nv - referenced,
        non_finite_vertices: mesh
            .positions
            .iter()
            .filter(|p| p.iter().any(|c| !c.is_finite()))
            .count(),
        invalid_triangles,
        attr_length_mismatch: !(mesh.tri_attr.is_empty() || mesh.tri_attr.len() == nt),
        boundary_edges,
        holes,
        non_manifold_edges,
        inconsistent_edges,
        flipped_triangles: orient.flipped,
        orientation_conflicts: orient.conflicts,
        degenerate_triangles: degenerate,
        duplicate_triangles,
        components: comps.count,
        closed_components: comps.count - open_components,
        open_components,
        singular_vertices,
        euler_characteristic: euler,
        volume: volume / 6.0,
        area,
        bounding_box: mesh.bounding_box(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::unit_cube;

    #[test]
    fn clean_cube() {
        let r = analyze(&unit_cube());
        assert!(r.is_clean(), "{r:?}");
        assert_eq!(r.euler_characteristic, 2);
        assert_eq!(r.genus(), Some(0));
        assert!((r.volume - 1.0).abs() < 1e-12 && (r.area - 6.0).abs() < 1e-12);
    }

    #[test]
    fn defects_are_counted() {
        let mut m = unit_cube();
        m.triangles.truncate(10);
        m.triangles[3].swap(0, 1);
        m.triangles.push(m.triangles[0]);
        m.triangles.push([0, 0, 1]);
        m.positions.push([9.0; 3]);
        let r = analyze(&m);
        assert!(!r.is_watertight());
        // square hole (4 edges) + the self-loop edge 0-0 of the degenerate triangle
        assert_eq!(r.boundary_edges, 5);
        assert_eq!(r.holes, 2); // flipped face at the hole must not split the loop
        assert!(r.inconsistent_edges > 0 && r.flipped_triangles >= 1);
        assert_eq!(r.duplicate_triangles, 1);
        assert_eq!(r.degenerate_triangles, 1);
        assert_eq!(r.unreferenced_vertices, 1);
        assert!(r.non_manifold_edges >= 1);
    }
}
