//! Rebuild with voxels for meshes that cannot be repaired locally.
//!
//! 1. Unsigned distance to the input triangles on a regular grid, only in a narrow band
//!    around the surface (BVH nearest-point queries, parallel per 8³ block).
//! 2. Nodes closer than `τ ≈ h/2 (+ close_gaps)` block a 6-connected flood fill from the
//!    grid border; everything the fill reaches is outside. This seals holes narrower than
//!    about one voxel (or `close_gaps`) and ignores inner junk, flipped faces and
//!    self-intersections.
//! 3. The iso-surface `distance = τ` on the outside is extracted with marching
//!    tetrahedra (6-tetrahedra Kuhn split, same in every cube), which yields a closed,
//!    consistently oriented 2-manifold.
//! 4. Optionally every vertex is projected back onto the nearest input surface point
//!    (removes the τ offset; projections that would flip a triangle are undone) and the
//!    triangle attributes are taken from the nearest input triangle.
//!
//! Memory is bounded by `max_memory_mb`; the voxel size is coarsened if needed.

use crate::bvh::Bvh;
use crate::geom::*;
use rayon::prelude::*;
use splitter_mesh::Mesh;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct VoxelOptions {
    /// Voxel edge length (mm). If `None`, `resolution` cells are used along the longest side.
    pub voxel_size: Option<f64>,
    pub resolution: usize,
    /// Upper bound for the grid buffers (MiB); the voxel size is increased to stay below.
    pub max_memory_mb: usize,
    /// Additional gap width (mm) that the flood fill treats as closed.
    pub close_gaps: f64,
    /// Move vertices back onto the input surface (recommended).
    pub project_to_surface: bool,
}

