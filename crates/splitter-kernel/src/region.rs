//! Bounded cut faces: a plane cut that only separates the part of the model inside a prism
//! (a rectangle or circle in the plane, extruded along the normal).
//!
//! Semantics ("variant B", kernel independent apart from the boolean):
//!
//! * `part = (model above the plane) ∩ prism`, `rest = model − part`;
//! * the cap (numbered cut face) is the flat face of `part` in the plane, paired with the same
//!   face on `rest`;
//! * where the prism wall passes through material (the region covers a cross section only
//!   partly) the wall is cut as well. Those wall faces are plain surface (tag
//!   [`FaceTag::SURFACE`], attribute 0), not numbered cut faces.
//!
//! With [`CutRegion::only_enclosed`] ("variant A") the cut keeps only the shells of `part` that the prism wall
//! never touched, i.e. only features that lie completely inside the region are cut off.
//!
//! Needs a boolean, so only the Manifold kernel can do it.

use splitter_mesh::math::{add, scale, Vec3};
#[cfg(feature = "manifold")]
use splitter_mesh::Mesh;

#[cfg(feature = "manifold")]
use crate::FaceTag;
use crate::{Piece, Plane};

/// Shape of a region in plane coordinates (see [`CutRegion`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RegionShape {
    Rect {
        width: f64,
        height: f64,
        center: [f64; 2],
        /// Counter-clockwise seen against the normal.
        rotation_deg: f64,
    },
    Circle {
        radius: f64,
        center: [f64; 2],
    },
}

/// Region of a plane cut. `origin` is a point of the plane (it is projected onto it); `u`/`v`
/// are [`Plane::basis`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutRegion {
    pub origin: Vec3,
    pub shape: RegionShape,
    /// Variant A ([`RegionMode::WholeLoops`] semantics): cut off only sections that lie
    /// completely inside the region; sections crossing its edge stay uncut and are counted in
    /// [`crate::CutTree::skipped_sections`]. `false`: variant B (prism wall is cut).
    pub only_enclosed: bool,
}

/// Number of corners of the polygon that stands for a circle (vertices on the circle).
pub const CIRCLE_SEGMENTS: usize = 96;

/// Tag of prism faces inside the kernel; mapped to [`FaceTag::SURFACE`] before anything leaves
/// this module. Not a valid cap number (`MAX_NUMBER << 1 | 1` is `u32::MAX - 3`).
#[cfg(feature = "manifold")]
const WALL: FaceTag = FaceTag(u32::MAX - 1);

impl CutRegion {
    /// Corners of the region in model coordinates, counter-clockwise around `+normal`, lying
    /// in `plane`. `None` for degenerate input.
    pub fn polygon(&self, plane: &Plane) -> Option<Vec<Vec3>> {
        let (e1, e2) = plane.basis();
        // project the origin onto the plane
        let o = add(
            self.origin,
            scale(plane.normal, -plane.distance(self.origin)),
        );
        let pts: Vec<[f64; 2]> = match self.shape {
            RegionShape::Rect {
                width,
                height,
                center,
                rotation_deg,
            } => {
                let (hw, hh) = (width / 2.0, height / 2.0);
                let (s, c) = rotation_deg.to_radians().sin_cos();
                [[-hw, -hh], [hw, -hh], [hw, hh], [-hw, hh]]
                    .iter()
                    .map(|p| {
                        [
                            center[0] + c * p[0] - s * p[1],
                            center[1] + s * p[0] + c * p[1],
                        ]
                    })
                    .collect()
            }
            RegionShape::Circle { radius, center } => (0..CIRCLE_SEGMENTS)
                .map(|i| {
                    let a = std::f64::consts::TAU * i as f64 / CIRCLE_SEGMENTS as f64;
                    [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
                })
                .collect(),
        };
        let poly: Vec<Vec3> = pts
            .iter()
            .map(|p| add(o, add(scale(e1, p[0]), scale(e2, p[1]))))
            .collect();
        poly.iter()
            .all(|p| p.iter().all(|c| c.is_finite()))
            .then_some(poly)
    }
}

/// A separating axis in the plane rules out contact anywhere along the prism.
#[cfg(any(feature = "manifold", test))]
fn misses_prism(points: &[Vec3], poly: &[Vec3], plane: &Plane) -> bool {
    use splitter_mesh::math::dot;

    let (u, v) = plane.basis();
    [u, v].into_iter().any(|axis| {
        let (lo, hi) = poly
            .iter()
            .map(|&p| dot(p, axis))
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), d| {
                (lo.min(d), hi.max(d))
            });
        points.iter().all(|&p| dot(p, axis) < lo) || points.iter().all(|&p| dot(p, axis) > hi)
    })
}

