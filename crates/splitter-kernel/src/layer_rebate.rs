//! Transactional connections. Placement uses original surface edges; access uses swept
//! solids, never centre rays or a convex hull of a complete (possibly concave) insert.
use super::*;
use std::collections::{BTreeSet, VecDeque};

const CONTACT: f64 = 1e-6;
/// Largest single piece and largest total of lip material that may be missing after the socket cut
/// and still count as a numerical seam (mm³).
const SEAM_PIECE: f64 = 0.01;
const SEAM_TOTAL: f64 = 0.05;

/// True when `missing` consists only of seam slivers: every piece is tiny and all together stay small.
fn only_seam_slivers(missing: &Manifold) -> bool {
    let pieces = missing.decompose();
    let volumes: Vec<f64> = pieces.iter().map(|p| p.volume().abs()).collect();
    volumes.iter().all(|v| *v <= SEAM_PIECE) && volumes.iter().sum::<f64>() <= SEAM_TOTAL
}
const MAX_EDGES: usize = 4096;
const MAX_FLOOD_CELLS: usize = 200_000;

pub(super) fn valid(cfg: &LayerConfig) -> bool {
    [
        (cfg.lip_mm, 0.1, 10.0),
        (cfg.rebate_width_mm, 0.1, 20.0),
        (cfg.rebate_clearance_mm, 0.1, 1.0),
    ]
    .into_iter()
    .all(|(v, a, b)| v.is_finite() && (a..=b).contains(&v))
}

fn empty(m: &Manifold) -> Result<bool, KernelError> {
    let v = m.volume();
    if !v.is_finite() {
        return Err(failed("non-finite rebate volume"));
    }
    Ok(v.abs() <= CONTACT)
}

pub(super) fn conflict(
    a: &Manifold,
    b: &Manifold,
    gap: f64,
    work: &LayerWork<'_>,
) -> Result<bool, KernelError> {
    if !empty(&work.eval(a.intersection(b))?)? {
        return Ok(true);
    }
    if gap <= 0.0 || b.is_empty() {
        return Ok(false);
    }
    let distance = a.min_gap(b, gap);
    work.check()?;
    if !distance.is_finite() {
        return Err(failed("non-finite rebate gap"));
    }
    Ok(distance + 1e-7 < gap)
}

/// The union of the start solid and all swept boundary triangles is its exact linear
/// sweep, including concavities and holes. Endpoint-only checks would miss narrow walls.
pub(super) fn sweep(
    body: &Manifold,
    displacement: Vec3,
    work: &LayerWork<'_>,
) -> Result<Manifold, KernelError> {
    let body = work.eval(body.as_original().simplify(0.0))?;
    let mesh = from_manifold(&body, &Default::default())?.mesh;
    if mesh.triangles.len() > MAX_POCKET_FACES {
        return Err(KernelError::ResourceLimit("rebate_sweep_faces".into()));
    }
    let mut batches = vec![body.clone()];
    let mut batch = Vec::new();
    for t in 0..mesh.triangles.len() {
        work.check()?;
        let c = mesh.corners(t);
        let points: Vec<_> = c
            .into_iter()
            .chain(c.map(|p| add(p, displacement)))
            .collect();
        let hull = Manifold::hull_pts(&points);
        if !hull.is_empty() {
            batch.push(hull);
        }
        if batch.len() == SWEEP_BATCH {
            batches.push(work.union(&batch)?);
            batch.clear();
        }
    }
    if !batch.is_empty() {
        batches.push(work.union(&batch)?);
    }
    work.union(&batches)
}

fn moved(m: &Manifold, v: Vec3) -> Manifold {
    m.translate(v[0], v[1], v[2])
}

fn inside(m: &Manifold, p: Vec3, reach: f64) -> bool {
    m.ray_cast(p, add(p, [reach, 0.0, 0.0]))
        .into_iter()
        .filter(|h| h.distance > 1e-9)
        .min_by(|a, b| a.distance.total_cmp(&b.distance))
        .is_some_and(|h| h.normal[0] > 0.0)
}

/// One millimetre lattice, used only to reject disconnected cavities. Segment checks
/// between cell centres prevent a thin wall from leaking between occupied samples.
fn exterior_connected(
    model: &Manifold,
    start: Vec3,
    work: &LayerWork<'_>,
) -> Result<bool, KernelError> {
    let bounds = model
        .bounding_box()
        .ok_or_else(|| failed("empty access model"))?;
    let lo = bounds.min();
    let hi = bounds.max();
    let reach = length(sub(hi, lo)) + 4.0;
    if inside(model, start, reach) {
        return Ok(false);
    }
    let mut seen = BTreeSet::from([[0_i32; 3]]);
    let mut queue = VecDeque::from([[0_i32; 3]]);
    while let Some(cell) = queue.pop_front() {
        work.check()?;
        let p = add(start, cell.map(f64::from));
        if (0..3).any(|k| p[k] < lo[k] - 1.0 || p[k] > hi[k] + 1.0) {
            return Ok(true);
        }
        for axis in 0..3 {
            for sign in [-1, 1] {
                let mut next = cell;
                next[axis] += sign;
                if !seen.insert(next) {
                    continue;
                }
                if seen.len() > MAX_FLOOD_CELLS {
                    return Ok(false);
                }
                let q = add(start, next.map(f64::from));
                if model.ray_cast(p, q).is_empty() && !inside(model, q, reach) {
                    queue.push_back(next);
                }
            }
        }
    }
    Ok(false)
}