impl Default for VoxelOptions {
    fn default() -> Self {
        VoxelOptions {
            voxel_size: None,
            resolution: 160,
            max_memory_mb: 2048,
            close_gaps: 0.0,
            project_to_surface: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct VoxelReport {
    pub voxel_size: f64,
    pub grid: [usize; 3],
    /// Grid buffer size actually used (MiB).
    pub memory_mb: f64,
    /// True if the voxel size had to be increased to respect `max_memory_mb`.
    pub coarsened: bool,
    pub triangles: usize,
    pub volume_before: f64,
    pub volume_after: f64,
    /// Vertices whose projection was shortened or undone to avoid flipped/collapsed triangles.
    pub projections_reverted: usize,
}

#[derive(Debug, Clone)]
pub struct VoxelResult {
    pub mesh: Mesh,
    pub report: VoxelReport,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoxelError {
    EmptyMesh,
    InvalidOptions(&'static str),
    /// The model would leave fewer than 4 cells along an axis at the memory limit.
    MemoryLimit,
}

impl std::fmt::Display for VoxelError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            VoxelError::EmptyMesh => write!(f, "mesh is empty"),
            VoxelError::InvalidOptions(s) => write!(f, "invalid options: {s}"),
            VoxelError::MemoryLimit => write!(f, "memory limit too small for this model"),
        }
    }
}
impl std::error::Error for VoxelError {}

/// Bytes per grid node: distance (f32) + state (u8) + flood-fill queue (u32).
const BYTES_PER_NODE: f64 = 9.0;
const BLOCK: usize = 8;

// Kuhn split of the unit cube: corner bit 0 = x, 1 = y, 2 = z.
const TETS: [[usize; 4]; 6] = [
    [0, 1, 3, 7],
    [0, 1, 5, 7],
    [0, 2, 3, 7],
    [0, 2, 6, 7],
    [0, 4, 5, 7],
    [0, 4, 6, 7],
];

pub fn voxel_remesh(mesh: &Mesh, opt: &VoxelOptions) -> Result<VoxelResult, VoxelError> {
    let (lo, hi) = mesh.bounding_box().ok_or(VoxelError::EmptyMesh)?;
    if mesh.triangles.is_empty() {
        return Err(VoxelError::EmptyMesh);
    }
    let ext = sub(hi, lo);
    let longest = ext[0].max(ext[1]).max(ext[2]);
    if longest <= 0.0 || !longest.is_finite() {
        return Err(VoxelError::InvalidOptions("degenerate bounding box"));
    }
    let mut h = match opt.voxel_size {
        Some(s) if s > 0.0 => s,
        Some(_) => return Err(VoxelError::InvalidOptions("voxel_size must be > 0")),
        None => longest / opt.resolution.max(4) as f64,
    };
    if opt.close_gaps < 0.0 {
        return Err(VoxelError::InvalidOptions("close_gaps must be >= 0"));
    }
    let budget = opt.max_memory_mb as f64 * 1024.0 * 1024.0;
    let mut coarsened = false;
    let dims = |h: f64| -> [usize; 3] {
        let pad = 2.0 * h + opt.close_gaps;
        [0, 1, 2].map(|k| ((ext[k] + 2.0 * pad) / h).ceil() as usize + 1)
    };
    loop {
        let d = dims(h);
        let nodes = d[0] as f64 * d[1] as f64 * d[2] as f64;
        if nodes * BYTES_PER_NODE <= budget && nodes < u32::MAX as f64 {
            break;
        }
        coarsened = true;
        h *= (nodes * BYTES_PER_NODE / budget).cbrt().max(1.0) * 1.02;
    }
    let [nx, ny, nz] = dims(h);
    if nx.min(ny).min(nz) < 4 || longest / h < 4.0 {
        return Err(VoxelError::MemoryLimit);
    }
    let pad = 2.0 * h + opt.close_gaps;
    let origin = sub(lo, [pad; 3]);
    let nnodes = nx * ny * nz;
    let idx = |x: usize, y: usize, z: usize| (z * ny + y) * nx + x;
    let node_pos =
        |x: usize, y: usize, z: usize| add(origin, [x as f64 * h, y as f64 * h, z as f64 * h]);

    let tau = 0.505 * h + opt.close_gaps;
    let band = tau + 0.5 * h;
    let bvh = Bvh::from_mesh(mesh);

    // 1. Narrow-band distances.
    let mut dist = vec![f32::INFINITY; nnodes];
    let (bx, by, bz) = (nx.div_ceil(BLOCK), ny.div_ceil(BLOCK), nz.div_ceil(BLOCK));
    let block_r = (BLOCK as f64) * h * 3f64.sqrt() / 2.0;
    let results: Vec<Vec<(u32, f32)>> = (0..bx * by * bz)
        .into_par_iter()
        .map(|b| {
            let (ix, iy, iz) = (b % bx, (b / bx) % by, b / (bx * by));
            let (x0, y0, z0) = (ix * BLOCK, iy * BLOCK, iz * BLOCK);
            let c = node_pos(x0, y0, z0);
            let c = add(c, [BLOCK as f64 * h / 2.0; 3]);
            let mut out = Vec::new();
            if bvh.nearest(c, (block_r + band).powi(2)).is_none() {
                return out;
            }
            for z in z0..(z0 + BLOCK).min(nz) {
                for y in y0..(y0 + BLOCK).min(ny) {
                    for x in x0..(x0 + BLOCK).min(nx) {
                        if let Some((d2, _, _)) = bvh.nearest(node_pos(x, y, z), band * band) {
                            out.push((idx(x, y, z) as u32, d2.sqrt() as f32));
                        }
                    }
                }
            }
            out
        })
        .collect();
    for r in results {
        for (i, d) in r {
            dist[i as usize] = d;
        }
    }

    // 2. Flood fill from the border (state: 0 unknown, 1 outside).
    let tau32 = tau as f32;
    let mut outside = vec![0u8; nnodes];
    let mut queue: Vec<u32> = Vec::new();
    for z in 0..nz {
        for y in 0..ny {
            for x in 0..nx {
                if x == 0 || y == 0 || z == 0 || x == nx - 1 || y == ny - 1 || z == nz - 1 {
                    let i = idx(x, y, z);
                    if dist[i] > tau32 {
                        outside[i] = 1;
                        queue.push(i as u32);
                    }
                }
            }
        }
    }
    let mut head = 0;
    while head < queue.len() {
        let i = queue[head] as usize;
        head += 1;
        let (x, y, z) = (i % nx, (i / nx) % ny, i / (nx * ny));
        let mut visit = |j: usize| {
            if outside[j] == 0 && dist[j] > tau32 {
                outside[j] = 1;
                queue.push(j as u32);
            }
        };
        if x > 0 {
            visit(i - 1);
        }
        if x + 1 < nx {
            visit(i + 1);
        }
        if y > 0 {
            visit(i - nx);
        }
        if y + 1 < ny {
            visit(i + nx);
        }
        if z > 0 {
            visit(i - nx * ny);
        }
        if z + 1 < nz {
            visit(i + nx * ny);
        }
    }
    drop(queue);

    // 3. Morphological closing: the outside region reached by the fill is grown back by
    //    τ (exact Euclidean distance transform over the grid). Walls return to their
    //    original place, gaps narrower than about 2τ stay closed.
    let mut edt = dist;
    for (e, o) in edt.iter_mut().zip(outside.iter()) {
        *e = if *o == 1 { 0.0 } else { f32::INFINITY };
    }
    drop(outside);
    distance_transform(&mut edt, nx, ny, nz);
    let h32 = h as f32;
    // f > 0 outside, < 0 inside; never exactly 0.
    let field = |i: usize| -> f64 {
        let d = (edt[i].sqrt() * h32) as f64;
        let f = tau - d.min(tau + 2.0 * h);
        if f == 0.0 {
            -1e-9 * h
        } else {
            f
        }
    };

    // 4. Marching tetrahedra, per z-slab in parallel, merged deterministically.
    let corner = |x: usize, y: usize, z: usize, c: usize| {
        idx(x + (c & 1), y + ((c >> 1) & 1), z + ((c >> 2) & 1))
    };
    let slabs: Vec<Vec<[u64; 3]>> = (0..nz - 1)
        .into_par_iter()
        .map(|z| {
            let mut tris = Vec::new();
            for y in 0..ny - 1 {
                for x in 0..nx - 1 {
                    let ids: [usize; 8] = std::array::from_fn(|c| corner(x, y, z, c));
                    let f: [f64; 8] = ids.map(field);
                    if f.iter().all(|&v| v > 0.0) || f.iter().all(|&v| v < 0.0) {
                        continue;
                    }
                    // Orientation is fixed geometrically when the vertices are created.
                    for tet in &TETS {
                        let ins: Vec<usize> = tet.iter().copied().filter(|&c| f[c] < 0.0).collect();
                        let outs: Vec<usize> =
                            tet.iter().copied().filter(|&c| f[c] >= 0.0).collect();
                        let key = |a: usize, b: usize| -> u64 {
                            let (p, q) = (ids[a] as u64, ids[b] as u64);
                            (p.min(q) << 32) | p.max(q)
                        };
                        match ins.len() {
                            1 | 3 => {
                                let (lone, others) = if ins.len() == 1 {
                                    (ins[0], &outs)
                                } else {
                                    (outs[0], &ins)
                                };
                                tris.push([
                                    key(lone, others[0]),
                                    key(lone, others[1]),
                                    key(lone, others[2]),
                                ]);
                            }
                            2 => {
                                let (a, b, c, d) = (ins[0], ins[1], outs[0], outs[1]);
                                let q = [key(a, c), key(a, d), key(b, d), key(b, c)];
                                tris.push([q[0], q[1], q[2]]);
                                tris.push([q[0], q[2], q[3]]);
                            }
                            _ => {}
                        }
                    }
                }
            }
            tris
        })
        .collect();

    let mut vmap: HashMap<u64, u32> = HashMap::new();
    let mut positions: Vec<V3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let node_xyz = |i: usize| node_pos(i % nx, (i / nx) % ny, i / (nx * ny));
    for slab in &slabs {
        for t in slab {
            let ids = t.map(|k| {
                *vmap.entry(k).or_insert_with(|| {
                    let (a, b) = ((k >> 32) as usize, (k & 0xffff_ffff) as usize);
                    let (fa, fb) = (field(a), field(b));
                    let s = (fa / (fa - fb)).clamp(1e-3, 1.0 - 1e-3);
                    positions.push(lerp(node_xyz(a), node_xyz(b), s));
                    (positions.len() - 1) as u32
                })
            });
            // Orient so the normal points from inside (f < 0) to outside: use the field
            // gradient direction across the first edge.
            let k = t[0];
            let (a, b) = ((k >> 32) as usize, (k & 0xffff_ffff) as usize);
            let (pin, pout) = if field(a) < 0.0 { (a, b) } else { (b, a) };
            let dir = sub(node_xyz(pout), node_xyz(pin));
            let n = tri_normal(
                positions[ids[0] as usize],
                positions[ids[1] as usize],
                positions[ids[2] as usize],
            );
            let ids = if dot(n, dir) < 0.0 {
                [ids[0], ids[2], ids[1]]
            } else {
                ids
            };
            triangles.push(ids);
        }
    }
    drop(slabs);
    drop(vmap);
    drop(edt);

    // 5. Projection back onto the input surface.
    let mut projections_reverted = 0;
    if opt.project_to_surface {
        let iso = positions.clone();
        let reach2 = (2.0 * h).powi(2);
        // Vertex normals of the iso-surface (area weighted).
        let mut vn = vec![[0.0f64; 3]; iso.len()];
        for t in &triangles {
            let n = tri_normal(iso[t[0] as usize], iso[t[1] as usize], iso[t[2] as usize]);
            for &v in t {
                vn[v as usize] = add(vn[v as usize], n);
            }
        }
        // Move only along the surface normal and only within 2 voxels: vertices that
        // bridge a closed gap stay where they are. 95 % of the way avoids pinching
        // vertices from both sides of a sharp edge into the same point.
        let cos_max = 35f64.to_radians().cos();
        let proj: Vec<V3> = iso
            .par_iter()
            .zip(vn.par_iter())
            .map(|(&p, &n)| match bvh.nearest(p, reach2) {
                Some((_, _, q)) if dot(normalize(sub(p, q)), normalize(n)).abs() >= cos_max => {
                    lerp(p, q, 0.95)
                }
                _ => p,
            })
            .collect();
        positions = proj.clone();
        // Vertices of flipped triangles move only part of the way (halved per round,
        // finally not at all).
        let mut factor = vec![1.0f64; positions.len()];
        for round in 0..8 {
            let bad: Vec<usize> = (0..triangles.len())
                .into_par_iter()
                .filter(|&t| {
                    let [a, b, c] = triangles[t].map(|v| v as usize);
                    let n0 = tri_normal(iso[a], iso[b], iso[c]);
                    let n1 = tri_normal(positions[a], positions[b], positions[c]);
                    dot(n0, n1) <= 0.0
                })
                .collect();
            if bad.is_empty() {
                break;
            }
            for t in bad {
                for v in triangles[t] {
                    let v = v as usize;
                    factor[v] = if round == 7 { 0.0 } else { factor[v] * 0.5 };
                    positions[v] = lerp(iso[v], proj[v], factor[v]);
                }
            }
        }
        projections_reverted = factor.iter().filter(|&&f| f < 1.0).count();
    }
    let mut out = Mesh::new(positions, triangles);

    // 6. Attributes from the nearest input triangle.
    if !mesh.tri_attr.is_empty() {
        out.tri_attr = (0..out.triangles.len())
            .into_par_iter()
            .map(|t| {
                let c = centroid(&out.corners(t));
                bvh.nearest(c, f64::INFINITY)
                    .map(|x| mesh.attr(x.1 as usize))
                    .unwrap_or(0)
            })
            .collect();
    }

    let memory_mb = nnodes as f64 * BYTES_PER_NODE / (1024.0 * 1024.0);
    let report = VoxelReport {
        voxel_size: h,
        grid: [nx, ny, nz],
        memory_mb,
        coarsened,
        triangles: out.triangles.len(),
        volume_before: mesh.signed_volume(),
        volume_after: out.signed_volume(),
        projections_reverted,
    };
    Ok(VoxelResult { mesh: out, report })
}

/// Exact squared Euclidean distance transform (grid units) in place
/// (Felzenszwalb & Huttenlocher), separable passes along x, y and z.
fn distance_transform(g: &mut [f32], nx: usize, ny: usize, nz: usize) {
    fn line(f: &[f32], out: &mut [f32], v: &mut Vec<usize>, z: &mut Vec<f32>) {
        let n = f.len();
        v.clear();
        z.clear();
        let mut k = 0usize;
        for q in 0..n {
            if !f[q].is_finite() {
                continue;
            }
            if v.is_empty() {
                v.push(q);
                z.push(f32::NEG_INFINITY);
                z.push(f32::INFINITY);
                k = 0;
                continue;
            }
            loop {
                let p = v[k];
                let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32))
                    / (2.0 * (q as f32 - p as f32));
                if s <= z[k] && k > 0 {
                    v.pop();
                    z.pop();
                    k -= 1;
                    continue;
                }
                if s <= z[k] {
                    // k == 0: replace the only parabola
                    v[0] = q;
                    z[1] = f32::INFINITY;
                    break;
                }
                k += 1;
                v.push(q);
                z[k] = s;
                z.push(f32::INFINITY);
                break;
            }
        }
        if v.is_empty() {
            out.iter_mut().for_each(|o| *o = f32::INFINITY);
            return;
        }
        let mut k = 0;
        for (q, o) in out.iter_mut().enumerate() {
            while z[k + 1] < q as f32 {
                k += 1;
            }
            let d = q as f32 - v[k] as f32;
            *o = d * d + f[v[k]];
        }
    }
    // x lines are contiguous.
    g.par_chunks_mut(nx).for_each(|row| {
        let f = row.to_vec();
        let (mut v, mut z) = (Vec::new(), Vec::new());
        line(&f, row, &mut v, &mut z);
    });
    // y lines inside each z slab.
    g.par_chunks_mut(nx * ny).for_each(|slab| {
        let (mut v, mut z) = (Vec::new(), Vec::new());
        let mut f = vec![0.0f32; ny];
        let mut o = vec![0.0f32; ny];
        for x in 0..nx {
            for y in 0..ny {
                f[y] = slab[y * nx + x];
            }
            line(&f, &mut o, &mut v, &mut z);
            for y in 0..ny {
                slab[y * nx + x] = o[y];
            }
        }
    });
    // z lines: process columns in chunks, scatter sequentially.
    let cols = nx * ny;
    let chunk = 4096usize;
    for start in (0..cols).step_by(chunk) {
        let end = (start + chunk).min(cols);
        let gr: &[f32] = g;
        let res: Vec<Vec<f32>> = (start..end)
            .into_par_iter()
            .map(|c| {
                let f: Vec<f32> = (0..nz).map(|zz| gr[zz * cols + c]).collect();
                let mut o = vec![0.0f32; nz];
                let (mut v, mut z) = (Vec::new(), Vec::new());
                line(&f, &mut o, &mut v, &mut z);
                o
            })
            .collect();
        for (i, col) in res.into_iter().enumerate() {
            for (zz, val) in col.into_iter().enumerate() {
                g[zz * cols + start + i] = val;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edt_matches_brute_force() {
        let (nx, ny, nz) = (7, 5, 6);
        let mut g = vec![f32::INFINITY; nx * ny * nz];
        let seeds = [(1usize, 1usize, 1usize), (5, 3, 4), (0, 4, 5)];
        for &(x, y, z) in &seeds {
            g[(z * ny + y) * nx + x] = 0.0;
        }
        distance_transform(&mut g, nx, ny, nz);
        for z in 0..nz {
            for y in 0..ny {
                for x in 0..nx {
                    let b = seeds
                        .iter()
                        .map(|&(a, b, c)| {
                            let d = [
                                x as f32 - a as f32,
                                y as f32 - b as f32,
                                z as f32 - c as f32,
                            ];
                            d[0] * d[0] + d[1] * d[1] + d[2] * d[2]
                        })
                        .fold(f32::INFINITY, f32::min);
                    assert_eq!(g[(z * ny + y) * nx + x], b, "{x} {y} {z}");
                }
            }
        }
    }
}
