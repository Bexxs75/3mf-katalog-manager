//! Tolerance check of placed parts: contact, gaps and overlap between every pair.

use crate::bvh::Bvh;
use crate::math::{add, dot, norm, normalize, scale, sub, tri_normal2, Transform, V3};
use crate::part::Part;
use splitter_mesh::Mesh;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tolerance {
    /// Facing surfaces closer than this count as touching, mm.
    pub contact: f64,
    /// Facing surfaces up to this distance are reported as a gap, mm.
    pub max_gap: f64,
    /// Penetration deeper than this is reported as overlap, mm.
    pub max_overlap: f64,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self {
            contact: 0.05,
            max_gap: 1.0,
            max_overlap: 0.05,
        }
    }
}

/// A part with its search structure and placement. Distances assume a rigid (or mirroring) placement.
pub struct Placed<'a> {
    pub mesh: &'a Mesh,
    pub bvh: Bvh,
    pub to_world: Transform,
    to_local: Transform,
    lo: V3,
    hi: V3,
    area: f64,
}

impl<'a> Placed<'a> {
    pub fn new(mesh: &'a Mesh, to_world: Transform) -> Self {
        let mut p = Self {
            mesh,
            bvh: Bvh::build(mesh),
            to_world,
            to_local: Transform::IDENTITY,
            lo: [0.0; 3],
            hi: [0.0; 3],
            area: crate::topo::surface_area(mesh),
        };
        p.set_transform(to_world);
        p
    }

    pub fn set_transform(&mut self, to_world: Transform) {
        self.to_world = to_world;
        self.to_local = to_world.inverse().unwrap_or(Transform::IDENTITY);
        let (lo, hi) = self.mesh.bounding_box().unwrap_or(([0.0; 3], [0.0; 3]));
        let (mut wlo, mut whi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        for c in 0..8 {
            let p = to_world.apply([
                if c & 1 == 0 { lo[0] } else { hi[0] },
                if c & 2 == 0 { lo[1] } else { hi[1] },
                if c & 4 == 0 { lo[2] } else { hi[2] },
            ]);
            for k in 0..3 {
                wlo[k] = wlo[k].min(p[k]);
                whi[k] = whi[k].max(p[k]);
            }
        }
        self.lo = wlo;
        self.hi = whi;
    }

    fn near_box(&self, lo: V3, hi: V3, margin: f64) -> bool {
        (0..3).all(|k| lo[k] <= self.hi[k] + margin && hi[k] >= self.lo[k] - margin)
    }

    fn world_normal(&self, tri: u32) -> V3 {
        let n = normalize(
            self.to_world
                .apply_vec(tri_normal2(&self.mesh.corners(tri as usize))),
        );
        if self.to_world.mirrors() {
            scale(n, -1.0)
        } else {
            n
        }
    }
}

/// Contact figures of one pair of parts.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PairReport {
    pub a: usize,
    pub b: usize,
    /// Area of facing surfaces within `contact`, mm² (mean of both directions).
    pub contact_area: f64,
    /// Area of facing surfaces farther apart than `contact` but within `max_gap`, mm².
    pub gap_area: f64,
    /// Largest distance among those, mm.
    pub max_gap: f64,
    /// Deepest penetration of a vertex or triangle centre of one part into the other, mm.
    pub penetration: f64,
    /// Number of sample points deeper than `max_overlap`.
    pub penetrating_points: usize,
}

#[derive(Default)]
struct OneWay {
    contact: f64,
    gap: f64,
    max_gap: f64,
    pen: f64,
    pen_points: usize,
}

fn penetration_of(p: V3, b: &Placed, tol: &Tolerance) -> Option<f64> {
    let q = b.to_local.apply(p);
    if b.bvh.closest(q, tol.max_overlap).is_some() || !b.bvh.inside(q) {
        return None;
    }
    b.bvh.closest(q, f64::INFINITY).map(|c| c.dist)
}

