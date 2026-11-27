//! Deliberately defective meshes ("kaputte Netze") for validation and repair tests.
//! Each function documents which `MeshReport` counters it is expected to trigger.

use splitter_mesh::{merge, Mesh};

use crate::models::{cube, cuboid_grid};

/// 10 mm cube with one side (2 triangles, x = 10) removed: one square hole,
/// 4 boundary edges, one open component.
pub fn with_hole() -> Mesh {
    let mut m = cube(10.0);
    m.triangles.truncate(10);
    m
}

/// 10 mm box with `n` holes (`n` ≤ 4): a 4 x 4 grid box with `n` grid squares removed from the
/// top face; the squares do not touch each other, so there are `n` independent holes.
pub fn with_holes(n: usize) -> Mesh {
    let mut m = cuboid_grid([10.0, 10.0, 10.0], 4);
    // top face is the second face block: triangles 32..64, square (a,b) -> 2 triangles
    let squares = [(0, 0), (0, 2), (2, 0), (2, 2)];
    let mut remove: Vec<usize> = squares
        .iter()
        .take(n.min(squares.len()))
        .flat_map(|&(a, b)| {
            let base = 32 + 2 * (a * 4 + b);
            [base, base + 1]
        })
        .collect();
    remove.sort_unstable();
    for t in remove.into_iter().rev() {
        m.triangles.remove(t);
    }
    m
}

/// 10 mm cube with two triangles reversed (indices 0 and 7):
/// `inconsistent_edges > 0`, `flipped_triangles == 2`.
pub fn with_flipped_faces() -> Mesh {
    let mut m = cube(10.0);
    m.triangles[0].swap(1, 2);
    m.triangles[7].swap(1, 2);
    m
}

/// Completely inverted 10 mm cube (all normals inward): `flipped_triangles == 12`, volume < 0.
pub fn inverted_cube() -> Mesh {
    let mut m = cube(10.0);
    m.flip_orientation();
    m
}

/// Two 10 mm cubes sharing exactly one edge (the second offset by (10, 10, 0)), welded:
/// 1 non-manifold edge with four triangles, its two end vertices are singular.
pub fn non_manifold_edge() -> Mesh {
    let mut b = cube(10.0);
    b.translate([10.0, 10.0, 0.0]);
    splitter_mesh::weld_vertices(&merge(&[cube(10.0), b]), 0.0)
}

/// 10 mm cube with an extra "fin" triangle hanging on one edge: that edge has three triangles
/// (non-manifold), the fin adds two boundary edges.
pub fn with_fin() -> Mesh {
    let mut m = cube(10.0);
    let (a, b) = (vertex_at(&m, [0.0; 3]), vertex_at(&m, [10.0, 0.0, 0.0]));
    let v = m.positions.len() as u32;
    m.positions.push([5.0, -5.0, 0.0]);
    m.triangles.push([a, b, v]);
    m
}

/// 10 mm cube plus degenerate triangles: one with a repeated index and one collinear sliver
/// along an edge (extra vertex on the edge midpoint). `degenerate_triangles == 2`.
pub fn with_degenerate() -> Mesh {
    let mut m = cube(10.0);
    let (a, b) = (vertex_at(&m, [0.0; 3]), vertex_at(&m, [10.0, 0.0, 0.0]));
    let v = m.positions.len() as u32;
    m.positions.push([5.0, 0.0, 0.0]); // midpoint of edge a-b
    m.triangles.push([a, a, b]);
    m.triangles.push([a, v, b]);
    m
}

/// 10 mm cube with its first triangle duplicated twice (one same winding, one reversed):
/// `duplicate_triangles == 2`.
pub fn with_duplicates() -> Mesh {
    let mut m = cube(10.0);
    let t = m.triangles[0];
    m.triangles.push(t);
    m.triangles.push([t[0], t[2], t[1]]);
    m
}

/// 10 mm cube + small closed tetrahedron far away + one stray triangle + an unused vertex:
/// 3 components (2 closed, 1 open), 1 unreferenced vertex.
pub fn with_loose_parts() -> Mesh {
    let mut tet = Mesh::new(
        vec![
            [50.0, 0.0, 0.0],
            [51.0, 0.0, 0.0],
            [50.0, 1.0, 0.0],
            [50.0, 0.0, 1.0],
        ],
        vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
    );
    let stray = Mesh::new(
        vec![[-20.0, 0.0, 0.0], [-19.0, 0.0, 0.0], [-20.0, 1.0, 0.0]],
        vec![[0, 1, 2]],
    );
    tet.positions.push([99.0, 99.0, 99.0]);
    merge(&[cube(10.0), tet, stray])
}

/// Two 10 mm cubes touching at exactly one corner (10,10,10), welded: one singular vertex,
/// edge-manifold, 2 edge-components but 1 vertex-component.
pub fn touching_vertex() -> Mesh {
    let mut b = cube(10.0);
    b.translate([10.0, 10.0, 10.0]);
    splitter_mesh::weld_vertices(&merge(&[cube(10.0), b]), 0.0)
}

/// Index of the vertex at exactly `p`. Panics if there is none.
pub fn vertex_at(mesh: &Mesh, p: [f64; 3]) -> u32 {
    mesh.positions
        .iter()
        .position(|q| *q == p)
        .expect("no vertex at the given position") as u32
}

/// Unwelded copy: every triangle gets its own three vertices (like a raw STL).
pub fn triangle_soup(mesh: &Mesh) -> Mesh {
    let mut out = Mesh::default();
    for t in 0..mesh.triangles.len() {
        let c = mesh.corners(t);
        let b = out.positions.len() as u32;
        out.positions.extend_from_slice(&c);
        out.triangles.push([b, b + 1, b + 2]);
    }
    out.tri_attr = mesh.tri_attr.clone();
    out
}

/// Unwelded copy with every corner moved by a deterministic pseudo-random offset of at most
/// `max_offset` per axis (so at most `max_offset * sqrt(3)` in distance).
pub fn jittered_soup(mesh: &Mesh, max_offset: f64, seed: u64) -> Mesh {
    let mut s = triangle_soup(mesh);
    let mut rng = SplitMix64(seed);
    for p in s.positions.iter_mut() {
        for c in p.iter_mut() {
            *c += max_offset * (2.0 * rng.next_f64() - 1.0);
        }
    }
    s
}

/// Small deterministic PRNG (SplitMix64) used by the generators.
#[derive(Debug, Clone)]
pub struct SplitMix64(pub u64);

impl SplitMix64 {
    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in `[0, 1)`.
    pub fn next_f64(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }
}
