//! Automatic assignment of cut faces for parts without metadata, and the arrangement proposal.

use crate::check::{penetration, Placed, Tolerance, Warning};
use crate::faces::{extract_planar_faces, FaceOptions, PlanarFace};
use crate::math::{dist, Transform};
use crate::part::Part;
use crate::register::{register_faces, FaceFit, RegisterOptions};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatchOptions {
    pub faces: FaceOptions,
    pub register: RegisterOptions,
    /// Relative tolerance for the area / perimeter pre-filter (0.1 = 10 %).
    pub area_rel_tol: f64,
    /// Matches below this quality are discarded.
    pub min_quality: f64,
    /// Registrations tried per face (best pre-filter candidates first).
    pub max_pairs_per_face: usize,
    /// Accept matches that need a mirrored part (placement then has determinant -1).
    pub allow_mirror: bool,
    /// Reject joins whose bodies would penetrate each other.
    pub check_collisions: bool,
    pub tolerance: Tolerance,
}

impl Default for MatchOptions {
    fn default() -> Self {
        Self {
            faces: FaceOptions::default(),
            register: RegisterOptions::default(),
            area_rel_tol: 0.1,
            min_quality: 0.6,
            max_pairs_per_face: 6,
            allow_mirror: false,
            check_collisions: true,
            tolerance: Tolerance::default(),
        }
    }
}

/// A face of a part: index into the part slice and into that part's face list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FaceRef {
    pub part: usize,
    pub face: usize,
}

/// Candidate pair of counterpart faces. `fit.transform` moves part `b` into the frame of part `a`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceMatch {
    pub a: FaceRef,
    pub b: FaceRef,
    pub fit: FaceFit,
    /// Smaller of the two face areas, mm².
    pub area: f64,
}

impl FaceMatch {
    /// Sort key: quality (slightly reduced for ambiguous rotations), then area.
    fn rank(&self) -> (i64, f64) {
        let q = self.fit.quality
            * if self.fit.symmetry_order > 1 {
                0.9
            } else {
                1.0
            };
        ((q * 200.0).round() as i64, self.area)
    }
}

fn ratio(a: f64, b: f64) -> f64 {
    let (lo, hi) = (a.min(b), a.max(b));
    if hi > 0.0 {
        lo / hi
    } else {
        1.0
    }
}

/// Finds counterpart faces between different parts, best first.
pub fn find_face_matches(faces: &[Vec<PlanarFace>], opts: &MatchOptions) -> Vec<FaceMatch> {
    // Pre-filter on area, perimeter and principal moments.
    let mut cand: Vec<(f64, FaceRef, FaceRef)> = Vec::new();
    let lim = 1.0 - opts.area_rel_tol;
    for i in 0..faces.len() {
        for j in i + 1..faces.len() {
            for (fi, a) in faces[i].iter().enumerate() {
                for (fj, b) in faces[j].iter().enumerate() {
                    let (ra, rp) = (ratio(a.area, b.area), ratio(a.perimeter, b.perimeter));
                    let rm =
                        ratio(a.moments[0], b.moments[0]).min(ratio(a.moments[1], b.moments[1]));
                    if ra >= lim && rp >= lim && rm >= 1.0 - 3.0 * opts.area_rel_tol {
                        cand.push((
                            ra * rp * rm,
                            FaceRef { part: i, face: fi },
                            FaceRef { part: j, face: fj },
                        ));
                    }
                }
            }
        }
    }
    cand.sort_by(|x, y| y.0.total_cmp(&x.0));
    let mut used: std::collections::HashMap<FaceRef, usize> = std::collections::HashMap::new();
    let mut out = Vec::new();
    for (_, a, b) in cand {
        if used.get(&a).copied().unwrap_or(0) >= opts.max_pairs_per_face
            || used.get(&b).copied().unwrap_or(0) >= opts.max_pairs_per_face
        {
            continue;
        }
        *used.entry(a).or_default() += 1;
        *used.entry(b).or_default() += 1;
        let (fa, fb) = (&faces[a.part][a.face], &faces[b.part][b.face]);
        if let Some(fit) = register_faces(fa, fb, &opts.register) {
            if fit.quality >= opts.min_quality {
                out.push(FaceMatch {
                    a,
                    b,
                    fit,
                    area: fa.area.min(fb.area),
                });
            }
        }
    }
    out.sort_by(|x, y| {
        let (rx, ry) = (x.rank(), y.rank());
        ry.0.cmp(&rx.0).then(ry.1.total_cmp(&rx.1))
    });
    out
}