fn escape(
    body: &Manifold,
    base: &Manifold,
    inward: Vec3,
    diagonal: f64,
    cfg: &LayerConfig,
    work: &LayerWork<'_>,
) -> Result<bool, KernelError> {
    let first = scale(inward, cfg.rebate_clearance_mm + cfg.lip_mm + 0.5);
    if !empty(&work.eval(sweep(body, first, work)?.intersection(base))?)? {
        return Ok(false);
    }
    let start = work.eval(moved(body, first))?;
    // Equal-area Fibonacci directions on the specified 60-degree spherical cap.
    let axis = if inward[0].abs() < 0.8 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(inward, axis));
    let v = cross(inward, u);
    let golden = std::f64::consts::PI * (3.0 - 5.0_f64.sqrt());
    for i in 0..64 {
        work.check()?;
        let z = 1.0 - 0.5 * (i as f64 + 0.5) / 64.0;
        let r = (1.0 - z * z).sqrt();
        let angle = golden * i as f64;
        let direction = add(
            scale(inward, z),
            add(scale(u, r * angle.cos()), scale(v, r * angle.sin())),
        );
        if empty(&work.eval(sweep(&start, scale(direction, diagonal), work)?.intersection(base))?)?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

struct Edge {
    a: u32,
    b: u32,
    normal: Vec3,
    outward: Vec3,
}
pub(super) struct Border {
    mesh: Mesh,
    edges: Vec<Edge>,
    normals: BTreeMap<u32, Vec3>,
    sides: BTreeMap<u32, Vec3>,
    pub(super) inward: Vec3,
    deviation: f64,
    centre: Vec3,
}

pub(super) fn border(
    island: &Manifold,
    color: u32,
    runs: &crate::manifold_kernel::RunMap,
    work: &LayerWork<'_>,
) -> Result<Border, KernelError> {
    let piece = from_manifold(island, runs)?;
    let mesh = piece.mesh;
    let mut edges = BTreeMap::<(u32, u32), Vec<Edge>>::new();
    let mut normals = BTreeMap::new();
    let mut face_normals = Vec::new();
    let mut weighted = [0.0; 3];
    let mut centre = [0.0; 3];
    let mut area = 0.0;
    for t in 0..mesh.triangles.len() {
        work.check()?;
        if !piece.faces[t].is_surface() || mesh.tri_attr[t] != color {
            continue;
        }
        let c = mesh.corners(t);
        let w = cross(sub(c[1], c[0]), sub(c[2], c[0]));
        let n = normalize(w);
        let a = length(w) / 2.0;
        if a < 1e-10 {
            continue;
        }
        weighted = add(weighted, w);
        centre = add(centre, scale(add(add(c[0], c[1]), c[2]), a / 3.0));
        area += a;
        face_normals.push(n);
        let tri = mesh.triangles[t];
        for vertex in tri {
            let entry = normals.entry(vertex).or_insert([0.0; 3]);
            *entry = add(*entry, w);
        }
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            edges.entry((a.min(b), a.max(b))).or_default().push(Edge {
                a,
                b,
                normal: n,
                outward: normalize(cross(
                    sub(mesh.positions[b as usize], mesh.positions[a as usize]),
                    n,
                )),
            });
        }
    }
    let edges: Vec<_> = edges
        .into_values()
        .filter(|v| v.len() == 1)
        .flatten()
        .collect();
    if edges.len() > MAX_EDGES {
        return Err(KernelError::ResourceLimit("rebate_edges".into()));
    }
    let n = normalize(weighted);
    let deviation = face_normals
        .iter()
        .map(|m| dot(*m, n).clamp(-1.0, 1.0).acos())
        .fold(0.0, f64::max);
    for value in normals.values_mut() {
        *value = normalize(*value);
    }
    let mut sides = BTreeMap::new();
    for e in &edges {
        for vertex in [e.a, e.b] {
            let side = sides.entry(vertex).or_insert([0.0; 3]);
            *side = add(*side, e.outward);
        }
    }
    for side in sides.values_mut() {
        *side = normalize(*side);
    }
    Ok(Border {
        mesh,
        edges,
        normals,
        sides,
        inward: scale(n, -1.0),
        deviation,
        centre: scale(centre, 1.0 / area.max(1e-12)),
    })
}

/// Shared mitered vertices follow the curved painted boundary. Each profile is (lateral,
/// inward depth); the inner tip is bevelled by equal lateral/axial distances (45 degrees).
fn strip(b: &Border, e: &Edge, profile: &[(f64, f64)], model: &Manifold) -> Option<Manifold> {
    strip_extended(b, e, profile, 0.0, model)
}

fn strip_extended(
    b: &Border,
    e: &Edge,
    profile: &[(f64, f64)],
    extension: f64,
    model: &Manifold,
) -> Option<Manifold> {
    let mut points = Vec::new();
    for vertex in [e.a, e.b] {
        let tangent = normalize(sub(
            b.mesh.positions[e.b as usize],
            b.mesh.positions[e.a as usize],
        ));
        let p = add(
            b.mesh.positions[vertex as usize],
            scale(tangent, if vertex == e.a { -extension } else { extension }),
        );
        let n = b.normals[&vertex];
        let side = b.sides[&vertex];
        let lean = dot(n, e.normal);
        let miter = dot(side, e.outward);
        if lean < 0.35 || miter < 0.35 {
            return None;
        }
        for &(lateral, depth) in profile {
            let tangent_point = add(p, scale(side, lateral / miter));
            // Locate the actual neighbouring surface, rather than extending the painted
            // tangent plane across a curved wall. Full-volume guards below remain decisive.
            let reach = lateral.abs() / miter + depth + 2.0;
            let start = add(tangent_point, scale(n, reach));
            let end = sub(tangent_point, scale(n, reach));
            let hit = model
                .ray_cast(start, end)
                .into_iter()
                .filter(|h| dot(h.normal, n) > 0.35)
                .min_by(|a, b| a.distance.total_cmp(&b.distance))?;
            points.push(sub(
                hit.position,
                scale(n, depth / dot(n, normalize(hit.normal))),
            ));
        }
    }
    Some(Manifold::hull_pts(&points))
}

/// Longest connected surviving arc, rather than the sum of scattered short tabs.
fn supported_length(b: &Border, accepted: &[bool]) -> f64 {
    let mut seen = vec![false; b.edges.len()];
    let mut best: f64 = 0.0;
    for root in 0..b.edges.len() {
        if !accepted[root] || seen[root] {
            continue;
        }
        let mut queue = vec![root];
        seen[root] = true;
        let mut sum = 0.0;
        while let Some(i) = queue.pop() {
            let e = &b.edges[i];
            sum += length(sub(
                b.mesh.positions[e.a as usize],
                b.mesh.positions[e.b as usize],
            ));
            for (j, other) in b.edges.iter().enumerate() {
                if accepted[j]
                    && !seen[j]
                    && [e.a, e.b].iter().any(|v| *v == other.a || *v == other.b)
                {
                    seen[j] = true;
                    queue.push(j);
                }
            }
        }
        best = best.max(sum);
    }
    best
}

