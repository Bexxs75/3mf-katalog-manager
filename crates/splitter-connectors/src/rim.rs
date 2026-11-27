//! Rim joint: a ridge along the outline of a cut face on part A and a matching groove in part B.
//!
//! The ridge and the groove follow the face outline moved inwards by a distance. Outlines are
//! moved with mitred corners, which is exact for straight edges and slightly sharper than a true
//! offset at reflex corners. Anything the simple method cannot do reliably is refused.

use crate::boolean::BooleanOps;
use crate::frame::Frame;
use crate::geom2::{Region2, P2};
use crate::solid::extrude_region;
use splitter_mesh::Mesh;

/// Part of a ridge that sinks into part A (and a groove cutter that leaves part B), so the
/// boolean operations never meet coplanar faces.
pub const OVERLAP_MM: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RimSpec {
    /// Ridge width in the cut plane.
    pub width_mm: f64,
    /// How far the ridge stands out of the cut face.
    pub height_mm: f64,
    /// Wall that stays in part B between the face edge and the groove.
    pub edge_distance_mm: f64,
    /// Gap on each side of the ridge inside the groove.
    pub clearance_mm: f64,
    /// Gap between the ridge top and the groove bottom.
    pub axial_clearance_mm: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RimError {
    /// A number is not finite or outside its allowed range.
    InvalidSpec,
    /// The face outline is too narrow, too sharp or too intricate for this ridge.
    FaceTooSmall,
    /// A boolean operation failed.
    Boolean,
}

impl RimSpec {
    pub fn validate(&self) -> Result<(), RimError> {
        let ok = |v: f64, lo: f64, hi: f64| v.is_finite() && v >= lo && v <= hi;
        if ok(self.width_mm, 0.4, 30.0)
            && ok(self.height_mm, 0.4, 30.0)
            && ok(self.edge_distance_mm, 0.0, 60.0)
            && ok(self.clearance_mm, 0.0, 1.0)
            && ok(self.axial_clearance_mm, 0.0, 1.0)
        {
            Ok(())
        } else {
            Err(RimError::InvalidSpec)
        }
    }

    /// Distance from the face edge to the inner side of the groove.
    pub fn reach_mm(&self) -> f64 {
        self.edge_distance_mm + self.width_mm + 2.0 * self.clearance_mm
    }

    /// Depth of the groove.
    pub fn groove_depth_mm(&self) -> f64 {
        self.height_mm + self.axial_clearance_mm
    }
}

/// `region` with its edge moved inwards by `d`; the result is checked for validity.
pub fn offset_inward(region: &Region2, d: f64) -> Result<Region2, RimError> {
    if d <= 0.0 {
        return Ok(region.clone());
    }
    let shift = |l: &[P2]| -> Result<Vec<P2>, RimError> {
        let n = l.len();
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let (a, p, b) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
            let normal = |s: P2, e: P2| {
                let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
                let len = dx.hypot(dy);
                (len > 1e-9).then(|| [-dy / len, dx / len])
            };
            let (n1, n2) = normal(a, p)
                .zip(normal(p, b))
                .ok_or(RimError::FaceTooSmall)?;
            let denom = 1.0 + n1[0] * n2[0] + n1[1] * n2[1];
            if denom < 0.3 {
                return Err(RimError::FaceTooSmall);
            }
            out.push([
                p[0] + (n1[0] + n2[0]) / denom * d,
                p[1] + (n1[1] + n2[1]) / denom * d,
            ]);
        }
        Ok(out)
    };
    let outer = shift(region.outer())?;
    let holes = region
        .holes()
        .iter()
        .map(|h| shift(h))
        .collect::<Result<Vec<_>, _>>()?;
    let moved = Region2::new(outer, holes).map_err(|_| RimError::FaceTooSmall)?;
    let tol = 1e-3 * d + 1e-6;
    let far_enough = |p: P2| moved_ok(region, p, d, tol);
    let good = moved.is_simple()
        && moved.area() > 0.0
        && moved.area() < region.area()
        && moved.loops().all(|l| {
            (0..l.len()).all(|i| {
                let (p, q) = (l[i], l[(i + 1) % l.len()]);
                far_enough(p) && far_enough([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0])
            })
        });
    if good {
        Ok(moved)
    } else {
        Err(RimError::FaceTooSmall)
    }
}

