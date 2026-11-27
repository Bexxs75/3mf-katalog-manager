//! Painted (multi-colour) variants: `tri_attr` assigned by region. Attribute values start at 1
//! (0 = "unpainted/default").

use std::f64::consts::PI;

use splitter_mesh::Mesh;

use crate::models::{cube, icosphere, torus};

fn centroid(m: &Mesh, t: usize) -> [f64; 3] {
    let [a, b, c] = m.corners(t);
    [
        (a[0] + b[0] + c[0]) / 3.0,
        (a[1] + b[1] + c[1]) / 3.0,
        (a[2] + b[2] + c[2]) / 3.0,
    ]
}

fn paint(mut m: Mesh, f: impl Fn([f64; 3]) -> u32) -> Mesh {
    m.tri_attr = (0..m.triangles.len()).map(|t| f(centroid(&m, t))).collect();
    m
}

/// Icosphere (radius 10) whose upper half (triangle centroid `z >= 0`) has attribute 1 and lower
/// half attribute 2. The boundary follows mesh edges only approximately (staircase).
pub fn hemispheres(subdivisions: u32) -> Mesh {
    paint(icosphere(10.0, subdivisions), |c| {
        if c[2] >= 0.0 {
            1
        } else {
            2
        }
    })
}

/// Icosphere (radius 10) painted in `n` stripes along `axis` (0 = X, 1 = Y, 2 = Z):
/// attribute `1 + stripe index`, stripes of equal width over the diameter.
pub fn stripes(subdivisions: u32, n: u32, axis: usize) -> Mesh {
    let n = n.max(1);
    paint(icosphere(10.0, subdivisions), move |c| {
        let s = ((c[axis] + 10.0) / 20.0 * n as f64).floor() as i64;
        1 + s.clamp(0, n as i64 - 1) as u32
    })
}

/// Icosphere (radius 10) with a jagged colour border: attribute 1 above a zig-zag line
/// `z = amplitude * triangle_wave(teeth * phi)`, attribute 2 below.
pub fn zigzag(subdivisions: u32, teeth: u32, amplitude: f64) -> Mesh {
    paint(icosphere(10.0, subdivisions), move |c| {
        let phi = c[1].atan2(c[0]); // -pi..pi
        let x = (teeth as f64 * (phi + PI) / (2.0 * PI)).fract(); // 0..1 per tooth
        let wave = 4.0 * (x - 0.5).abs() - 1.0; // -1..1 triangle wave
        if c[2] > amplitude * wave {
            1
        } else {
            2
        }
    })
}

/// 10 mm cube with every side in its own colour (attributes 1..=6, two triangles each).
pub fn cube_faces() -> Mesh {
    let mut m = cube(10.0);
    m.tri_attr = (0..12).map(|t| 1 + t / 2).collect();
    m
}

/// Cube with only a single painted triangle (attribute 1 on triangle 0, rest 0), i.e. a tiny
/// colour island.
pub fn single_island() -> Mesh {
    let mut m = cube(10.0);
    m.tri_attr = vec![0; 12];
    m.tri_attr[0] = 1;
    m
}

/// Large mesh with exactly 1 000 000 triangles: torus (R = 50, r = 15, 1000 x 500 segments).
pub fn large_torus_1m() -> Mesh {
    torus(50.0, 15.0, 1000, 500)
}

/// Large painted mesh: [`large_torus_1m`] with the upper half (z ≥ 0) attribute 1, lower 2.
pub fn large_torus_1m_painted() -> Mesh {
    paint(large_torus_1m(), |c| if c[2] >= 0.0 { 1 } else { 2 })
}

/// Icosphere with `20 * 4^subdivisions` triangles (subdivisions 8 ≈ 1.31 million).
pub fn large_icosphere(subdivisions: u32) -> Mesh {
    icosphere(50.0, subdivisions)
}