pub(super) struct Built {
    pub(super) base: Manifold,
    pub(super) island: Manifold,
    pub(super) reserved: Manifold,
    /// The axial play had to be reduced to fit the measured wall (rebate only).
    pub(super) clearance_reduced: bool,
}

/// Enclose the *played* pocket, including its direction-cluster and simplification
/// padding. The polygon circumradius alone only encloses a planar, unsimplified
/// pocket. Project the axial padding into the local surface plane as well.
fn rim_gap(cfg: &LayerConfig) -> f64 {
    let angle = crate::clearance::MAX_CLUSTER_ANGLE;
    let tolerance = [cfg.lateral_clearance, cfg.depth_clearance]
        .into_iter()
        .filter(|v| *v > 0.0)
        .reduce(f64::min)
        .unwrap_or(0.0)
        / 20.0;
    let direction = Direction {
        normal: [0.0, 0.0, 1.0],
        tangent: [1.0, 0.0, 0.0],
        angle,
    };
    let profile = direction.profile(cfg.lateral_clearance, cfg.depth_clearance, tolerance);
    profile.radius + profile.inward.max(profile.outward) * angle.sin() + 1e-6
}

fn build(
    base: &Manifold,
    reserve: &Manifold,
    island: &Manifold,
    others: &[Manifold],
    features: &[Manifold],
    model: &Manifold,
    runs: &crate::manifold_kernel::RunMap,
    color: u32,
    cfg: &LayerConfig,
    automatic: bool,
    work: &LayerWork<'_>,
) -> Result<Result<Built, &'static str>, KernelError> {
    let b = border(island, color, runs, work)?;
    if b.edges.is_empty() || length(b.inward) < 0.5 {
        return Ok(Err("too_small"));
    }
    if automatic && b.deviation > 20.0_f64.to_radians() {
        return Ok(Err("no_access_a"));
    }
    let lip = cfg.lip_mm;
    let gap = rim_gap(cfg);
    let width = cfg.rebate_width_mm;
    // Thinnest wall behind the painted surface decides the axial play: a wall a few
    // hundredths under 2 * lip + play (measurement noise on a nominal 1.7 mm shell) still
    // gets a rebate, with the play reduced to what is left, but never below 0.05 mm.
    let full = 2.0 * lip + cfg.rebate_clearance_mm;
    // Area-weighted 2 % quantile, like the thickness report: single thin triangles (an eave
    // edge, a ridge) must not veto the whole island.
    let mut samples: Vec<(f64, f64)> = Vec::new();
    for t in 0..b.mesh.triangles.len() {
        if b.mesh.tri_attr[t] != color {
            continue;
        }
        let c = b.mesh.corners(t);
        let n = normalize(cross(sub(c[1], c[0]), sub(c[2], c[0])));
        if dot(n, scale(b.inward, -1.0)) < 0.5 {
            continue;
        }
        let centre = scale(add(add(c[0], c[1]), c[2]), 1.0 / 3.0);
        let h = first_hit(
            model,
            sub(centre, scale(n, 1e-5)),
            scale(n, -1.0),
            full + 0.01,
        )
        .map_or(f64::INFINITY, |h| h + 1e-5);
        samples.push((h, b.mesh.triangle_area(t)));
    }
    samples.sort_by(|a, c| a.0.total_cmp(&c.0));
    let total: f64 = samples.iter().map(|s| s.1).sum();
    let mut seen = 0.0;
    let mut thinnest = f64::INFINITY;
    for (h, a) in &samples {
        seen += a;
        if seen >= 0.02 * total {
            thinnest = *h;
            break;
        }
    }
    let axial = if thinnest < full - 1e-6 {
        let left = thinnest - 2.0 * lip;
        if left < 0.05 - 1e-9 {
            return Ok(Err("too_thin"));
        }
        left.min(cfg.rebate_clearance_mm)
    } else {
        cfg.rebate_clearance_mm
    };
    // Reported as a warning: the fit is tighter than requested (FALZ-002).
    let clearance_reduced = axial < cfg.rebate_clearance_mm - 1e-9;
    let top = lip + axial;
    let bottom = top + lip;
    let mut accepted = Vec::new();
    let mut lips = Vec::new();
    let mut flanges = Vec::new();
    let mut sockets = Vec::new();
    let bevel = lip.min(width);
    // Flange anchor and socket overlap the island wall slightly, so the flange never ends in uncut base.
    let anchor = 0.02;
    for e in &b.edges {
        work.check()?;
        // Reserve a full-width attachment beyond the overlap as well: a strip less than
        // 2 * width between colours cannot carry this rim.
        let guard = strip(
            &b,
            e,
            &[
                (gap, 0.0),
                (2.0 * gap + 2.0 * width, 0.0),
                (2.0 * gap + 2.0 * width, bottom),
                (gap, bottom),
            ],
            model,
        );
        let lip_body = strip(
            &b,
            e,
            &[
                (gap, 0.0),
                (gap + width, 0.0),
                (gap + width, lip),
                (gap, lip),
            ],
            model,
        );
        let flange = strip(
            &b,
            e,
            &[
                (-anchor, top),
                (gap + width, top),
                (gap + width, bottom - bevel),
                (gap + width - bevel, bottom),
                (-anchor, bottom),
            ],
            model,
        );
        // Socket opens into the cavity; its roof preserves the full lip thickness.
        let socket = strip_extended(
            &b,
            e,
            &[
                (-anchor, lip),
                (2.0 * gap + width, lip),
                (2.0 * gap + width, bottom + cfg.depth_clearance),
                (-anchor, bottom + cfg.depth_clearance),
            ],
            gap,
            model,
        );
        let (Some(guard), Some(l), Some(f), Some(s)) = (guard, lip_body, flange, socket) else {
            accepted.push(false);
            continue;
        };
        let guard = work.eval(guard)?;
        let l = work.eval(l)?;
        let f = work.eval(f)?;
        let s = work.eval(s)?;
        let available = work.eval(reserve.union(island))?;
        let mut ok = empty(&work.eval(guard.difference(reserve))?)?
            && empty(&work.eval(l.difference(base))?)?
            && empty(&work.eval(f.difference(&available))?)?;
        if ok {
            let complete = work.eval(l.union(&f))?;
            for other in others.iter().chain(features) {
                if conflict(&complete, other, gap, work)? || conflict(&s, other, 0.0, work)? {
                    ok = false;
                    break;
                }
            }
        }
        accepted.push(ok);
        if ok {
            lips.push(l);
            flanges.push(f);
            sockets.push(s);
        }
    }
    let perimeter: f64 = b
        .edges
        .iter()
        .map(|e| {
            length(sub(
                b.mesh.positions[e.a as usize],
                b.mesh.positions[e.b as usize],
            ))
        })
        .sum();
    if supported_length(&b, &accepted) + 1e-6 < perimeter * 0.5 || flanges.is_empty() {
        return Ok(Err("rebate_conflict"));
    }
    let lip_body = work.union(&lips)?;
    // Keep the original island's boundary ownership. The 0.02 mm construction
    // overlap is useful for constructing each flange, but passing its coplanar
    // back face to Union can replace original SURFACE triangles with hull caps.
    // Subtract it before joining: the shared side face still joins the solids,
    // and no original outer face has two competing provenance records.
    let flange = work.eval(work.union(&flanges)?.difference(island))?;
    let socket = work.union(&sockets)?;
    let next_base = work.eval(base.difference(&socket))?;
    let next_island = work.eval(island.union(&flange))?;
    if next_island.decompose().iter().filter(|p| p.volume().abs() > CONTACT).count() != 1
        || next_base.is_empty()
        // Hull seams at mitred corners of a curved rim leave tiny slivers; any larger piece of
        // missing lip is a real intrusion that would undercut the minimum lip thickness.
        || !only_seam_slivers(&work.eval(lip_body.difference(&next_base))?)
        || conflict(&next_base, &next_island, 0.0, work)?
    {
        return Ok(Err("rebate_skipped"));
    }
    for other in others {
        if conflict(&next_island, other, gap, work)? {
            return Ok(Err("rebate_conflict"));
        }
    }
    if automatic {
        let behind = add(b.centre, scale(b.inward, bottom + 0.5));
        if !exterior_connected(model, behind, work)? {
            return Ok(Err("no_access_b"));
        }
        let without_lip = work.eval(next_base.difference(&lip_body))?;
        let approach = sweep(&next_island, scale(b.inward, width + 3.0), work)?;
        if !empty(&work.eval(approach.intersection(&without_lip))?)? {
            return Ok(Err("no_access_a"));
        }
        let diagonal = model
            .bounding_box()
            .map(|b| length(b.dimensions()))
            .unwrap_or(0.0);
        if !escape(&next_island, &next_base, b.inward, diagonal, cfg, work)? {
            return Ok(Err("no_access_b"));
        }
    }
    let reserved = work.eval(socket.union(&lip_body))?;
    Ok(Ok(Built {
        base: next_base,
        island: next_island,
        reserved,
        clearance_reduced,
    }))
}