fn one_way(a: &Placed, b: &Placed, others: &[&Placed], tol: &Tolerance, contact: bool) -> OneWay {
    let mut out = OneWay::default();
    let world: Vec<V3> = a
        .mesh
        .positions
        .iter()
        .map(|&p| a.to_world.apply(p))
        .collect();
    let flip = if a.to_world.mirrors() { -1.0 } else { 1.0 };
    let pen = |p: V3, out: &mut OneWay| {
        if b.near_box(p, p, 0.0) {
            if let Some(d) = penetration_of(p, b, tol) {
                out.pen = out.pen.max(d);
                out.pen_points += 1;
            }
        }
    };
    for &p in &world {
        pen(p, &mut out);
    }
    const W: [[f64; 3]; 4] = [
        [1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0],
        [2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0],
        [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0],
        [1.0 / 6.0, 1.0 / 6.0, 2.0 / 3.0],
    ];
    for t in &a.mesh.triangles {
        let c = [
            world[t[0] as usize],
            world[t[1] as usize],
            world[t[2] as usize],
        ];
        let (mut lo, mut hi) = (c[0], c[0]);
        for p in &c[1..] {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if !b.near_box(lo, hi, tol.max_gap) {
            continue;
        }
        let n2 = tri_normal2(&c);
        let area = 0.5 * norm(n2);
        if area <= 0.0 {
            continue;
        }
        let n = scale(normalize(n2), flip); // a mirror reverses the winding of the world corners
        for (i, w) in W.iter().enumerate() {
            let p = add(add(scale(c[0], w[0]), scale(c[1], w[1])), scale(c[2], w[2]));
            if i == 0 {
                pen(p, &mut out);
            }
            if !contact {
                break;
            }
            if let Some(hit) = b.bvh.closest(b.to_local.apply(p), tol.max_gap) {
                let dir = sub(b.to_world.apply(hit.point), p);
                let facing = dot(n, b.world_normal(hit.tri));
                if hit.dist <= tol.contact {
                    if facing < -0.7 {
                        out.contact += area / 4.0;
                    }
                } else if facing < -0.94 && dot(dir, n) >= 0.94 * hit.dist {
                    // A gap needs nearly parallel surfaces straight in front of each other (wedges
                    // between parts that only share an edge are not gaps) and empty space between
                    // them (a thin third part in between is not a gap either).
                    let mid = add(p, scale(dir, 0.5));
                    if !others
                        .iter()
                        .any(|c| c.near_box(mid, mid, 0.0) && c.bvh.inside(c.to_local.apply(mid)))
                    {
                        out.gap += area / 4.0;
                        out.max_gap = out.max_gap.max(hit.dist);
                    }
                }
            }
        }
    }
    out
}

/// Contact analysis of two placed parts; `None` if their bounding boxes are farther apart than
/// `max_gap`. `others` are further placed parts: space filled by them does not count as a gap.
pub fn pair_report(
    a: &Placed,
    b: &Placed,
    others: &[&Placed],
    tol: &Tolerance,
) -> Option<PairReport> {
    if !a.near_box(b.lo, b.hi, tol.max_gap) {
        return None;
    }
    let (ab, ba) = (
        one_way(a, b, others, tol, true),
        one_way(b, a, others, tol, true),
    );
    Some(PairReport {
        a: 0,
        b: 0,
        contact_area: 0.5 * (ab.contact + ba.contact),
        gap_area: 0.5 * (ab.gap + ba.gap),
        max_gap: ab.max_gap.max(ba.max_gap),
        penetration: ab.pen.max(ba.pen),
        penetrating_points: ab.pen_points + ba.pen_points,
    })
}

/// Deepest penetration between two placed parts (0 if none beyond `max_overlap`).
pub fn penetration(a: &Placed, b: &Placed, tol: &Tolerance) -> f64 {
    if !a.near_box(b.lo, b.hi, 0.0) {
        return 0.0;
    }
    one_way(a, b, &[], tol, false)
        .pen
        .max(one_way(b, a, &[], tol, false).pen)
}

/// Things the user should know about. Indices refer to the input part slice.
#[derive(Debug, Clone, PartialEq)]
pub enum Warning {
    /// Part carries no usable `splitter:origin` record.
    MissingOrigin { part: usize },
    /// Parts of several split jobs were given; only the largest group is placed by position.
    MixedModels { models: Vec<String> },
    /// Two parts claim the same piece of the same split job.
    DuplicatePiece { part: usize, other: usize },
    /// Pieces of the split job that were not supplied (0-based indices).
    MissingPieces { model: String, missing: Vec<u32> },
    /// Placement mirrors the part (determinant < 0).
    Mirrored { part: usize },
    /// Placement is not rigid (scale / shear); `error` is the deviation from orthonormality.
    NonRigid { part: usize, error: f64 },
    /// Parts face each other without touching.
    Gap {
        a: usize,
        b: usize,
        gap: f64,
        area: f64,
    },
    /// Parts penetrate each other.
    Overlap { a: usize, b: usize, depth: f64 },
    /// Part touches no other part.
    Isolated { part: usize },
    /// Part could not be placed.
    Unplaced { part: usize },
    /// Part mesh is not closed.
    OpenMesh { part: usize, boundary_edges: usize },
    /// In-plane rotation of a face pair is not unique (`order` equally good solutions).
    AmbiguousRotation { a: usize, b: usize, order: usize },
    /// Welding left an open or non-manifold seam.
    WeldIncomplete {
        boundary_edges: usize,
        nonmanifold_edges: usize,
    },
    /// Welding was abandoned and the parts were kept as separate bodies.
    WeldFellBack,
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingOrigin { part } => write!(f, "part {part} has no usable origin metadata"),
            Self::MixedModels { models } => write!(
                f,
                "parts of {} different split jobs were given",
                models.len()
            ),
            Self::DuplicatePiece { part, other } => {
                write!(f, "parts {part} and {other} are the same piece")
            }
            Self::MissingPieces { model, missing } => {
                write!(f, "split job {model}: {} piece(s) missing", missing.len())
            }
            Self::Mirrored { part } => write!(f, "part {part} is mirrored"),
            Self::NonRigid { part, error } => write!(
                f,
                "placement of part {part} is not rigid (error {error:.3e})"
            ),
            Self::Gap { a, b, gap, area } => write!(
                f,
                "gap of {gap:.3} mm between parts {a} and {b} over {area:.1} mm²"
            ),
            Self::Overlap { a, b, depth } => {
                write!(f, "parts {a} and {b} overlap by {depth:.3} mm")
            }
            Self::Isolated { part } => write!(f, "part {part} touches no other part"),
            Self::Unplaced { part } => write!(f, "part {part} could not be placed"),
            Self::OpenMesh {
                part,
                boundary_edges,
            } => write!(f, "part {part} is not closed ({boundary_edges} open edges)"),
            Self::AmbiguousRotation { a, b, order } => write!(
                f,
                "rotation between parts {a} and {b} is ambiguous ({order} solutions)"
            ),
            Self::WeldIncomplete {
                boundary_edges,
                nonmanifold_edges,
            } => write!(
                f,
                "weld left {boundary_edges} open and {nonmanifold_edges} non-manifold edges"
            ),
            Self::WeldFellBack => write!(f, "weld abandoned, parts kept as separate bodies"),
        }
    }
}

