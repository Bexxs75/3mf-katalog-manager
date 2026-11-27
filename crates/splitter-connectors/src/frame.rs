//! Local coordinate frame of a cut face.

use crate::geom2::P2;
use crate::v3::{add, cross, dot, normalize, scale, sub, V3};

/// Right-handed orthonormal frame of a cut face: `u` and `v` span the cut plane, `n = u × v`.
///
/// Convention used by this crate: `n` is the outward normal of the cut face of the **peg part**
/// (part A). It therefore points into the **socket part** (part B); pegs grow along `+n`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub origin: V3,
    pub u: V3,
    pub v: V3,
    pub n: V3,
}

impl Frame {
    /// Frame with the given origin and normal; `u` is chosen deterministically.
    /// Returns `None` for a zero or non-finite normal.
    pub fn from_normal(origin: V3, normal: V3) -> Option<Self> {
        let n = normalize(normal)?;
        // Helper axis: the world axis least aligned with the normal.
        let mut k = 0;
        for i in 1..3 {
            if n[i].abs() < n[k].abs() {
                k = i;
            }
        }
        let mut helper = [0.0; 3];
        helper[k] = 1.0;
        let u = normalize(cross(helper, n))?;
        Some(Self {
            origin,
            u,
            v: cross(n, u),
            n,
        })
    }

    /// World XY plane at height `z`, normal +Z.
    pub fn xy(z: f64) -> Self {
        Self {
            origin: [0.0, 0.0, z],
            u: [1.0, 0.0, 0.0],
            v: [0.0, 1.0, 0.0],
            n: [0.0, 0.0, 1.0],
        }
    }

    /// Local `(u, v)` plus height `z` along the normal to world coordinates.
    pub fn to_world(&self, p: P2, z: f64) -> V3 {
        add(
            self.origin,
            add(
                add(scale(self.u, p[0]), scale(self.v, p[1])),
                scale(self.n, z),
            ),
        )
    }

    /// World point to local `(u, v)` and height along the normal.
    pub fn to_local(&self, p: V3) -> (P2, f64) {
        let d = sub(p, self.origin);
        ([dot(d, self.u), dot(d, self.v)], dot(d, self.n))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_handedness() {
        let f = Frame::from_normal([1.0, 2.0, 3.0], [0.3, -0.5, 0.8]).unwrap();
        assert!((dot(cross(f.u, f.v), f.n) - 1.0).abs() < 1e-12);
        let w = f.to_world([4.0, -2.0], 1.5);
        let (p, z) = f.to_local(w);
        assert!(
            (p[0] - 4.0).abs() < 1e-12 && (p[1] + 2.0).abs() < 1e-12 && (z - 1.5).abs() < 1e-12
        );
        assert!(Frame::from_normal([0.0; 3], [0.0; 3]).is_none());
    }
}
