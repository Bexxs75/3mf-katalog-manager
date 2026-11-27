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
