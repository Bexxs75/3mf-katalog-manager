//! Placement of connectors on a cut face: count by area, even distribution, manual points.
//!
//! Everything here is deterministic: no random numbers, no hash-order dependence.

use crate::consts::*;
use crate::geom2::{dist, dist_convex_convex, dist_segment_convex, Region2, P2};
use crate::shape::{ConnectorShape, ConnectorSpec, Placement, SpecError};

/// How many connectors a face should get.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CountRule {
    /// Exactly this many (fewer if they do not fit).
    Fixed(usize),
    /// One connector per `cm2` of cut face, at least one: `max(1, floor(area / cm2))`.
    AreaPerConnector { cm2: f64 },
    /// As many connectors as needed so that their cross-sections cover `percent` of the face,
    /// at least one: `max(1, round(area * percent / 100 / cross_section))`.
    Coverage { percent: f64 },
}

/// Rules for placing connectors on a face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacementParams {
    pub count: CountRule,
    /// Minimum material between a socket and the face outline or a hole.
    pub min_wall_mm: f64,
    /// Minimum material between two sockets.
    pub min_spacing_mm: f64,
    /// Rotation of automatically placed connectors about the face normal (radians).
    pub rotation: f64,
    /// Hard upper bound for automatic placement.
    pub max_count: usize,
}

