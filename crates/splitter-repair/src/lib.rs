//! Mesh check, repair, simplification and voxel rebuild for the model splitter.
//!
//! All functions take a [`splitter_mesh::Mesh`] by reference and return a new mesh plus
//! a report; inputs are never modified. Per-triangle attributes (`tri_attr`, colour or
//! filament index) are preserved or transferred from neighbouring/nearest triangles.
//!
//! * [`check()`] – counts and positions of defects (holes, non-manifold, flips, …).
//! * [`repair()`] – weld, clean, orient, fill holes, drop small parts, with a step log.
//! * [`simplify()`] – quadric edge collapse to a share of triangles, borders protected.
//! * [`voxel_remesh()`] – rebuild a closed surface via a voxel grid.

#![forbid(unsafe_code)]
// Index loops over parallel per-triangle arrays read better than zipped iterators here.
#![allow(clippy::needless_range_loop)]

mod bvh;
pub mod check;
pub mod geom;
mod holes;
pub mod repair;
pub mod simplify;
mod topo;
pub mod voxel;

pub use check::{check, CheckOptions, CheckReport, Finding, HoleInfo, PartInfo};
pub use repair::{
    repair, repair_with, Assessment, HoleFill, Intersections, RepairOptions, RepairResult,
    RepairStep, UnionKernel,
};
pub use simplify::{deviation, simplify, SimplifyOptions, SimplifyReport, SimplifyResult};
pub use splitter_mesh::Mesh;
pub use voxel::{voxel_remesh, VoxelError, VoxelOptions, VoxelReport, VoxelResult};

/// What [`separate_shells`] changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShellReport {
    /// Back-to-back face pairs dropped (zero-volume inner walls), counted in faces.
    pub duplicate_faces: usize,
    /// Edges used by more than two triangles before the separation.
    pub nonmanifold_edges: usize,
    /// Vertex copies added to separate the sheets.
    pub vertices_added: usize,
}

/// Makes a closed but self-touching surface 2-manifold without moving anything: drops
/// back-to-back face pairs (they enclose no volume) and gives every corner fan at a
/// non-manifold edge or vertex its own copy of the shared vertex, so shells that touch
/// along an edge or in a point become separate shells. Positions stay as they are and
/// `tri_attr` follows its triangle, so per-triangle data such as paint keeps matching.
pub fn separate_shells(mesh: &mut Mesh) -> ShellReport {
    repair::ensure_attr(mesh);
    // Repeats with the same orientation stay: removing one copy can open a shell that used
    // both, while separating them below keeps every copy closed.
    let duplicate_faces = repair::remove_duplicate_faces(mesh, false);
    let adj = topo::adjacency(mesh);
    let nonmanifold_edges = adj.nonmanifold.len();
    let vertices_added = topo::split_fans(mesh, &adj.opp);
    ShellReport {
        duplicate_faces,
        nonmanifold_edges,
        vertices_added,
    }
}
