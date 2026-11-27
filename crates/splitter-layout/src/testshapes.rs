//! Small closed reference shapes for tests, examples and benchmarks.
//! (Will be replaced by `splitter-testkit` once that crate exists.)

use crate::geom2d::{polygon_area, triangulate, P2};
use splitter_mesh::Mesh;

/// Axis-aligned box from `min` with edge lengths `size`, outward oriented.
pub fn cuboid(min: [f64; 3], size: [f64; 3]) -> Mesh {
    let [x0, y0, z0] = min;
    let [x1, y1, z1] = [x0 + size[0], y0 + size[1], z0 + size[2]];
    let p = vec![
        [x0, y0, z0],
        [x1, y0, z0],
        [x1, y1, z0],
        [x0, y1, z0],
        [x0, y0, z1],
        [x1, y0, z1],
        [x1, y1, z1],
        [x0, y1, z1],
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

/// Vertical prism over a simple polygon (any orientation), from `z0` with `height`.
pub fn prism(outline: &[P2], z0: f64, height: f64) -> Mesh {
    let mut poly: Vec<P2> = outline.to_vec();
    if polygon_area(&poly) < 0.0 {
        poly.reverse();
    }
    let n = poly.len() as u32;
    let mut positions = Vec::with_capacity(2 * poly.len());
    positions.extend(poly.iter().map(|p| [p[0], p[1], z0]));
    positions.extend(poly.iter().map(|p| [p[0], p[1], z0 + height]));
    let mut triangles = Vec::new();
    let m = poly.len();
    let convex = (0..m).all(|i| {
        let (a, b, c) = (poly[i], poly[(i + 1) % m], poly[(i + 2) % m]);
        (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) >= 0.0
    });
    // Fan for convex outlines (O(n)), ear clipping otherwise.
    let tris = if convex {
        (1..m - 1).map(|i| [0, i, i + 1]).collect()
    } else {
        triangulate(&poly)
    };
    for t in tris {
        let [a, b, c] = t.map(|i| i as u32);
        triangles.push([a, c, b]); // bottom faces down
        triangles.push([a + n, b + n, c + n]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        triangles.push([i, j, j + n]);
        triangles.push([i, j + n, i + n]);
    }
    Mesh::new(positions, triangles)
}

/// L-shaped prism: `w` x `d` outer size, arm thickness `arm`.
pub fn l_prism(w: f64, d: f64, arm: f64, height: f64) -> Mesh {
    prism(
        &[
            [0.0, 0.0],
            [w, 0.0],
            [w, arm],
            [arm, arm],
            [arm, d],
            [0.0, d],
        ],
        0.0,
        height,
    )
}

/// Cylinder approximation with `segments` sides, axis along Z, base centred at the origin.
pub fn cylinder(radius: f64, height: f64, segments: usize) -> Mesh {
    let outline: Vec<P2> = (0..segments.max(3))
        .map(|i| {
            let a = i as f64 / segments.max(3) as f64 * std::f64::consts::TAU;
            [radius * a.cos(), radius * a.sin()]
        })
        .collect();
    prism(&outline, 0.0, height)
}

/// Square pyramid with apex up (base `base` x `base`, height `h`); flat base is the only stable face.
pub fn pyramid(base: f64, h: f64) -> Mesh {
    let b = base;
    let p = vec![
        [0.0, 0.0, 0.0],
        [b, 0.0, 0.0],
        [b, b, 0.0],
        [0.0, b, 0.0],
        [b / 2.0, b / 2.0, h],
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes() {
        assert!((cuboid([1.0; 3], [2.0, 3.0, 4.0]).signed_volume() - 24.0).abs() < 1e-9);
        assert!((l_prism(10.0, 10.0, 2.0, 5.0).signed_volume() - (36.0 * 5.0)).abs() < 1e-9);
        assert!((pyramid(3.0, 4.0).signed_volume() - 12.0).abs() < 1e-9);
        assert!(cylinder(5.0, 2.0, 64).signed_volume() > 0.0);
    }
}
