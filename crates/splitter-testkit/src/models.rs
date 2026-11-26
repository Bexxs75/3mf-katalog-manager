//! Clean reference models: closed, welded, outward oriented, deterministic.
//! All sizes in mm. Unless stated otherwise the model sits with its minimum corner at the origin
//! (boxes, extrusions) or is centred at the origin (sphere, torus, cylinder axis = Z).

use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use splitter_mesh::{merge, Mesh};

/// Axis-aligned cube with edge `size`, corner at the origin (12 triangles).
pub fn cube(size: f64) -> Mesh {
    cuboid([size, size, size])
}

/// Axis-aligned box `[0,sx]x[0,sy]x[0,sz]` (12 triangles).
pub fn cuboid(size: [f64; 3]) -> Mesh {
    cuboid_grid(size, 1)
}

/// Box whose six faces are each split into an `n x n` grid (`12 n²` triangles). Lots of
/// coplanar triangles; vertices lie on an exact lattice, so faces share vertices bitwise.
pub fn cuboid_grid(size: [f64; 3], n: usize) -> Mesh {
    let n = n.max(1);
    let mut verts: HashMap<[usize; 3], u32> = HashMap::new();
    let mut m = Mesh::default();
    let mut vid = |m: &mut Mesh, g: [usize; 3]| -> u32 {
        *verts.entry(g).or_insert_with(|| {
            m.positions.push([
                size[0] * (g[0] as f64 / n as f64),
                size[1] * (g[1] as f64 / n as f64),
                size[2] * (g[2] as f64 / n as f64),
            ]);
            (m.positions.len() - 1) as u32
        })
    };
    // (fixed axis, fixed value 0|n, u axis, v axis) with u x v = outward normal
    let faces: [(usize, usize, usize, usize); 6] = [
        (2, 0, 1, 0),
        (2, n, 0, 1),
        (1, 0, 0, 2),
        (1, n, 2, 0),
        (0, 0, 2, 1),
        (0, n, 1, 2),
    ];
    for (fixed, val, u, v) in faces {
        for a in 0..n {
            for b in 0..n {
                let g = |da: usize, db: usize| {
                    let mut c = [0usize; 3];
                    c[fixed] = val;
                    c[u] = a + da;
                    c[v] = b + db;
                    c
                };
                let p00 = vid(&mut m, g(0, 0));
                let p10 = vid(&mut m, g(1, 0));
                let p11 = vid(&mut m, g(1, 1));
                let p01 = vid(&mut m, g(0, 1));
                m.triangles.push([p00, p10, p11]);
                m.triangles.push([p00, p11, p01]);
            }
        }
    }
    m
}