impl Default for PlacementParams {
    fn default() -> Self {
        Self {
            count: CountRule::AreaPerConnector {
                cm2: DEFAULT_AREA_PER_CONNECTOR_CM2,
            },
            min_wall_mm: DEFAULT_MIN_WALL_MM,
            min_spacing_mm: DEFAULT_MIN_SPACING_MM,
            rotation: 0.0,
            max_count: MAX_CONNECTORS_PER_FACE,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacementResult {
    /// Sorted by `v`, then `u`, so numbering is stable.
    pub placements: Vec<Placement>,
    /// Number asked for by the count rule (after `max_count`); `placements` may be shorter
    /// when the face is too small.
    pub requested: usize,
    pub face_area_mm2: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlacementError {
    Spec(SpecError),
    /// The point is not on the cut face.
    OutsideFace,
    /// The socket would come closer than the minimum wall to the outline or a hole.
    TooCloseToEdge {
        distance_mm: f64,
        required_mm: f64,
    },
    /// The socket would come closer than the minimum spacing to connector `index`.
    TooCloseToConnector {
        index: usize,
        distance_mm: f64,
        required_mm: f64,
    },
    /// The caller-supplied check (for example the 3D depth check) rejected the point.
    Rejected,
}

impl std::fmt::Display for PlacementError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Spec(e) => write!(f, "{e}"),
            Self::OutsideFace => write!(f, "the point is not on the cut face"),
            Self::TooCloseToEdge {
                distance_mm,
                required_mm,
            } => {
                write!(
                    f,
                    "only {distance_mm:.2} mm to the edge, {required_mm:.2} mm required"
                )
            }
            Self::TooCloseToConnector {
                index,
                distance_mm,
                required_mm,
            } => {
                write!(
                    f,
                    "only {distance_mm:.2} mm to connector {index}, {required_mm:.2} mm required"
                )
            }
            Self::Rejected => write!(f, "the connector does not fit into the part at this point"),
        }
    }
}

impl std::error::Error for PlacementError {}

/// Number of connectors requested by `rule` for a face of `face_area_mm2` (before `max_count`).
pub fn target_count(face_area_mm2: f64, spec: &ConnectorSpec, rule: CountRule) -> usize {
    if spec.shape == ConnectorShape::None
        || face_area_mm2.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
    {
        return 0;
    }
    let clamp = |x: f64| {
        if x.is_finite() && x >= 1.0 {
            x.min(1e6) as usize
        } else {
            1
        }
    };
    match rule {
        CountRule::Fixed(n) => n,
        CountRule::AreaPerConnector { cm2 } => clamp((face_area_mm2 / 100.0 / cm2).floor()),
        CountRule::Coverage { percent } => {
            clamp((face_area_mm2 * percent / 100.0 / spec.cross_section_area()).round())
        }
    }
}

/// Connector size (see `ConnectorShape`) for which `count` connectors cover `percent` of the face.
/// The result is not clamped to the valid size range.
pub fn size_for_coverage(
    spec: &ConnectorSpec,
    face_area_mm2: f64,
    percent: f64,
    count: usize,
) -> f64 {
    let unit = ConnectorSpec {
        size_mm: 1.0,
        ..*spec
    }
    .cross_section_area();
    if unit <= 0.0 || count == 0 {
        return 0.0;
    }
    (face_area_mm2 * percent / 100.0 / count as f64 / unit)
        .max(0.0)
        .sqrt()
}

/// Socket cross-section of a placed connector in face coordinates (convex, counter-clockwise).
pub fn footprint(spec: &ConnectorSpec, placement: &Placement) -> Result<Vec<P2>, SpecError> {
    Ok(spec
        .socket_profile(placement.rotation)?
        .iter()
        .map(|p| [p[0] + placement.pos[0], p[1] + placement.pos[1]])
        .collect())
}

/// Distance between a socket footprint and the nearest outline or hole edge.
pub fn edge_distance(region: &Region2, footprint: &[P2]) -> f64 {
    region
        .segments()
        .map(|(a, b)| dist_segment_convex(a, b, footprint))
        .fold(f64::INFINITY, f64::min)
}

struct Samples {
    /// Admissible connector centres.
    pts: Vec<P2>,
    /// All grid points on the face (the density that Lloyd relaxation balances).
    face: Vec<P2>,
    need: f64,
}

/// Grid samples whose surrounding circle of radius `need` stays inside the face ("inner offset"
/// of the face evaluated through the boundary distance field), plus the pole of inaccessibility
/// so that faces narrower than the grid step still get their widest spot.
fn feasible_samples(region: &Region2, need: f64, extra: &dyn Fn(P2) -> bool) -> Samples {
    let (lo, hi) = region.bbox();
    let step = ((hi[0] - lo[0]).max(hi[1] - lo[1]) / PLACEMENT_GRID_CELLS as f64).max(1e-6);
    let (nx, ny) = (
        ((hi[0] - lo[0]) / step).ceil() as usize,
        ((hi[1] - lo[1]) / step).ceil() as usize,
    );
    let ok = |p: P2| region.contains(p) && region.boundary_distance(p) >= need && extra(p);
    let mut pts = Vec::new();
    let mut face = Vec::new();
    let (pole, _) = region.pole_of_inaccessibility();
    if ok(pole) {
        pts.push(pole);
    }
    for iy in 0..ny {
        for ix in 0..nx {
            let p = [
                lo[0] + (ix as f64 + 0.5) * step,
                lo[1] + (iy as f64 + 0.5) * step,
            ];
            if !region.contains(p) {
                continue;
            }
            face.push(p);
            if region.boundary_distance(p) >= need && extra(p) {
                pts.push(p);
            }
        }
    }
    Samples { pts, face, need }
}

fn min_pair_distance(sites: &[P2]) -> f64 {
    let mut m = f64::INFINITY;
    for i in 0..sites.len() {
        for j in i + 1..sites.len() {
            m = m.min(dist(sites[i], sites[j]));
        }
    }
    m
}

/// Automatic placement, see [`place_auto_with`].
pub fn place_auto(
    region: &Region2,
    spec: &ConnectorSpec,
    params: &PlacementParams,
) -> Result<PlacementResult, SpecError> {
    place_auto_with(region, spec, params, &|_| true)
}

/// Distributes connectors evenly over the face.
///
/// 1. The count comes from `params.count` and the face area.
/// 2. A connector centre is admissible if its circumscribed footprint circle keeps
///    `min_wall_mm` from the outline and all holes and `extra` accepts it (hook for the 3D
///    depth check). Using the circle makes the result independent of the rotation.
/// 3. Farthest-point seeding (starting at the widest spot of the face) picks centres that are
///    at least `2 * footprint_radius + min_spacing_mm` apart; if fewer fit, fewer are returned.
/// 4. Lloyd relaxation evens the distribution out: every connector moves to the centroid of the
///    part of the face nearest to it (or the nearest admissible spot); a relaxed layout is only
///    kept if it still satisfies every rule.
///
/// `ConnectorShape::None` yields an empty result.
pub fn place_auto_with(
    region: &Region2,
    spec: &ConnectorSpec,
    params: &PlacementParams,
    extra: &dyn Fn(P2) -> bool,
) -> Result<PlacementResult, SpecError> {
    let face_area_mm2 = region.area();
    let empty = |requested| PlacementResult {
        placements: Vec::new(),
        requested,
        face_area_mm2,
    };
    if spec.shape == ConnectorShape::None {
        return Ok(empty(0));
    }
    let radius = spec.footprint_radius(params.rotation)?;
    let requested = target_count(face_area_mm2, spec, params.count).min(params.max_count);
    if requested == 0 {
        return Ok(empty(0));
    }
    let samples = feasible_samples(region, radius + params.min_wall_mm.max(0.0), extra);
    let pts = &samples.pts;
    if pts.is_empty() {
        return Ok(empty(requested));
    }
    let min_dist = 2.0 * radius + params.min_spacing_mm.max(0.0);

    // Farthest-point seeding; sample 0 is the pole of inaccessibility when it is admissible.
    let mut first = 0;
    let mut best = f64::NEG_INFINITY;
    for (i, &p) in pts.iter().enumerate() {
        let d = region.boundary_distance(p);
        if d > best {
            best = d;
            first = i;
        }
    }
    let mut sites = vec![pts[first]];
    let mut nearest: Vec<f64> = pts.iter().map(|&p| dist(p, pts[first])).collect();
    while sites.len() < requested {
        let mut pick = 0;
        for i in 1..pts.len() {
            if nearest[i] > nearest[pick] {
                pick = i;
            }
        }
        if nearest[pick] < min_dist {
            break;
        }
        sites.push(pts[pick]);
        for (i, &p) in pts.iter().enumerate() {
            nearest[i] = nearest[i].min(dist(p, pts[pick]));
        }
    }

    // Lloyd relaxation: balance the whole face between the connectors, but keep every
    // connector on an admissible spot.
    let admissible =
        |p: P2| region.contains(p) && region.boundary_distance(p) >= samples.need && extra(p);
    let seeded = sites.clone();
    for _ in 0..LLOYD_ITERATIONS {
        let mut sum = vec![[0.0f64; 2]; sites.len()];
        let mut cnt = vec![0usize; sites.len()];
        for &p in &samples.face {
            let mut o = 0;
            let mut od = f64::INFINITY;
            for (s, &q) in sites.iter().enumerate() {
                let d = dist(p, q);
                if d < od {
                    od = d;
                    o = s;
                }
            }
            sum[o][0] += p[0];
            sum[o][1] += p[1];
            cnt[o] += 1;
        }
        let mut moved: f64 = 0.0;
        for s in 0..sites.len() {
            if cnt[s] == 0 {
                continue;
            }
            let c = [sum[s][0] / cnt[s] as f64, sum[s][1] / cnt[s] as f64];
            let target = if admissible(c) {
                c
            } else {
                // Centroid too close to an edge or outside (concave cell): nearest admissible sample.
                let mut t = sites[s];
                let mut td = f64::INFINITY;
                for &p in pts {
                    if dist(p, c) < td {
                        td = dist(p, c);
                        t = p;
                    }
                }
                t
            };
            moved = moved.max(dist(target, sites[s]));
            sites[s] = target;
        }
        if moved < 1e-9 {
            break;
        }
    }
    if min_pair_distance(&sites) < min_dist {
        sites = seeded;
    }

    sites.sort_by(|a, b| a[1].total_cmp(&b[1]).then(a[0].total_cmp(&b[0])));
    let placements = sites
        .into_iter()
        .map(|pos| Placement {
            pos,
            rotation: params.rotation,
        })
        .collect();
    Ok(PlacementResult {
        placements,
        requested,
        face_area_mm2,
    })
}

/// Checks a manually picked point (a click on the cut face, already in face coordinates).
///
/// Unlike automatic placement this tests the exact rotated socket outline instead of its
/// circumscribed circle, so a connector may sit closer to an edge it is parallel to.
/// `extra` is the hook for the 3D depth check.
pub fn check_manual(
    region: &Region2,
    spec: &ConnectorSpec,
    params: &PlacementParams,
    existing: &[Placement],
    candidate: Placement,
    extra: &dyn Fn(P2) -> bool,
) -> Result<Placement, PlacementError> {
    let fp = footprint(spec, &candidate).map_err(PlacementError::Spec)?;
    if !candidate.pos[0].is_finite()
        || !candidate.pos[1].is_finite()
        || !candidate.rotation.is_finite()
    {
        return Err(PlacementError::OutsideFace);
    }
    if !region.contains(candidate.pos) || fp.iter().any(|&p| !region.contains(p)) {
        return Err(PlacementError::OutsideFace);
    }
    let edge = edge_distance(region, &fp);
    if edge < params.min_wall_mm {
        return Err(PlacementError::TooCloseToEdge {
            distance_mm: edge,
            required_mm: params.min_wall_mm,
        });
    }
    for (index, other) in existing.iter().enumerate() {
        let d = dist_convex_convex(&fp, &footprint(spec, other).map_err(PlacementError::Spec)?);
        if d < params.min_spacing_mm {
            return Err(PlacementError::TooCloseToConnector {
                index,
                distance_mm: d,
                required_mm: params.min_spacing_mm,
            });
        }
    }
    if !extra(candidate.pos) {
        return Err(PlacementError::Rejected);
    }
    Ok(candidate)
}

/// Nearest admissible position to `point` (for snapping a click that does not fit), using the
/// same conservative rule as automatic placement. `None` if the connector fits nowhere.
pub fn nearest_valid(
    region: &Region2,
    spec: &ConnectorSpec,
    params: &PlacementParams,
    existing: &[Placement],
    point: P2,
    rotation: f64,
    extra: &dyn Fn(P2) -> bool,
) -> Result<Option<Placement>, SpecError> {
    let radius = spec.footprint_radius(rotation)?;
    let mut radii = Vec::with_capacity(existing.len());
    for e in existing {
        radii.push(spec.footprint_radius(e.rotation)?);
    }
    let samples = feasible_samples(region, radius + params.min_wall_mm.max(0.0), extra);
    let mut best: Option<(f64, P2)> = None;
    for &p in &samples.pts {
        let d = dist(p, point);
        if best.is_some_and(|(bd, _)| d >= bd) {
            continue;
        }
        if existing
            .iter()
            .zip(&radii)
            .all(|(e, r)| dist(p, e.pos) >= radius + r + params.min_spacing_mm.max(0.0))
        {
            best = Some((d, p));
        }
    }
    Ok(best.map(|(_, pos)| Placement { pos, rotation }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(w: f64, h: f64) -> Region2 {
        Region2::new(vec![[0., 0.], [w, 0.], [w, h], [0., h]], vec![]).unwrap()
    }

    #[test]
    fn count_rules() {
        let spec = ConnectorSpec::default();
        assert_eq!(
            target_count(1000.0, &spec, CountRule::AreaPerConnector { cm2: 4.0 }),
            2
        );
        assert_eq!(
            target_count(100.0, &spec, CountRule::AreaPerConnector { cm2: 4.0 }),
            1
        );
        assert_eq!(target_count(1000.0, &spec, CountRule::Fixed(7)), 7);
        // 10 % of 1000 mm² = 100 mm², cylinder d=5 has about 19.5 mm² -> 5
        assert_eq!(
            target_count(1000.0, &spec, CountRule::Coverage { percent: 10.0 }),
            5
        );
        let none = ConnectorSpec {
            shape: ConnectorShape::None,
            ..spec
        };
        assert_eq!(target_count(1000.0, &none, CountRule::Fixed(3)), 0);
        let s = size_for_coverage(&spec, 1000.0, 10.0, 5);
        let sized = ConnectorSpec { size_mm: s, ..spec };
        assert!((5.0 * sized.cross_section_area() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn rectangle_gets_even_layout() {
        let r = rect(60.0, 20.0);
        let spec = ConnectorSpec::default();
        let res = place_auto(&r, &spec, &PlacementParams::default()).unwrap();
        assert_eq!(res.requested, 3);
        assert_eq!(res.placements.len(), 3);
        let mut xs: Vec<f64> = res.placements.iter().map(|p| p.pos[0]).collect();
        xs.sort_by(f64::total_cmp);
        // Lloyd on a 3:1 rectangle converges to three cells of width 20.
        for (x, want) in xs.iter().zip([10.0, 30.0, 50.0]) {
            assert!((x - want).abs() < 1.5, "x = {x}, want about {want}");
        }
        for p in &res.placements {
            assert!((p.pos[1] - 10.0).abs() < 1.0);
        }
    }

    #[test]
    fn too_small_face_gets_nothing_and_narrow_face_one() {
        let spec = ConnectorSpec::default();
        let res = place_auto(&rect(4.0, 4.0), &spec, &PlacementParams::default()).unwrap();
        assert!(res.placements.is_empty() && res.requested == 1);
        // 8.01 mm wide strip: only the centre line is admissible (needs 2.5+0.2+1.2 per side... 7.8)
        let res = place_auto(&rect(8.0, 300.0), &spec, &PlacementParams::default()).unwrap();
        assert!(!res.placements.is_empty());
    }

    #[test]
    fn manual_checks() {
        let r = rect(40.0, 40.0);
        let spec = ConnectorSpec {
            shape: ConnectorShape::Cuboid,
            ..Default::default()
        };
        let params = PlacementParams::default();
        let yes = &|_: P2| true;
        let at = |x: f64, y: f64| Placement {
            pos: [x, y],
            rotation: 0.0,
        };
        let first = check_manual(&r, &spec, &params, &[], at(20.0, 20.0), yes).unwrap();
        assert_eq!(
            check_manual(&r, &spec, &params, &[], at(50.0, 20.0), yes),
            Err(PlacementError::OutsideFace)
        );
        // Square socket half width 2.7: at x = 3.9 the wall is exactly 1.2 -> fits; at 3.8 it does not.
        assert!(check_manual(&r, &spec, &params, &[], at(3.95, 20.0), yes).is_ok());
        assert!(matches!(
            check_manual(&r, &spec, &params, &[], at(3.8, 20.0), yes),
            Err(PlacementError::TooCloseToEdge { .. })
        ));
        assert!(matches!(
            check_manual(&r, &spec, &params, &[first], at(26.0, 20.0), yes),
            Err(PlacementError::TooCloseToConnector { index: 0, .. })
        ));
        assert!(check_manual(&r, &spec, &params, &[first], at(27.5, 20.0), yes).is_ok());
        assert_eq!(
            check_manual(&r, &spec, &params, &[], at(20.0, 20.0), &|_| false),
            Err(PlacementError::Rejected)
        );
        let snapped = nearest_valid(&r, &spec, &params, &[first], [21.0, 20.0], 0.0, yes)
            .unwrap()
            .unwrap();
        assert!(check_manual(&r, &spec, &params, &[first], snapped, yes).is_ok());
    }
}