/// Result of the tolerance check.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FitReport {
    /// One entry per pair of placed parts whose bounding boxes are within `max_gap`.
    pub pairs: Vec<PairReport>,
    /// Placed parts without contact to any other placed part.
    pub isolated: Vec<usize>,
    pub warnings: Vec<Warning>,
}

impl FitReport {
    pub fn max_penetration(&self) -> f64 {
        self.pairs.iter().map(|p| p.penetration).fold(0.0, f64::max)
    }
    pub fn total_contact_area(&self) -> f64 {
        self.pairs.iter().map(|p| p.contact_area).sum()
    }
    /// No gap, overlap or isolated-part warning.
    pub fn is_clean(&self) -> bool {
        self.warnings.is_empty()
    }
}

/// Checks all placed parts (`transforms[i] == None` = not placed) against each other.
pub fn analyze_fit(parts: &[Part], transforms: &[Option<Transform>], tol: &Tolerance) -> FitReport {
    let placed: Vec<Option<Placed>> = parts
        .iter()
        .zip(transforms)
        .map(|(p, t)| t.map(|t| Placed::new(&p.mesh, t)))
        .collect();
    analyze_placed(&placed, tol)
}

pub(crate) fn analyze_placed(placed: &[Option<Placed>], tol: &Tolerance) -> FitReport {
    let mut rep = FitReport::default();
    let n = placed.len();
    let mut touches = vec![false; n];
    for i in 0..n {
        for j in i + 1..n {
            let (Some(a), Some(b)) = (&placed[i], &placed[j]) else {
                continue;
            };
            let others: Vec<&Placed> = (0..n)
                .filter(|&k| k != i && k != j)
                .filter_map(|k| placed[k].as_ref())
                .collect();
            let Some(mut pr) = pair_report(a, b, &others, tol) else {
                continue;
            };
            pr.a = i;
            pr.b = j;
            if pr.contact_area > 0.0 {
                touches[i] = true;
                touches[j] = true;
            }
            if pr.penetration > tol.max_overlap {
                rep.warnings.push(Warning::Overlap {
                    a: i,
                    b: j,
                    depth: pr.penetration,
                });
            }
            // Report a gap only if nothing touches and the facing area is more than a sliver.
            let significant = (0.001 * a.area.min(b.area)).max(1.0);
            if pr.gap_area >= significant && pr.contact_area < 0.01 * pr.gap_area {
                rep.warnings.push(Warning::Gap {
                    a: i,
                    b: j,
                    gap: pr.max_gap,
                    area: pr.gap_area,
                });
            }
            rep.pairs.push(pr);
        }
    }
    let count = placed.iter().filter(|p| p.is_some()).count();
    if count > 1 {
        for i in (0..n).filter(|&i| placed[i].is_some() && !touches[i]) {
            rep.isolated.push(i);
            rep.warnings.push(Warning::Isolated { part: i });
        }
    }
    rep
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refslice::models;

    fn two_boxes(dx: f64) -> FitReport {
        let a = Part::new("a", models::cuboid([0.0; 3], [10.0, 10.0, 10.0]));
        let b = Part::new("b", models::cuboid([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]));
        analyze_fit(
            &[a, b],
            &[
                Some(Transform::IDENTITY),
                Some(Transform::translation([dx, 0.0, 0.0])),
            ],
            &Tolerance::default(),
        )
    }

    #[test]
    fn touching_boxes_are_clean() {
        let r = two_boxes(0.0);
        assert!(r.is_clean(), "{:?}", r.warnings);
        assert!((r.pairs[0].contact_area - 100.0).abs() < 1e-9);
        assert_eq!(r.pairs[0].penetration, 0.0);
    }

    #[test]
    fn gap_and_overlap_are_reported() {
        let r = two_boxes(0.4);
        assert!(
            matches!(r.warnings[0], Warning::Gap { gap, .. } if (gap - 0.4).abs() < 1e-9),
            "{:?}",
            r.warnings
        );
        assert!(r.warnings.contains(&Warning::Isolated { part: 0 }));
        let r = two_boxes(-0.8);
        assert!(
            matches!(r.warnings[0], Warning::Overlap { depth, .. } if (depth - 0.8).abs() < 1e-9),
            "{:?}",
            r.warnings
        );
        let r = two_boxes(5.0);
        assert!(r.pairs.is_empty() && r.isolated == vec![0, 1]);
    }
}
