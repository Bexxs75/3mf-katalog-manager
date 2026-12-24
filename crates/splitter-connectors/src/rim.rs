//! Rim joint: a ridge along the outline of a cut face on part A and a matching groove in part B.
//!
//! The ridge and the groove follow the face outline moved inwards by a distance. Outlines are
//! moved with mitred corners, which is exact for straight edges and slightly sharper than a true
//! offset at reflex corners. Organic outlines (many tiny edges, as on a cut through a scanned or
//! sculpted model) make mitred corners cross each other; for those the outline is traced again
//! from the distance to the edge on a fine grid. Anything still not clean is refused.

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
    mitred(region, d).or_else(|_| traced(region, d))
}

/// Whether `moved` is a clean inner offset of `region` by `d`: simple, smaller, and every vertex
/// and edge midpoint at least `d` (less a small tolerance) inside the original outline.
fn valid_offset(region: &Region2, moved: &Region2, d: f64) -> bool {
    let tol = 1e-3 * d + 1e-6;
    let far_enough = |p: P2| moved_ok(region, p, d, tol);
    moved.is_simple()
        && moved.area() > 0.0
        && moved.area() < region.area()
        && moved.loops().all(|l| {
            (0..l.len()).all(|i| {
                let (p, q) = (l[i], l[(i + 1) % l.len()]);
                far_enough(p) && far_enough([(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0])
            })
        })
}

/// Grid cells across the longer side of a face for [`traced`].
const TRACE_CELLS: f64 = 400.0;

/// The inner offset traced as the level line `distance to the edge = d + step` on a grid
/// (marching squares), then thinned by half a step. The extra step keeps the thinned outline at
/// least `d` inside. One outline with any number of holes; a face that falls apart into several
/// islands at this distance is refused.
fn traced(region: &Region2, d: f64) -> Result<Region2, RimError> {
    let (lo, hi) = region.bbox();
    let extent = (hi[0] - lo[0]).max(hi[1] - lo[1]);
    if !(extent.is_finite() && extent > 0.0) {
        return Err(RimError::FaceTooSmall);
    }
    let h = (d / 6.0).min(0.25).max(extent / TRACE_CELLS);
    let level = d + h;
    let (nx, ny) = (
        ((hi[0] - lo[0]) / h).ceil() as usize + 3,
        ((hi[1] - lo[1]) / h).ceil() as usize + 3,
    );
    let origin = [lo[0] - h, lo[1] - h];
    let node = |ix: usize, iy: usize| [origin[0] + ix as f64 * h, origin[1] + iy as f64 * h];
    // Signed distance to the outline (inside positive) minus the level.
    let f: Vec<f64> = (0..ny)
        .flat_map(|iy| (0..nx).map(move |ix| (ix, iy)))
        .map(|(ix, iy)| {
            let p = node(ix, iy);
            let bd = region.boundary_distance(p);
            (if region.contains(p) { bd } else { -bd }) - level
        })
        .collect();
    let at = |ix: usize, iy: usize| f[iy * nx + ix];
    // Edge keys: 2 * (iy * nx + ix) for the edge to the right of a node, +1 for the one above.
    let cross = |key: usize| -> P2 {
        let (n, up) = (key / 2, key % 2 == 1);
        let (ix, iy) = (n % nx, n / nx);
        let (jx, jy) = if up { (ix, iy + 1) } else { (ix + 1, iy) };
        let (a, b) = (at(ix, iy), at(jx, jy));
        let t = a / (a - b);
        let (p, q) = (node(ix, iy), node(jx, jy));
        [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]
    };
    let mut links: std::collections::HashMap<usize, Vec<usize>> = Default::default();
    let mut link = |a: usize, b: usize| {
        links.entry(a).or_default().push(b);
        links.entry(b).or_default().push(a);
    };
    for iy in 0..ny - 1 {
        for ix in 0..nx - 1 {
            let inside = [
                at(ix, iy) >= 0.0,
                at(ix + 1, iy) >= 0.0,
                at(ix + 1, iy + 1) >= 0.0,
                at(ix, iy + 1) >= 0.0,
            ];
            // Cell edges: bottom, right, top, left.
            let e = [
                2 * (iy * nx + ix),
                2 * (iy * nx + ix + 1) + 1,
                2 * ((iy + 1) * nx + ix),
                2 * (iy * nx + ix) + 1,
            ];
            let crossed: Vec<usize> = (0..4)
                .filter(|&k| inside[k] != inside[(k + 1) % 4])
                .collect();
            match crossed.len() {
                2 => link(e[crossed[0]], e[crossed[1]]),
                4 => {
                    // Saddle: the centre decides which corners belong together.
                    let centre =
                        (at(ix, iy) + at(ix + 1, iy) + at(ix + 1, iy + 1) + at(ix, iy + 1)) / 4.0
                            >= 0.0;
                    // Cut off the corners that differ from the centre: corner k lies between
                    // edges k - 1 and k.
                    for k in 0..4 {
                        if inside[k] != centre {
                            link(e[(k + 3) % 4], e[k]);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let mut loops: Vec<Vec<P2>> = Vec::new();
    let mut done: std::collections::HashSet<usize> = Default::default();
    let mut keys: Vec<usize> = links.keys().copied().collect();
    keys.sort_unstable();
    for start in keys {
        if !done.insert(start) {
            continue;
        }
        let mut ring = vec![cross(start)];
        let (mut prev, mut cur) = (start, links[&start][0]);
        while cur != start {
            if !done.insert(cur) {
                return Err(RimError::FaceTooSmall);
            }
            ring.push(cross(cur));
            let next = links[&cur].iter().copied().find(|&k| k != prev);
            match next {
                Some(k) => {
                    prev = cur;
                    cur = k;
                }
                None => return Err(RimError::FaceTooSmall),
            }
        }
        let ring = thin(&ring, h / 2.0);
        if ring.len() >= 3 {
            loops.push(ring);
        }
    }
    if loops.is_empty() {
        return Err(RimError::FaceTooSmall);
    }
    loops.sort_by(|a, b| {
        crate::geom2::signed_area(b)
            .abs()
            .total_cmp(&crate::geom2::signed_area(a).abs())
    });
    let outer = loops.remove(0);
    let shell = Region2::new(outer.clone(), vec![]).map_err(|_| RimError::FaceTooSmall)?;
    // Every other loop must be a hole of the outline, not an island beside it.
    if loops.iter().any(|l| !shell.contains(l[0])) {
        return Err(RimError::FaceTooSmall);
    }
    let moved = Region2::new(outer, loops).map_err(|_| RimError::FaceTooSmall)?;
    if valid_offset(region, &moved, d) {
        Ok(moved)
    } else {
        Err(RimError::FaceTooSmall)
    }
}

/// A closed polyline with every point dropped that lies within `tol` of the simplified line
/// (Douglas-Peucker, split at the point farthest from the first one).
fn thin(ring: &[P2], tol: f64) -> Vec<P2> {
    fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p[0] - a[0] - t * dx).hypot(p[1] - a[1] - t * dy)
    }
    fn simplify(pts: &[P2], tol: f64, out: &mut Vec<P2>) {
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        let mut far = (0.0, 0);
        for (i, &p) in pts.iter().enumerate().take(pts.len() - 1).skip(1) {
            let d = seg_dist(p, a, b);
            if d > far.0 {
                far = (d, i);
            }
        }
        if far.0 > tol {
            simplify(&pts[..=far.1], tol, out);
            simplify(&pts[far.1..], tol, out);
        } else {
            out.push(a);
        }
    }
    let n = ring.len();
    if n < 4 {
        return ring.to_vec();
    }
    let dist = |p: P2| (p[0] - ring[0][0]).hypot(p[1] - ring[0][1]);
    let split = (1..n)
        .max_by(|&i, &j| dist(ring[i]).total_cmp(&dist(ring[j])))
        .unwrap_or(n / 2);
    let first: Vec<P2> = ring[..=split].to_vec();
    let mut second: Vec<P2> = ring[split..].to_vec();
    second.push(ring[0]);
    let mut out = Vec::new();
    simplify(&first, tol, &mut out);
    simplify(&second, tol, &mut out);
    out
}

/// `region` with mitred corners moved inwards by `d`.
fn mitred(region: &Region2, d: f64) -> Result<Region2, RimError> {
    let shift = |l: &[P2]| -> Result<Vec<P2>, RimError> {
        let n = l.len();
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let (a, p, b) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
            let normal = |s: P2, e: P2| {
                let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
                let len = dx.hypot(dy);
                (len > 1e-9).then_some([-dy / len, dx / len])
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
    if valid_offset(region, &moved, d) {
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

    /// A cut through a sculpted branch: an outline of hundreds of tiny, wavy edges.
    fn wavy_disc(r: f64, n: usize, wave: f64) -> Vec<P2> {
        (0..n)
            .map(|i| {
                let a = std::f64::consts::TAU * i as f64 / n as f64;
                // Every third point dented inwards: narrow notches between tiny edges.
                let rr = if i % 3 == 0 { r - wave } else { r };
                [rr * a.cos(), rr * a.sin()]
            })
            .collect()
    }

    #[test]
    fn an_organic_outline_is_traced_when_mitred_corners_cross() {
        let r = Region2::new(wavy_disc(7.0, 270, 0.25), vec![]).unwrap();
        assert!(
            mitred(&r, 3.4).is_err(),
            "the test outline must defeat the mitred offset"
        );
        let moved = offset_inward(&r, 3.4).unwrap();
        // About a disc of radius 7 - 3.4 = 3.6, less because the dents reach 0.25 mm further in.
        let want = std::f64::consts::PI * 3.6 * 3.6;
        assert!(
            moved.area() < want && moved.area() > 0.7 * want,
            "{}",
            moved.area()
        );
        for &p in moved.outer() {
            assert!(r.boundary_distance(p) >= 3.4 - 1e-3, "{p:?}");
        }
        // With a hole: the hole grows, the outline shrinks, both stay clean.
        let hole: Vec<P2> = wavy_disc(1.0, 60, 0.05).into_iter().rev().collect();
        let big = Region2::new(wavy_disc(12.0, 450, 0.25), vec![hole]).unwrap();
        let moved = offset_inward(&big, 2.0).unwrap();
        assert_eq!(moved.holes().len(), 1);
        assert!(moved.is_simple());
        // Still refused when nothing is left.
        assert_eq!(offset_inward(&r, 7.5), Err(RimError::FaceTooSmall));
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