fn moved_ok(region: &Region2, p: P2, d: f64, tol: f64) -> bool {
    region.contains(p) && region.boundary_distance(p) >= d - tol
}

/// Ring between the outline moved by `from` and by `to` (`from < to`), from `z0` to `z1`.
fn ring<O: BooleanOps>(
    ops: &O,
    region: &Region2,
    frame: &Frame,
    (from, to): (f64, f64),
    (z0, z1): (f64, f64),
) -> Result<Mesh, RimError> {
    let outer = offset_inward(region, from)?;
    let inner = offset_inward(region, to)?;
    let a = extrude_region(&outer, frame, z0, z1, 1).map_err(|_| RimError::FaceTooSmall)?;
    let b = extrude_region(&inner, frame, z0 - OVERLAP_MM, z1 + OVERLAP_MM, 1)
        .map_err(|_| RimError::FaceTooSmall)?;
    ops.difference(&a, &b).map_err(|_| RimError::Boolean)
}

/// Ridge for part A and groove cutter for part B, both in world space. `frame` has its normal
/// pointing out of part A, towards part B.
pub fn build_rim<O: BooleanOps>(
    ops: &O,
    region: &Region2,
    frame: &Frame,
    spec: &RimSpec,
) -> Result<(Mesh, Mesh), RimError> {
    spec.validate()?;
    let e = spec.edge_distance_mm;
    let (c, w) = (spec.clearance_mm, spec.width_mm);
    let ridge = ring(
        ops,
        region,
        frame,
        (e + c, e + c + w),
        (-OVERLAP_MM, spec.height_mm),
    )?;
    let groove = ring(
        ops,
        region,
        frame,
        (e, e + w + 2.0 * c),
        (-OVERLAP_MM, spec.groove_depth_mm()),
    )?;
    Ok((ridge, groove))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(s: f64) -> Vec<P2> {
        vec![[0.0, 0.0], [s, 0.0], [s, s], [0.0, s]]
    }

    #[test]
    fn square_shrinks_by_the_distance_on_every_side() {
        let r = Region2::new(square(10.0), vec![]).unwrap();
        let moved = offset_inward(&r, 2.0).unwrap();
        assert!((moved.area() - 36.0).abs() < 1e-9);
    }

    #[test]
    fn a_hole_grows_while_the_outline_shrinks() {
        let hole = vec![[4.0, 4.0], [6.0, 4.0], [6.0, 6.0], [4.0, 6.0]];
        let r = Region2::new(square(20.0), vec![hole]).unwrap();
        let moved = offset_inward(&r, 1.0).unwrap();
        // 18 x 18 outline minus a 4 x 4 hole
        assert!((moved.area() - (324.0 - 16.0)).abs() < 1e-9);
    }

    #[test]
    fn a_face_that_is_too_narrow_is_refused() {
        let r = Region2::new(square(10.0), vec![]).unwrap();
        assert_eq!(offset_inward(&r, 5.5), Err(RimError::FaceTooSmall));
        assert_eq!(offset_inward(&r, 5.0), Err(RimError::FaceTooSmall));
    }

    #[test]
    fn an_l_shape_keeps_its_corners() {
        let l = vec![
            [0.0, 0.0],
            [20.0, 0.0],
            [20.0, 8.0],
            [8.0, 8.0],
            [8.0, 20.0],
            [0.0, 20.0],
        ];
        let r = Region2::new(l, vec![]).unwrap();
        let moved = offset_inward(&r, 1.0).unwrap();
        // Arms 8 wide become 6 wide; the reflex corner is mitred, so the area is exact here.
        assert!((moved.area() - (6.0 * 18.0 + 6.0 * 12.0 + 0.0)).abs() < 1.0);
    }
}