/// Icosphere (subdivided icosahedron) of `radius` around the origin: `20 * 4^subdivisions`
/// triangles. Vertices lie exactly on the sphere.
pub fn icosphere(radius: f64, subdivisions: u32) -> Mesh {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut pos: Vec<[f64; 3]> = vec![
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
    ];
    let mut tris: Vec<[u32; 3]> = vec![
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
    let unit = |p: [f64; 3]| {
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        [p[0] / l, p[1] / l, p[2] / l]
    };
    for p in pos.iter_mut() {
        *p = unit(*p);
    }
    for _ in 0..subdivisions {
        let mut cache: HashMap<(u32, u32), u32> = HashMap::new();
        let mut next = Vec::with_capacity(tris.len() * 4);
        let mut mid = |a: u32, b: u32, pos: &mut Vec<[f64; 3]>| -> u32 {
            let key = if a < b { (a, b) } else { (b, a) };
            *cache.entry(key).or_insert_with(|| {
                let (pa, pb) = (pos[a as usize], pos[b as usize]);
                pos.push(unit([pa[0] + pb[0], pa[1] + pb[1], pa[2] + pb[2]]));
                (pos.len() - 1) as u32
            })
        };
        for [a, b, c] in tris {
            let ab = mid(a, b, &mut pos);
            let bc = mid(b, c, &mut pos);
            let ca = mid(c, a, &mut pos);
            next.extend_from_slice(&[[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        tris = next;
    }
    for p in pos.iter_mut() {
        *p = [p[0] * radius, p[1] * radius, p[2] * radius];
    }
    Mesh::new(pos, tris)
}

/// Closed cylinder around the Z axis from `z = 0` to `z = height` with `segments` sides
/// (`4 * segments` triangles).
pub fn cylinder(radius: f64, height: f64, segments: usize) -> Mesh {
    let s = segments.max(3);
    let ring: Vec<[f64; 2]> = (0..s)
        .map(|i| {
            let a = TAU * i as f64 / s as f64;
            [radius * a.cos(), radius * a.sin()]
        })
        .collect();
    let mut m = Mesh::default();
    for z in [0.0, height] {
        for p in &ring {
            m.positions.push([p[0], p[1], z]);
        }
    }
    let cb = m.positions.len() as u32;
    m.positions.push([0.0, 0.0, 0.0]);
    let ct = cb + 1;
    m.positions.push([0.0, 0.0, height]);
    let s32 = s as u32;
    for i in 0..s32 {
        let j = (i + 1) % s32;
        m.triangles.push([cb, j, i]);
        m.triangles.push([ct, s32 + i, s32 + j]);
        m.triangles.push([i, j, s32 + j]);
        m.triangles.push([i, s32 + j, s32 + i]);
    }
    m
}

/// Torus around the Z axis: `2 * n_major * n_minor` triangles.
pub fn torus(major: f64, minor: f64, n_major: usize, n_minor: usize) -> Mesh {
    let (nu, nv) = (n_major.max(3), n_minor.max(3));
    let mut m = Mesh::default();
    for i in 0..nu {
        let u = TAU * i as f64 / nu as f64;
        for j in 0..nv {
            let v = TAU * j as f64 / nv as f64;
            let r = major + minor * v.cos();
            m.positions
                .push([r * u.cos(), r * u.sin(), minor * v.sin()]);
        }
    }
    let id = |i: usize, j: usize| ((i % nu) * nv + (j % nv)) as u32;
    for i in 0..nu {
        for j in 0..nv {
            let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
            m.triangles.push([a, b, c]);
            m.triangles.push([a, c, d]);
        }
    }
    m
}

/// Square pyramid: base `[0,base]²` at `z = 0`, apex at `(base/2, base/2, height)` (6 triangles).
pub fn pyramid(base: f64, height: f64) -> Mesh {
    let p = vec![
        [0.0, 0.0, 0.0],
        [base, 0.0, 0.0],
        [base, base, 0.0],
        [0.0, base, 0.0],
        [base / 2.0, base / 2.0, height],
    ];
    let t = vec![
        [0, 2, 1],
        [0, 3, 2],
        [0, 1, 4],
        [1, 2, 4],
        [2, 3, 4],
        [3, 0, 4],
    ];
    Mesh::new(p, t)
}

/// Prism from a simple polygon (counter-clockwise in XY), from `z = 0` to `z = height`.
/// Caps are ear-clipped. Panics on fewer than 3 points or a non-simple polygon.
pub fn extrude_polygon(poly: &[[f64; 2]], height: f64) -> Mesh {
    let n = poly.len();
    assert!(n >= 3, "polygon needs at least 3 points");
    let cap = ear_clip(poly);
    let mut m = Mesh::default();
    for z in [0.0, height] {
        for p in poly {
            m.positions.push([p[0], p[1], z]);
        }
    }
    let n32 = n as u32;
    for [a, b, c] in &cap {
        m.triangles.push([*a, *c, *b]);
        m.triangles.push([n32 + a, n32 + b, n32 + c]);
    }
    for i in 0..n32 {
        let j = (i + 1) % n32;
        m.triangles.push([i, j, n32 + j]);
        m.triangles.push([i, n32 + j, n32 + i]);
    }
    m
}

fn ear_clip(poly: &[[f64; 2]]) -> Vec<[u32; 3]> {
    let cross = |o: [f64; 2], a: [f64; 2], b: [f64; 2]| {
        (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
    };
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    let mut out = Vec::new();
    while idx.len() > 3 {
        let k = idx.len();
        let ear = (0..k).find(|&i| {
            let (a, b, c) = (
                poly[idx[(i + k - 1) % k]],
                poly[idx[i]],
                poly[idx[(i + 1) % k]],
            );
            if cross(a, b, c) <= 0.0 {
                return false;
            }
            idx.iter().all(|&j| {
                let p = poly[j];
                if p == a || p == b || p == c {
                    return true;
                }
                !(cross(a, b, p) >= 0.0 && cross(b, c, p) >= 0.0 && cross(c, a, p) >= 0.0)
            })
        });
        let i = ear.expect("polygon is not simple / not counter-clockwise");
        out.push([
            idx[(i + k - 1) % k] as u32,
            idx[i] as u32,
            idx[(i + 1) % k] as u32,
        ]);
        idx.remove(i);
    }
    out.push([idx[0] as u32, idx[1] as u32, idx[2] as u32]);
    out
}

/// L-shaped prism: 30 x 30 footprint with a 10 mm wide leg, height 10 (volume 5000 mm³).
pub fn l_shape() -> Mesh {
    extrude_polygon(
        &[
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 10.0],
            [10.0, 10.0],
            [10.0, 30.0],
            [0.0, 30.0],
        ],
        10.0,
    )
}

/// T-shaped prism: bar 30 x 10, stem 10 x 20, height 10 (volume 5000 mm³).
pub fn t_shape() -> Mesh {
    extrude_polygon(
        &[
            [10.0, 0.0],
            [20.0, 0.0],
            [20.0, 20.0],
            [30.0, 20.0],
            [30.0, 30.0],
            [0.0, 30.0],
            [0.0, 20.0],
            [10.0, 20.0],
        ],
        10.0,
    )
}

/// Hollow cube: outer cube `outer`, closed inner cavity with wall thickness `wall`
/// (inner shell oriented inward). Volume `outer³ - (outer - 2 wall)³`.
pub fn hollow_cube(outer: f64, wall: f64) -> Mesh {
    let mut inner = cube(outer - 2.0 * wall);
    inner.translate([wall, wall, wall]);
    inner.flip_orientation();
    merge(&[cube(outer), inner])
}

/// Hollow sphere: two concentric icospheres, inner one inward.
pub fn hollow_sphere(r_outer: f64, r_inner: f64, subdivisions: u32) -> Mesh {
    let mut inner = icosphere(r_inner, subdivisions);
    inner.flip_orientation();
    merge(&[icosphere(r_outer, subdivisions), inner])
}

/// Two disjoint 10 mm cubes, the second shifted by 20 mm in X (two components in one file).
pub fn two_bodies() -> Mesh {
    let mut b = cube(10.0);
    b.translate([20.0, 0.0, 0.0]);
    merge(&[cube(10.0), b])
}

/// Model with many coplanar faces: a 40 x 20 x 10 block with 4 x 4 grids on every side.
pub fn coplanar_faces() -> Mesh {
    cuboid_grid([40.0, 20.0, 10.0], 4)
}

/// Exact volume of a regular-polygon cylinder as built by [`cylinder`].
pub fn cylinder_volume(radius: f64, height: f64, segments: usize) -> f64 {
    let s = segments.max(3) as f64;
    0.5 * s * radius * radius * (TAU / s).sin() * height
}

/// Analytic volume of a perfect sphere.
pub fn sphere_volume(radius: f64) -> f64 {
    4.0 / 3.0 * PI * radius.powi(3)
}

/// Analytic volume of a perfect torus.
pub fn torus_volume(major: f64, minor: f64) -> f64 {
    2.0 * PI * PI * major * minor * minor
}
