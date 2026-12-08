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

/// Separates sheets that still share an edge after [`separate_shells`].
///
/// [`separate_shells`] gives every corner fan its own vertex copy. Where two sheets meet
/// along a single edge and run into each other around both of its ends, each end has only
/// one fan, so no copy is made and the edge keeps four triangles. Such a surface is closed
/// and consistently oriented, only its indexing says otherwise. Here one of the two sheets
/// gets a vertex in the middle of that edge (its two triangles become four), which makes
/// every edge 2-manifold without moving a position: volume, shape and `tri_attr` stay.
/// Returns the number of edges treated.
pub fn split_double_edges(mesh: &mut Mesh) -> usize {
    use std::collections::{BTreeMap, HashSet};
    repair::ensure_attr(mesh);
    let mut done = 0;
    // A triangle is cut once per round; one with two such edges needs a second round.
    for _round in 0..8 {
        let adj = topo::adjacency(mesh);
        if adj.nonmanifold.is_empty() {
            break;
        }
        let keys: HashSet<(u32, u32)> = adj.nonmanifold.iter().map(|&(a, b, _)| (a, b)).collect();
        let mut runs: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
        for h in 0..(mesh.triangles.len() * 3) as u32 {
            let (a, b) = (topo::he_from(mesh, h), topo::he_to(mesh, h));
            let key = if a < b { (a, b) } else { (b, a) };
            if keys.contains(&key) {
                runs.entry(key).or_default().push(h);
            }
        }
        let mut touched = vec![false; mesh.triangles.len()];
        let mut changed = false;
        for hs in runs.values() {
            // The sheet of the first half-edge keeps the edge, every other pair gets a
            // midpoint of its own.
            let keep = hs[0];
            for &h in hs {
                let o = adj.opp[h as usize];
                if o == topo::NONE || o < h || h == keep || o == keep || !hs.contains(&o) {
                    continue;
                }
                let (t, t2) = ((h / 3) as usize, (o / 3) as usize);
                if t == t2 || touched[t] || touched[t2] {
                    continue;
                }
                touched[t] = true;
                touched[t2] = true;
                let pa = mesh.positions[topo::he_from(mesh, h) as usize];
                let pb = mesh.positions[topo::he_to(mesh, h) as usize];
                let mid = mesh.positions.len() as u32;
                mesh.positions
                    .push([0, 1, 2].map(|k| 0.5 * (pa[k] + pb[k])));
                for half in [h, o] {
                    let (t, i) = ((half / 3) as usize, (half % 3) as usize);
                    let tri = mesh.triangles[t];
                    let (a, b, c) = (tri[i], tri[(i + 1) % 3], tri[(i + 2) % 3]);
                    mesh.triangles[t] = [a, mid, c];
                    mesh.triangles.push([mid, b, c]);
                    mesh.tri_attr.push(mesh.tri_attr[t]);
                }
                done += 1;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    done
}
