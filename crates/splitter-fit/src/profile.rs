//! Cross-section profile of a mesh along a direction: section area at regularly spaced
//! offsets and the exact bounding extents (in a given frame) of both halves of each cut.
//! Cost: one pass over the vertices plus one segment per (triangle, crossed sample).

use crate::geom::{cross, dot, lerp, V3};
use crate::section::tri_segment;
use splitter_mesh::Mesh;

/// Fraction of a sample step by which all sample offsets are shifted, so that regular
/// models (integer coordinates) are not cut exactly through vertices.
pub const SAMPLE_SHIFT: f64 = 0.013_7;

#[derive(Debug, Clone)]
pub struct DirProfile {
    /// Orthonormal frame; `frame[0]` is the cut normal.
    pub frame: [V3; 3],
    pub lo: f64,
    pub hi: f64,
    /// Cut offsets along `frame[0]` (strictly inside `(lo, hi)`).
    pub offsets: Vec<f64>,
    /// Section area at each offset (holes subtract), mm².
    pub area: Vec<f64>,
    /// Extents of the part below / above each cut in frame coordinates:
    /// `[[min0, max0], [min1, max1], [min2, max2]]`.
    pub below: Vec<[[f64; 2]; 3]>,
    pub above: Vec<[[f64; 2]; 3]>,
}

const EMPTY: [[f64; 2]; 3] = [[f64::INFINITY, f64::NEG_INFINITY]; 3];

fn grow(e: &mut [[f64; 2]; 3], c: [f64; 3]) {
    for k in 0..3 {
        e[k][0] = e[k][0].min(c[k]);
        e[k][1] = e[k][1].max(c[k]);
    }
}
fn merge(a: &[[f64; 2]; 3], b: &[[f64; 2]; 3]) -> [[f64; 2]; 3] {
    let mut r = *a;
    for k in 0..3 {
        r[k][0] = r[k][0].min(b[k][0]);
        r[k][1] = r[k][1].max(b[k][1]);
    }
    r
}

/// Profile with `n` intervals (`n - 1` cut offsets).
pub fn profile(mesh: &Mesh, frame: [V3; 3], n: usize) -> DirProfile {
    let n = n.max(2);
    let coords: Vec<[f64; 3]> = mesh
        .positions
        .iter()
        .map(|&p| [dot(p, frame[0]), dot(p, frame[1]), dot(p, frame[2])])
        .collect();
    let lo = coords.iter().map(|c| c[0]).fold(f64::INFINITY, f64::min);
    let hi = coords
        .iter()
        .map(|c| c[0])
        .fold(f64::NEG_INFINITY, f64::max);
    let step = (hi - lo) / n as f64;
    let offsets: Vec<f64> = (1..n)
        .map(|i| lo + (i as f64 + SAMPLE_SHIFT) * step)
        .collect();
    let m = offsets.len();
    // Bucket k(v): first sample index (0-based into offsets) with offset >= c0; m = none.
    let bucket = |c0: f64| -> usize {
        if step <= 0.0 {
            return m;
        }
        let mut k = (((c0 - lo) / step) - SAMPLE_SHIFT - 1.0).ceil().max(0.0) as usize;
        k = k.min(m);
        while k > 0 && offsets[k - 1] >= c0 {
            k -= 1;
        }
        while k < m && offsets[k] < c0 {
            k += 1;
        }
        k
    };
    let mut bucket_ext = vec![EMPTY; m + 1];
    for c in &coords {
        grow(&mut bucket_ext[bucket(c[0])], *c);
    }
    let mut sect_ext = vec![EMPTY; m];
    let mut area = vec![0.0; m];
    for &t in &mesh.triangles {
        let c = [
            coords[t[0] as usize][0],
            coords[t[1] as usize][0],
            coords[t[2] as usize][0],
        ];
        let mn = c[0].min(c[1]).min(c[2]);
        let mx = c[0].max(c[1]).max(c[2]);
        if mx <= mn {
            continue;
        }
        // samples with mn <= off < mx
        let i0 = bucket(mn);
        let mut i = i0;
        while i < m && offsets[i] < mx {
            let off = offsets[i];
            if let Some((q, p)) = tri_segment(t, |v| coords[v as usize][0] > off) {
                let pt = |(a, b): (u32, u32)| {
                    let (ca, cb) = (coords[a as usize], coords[b as usize]);
                    let s = (off - ca[0]) / (cb[0] - ca[0]);
                    lerp(ca, cb, s)
                };
                let (a, b) = (pt(q), pt(p));
                grow(&mut sect_ext[i], a);
                grow(&mut sect_ext[i], b);
                // In frame coordinates the normal is e0; area about e0 of (a, b) relative to
                // the plane origin (off, 0, 0).
                let a0 = [0.0, a[1], a[2]];
                let b0 = [0.0, b[1], b[2]];
                area[i] += 0.5 * cross(a0, b0)[0];
            }
            i += 1;
        }
    }
    let mut below = vec![EMPTY; m];
    let mut acc = EMPTY;
    for i in 0..m {
        acc = merge(&acc, &bucket_ext[i]);
        below[i] = merge(&acc, &sect_ext[i]);
        below[i][0] = [lo, offsets[i]];
    }
    let mut above = vec![EMPTY; m];
    let mut acc = bucket_ext[m];
    for i in (0..m).rev() {
        above[i] = merge(&acc, &sect_ext[i]);
        above[i][0] = [offsets[i], hi];
        acc = merge(&acc, &bucket_ext[i]);
    }
    DirProfile {
        frame,
        lo,
        hi,
        offsets,
        area,
        below,
        above,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testmodels::{cuboid, revolve, transformed, Z_TO_X};

    #[test]
    fn box_profile() {
        let m = cuboid([0.0; 3], [10.0, 2.0, 3.0]);
        let p = profile(&m, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], 10);
        assert_eq!(p.offsets.len(), 9);
        for (i, a) in p.area.iter().enumerate() {
            assert!((a - 6.0).abs() < 1e-9, "sample {i}: {a}");
            assert_eq!(p.below[i][1], [0.0, 2.0]);
            assert_eq!(p.above[i][2], [0.0, 3.0]);
            assert!((p.below[i][0][1] - p.offsets[i]).abs() < 1e-12);
        }
    }

    #[test]
    fn cone_profile_and_half_extents() {
        // Cone-ish solid along X: radius 1 at x=0 growing to 11 at x=100.
        let prof: Vec<(f64, f64)> = (0..=20)
            .map(|i| (i as f64 * 5.0, 1.0 + i as f64 * 0.5))
            .collect();
        let m = transformed(&revolve(&prof, 256), &Z_TO_X, [0.0; 3]);
        let p = profile(&m, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], 50);
        for (i, &x) in p.offsets.iter().enumerate() {
            let r = 1.0 + x * 0.1;
            let expect = std::f64::consts::PI * r * r;
            assert!(
                (p.area[i] - expect).abs() / expect < 2e-3,
                "x={x}: {} vs {expect}",
                p.area[i]
            );
            // lower half's radial extent equals the radius at the cut
            assert!(
                (p.below[i][1][1] - r).abs() < 0.02,
                "x={x}: {:?}",
                p.below[i][1]
            );
            assert!((p.above[i][1][1] - 11.0).abs() < 1e-9);
        }
    }
}
