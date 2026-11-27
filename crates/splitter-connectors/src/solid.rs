//! Extruded test and demo solids: a prism over a face with holes.

use crate::frame::Frame;
use crate::geom2::{triangulate, Region2, TriangulateError, P2};
use splitter_mesh::Mesh;

/// Watertight prism over `region`, from height `z0` to `z1` (`z0 < z1`) along the frame normal.
/// The side walls are split into `layers` rows of quads (use more to produce large meshes).
///
/// The cap at `z1` faces `+n`, the cap at `z0` faces `-n`; both reuse the outline vertices, so
/// a cut face produced this way has exactly the vertices of `region`.
pub fn extrude_region(
    region: &Region2,
    frame: &Frame,
    z0: f64,
    z1: f64,
    layers: usize,
) -> Result<Mesh, TriangulateError> {
    let loops: Vec<&[P2]> = region.loops().collect();
    let cap = triangulate(&loops)?;
    let flat: Vec<P2> = loops.iter().flat_map(|l| l.iter().copied()).collect();
    let n = flat.len();
    let layers = layers.max(1);
    let mut positions = Vec::with_capacity(n * (layers + 1));
    for k in 0..=layers {
        let z = z0 + (z1 - z0) * k as f64 / layers as f64;
        positions.extend(flat.iter().map(|&p| frame.to_world(p, z)));
    }
    let idx = |k: usize, i: usize| (k * n + i) as u32;
    let mut triangles = Vec::with_capacity(2 * n * layers + 2 * cap.len());
    for k in 0..layers {
        let mut off = 0;
        for l in &loops {
            for i in 0..l.len() {
                let (i0, i1) = (off + i, off + (i + 1) % l.len());
                triangles.push([idx(k, i0), idx(k, i1), idx(k + 1, i1)]);
                triangles.push([idx(k, i0), idx(k + 1, i1), idx(k + 1, i0)]);
            }
            off += l.len();
        }
    }
    for t in &cap {
        triangles.push([idx(layers, t[0]), idx(layers, t[1]), idx(layers, t[2])]);
        triangles.push([idx(0, t[0]), idx(0, t[2]), idx(0, t[1])]);
    }
    Ok(Mesh::new(positions, triangles))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::is_watertight;

    #[test]
    fn prism_with_hole_is_watertight() {
        let r = Region2::new(
            vec![[0., 0.], [20., 0.], [20., 10.], [0., 10.]],
            vec![vec![[5., 4.], [7., 4.], [7., 6.], [5., 6.]]],
        )
        .unwrap();
        let f = Frame::from_normal([1., 2., 3.], [0.2, 0.3, 0.9]).unwrap();
        let m = extrude_region(&r, &f, -4.0, 0.0, 3).unwrap();
        assert!(is_watertight(&m));
        assert!((m.signed_volume() - (200.0 - 4.0) * 4.0).abs() < 1e-9);
    }
}