/// Closed prism over the convex counter-clockwise polygon `poly` (in the plane), from
/// `lo` to `hi` along the normal. All faces carry the internal wall tag.
#[cfg(feature = "manifold")]
pub(crate) fn prism(poly: &[Vec3], normal: Vec3, lo: f64, hi: f64) -> Piece {
    let n = poly.len() as u32;
    let mut mesh = Mesh::default();
    for z in [lo, hi] {
        for p in poly {
            mesh.positions.push(add(*p, scale(normal, z)));
        }
    }
    for i in 1..n - 1 {
        mesh.triangles.push([0, i + 1, i]); // bottom, outward = -normal
        mesh.triangles.push([n, n + i, n + i + 1]); // top
    }
    for i in 0..n {
        let j = (i + 1) % n;
        mesh.triangles.push([i, j, n + j]);
        mesh.triangles.push([i, n + j, n + i]);
    }
    mesh.tri_attr = vec![0; mesh.triangles.len()];
    let faces = vec![WALL; mesh.triangles.len()];
    Piece { mesh, faces }
}

#[cfg(feature = "manifold")]
mod split {
    use super::*;
    use crate::kernel::{BoolOp, GeomKernel, KernelError, RawSplit};
    use crate::split::{
        edge_defects, CheckedSplit, EngineError, KernelChoice, KernelUsed, Splitter,
    };
    use crate::ManifoldKernel;

    fn retag(p: &mut Piece) {
        for f in &mut p.faces {
            if *f == WALL {
                *f = FaceTag::SURFACE;
            }
        }
    }