/// One step of the assembly order: `part` (with everything already attached to it, `moved`) is
/// laid with `part_face` onto `onto_face` of `onto`.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub part: usize,
    pub onto: usize,
    pub part_face: usize,
    pub onto_face: usize,
    pub quality: f64,
    pub rms: f64,
    pub ambiguous_rotation: bool,
    pub moved: Vec<usize>,
}

/// Why a candidate match was not used.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Conflict {
    /// One of the faces was already used by a better match.
    FaceTaken {
        a: FaceRef,
        b: FaceRef,
        quality: f64,
    },
    /// Joining would make the bodies penetrate each other.
    Collision { a: FaceRef, b: FaceRef, depth: f64 },
    /// Both parts are already placed and the match disagrees with their placement by `deviation` mm.
    Inconsistent {
        a: FaceRef,
        b: FaceRef,
        deviation: f64,
    },
    /// The faces only fit if one part is mirrored.
    MirroredPart {
        a: FaceRef,
        b: FaceRef,
        quality: f64,
    },
}

/// Proposed arrangement.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Proposal {
    /// Placement per part in the frame of the anchor part (or of the `fixed` placements).
    pub transforms: Vec<Option<Transform>>,
    /// Assembly order.
    pub steps: Vec<Step>,
    /// Matches between already joined parts that agree with the arrangement (loop closures).
    pub confirmations: usize,
    pub conflicts: Vec<Conflict>,
    pub unplaced: Vec<usize>,
    /// Overall quality 0..1: mean step quality times the share of placed parts.
    pub quality: f64,
    pub warnings: Vec<Warning>,
    /// Faces per part that the references in `steps` / `conflicts` / `candidates` point into.
    pub faces: Vec<Vec<PlanarFace>>,
    /// All candidate matches, best first.
    pub candidates: Vec<FaceMatch>,
}