struct Island {
    color: u32,
    index: usize,
    body: Manifold,
}

pub(super) fn connect(
    split: &mut LayerSplit,
    mut base: Manifold,
    kept: Vec<(u32, Manifold)>,
    model: &Manifold,
    runs: &crate::manifold_kernel::RunMap,
    mut reserve: Manifold,
    cfg: &LayerConfig,
    mode: Connection,
    cancel: &AtomicBool,
    limits: PocketLimits,
) -> Result<(), KernelError> {
    let mut islands: Vec<_> = kept
        .iter()
        .flat_map(|(color, body)| {
            solids(body)
                .into_iter()
                .enumerate()
                .map(move |(index, body)| Island {
                    color: *color,
                    index,
                    body,
                })
        })
        .collect();
    let mut order: Vec<_> = (0..islands.len()).collect();
    order.sort_by(|&a, &b| {
        islands[b]
            .body
            .volume()
            .total_cmp(&islands[a].body.volume())
            .then(islands[a].color.cmp(&islands[b].color))
            .then(islands[a].index.cmp(&islands[b].index))
    });
    let mut features = Vec::new();
    for i in order {
        let own = &islands[i];
        let mut outcome = IslandConnection {
            color: own.color,
            island: own.index,
            kind: "none",
            reason: Some("disabled"),
            access_check: None,
        };
        if mode == Connection::None {
            split.connection_by_island.push(outcome);
            continue;
        }
        let others: Vec<_> = islands
            .iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, x)| x.body.clone())
            .collect();
        let attempt = with_layer_work(cancel, limits.time, |work| {
            let mut diagnostic = None;
            let mut placed = 0;
            let mut kind = "rebate";
            let mut built = None;
            if matches!(mode, Connection::Auto | Connection::Pegs) {
                let gap = if split.clearance_skipped.is_none() {
                    cfg.depth_clearance
                } else {
                    0.0
                };
                let (b, k, count, ds) = pegs::build(
                    &base,
                    &[(own.color, own.body.clone())],
                    model,
                    runs,
                    cfg,
                    gap,
                    work,
                )?;
                diagnostic = ds.into_iter().next().map(|mut d| {
                    d.island = own.index;
                    d
                });
                if count > 0 {
                    let body = k[0].1.clone();
                    let feature =
                        work.eval(base.difference(&b).union(&body.difference(&own.body)))?;
                    if !others
                        .iter()
                        .chain(&features)
                        .try_fold(false, |found, other| {
                            Ok::<_, KernelError>(
                                found || conflict(&feature, other, cfg.lateral_clearance, work)?,
                            )
                        })?
                    {
                        placed = count;
                        kind = "peg";
                        built = Some(Built {
                            base: b,
                            island: body,
                            reserved: feature,
                            clearance_reduced: false,
                        });
                    }
                }
                if built.is_none() && mode == Connection::Pegs {
                    let reason = diagnostic
                        .as_ref()
                        .map(|d| d.reason)
                        .unwrap_or("hole_collision");
                    return Ok((None, "none", 0, diagnostic, Some(reason)));
                }
            }
            let mut fallback_reason = None;
            if built.is_none() && mode != Connection::Ribs {
                match build(
                    &base,
                    &reserve,
                    &own.body,
                    &others,
                    &features,
                    model,
                    runs,
                    own.color,
                    cfg,
                    mode == Connection::Auto,
                    work,
                )? {
                    Ok(b) => built = Some(b),
                    Err(reason) => fallback_reason = Some(reason),
                }
            }
            if built.is_none() && matches!(mode, Connection::Auto | Connection::Ribs) {
                match ribs::build(
                    &base, &own.body, &others, &features, model, runs, own.color, cfg, work,
                )? {
                    Ok((b, count)) => {
                        built = Some(b);
                        kind = "rib";
                        placed = count;
                    }
                    // An access refusal of the rebate explains the assembly obstacle better than
                    // the rib reason, so keep it when no fallback succeeds.
                    Err(reason) => {
                        let reason = match fallback_reason {
                            Some(r @ ("no_access_a" | "no_access_b")) => r,
                            _ => reason,
                        };
                        return Ok((None, "none", 0, diagnostic, Some(reason)));
                    }
                }
            }
            let Some(built) = built else {
                return Ok((None, "none", 0, diagnostic, fallback_reason));
            };
            // Finish inside the transaction: any Boolean, conversion or measurement failure
            // leaves both geometry and counters at the state before this island.
            let mut parts = Vec::new();
            if let Some(p) = finish(
                &built.base,
                model,
                runs,
                split.base_color,
                true,
                cfg.min_wall,
                work,
            )? {
                parts.push(p);
            }
            let bodies: Vec<_> = islands
                .iter()
                .enumerate()
                .filter(|(_, s)| s.color == own.color)
                .map(|(j, s)| {
                    if j == i {
                        built.island.clone()
                    } else {
                        s.body.clone()
                    }
                })
                .collect();
            if let Some(p) = finish(
                &compose(&bodies),
                model,
                runs,
                own.color,
                false,
                cfg.min_wall,
                work,
            )? {
                parts.push(p);
            }
            for p in &parts {
                let topology = splitter_mesh::Topology::build(&p.piece.mesh);
                if !topology.boundary_edges().is_empty()
                    || !topology.non_manifold_edges().is_empty()
                {
                    return Err(failed("rebate not watertight"));
                }
            }
            parts.extend(
                split
                    .parts
                    .iter()
                    .filter(|p| !p.base && p.color != own.color)
                    .cloned(),
            );
            parts.sort_by_key(|p| (!p.base, p.color));
            let added = work.eval(built.island.difference(&own.body))?.volume();
            let removed = work.eval(base.difference(&built.base))?.volume();
            let incoming = base.volume() + own.body.volume();
            let outgoing = built.base.volume() + built.island.volume();
            let tolerance = (incoming.abs() * 1e-7).max(1e-5);
            let embedded = work
                .eval(built.island.difference(&own.body).intersection(&base))?
                .volume();
            let clearance = removed - embedded;
            if !added.is_finite()
                || !removed.is_finite()
                || clearance < -tolerance
                || (incoming + added - outgoing - removed).abs() > tolerance
            {
                return Err(failed("invalid connection volume balance"));
            }
            let output_volume: f64 = parts.iter().map(|p| p.volume).sum();
            if (split.input_volume + split.added_volume + added
                - output_volume
                - split.removed_volume
                - removed)
                .abs()
                > (split.input_volume.abs() * 1e-5).max(0.01)
            {
                return Err(failed("invalid cumulative connection volume balance"));
            }
            let new_reserve = work.eval(reserve.difference(&built.reserved))?;
            Ok((
                Some((
                    built,
                    new_reserve,
                    parts,
                    added,
                    removed,
                    clearance.max(0.0),
                )),
                kind,
                placed,
                diagnostic,
                None,
            ))
        });
        match attempt {
            Ok((built, kind, placed, diagnostic, reason)) => {
                if let Some(d) = diagnostic {
                    split.peg_diagnostics.push(d);
                }
                outcome.kind = kind;
                outcome.reason = reason;
                if let Some((built, new_reserve, parts, added, removed, clearance)) = built {
                    base = built.base;
                    islands[i].body = built.island;
                    reserve = new_reserve;
                    features.push(built.reserved);
                    split.parts = parts;
                    split.added_volume += added;
                    split.removed_volume += removed;
                    split.clearance_volume += clearance;
                    if kind == "rib" {
                        split.ribs_placed += placed;
                    }
                    if kind == "peg" {
                        split.pegs_placed += placed;
                    }
                    outcome.reason = Some(if mode == Connection::Auto {
                        match kind {
                            "peg" => "auto_pegs_suitable",
                            "rebate" => "auto_pegs_unavailable",
                            _ => "auto_pegs_and_rebate_unavailable",
                        }
                    } else {
                        "requested"
                    });
                    if kind == "rebate" {
                        split.rebates_placed += 1;
                        if built.clearance_reduced {
                            split
                                .connection_warnings
                                .push(("rebate_clearance_reduced", "wall_tolerance"));
                        }
                        if mode == Connection::Rebate {
                            split
                                .connection_warnings
                                .push(("access_unchecked", "forced_rebate"));
                        }
                    }
                } else if matches!(mode, Connection::Auto | Connection::Ribs) {
                    split
                        .connection_warnings
                        .push(("ribs_skipped", reason.unwrap_or("geometry_failed")));
                } else if reason == Some("rebate_skipped") {
                    split
                        .connection_warnings
                        .push(("rebate_skipped", "geometry_failed"));
                }
            }
            Err(KernelError::Cancelled) => return Err(KernelError::Cancelled),
            Err(error) => {
                let reason = if matches!(error, KernelError::ResourceLimit(_)) {
                    "resource_limit"
                } else {
                    "geometry_failed"
                };
                outcome.reason = Some(reason);
                split.connection_warnings.push((
                    if matches!(mode, Connection::Auto | Connection::Ribs) {
                        "ribs_skipped"
                    } else if mode == Connection::Pegs {
                        "pegs_skipped"
                    } else {
                        "rebate_skipped"
                    },
                    reason,
                ));
            }
        }
        if let Some(reason @ ("no_access_a" | "no_access_b")) = outcome.reason {
            outcome.access_check = Some(if reason == "no_access_a" { "a" } else { "b" });
            outcome.reason = Some("no_access");
        }
        split.connection_by_island.push(outcome);
    }
    split
        .connection_by_island
        .sort_by_key(|c| (c.color, c.island));
    split.ribs_islands_without = split
        .connection_by_island
        .iter()
        .filter(|c| c.kind != "rib")
        .count();
    split.pegs_islands_without = split
        .connection_by_island
        .iter()
        .filter(|c| c.kind != "peg")
        .count();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seam_slivers_are_tolerated_but_real_lip_intrusion_is_not() {
        let sliver = |x: f64| Manifold::cube(0.2, 0.05, 0.8, false).translate(x, 0.0, 0.0);
        // One sliver of 0.008 mm³ (the size hull seams leave) passes.
        assert!(only_seam_slivers(&sliver(0.0)));
        // A localized notch of 0.08 mm³ (0.1 mm deep over the 0.8 mm lip) is a real intrusion,
        // although the old total-volume limit of 0.05 mm³ would have let one half of it pass.
        let notch = Manifold::cube(0.1, 1.0, 0.8, false);
        assert!(!only_seam_slivers(&notch));
        let half = Manifold::cube(0.1, 0.6, 0.8, false);
        assert!(half.volume() < 0.05 && !only_seam_slivers(&half));
        // Many separate slivers add up past the total limit.
        let many = (0..8)
            .map(|i| sliver(i as f64))
            .reduce(|a, b| a.union(&b))
            .unwrap();
        assert!(many.volume() > SEAM_TOTAL && !only_seam_slivers(&many));
        // Nothing missing is fine.
        assert!(only_seam_slivers(&sliver(0.0).difference(&sliver(0.0))));
    }

    fn painted_area(part: &LayerPart) -> f64 {
        part.piece
            .faces
            .iter()
            .enumerate()
            .filter(|(t, face)| face.is_surface() && part.piece.mesh.tri_attr[*t] == part.color)
            .map(|(t, _)| part.piece.mesh.triangle_area(t))
            .sum()
    }

    #[test]
    fn rim_encloses_pocket_offsets_in_tilted_surface_planes() {
        let cfg = config(Connection::Rebate);
        for angle in [0.0, 0.02, crate::clearance::MAX_CLUSTER_ANGLE] {
            let direction = Direction {
                normal: [0.0, 0.0, 1.0],
                tangent: [1.0, 0.0, 0.0],
                angle,
            };
            let offsets = direction.offsets(0.15, 0.15, 0.0075);
            for i in 0..64 {
                let azimuth = std::f64::consts::TAU * i as f64 / 64.0;
                let normal = [
                    angle.sin() * azimuth.cos(),
                    angle.sin() * azimuth.sin(),
                    angle.cos(),
                ];
                for offset in &offsets {
                    let lateral = sub(*offset, scale(normal, dot(*offset, normal)));
                    assert!(length(lateral) < rim_gap(&cfg));
                }
            }
        }
    }

    fn config(mode: Connection) -> LayerConfig {
        LayerConfig {
            connection: Some(mode),
            min_volume: 0.0,
            lateral_clearance: 0.15,
            depth_clearance: 0.15,
            base_color: Some(1),
            ..Default::default()
        }
    }

    fn house(closed: bool, wall: f64) -> Mesh {
        let exterior = Manifold::cube(60.0, 80.0, 40.0, false).refine(20);
        let mut mesh = from_manifold(&exterior, &Default::default()).unwrap().mesh;
        for t in 0..mesh.triangles.len() {
            let c = mesh.corners(t);
            let centre = scale(add(add(c[0], c[1]), c[2]), 1.0 / 3.0);
            mesh.tri_attr[t] = if c.iter().all(|p| p[1].abs() < 1e-6)
                && (18.0..42.0).contains(&centre[0])
                && (4.0..24.0).contains(&centre[2])
            {
                2
            } else {
                1
            };
        }
        let mut runs = Default::default();
        let outer = to_manifold(&Piece::from_mesh(mesh), &mut runs).unwrap();
        let floor = if closed { wall } else { -1.0 };
        let cavity = Manifold::cube(
            60.0 - 2.0 * wall,
            80.0 - 2.0 * wall,
            40.0 - wall - floor,
            false,
        )
        .translate(wall, wall, floor);
        let shell = outer.difference(&cavity);
        let mut result = from_manifold(&shell, &runs).unwrap().mesh;
        // Newly cut internal faces belong to the base.
        for attr in &mut result.tri_attr {
            if *attr != 2 {
                *attr = 1;
            }
        }
        result
    }

    fn check_parts(split: &LayerSplit) {
        assert!(
            (split.parts.iter().map(|p| p.volume).sum::<f64>() + split.removed_volume
                - split.input_volume
                - split.added_volume)
                .abs()
                < 1e-4
        );
        assert!(split.clearance_volume >= -1e-5);
        let mut bodies = Vec::new();
        for p in &split.parts {
            let t = splitter_mesh::Topology::build(&p.piece.mesh);
            assert!(t.boundary_edges().is_empty());
            assert!(t.non_manifold_edges().is_empty());
            bodies.push(to_manifold(&p.piece, &mut Default::default()).unwrap());
        }
        for i in 0..bodies.len() {
            for j in i + 1..bodies.len() {
                assert!(bodies[i].intersection(&bodies[j]).volume().abs() <= CONTACT);
            }
        }
    }

    #[test]
    fn thin_open_house_accepts_rebate_and_preserves_lip_surface_and_balance() {
        let mesh = house(false, 1.7);
        let cfg = config(Connection::Auto);
        let nominal = split_color_layers(&mesh, &config(Connection::None)).unwrap();
        let split = split_color_layers(&mesh, &cfg).unwrap();
        assert!(split.rebates_placed > 0, "{:?}", split.connection_by_island);
        assert_eq!(split.pegs_placed, 0);
        check_parts(&split);
        let colour = split.parts.iter().find(|p| !p.base).unwrap();
        let original = nominal.parts.iter().find(|p| !p.base).unwrap();
        assert!((painted_area(colour) - painted_area(original)).abs() < 1e-4);
        // Independently of provenance, the entire front stays the original painted area.
        let front_area: f64 = (0..colour.piece.mesh.triangles.len())
            .filter(|&t| {
                colour
                    .piece
                    .mesh
                    .corners(t)
                    .iter()
                    .all(|p| p[1].abs() < 1e-7)
            })
            .map(|t| colour.piece.mesh.triangle_area(t))
            .sum();
        assert!((front_area - painted_area(original)).abs() < 1e-4);
        let base = to_manifold(
            &split.parts.iter().find(|p| p.base).unwrap().piece,
            &mut Default::default(),
        )
        .unwrap();
        // In the middle of the left rim, measure the retained lip along the inward normal.
        let thickness = first_hit(&base, [17.5, 1e-5, 14.0], [0.0, 1.0, 0.0], 3.0).unwrap();
        assert!(thickness + 1e-5 >= cfg.lip_mm - 1e-6);
        let insert = to_manifold(&colour.piece, &mut Default::default()).unwrap();
        assert!(base.min_gap(&insert, 0.2) >= cfg.rebate_clearance_mm - 1e-6);
        // Below the lip, only the lateral fit remains; do not confuse its 0.15 mm
        // requirement with the separate 0.1 mm axial play above the flange.
        let band = Manifold::cube(60.0, 0.5, 40.0, false).translate(0.0, 1.05, 0.0);
        assert!(
            base.intersection(&band)
                .min_gap(&insert.intersection(&band), 0.2)
                >= cfg.lateral_clearance - 1e-6
        );
        assert!(split.connection_warnings.is_empty());
    }

    #[test]
    fn reduced_axial_play_is_reported_and_never_goes_below_half_a_tenth() {
        // FALZ-002: a wall a few hundredths under 2 * lip + play still takes a rebate, with the
        // play reduced to what is left; the result must say so. A nominal wall does not.
        let reduced = |wall: f64| {
            let split = split_color_layers(&house(false, wall), &config(Connection::Rebate)).unwrap();
            let warned = split
                .connection_warnings
                .iter()
                .any(|w| w.0 == "rebate_clearance_reduced");
            (split.rebates_placed, warned)
        };
        assert_eq!(reduced(1.7), (1, false));
        let (placed, warned) = reduced(1.66);
        assert!(placed > 0 && warned);
        assert_eq!(reduced(1.64).0, 0);
    }

    #[test]
    fn closed_thin_house_rejects_access_but_forced_rebate_checks_material() {
        let mesh = house(true, 1.7);
        let automatic = split_color_layers(&mesh, &config(Connection::Auto)).unwrap();
        assert_eq!(automatic.pegs_placed, 0);
        assert_eq!(automatic.rebates_placed, 0);
        // The rebate's access refusal explains the obstacle; it is not replaced by the rib reason.
        assert!(
            automatic
                .connection_by_island
                .iter()
                .any(|c| c.reason == Some("no_access") && c.access_check == Some("b")),
            "{:?}",
            automatic.connection_by_island
        );
        let forced = split_color_layers(&mesh, &config(Connection::Rebate)).unwrap();
        assert!(
            forced.rebates_placed > 0,
            "{:?}",
            forced.connection_by_island
        );
        assert!(forced
            .connection_warnings
            .iter()
            .any(|w| w.0 == "access_unchecked"));
        check_parts(&forced);
        let thin = split_color_layers(&house(false, 1.5), &config(Connection::Rebate)).unwrap();
        assert_eq!(thin.rebates_placed, 0);
        assert!(thin
            .connection_by_island
            .iter()
            .any(|c| c.reason == Some("too_thin")));
    }

    #[test]
    fn thick_and_solid_models_prefer_pegs_and_none_is_exactly_legacy() {
        let mut solid = super::super::tests::painted_box([60.0, 60.0, 20.0], 12, true);
        for t in 0..solid.triangles.len() {
            let c = solid.corners(t);
            let p = scale(add(add(c[0], c[1]), c[2]), 1.0 / 3.0);
            if p[0] < 10.0 || p[0] > 50.0 || p[1] < 10.0 || p[1] > 50.0 {
                solid.tri_attr[t] = 1;
            }
        }
        for mesh in [house(false, 8.0), solid] {
            let auto = split_color_layers(&mesh, &config(Connection::Auto)).unwrap();
            assert!(auto.pegs_placed > 0, "{:?}", auto.connection_by_island);
            assert_eq!(auto.rebates_placed, 0);
            check_parts(&auto);
            let none = split_color_layers(
                &mesh,
                &LayerConfig {
                    pegs: true,
                    ..config(Connection::None)
                },
            )
            .unwrap();
            let legacy = split_color_layers(
                &mesh,
                &LayerConfig {
                    connection: None,
                    pegs: false,
                    ..config(Connection::None)
                },
            )
            .unwrap();
            assert_eq!(none.parts, legacy.parts);
            assert_eq!(none.clearance_volume, legacy.clearance_volume);
        }
    }

    #[test]
    fn curved_boundary_uses_actual_surface_and_rotated_house_keeps_connections() {
        let mut curved = house(false, 2.0);
        for p in &mut curved.positions {
            p[1] += 0.001 * (p[0] - 30.0).powi(2);
        }
        let nominal = split_color_layers(&curved, &config(Connection::None)).unwrap();
        let split = split_color_layers(&curved, &config(Connection::Rebate)).unwrap();
        assert!(split.rebates_placed > 0, "{:?}", split.connection_by_island);
        assert!(
            (painted_area(split.parts.iter().find(|p| !p.base).unwrap())
                - painted_area(nominal.parts.iter().find(|p| !p.base).unwrap()))
            .abs()
                < 1e-4
        );
        check_parts(&split);
        let mut rotated = house(false, 1.7);
        let (sin, cos) = 0.4_f64.sin_cos();
        for p in &mut rotated.positions {
            *p = [cos * p[0] - sin * p[1], sin * p[0] + cos * p[1], p[2]];
        }
        let split = split_color_layers(&rotated, &config(Connection::Auto)).unwrap();
        assert!(split.rebates_placed > 0, "{:?}", split.connection_by_island);
        check_parts(&split);
    }

    #[test]
    fn mixed_model_selects_each_connection_and_keeps_successes_when_another_island_fails() {
        let mut mesh = house(false, 8.0);
        let mut thin = house(false, 1.7);
        for p in &mut thin.positions {
            p[0] += 100.0;
        }
        let mut closed = house(true, 1.7);
        for p in &mut closed.positions {
            p[0] += 200.0;
        }
        mesh.append(&thin);
        mesh.append(&closed);
        let mut roof = ribs::tests::fixture(1.7);
        for p in &mut roof.positions {
            p[0] += 300.0;
        }
        mesh.append(&roof);
        let split = split_color_layers(&mesh, &config(Connection::Auto)).unwrap();
        assert!(split.pegs_placed > 0);
        assert!(split.ribs_placed > 0, "{:?}", split.connection_by_island);
        assert_eq!(split.rebates_placed, 1, "{:?}", split.connection_by_island);
        assert_eq!(
            split
                .connection_by_island
                .iter()
                .filter(|c| c.kind == "peg")
                .count(),
            1
        );
        assert_eq!(
            split
                .connection_by_island
                .iter()
                .filter(|c| c.reason == Some("no_access"))
                .count(),
            1
        );
        check_parts(&split);
    }

    #[test]
    fn adjacent_colours_and_narrow_strips_never_share_reserved_material() {
        for separation in [0.0, 1.5] {
            let mut mesh = house(false, 1.7);
            for t in 0..mesh.triangles.len() {
                if mesh.tri_attr[t] != 2 {
                    continue;
                }
                let c = mesh.corners(t);
                let x = (c[0][0] + c[1][0] + c[2][0]) / 3.0;
                mesh.tri_attr[t] = if x < 30.0 {
                    2
                } else if x < 30.0 + separation {
                    1
                } else {
                    3
                };
            }
            let split = split_color_layers(&mesh, &config(Connection::Rebate)).unwrap();
            check_parts(&split);
            let colours: Vec<_> = split
                .parts
                .iter()
                .filter(|p| !p.base)
                .map(|p| to_manifold(&p.piece, &mut Default::default()).unwrap())
                .collect();
            assert_eq!(colours.len(), 2);
            // Nominal adjacent paint can already touch. No accepted rebate may claim such
            // an island is connected when the final inter-colour clearance is absent.
            if colours[0].min_gap(&colours[1], 0.15) < 0.15 - 1e-6 {
                assert!(split
                    .connection_by_island
                    .iter()
                    .all(|c| c.kind == "none" && c.reason == Some("rebate_conflict")));
            }
        }
    }

    #[test]
    fn exact_sweep_preserves_concavity_and_catches_a_wall_between_endpoints() {
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            let ring = Manifold::cube(10.0, 10.0, 1.0, false)
                .difference(&Manifold::cube(6.0, 6.0, 3.0, false).translate(2.0, 2.0, -1.0));
            let swept = sweep(&ring, [0.0, 0.0, 10.0], work)?;
            let in_hole = Manifold::cube(2.0, 2.0, 2.0, false).translate(4.0, 4.0, 4.0);
            assert!(empty(&work.eval(swept.intersection(&in_hole))?)?);
            let wall = Manifold::cube(1.0, 10.0, 0.1, false).translate(0.0, 0.0, 5.0);
            assert!(empty(&work.eval(ring.intersection(&wall))?)?);
            assert!(empty(
                &work.eval(moved(&ring, [0.0, 0.0, 10.0]).intersection(&wall))?
            )?);
            assert!(!empty(&work.eval(swept.intersection(&wall))?)?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn narrow_neck_and_bent_route_cannot_pass_a_rigid_twenty_by_forty_insert() {
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            let body = Manifold::cube(20.0, 40.0, 0.8, false).translate(-10.0, -20.0, 0.0);
            let outer = Manifold::cube(100.0, 100.0, 100.0, true);
            let chamber = Manifold::cube(60.0, 60.0, 30.0, false).translate(-30.0, -30.0, -10.0);
            let neck = Manifold::cube(3.0, 3.0, 60.0, false).translate(-1.5, -1.5, 10.0);
            let base = work.eval(outer.difference(&chamber.union(&neck)))?;
            assert!(!escape(
                &body,
                &base,
                [0.0, 0.0, 1.0],
                200.0,
                &config(Connection::Auto),
                work
            )?);
            // Wide exit behind a turn; a straight sweep still crosses the chamber wall.
            let horizontal = Manifold::cube(50.0, 44.0, 3.0, false).translate(10.0, -22.0, 12.0);
            let vertical = Manifold::cube(25.0, 44.0, 60.0, false).translate(35.0, -22.0, 12.0);
            let bent = work.eval(outer.difference(&chamber.union(&horizontal).union(&vertical)))?;
            assert!(!escape(
                &body,
                &bent,
                [0.0, 0.0, 1.0],
                200.0,
                &config(Connection::Auto),
                work
            )?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn access_checks_first_normal_leg_and_the_complete_lip_f7() {
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            let body = Manifold::cube(20.0, 40.0, 0.8, false);
            let empty_base = Manifold::empty();
            assert!(escape(
                &body,
                &empty_base,
                [0.0, 0.0, 1.0],
                100.0,
                &config(Connection::Auto),
                work
            )?);
            // A raised, curved-rim lip over the insert's far edge. An oblique translation
            // away from it is free without the prescribed first normal leg.
            let lip = Manifold::cube(1.0, 40.0, 0.8, false).translate(19.0, 0.0, 1.0);
            let oblique = sweep(&body, [-100.0, 0.0, 100.0], work)?;
            assert!(empty(&work.eval(oblique.intersection(&empty_base))?)?);
            assert!(!escape(
                &body,
                &lip,
                [0.0, 0.0, 1.0],
                100.0,
                &config(Connection::Auto),
                work
            )?);
            let raised_lip = Manifold::cube(500.0, 500.0, 0.8, true).translate(0.0, 0.0, 2.8);
            let first = scale([0.0, 0.0, 1.0], 1.4);
            assert!(empty(
                &work.eval(sweep(&body, first, work)?.intersection(&raised_lip))?
            )?);
            let second = sweep(&moved(&body, first), [-70.0, 0.0, 70.0], work)?;
            assert!(!empty(&work.eval(second.intersection(&raised_lip))?)?);
            assert!(!escape(
                &body,
                &raised_lip,
                [0.0, 0.0, 1.0],
                100.0,
                &config(Connection::Auto),
                work
            )?);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn failed_island_transaction_keeps_nominal_parts_and_reports_warning() {
        let mesh = house(false, 1.7);
        let cfg = config(Connection::Rebate);
        let nominal = split_color_layers(&mesh, &config(Connection::None)).unwrap();
        let (mut split, base, kept, model, runs, reserve) =
            with_layer_work(&AtomicBool::new(false), MAX_LAYER_TIME, |work| {
                split_layers(&mesh, &cfg, PocketLimits::default(), work)
            })
            .unwrap();
        connect(
            &mut split,
            base,
            kept,
            &model,
            &runs,
            reserve,
            &cfg,
            Connection::Rebate,
            &AtomicBool::new(false),
            PocketLimits {
                time: Duration::ZERO,
                ..PocketLimits::default()
            },
        )
        .unwrap();
        assert_eq!(split.parts, nominal.parts);
        assert_eq!(split.rebates_placed, 0);
        assert!(split
            .connection_warnings
            .contains(&("rebate_skipped", "resource_limit")));
    }
}