    impl Splitter {
        /// Cuts `piece` at `plane`, limited to `region`. `Ok(None)`: nothing to separate (the
        /// plane misses the piece, the region covers no material, or the region covers all of
        /// it); the reason goes to `warnings` where it is not the plane that misses.
        pub(crate) fn region_split(
            &self,
            piece: &Piece,
            plane: &Plane,
            region: &CutRegion,
            input_defects: usize,
            warnings: &mut Vec<String>,
            skipped: &mut usize,
        ) -> Result<Option<CheckedSplit>, EngineError> {
            if self.choice == KernelChoice::Own {
                return Err(
                    KernelError::Unsupported("a cut region needs the Manifold kernel").into(),
                );
            }
            let poly = region
                .polygon(plane)
                .ok_or_else(|| EngineError::InvalidInput("degenerate cut region".into()))?;
            // Recutting a previous cap at exactly the same height can leave an invalid
            // intermediate mesh for the boolean, even when this prism is far away.
            if misses_prism(&piece.mesh.positions, &poly, plane) {
                return Ok(None);
            }
            let c = self.raw_split(piece, plane, input_defects, warnings)?;
            if c.raw.above.is_empty() || c.raw.below.is_empty() {
                return Ok(None);
            }
            let diagnostics = c.raw.diagnostics;
            let above = c.raw.above;
            let (lo, hi) = above.mesh.bounding_box().expect("non-empty piece");
            let diag = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
            let margin = 0.01 * diag + 1e-3;
            let top = above
                .mesh
                .positions
                .iter()
                .map(|p| plane.distance(*p))
                .fold(0.0, f64::max);
            let pr = prism(&poly, plane.normal, -margin, top + margin);
            let k = ManifoldKernel;
            let mut part = k.boolean(&above, &pr, BoolOp::Intersection)?;
            if part.is_empty() {
                return Ok(None);
            }
            let mut dropped_crossing = false;
            if region.only_enclosed {
                let comps = splitter_mesh::Topology::build(&part.mesh).components();
                let (whole, crossing): (Vec<Vec<u32>>, Vec<Vec<u32>>) = comps
                    .triangles_per_component()
                    .into_iter()
                    .partition(|tris| tris.iter().all(|&t| part.faces[t as usize] != WALL));
                *skipped += crossing.len();
                let keep: Vec<u32> = whole.into_iter().flatten().collect();
                // A floating shell alone cannot justify skipping every section.
                // A recut can meet an existing face without making a new cap.
                let floating_only = !crossing.is_empty()
                    && !keep.iter().any(|&t| {
                        let t = t as usize;
                        part.faces[t] == FaceTag::NEW_CAP
                            || part.mesh.triangles[t]
                                .iter()
                                .all(|&v| plane.distance(part.mesh.positions[v as usize]) == 0.0)
                    });
                if keep.is_empty() || floating_only {
                    warnings.push(
                        "cut region covers no section completely; nothing was cut off".into(),
                    );
                    return Ok(None);
                }
                if keep.len() != part.faces.len() {
                    dropped_crossing = true;
                    let mut keep = keep;
                    keep.sort_unstable();
                    let mesh = splitter_mesh::submesh(&part.mesh, &keep);
                    let faces = keep.iter().map(|&t| part.faces[t as usize]).collect();
                    part = Piece { mesh, faces };
                }
            }
            // Re-intersecting a rounded part with its source can leave slivers.
            // Only subtract the part when the prism would also remove skipped sections.
            let mut rest = if dropped_crossing {
                k.boolean(piece, &part, BoolOp::Difference)?
            } else if !part.faces.contains(&WALL)
                && above.mesh.positions.iter().all(|&p| {
                    use splitter_mesh::math::{cross, dot, sub};
                    (0..poly.len()).all(|i| {
                        let edge = sub(poly[(i + 1) % poly.len()], poly[i]);
                        dot(cross(edge, sub(p, poly[i])), plane.normal) >= 0.0
                    })
                })
            {
                part = above;
                c.raw.below
            } else if !part.faces.contains(&WALL) && !part.faces.contains(&FaceTag::NEW_CAP) {
                // Nothing new is capped: a prism bottom would only overwrite an earlier cut face.
                k.boolean(piece, &part, BoolOp::Difference)?
            } else if !part.faces.contains(&WALL)
                && part.faces.contains(&FaceTag::NEW_CAP)
                && piece.mesh.triangles.iter().any(|tri| {
                    tri.iter()
                        .all(|&v| plane.distance(piece.mesh.positions[v as usize]) == 0.0)
                })
            {
                // A prism bottom on an existing surface can replace its tags.
                // Keep the plane split's cap footprint and reattach the other features.
                let remaining = k.boolean(&above, &pr, BoolOp::Difference)?;
                if remaining.is_empty() {
                    k.boolean(piece, &part, BoolOp::Difference)?
                } else {
                    k.boolean(&c.raw.below, &remaining, BoolOp::Union)?
                }
            } else {
                let mut cutter = prism(&poly, plane.normal, 0.0, top + margin);
                // prism emits alternating bottom and top triangles before the walls.
                for i in 0..poly.len() - 2 {
                    cutter.faces[2 * i] = FaceTag::NEW_CAP;
                }
                k.boolean(piece, &cutter, BoolOp::Difference)?
            };
            if rest.is_empty() {
                warnings.push("cut region covers the whole piece; nothing was cut".into());
                return Ok(None);
            }
            if !part.faces.contains(&FaceTag::NEW_CAP) {
                for face in &mut rest.faces {
                    if *face == FaceTag::NEW_CAP {
                        *face = FaceTag::SURFACE;
                    }
                }
            }
            retag(&mut part);
            retag(&mut rest);
            let defects = [edge_defects(&rest), edge_defects(&part)];
            if defects != [0, 0] {
                warnings.push(format!(
                    "cut with a region is not clean: {} defective edge(s) in the rest, {} in the part",
                    defects[0], defects[1]
                ));
            }
            Ok(Some(CheckedSplit {
                raw: RawSplit {
                    below: rest,
                    above: part,
                    diagnostics,
                },
                kernel: KernelUsed::Manifold,
                defects,
            }))
        }
    }
}

#[cfg(not(feature = "manifold"))]
mod split {
    use super::*;
    use crate::kernel::KernelError;
    use crate::split::{CheckedSplit, EngineError, Splitter};

    impl Splitter {
        pub(crate) fn region_split(
            &self,
            _piece: &Piece,
            _plane: &Plane,
            _region: &CutRegion,
            _input_defects: usize,
            _warnings: &mut Vec<String>,
            _skipped: &mut usize,
        ) -> Result<Option<CheckedSplit>, EngineError> {
            Err(KernelError::Unsupported("a cut region needs the Manifold kernel").into())
        }
    }
}

#[test]
fn prism_bounds_ignore_height_and_include_rotated_corners() {
    let plane = Plane::from_point_normal([0.0; 3], [0.0, 0.0, 1.0]).unwrap();
    let region = CutRegion {
        origin: [0.0; 3],
        only_enclosed: false,
        shape: RegionShape::Rect {
            width: 10.0,
            height: 10.0,
            center: [0.0; 2],
            rotation_deg: 45.0,
        },
    };
    let poly = region.polygon(&plane).unwrap();
    assert!(misses_prism(&[[8.0, 0.0, 0.0]], &poly, &plane));
    assert!(!misses_prism(&[[6.0, 0.0, 100.0]], &poly, &plane));
    assert!(!misses_prism(
        &[[-8.0, 0.0, 1.0], [8.0, 0.0, 1.0]],
        &poly,
        &plane
    ));
}