/// Proposes an arrangement from matching cut faces.
///
/// `fixed` may hold placements that are already known (for example from
/// [`assemble_by_origin`](crate::auto::assemble_by_origin)); those parts form the immovable core
/// and the remaining parts are attached to them or to each other.
pub fn propose_arrangement(
    parts: &[Part],
    fixed: Option<&[Option<Transform>]>,
    opts: &MatchOptions,
) -> Proposal {
    let n = parts.len();
    let faces: Vec<Vec<PlanarFace>> = parts
        .iter()
        .map(|p| extract_planar_faces(&p.mesh, &opts.faces))
        .collect();
    let candidates = find_face_matches(&faces, opts);
    let mut world: Vec<Transform> = vec![Transform::IDENTITY; n];
    let mut comp: Vec<usize> = (0..n).collect();
    let mut is_fixed = vec![false; n];
    let mut fixed_comp = None;
    if let Some(fx) = fixed {
        for i in 0..n.min(fx.len()) {
            if let Some(t) = fx[i] {
                world[i] = t;
                is_fixed[i] = true;
                comp[i] = *fixed_comp.get_or_insert(i);
            }
        }
    }
    let mut placed: Vec<Placed> = parts
        .iter()
        .zip(&world)
        .map(|(p, w)| Placed::new(&p.mesh, *w))
        .collect();
    let mut face_used: std::collections::HashSet<FaceRef> = std::collections::HashSet::new();
    let mut out = Proposal {
        faces,
        ..Default::default()
    };
    let limit = 2.0 * opts.register.match_tol;
    for m in &candidates {
        let (pa, pb) = (m.a.part, m.b.part);
        if m.fit.mirrored && !opts.allow_mirror {
            out.conflicts.push(Conflict::MirroredPart {
                a: m.a,
                b: m.b,
                quality: m.fit.quality,
            });
            continue;
        }
        if face_used.contains(&m.a) || face_used.contains(&m.b) {
            out.conflicts.push(Conflict::FaceTaken {
                a: m.a,
                b: m.b,
                quality: m.fit.quality,
            });
            continue;
        }
        // Where B would have to be for this match, given A's current placement.
        let want_b = world[pa].after(&m.fit.transform);
        if comp[pa] == comp[pb] {
            let fb = &out.faces[pb][m.b.face];
            let dev = fb
                .loops
                .iter()
                .flat_map(|l| l.points.iter())
                .map(|&p| dist(want_b.apply(p), world[pb].apply(p)))
                .fold(0.0, f64::max);
            if dev <= limit {
                out.confirmations += 1;
                face_used.insert(m.a);
                face_used.insert(m.b);
            } else {
                out.conflicts.push(Conflict::Inconsistent {
                    a: m.a,
                    b: m.b,
                    deviation: dev,
                });
            }
            continue;
        }
        // Move the smaller component (never the fixed one).
        let size = |c: usize| comp.iter().filter(|&&x| x == c).count();
        let move_b = if Some(comp[pb]) == fixed_comp {
            false
        } else if Some(comp[pa]) == fixed_comp {
            true
        } else {
            size(comp[pb]) <= size(comp[pa])
        };
        let (mover, target, delta) = if move_b {
            let Some(inv) = world[pb].inverse() else {
                continue;
            };
            (pb, pa, want_b.after(&inv))
        } else {
            let (Some(tinv), Some(inv)) = (m.fit.transform.inverse(), world[pa].inverse()) else {
                continue;
            };
            (pa, pb, world[pb].after(&tinv).after(&inv))
        };
        let (cm, ct) = (comp[mover], comp[target]);
        let moved: Vec<usize> = (0..n).filter(|&i| comp[i] == cm).collect();
        let old: Vec<Transform> = moved.iter().map(|&i| world[i]).collect();
        for &i in &moved {
            world[i] = delta.after(&world[i]);
            placed[i].set_transform(world[i]);
        }
        if opts.check_collisions {
            let mut depth: f64 = 0.0;
            for &i in &moved {
                for j in (0..n).filter(|&j| comp[j] == ct) {
                    depth = depth.max(penetration(&placed[i], &placed[j], &opts.tolerance));
                }
            }
            if depth > opts.tolerance.max_overlap.max(limit) {
                for (k, &i) in moved.iter().enumerate() {
                    world[i] = old[k];
                    placed[i].set_transform(old[k]);
                }
                out.conflicts.push(Conflict::Collision {
                    a: m.a,
                    b: m.b,
                    depth,
                });
                continue;
            }
        }
        for &i in &moved {
            comp[i] = ct;
        }
        face_used.insert(m.a);
        face_used.insert(m.b);
        let (mf, tf) = if move_b {
            (m.b.face, m.a.face)
        } else {
            (m.a.face, m.b.face)
        };
        if m.fit.symmetry_order > 1 {
            out.warnings.push(Warning::AmbiguousRotation {
                a: target,
                b: mover,
                order: m.fit.symmetry_order,
            });
        }
        if m.fit.mirrored {
            out.warnings.push(Warning::Mirrored { part: pb });
        }
        out.steps.push(Step {
            part: mover,
            onto: target,
            part_face: mf,
            onto_face: tf,
            quality: m.fit.quality,
            rms: m.fit.rms,
            ambiguous_rotation: m.fit.symmetry_order > 1,
            moved,
        });
    }
    // Main component: the fixed one, otherwise the one with most parts (largest volume on ties).
    let main = fixed_comp.unwrap_or_else(|| {
        let mut best = (0usize, 0.0f64, 0usize);
        for c in 0..n {
            let members: Vec<usize> = (0..n).filter(|&i| comp[i] == c).collect();
            let vol: f64 = members
                .iter()
                .map(|&i| parts[i].mesh.signed_volume().abs())
                .sum();
            if members.len() > best.0 || (members.len() == best.0 && vol > best.1) {
                best = (members.len(), vol, c);
            }
        }
        best.2
    });
    // Anchor: largest part of the main component that is not mirrored; it gets the identity.
    let mut norm = Transform::IDENTITY;
    let mut anchor = None;
    if fixed_comp.is_none() {
        let vol = |i: usize| parts[i].mesh.signed_volume().abs();
        let members = || (0..n).filter(|&i| comp[i] == main);
        anchor = members()
            .filter(|&i| !world[i].mirrors())
            .max_by(|&a, &b| vol(a).total_cmp(&vol(b)))
            .or_else(|| members().max_by(|&a, &b| vol(a).total_cmp(&vol(b))));
        if let Some(a) = anchor {
            norm = world[a].inverse().unwrap_or(Transform::IDENTITY);
        }
    }
    out.transforms = (0..n)
        .map(|i| {
            (comp[i] == main).then(|| {
                if anchor == Some(i) {
                    Transform::IDENTITY
                } else {
                    norm.after(&world[i])
                }
            })
        })
        .collect();
    out.unplaced = (0..n).filter(|&i| comp[i] != main).collect();
    for &i in &out.unplaced {
        out.warnings.push(Warning::Unplaced { part: i });
    }
    // Steps that ended up outside the main component are not part of the proposal's order.
    out.steps.retain(|s| comp[s.part] == main);
    let mean_q = if out.steps.is_empty() {
        1.0
    } else {
        out.steps.iter().map(|s| s.quality).sum::<f64>() / out.steps.len() as f64
    };
    out.quality = if n == 0 {
        0.0
    } else {
        mean_q * (n - out.unplaced.len()) as f64 / n as f64
    };
    out.candidates = candidates;
    out
}
