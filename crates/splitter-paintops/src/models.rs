//! Small generated models for tests, examples and measurements: a sphere and
//! a box with a regular surface grid, and ways to paint them with jagged
//! boundaries. (Stand-in until `splitter-testkit` provides painted reference
//! models.)

use crate::hash::{ekey, FastMap};
use crate::vec3::{add, normalize, scale, V3};
use splitter_mesh::Mesh;

/// Sphere around the origin from an icosahedron, `subdivisions` times split
/// in four (20 · 4ⁿ triangles). Closed, outward oriented.
pub fn icosphere(radius: f64, subdivisions: u32) -> Mesh {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut positions: Vec<V3> = [
        [-1.0, t, 0.0],
        [1.0, t, 0.0],
        [-1.0, -t, 0.0],
        [1.0, -t, 0.0],
        [0.0, -1.0, t],
        [0.0, 1.0, t],
        [0.0, -1.0, -t],
        [0.0, 1.0, -t],
        [t, 0.0, -1.0],
        [t, 0.0, 1.0],
        [-t, 0.0, -1.0],
        [-t, 0.0, 1.0],
    ]
    .iter()
    .map(|p| scale(normalize(*p), radius))
    .collect();
    let mut triangles: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..subdivisions {
        let mut mid: FastMap<u64, u32> = FastMap::default();
        let mut next = Vec::with_capacity(triangles.len() * 4);
        for tri in &triangles {
            let mut m = [0u32; 3];
            for k in 0..3 {
                let (a, b) = (tri[k], tri[(k + 1) % 3]);
                m[k] = *mid.entry(ekey(a, b)).or_insert_with(|| {
                    let p = scale(
                        normalize(add(positions[a as usize], positions[b as usize])),
                        radius,
                    );
                    positions.push(p);
                    (positions.len() - 1) as u32
                });
            }
            next.extend_from_slice(&[
                [tri[0], m[0], m[2]],
                [m[0], tri[1], m[1]],
                [m[2], m[1], tri[2]],
                [m[0], m[1], m[2]],
            ]);
        }
        triangles = next;
    }
    Mesh::new(positions, triangles)
}

/// Box from the origin to `size` whose faces are grids of `cells` squares
/// (two triangles each). Closed, outward oriented.
pub fn grid_box(size: [f64; 3], cells: [u32; 3]) -> Mesh {
    let n = cells.map(|c| c.max(1));
    let mut index: FastMap<u64, u32> = FastMap::default();
    let mut positions: Vec<V3> = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut vertex = |ijk: [u32; 3], positions: &mut Vec<V3>| -> u32 {
        let key = (u64::from(ijk[0]) << 42) | (u64::from(ijk[1]) << 21) | u64::from(ijk[2]);
        *index.entry(key).or_insert_with(|| {
            positions.push([0, 1, 2].map(|k| size[k] * f64::from(ijk[k]) / f64::from(n[k])));
            (positions.len() - 1) as u32
        })
    };
    // For each axis: the faces at its low and high end, spanned by the two
    // other axes in an order that gives outward normals.
    for axis in 0..3 {
        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
        for high in [false, true] {
            for i in 0..n[u] {
                for j in 0..n[v] {
                    let mut corner = |di: u32, dj: u32, positions: &mut Vec<V3>| {
                        let mut ijk = [0u32; 3];
                        ijk[axis] = if high { n[axis] } else { 0 };
                        ijk[u] = i + di;
                        ijk[v] = j + dj;
                        vertex(ijk, positions)
                    };
                    let a = corner(0, 0, &mut positions);
                    let b = corner(1, 0, &mut positions);
                    let c = corner(1, 1, &mut positions);
                    let d = corner(0, 1, &mut positions);
                    if high {
                        triangles.push([a, b, c]);
                        triangles.push([a, c, d]);
                    } else {
                        triangles.push([a, c, b]);
                        triangles.push([a, d, c]);
                    }
                }
            }
        }
    }
    Mesh::new(positions, triangles)
}

/// Gives every triangle the colour `color(centre)`.
pub fn paint_by(mesh: &mut Mesh, color: impl Fn(V3) -> u32) {
    mesh.tri_attr = (0..mesh.triangles.len())
        .map(|t| {
            let [a, b, c] = mesh.corners(t);
            color(scale(add(add(a, b), c), 1.0 / 3.0))
        })
        .collect();
}

/// Sphere in two colours (1 and 2) divided by a tilted plane through the
/// centre. The plane does not follow the triangle rows, so the boundary is a
/// zigzag along a great circle: the reference case for smoothing, whose ideal
/// result (length 2πr, half the surface per colour) is known.
pub fn jagged_sphere(radius: f64, subdivisions: u32, normal: V3) -> Mesh {
    let mut mesh = icosphere(radius, subdivisions);
    let n = normalize(normal);
    paint_by(&mut mesh, |c| {
        if c[0] * n[0] + c[1] * n[1] + c[2] * n[2] > 0.0 {
            1
        } else {
            2
        }
    });
    mesh
}

/// Sphere in three colours (1, 2, 3) like orange segments around the Z axis.
/// The three boundaries meet at both poles.
pub fn three_color_sphere(radius: f64, subdivisions: u32) -> Mesh {
    let mut mesh = icosphere(radius, subdivisions);
    paint_by(&mut mesh, |c| {
        let angle = (c[1].atan2(c[0]) + std::f64::consts::PI) / (2.0 * std::f64::consts::PI);
        1 + ((angle * 3.0) as u32).min(2)
    });
    mesh
}

/// Box whose surface is painted in two colours (1 and 2) along a slanted
/// plane, which gives staircase boundaries on the grid of every face.
pub fn staircase_box(size: [f64; 3], cells: [u32; 3]) -> Mesh {
    let mut mesh = grid_box(size, cells);
    let n = normalize([1.0, 0.45, 0.3]);
    let mid = scale(size, 0.5);
    paint_by(&mut mesh, |c| {
        if (c[0] - mid[0]) * n[0] + (c[1] - mid[1]) * n[1] + (c[2] - mid[2]) * n[2] > 0.0 {
            1
        } else {
            2
        }
    });
    mesh
}
