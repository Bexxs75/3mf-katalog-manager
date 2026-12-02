//! Pins on locally flat pocket floors. All edits are transactional: a failed Boolean leaves
//! the already completed pocket split intact.
use super::*;

const COS_15: f64 = 0.9659258262890683;
const MAX_CANDIDATES: usize = 10_000;
const MAX_PEGS: usize = 4096;
const EPS: f64 = 1e-4;

pub(super) fn valid(cfg: &LayerConfig) -> bool {
    [
        (cfg.peg_diameter, 0.5, 20.0),
        (cfg.peg_length, 0.2, 20.0),
        (cfg.peg_clearance, 0.0, 1.0),
        (cfg.peg_spacing, 1.0, 100.0),
    ]
    .into_iter()
    .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
}

fn frame(n: Vec3) -> (Vec3, Vec3) {
    let axis = if n[0].abs() < 0.8 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(axis, n));
    (u, cross(n, u))
}

fn cylinder(p: Vec3, n: Vec3, radius: f64, start: f64, end: f64) -> Manifold {
    let (u, v) = frame(n);
    let p = add(p, scale(n, start));
    Manifold::cylinder(end - start, radius, radius, 32, false).transform(&[
        u[0], u[1], u[2], v[0], v[1], v[2], n[0], n[1], n[2], p[0], p[1], p[2],
    ])
}

/// Box overlap is only a broad phase: rotated, separated sockets can have overlapping boxes.
fn sockets_conflict(
    a: &Manifold,
    b: &Manifold,
    min_wall: f64,
    work: &LayerWork<'_>,
) -> Result<bool, KernelError> {
    if !work.eval(a.intersection(b))?.is_empty() {
        return Ok(true);
    }
    if min_wall == 0.0 {
        return Ok(false);
    }
    let distance = a.min_gap(b, min_wall);
    work.check()?;
    if !distance.is_finite() {
        return Err(failed("non-finite socket distance"));
    }
    Ok(distance < min_wall)
}

fn distance_segment(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let len = d[0] * d[0] + d[1] * d[1];
    let t = if len > 0.0 {
        (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1])
}

fn barycentric(p: [f64; 2], q: [[f64; 2]; 3]) -> Option<[f64; 3]> {
    let cross2 = |a: [f64; 2], b: [f64; 2]| a[0] * b[1] - a[1] * b[0];
    let sub2 = |a: [f64; 2], b: [f64; 2]| [a[0] - b[0], a[1] - b[1]];
    let ab = sub2(q[1], q[0]);
    let ac = sub2(q[2], q[0]);
    let ap = sub2(p, q[0]);
    let det = cross2(ab, ac);
    if det.abs() < 1e-12 {
        return None;
    }
    let b = cross2(ap, ac) / det;
    let c = cross2(ab, ap) / det;
    let a = 1.0 - b - c;
    (a >= -1e-9 && b >= -1e-9 && c >= -1e-9).then_some([a, b, c])
}

/// Connected cap patches, with every normal at most 15° from the patch axis. Surface faces
/// never enter a patch; a ray back to the original surface distinguishes floors from walls.
fn floors(
    piece: &Piece,
    model: &Manifold,
    cfg: &LayerConfig,
    work: &LayerWork<'_>,
) -> Result<Vec<(Vec3, Vec<usize>)>, KernelError> {
    let mesh = &piece.mesh;
    if mesh.triangles.len() > MAX_POCKET_FACES {
        return Err(KernelError::ResourceLimit("peg_face_limit".into()));
    }
    let mut normals = vec![None; mesh.triangles.len()];
    let mut edges: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (t, face) in piece.faces.iter().enumerate() {
        work.check()?;
        if face.is_surface() {
            continue;
        }
        let [a, b, c] = mesh.corners(t);
        let n = normalize(cross(sub(b, a), sub(c, a)));
        let p = scale(add(add(a, b), c), 1.0 / 3.0);
        let origin = sub(p, scale(n, EPS));
        let reach = cfg.depth / COS_15 + 0.05;
        let hit = model
            .ray_cast(origin, sub(origin, scale(n, reach)))
            .into_iter()
            .filter(|h| h.distance > 0.0)
            .min_by(|a, b| a.distance.total_cmp(&b.distance));
        if !hit
            .is_some_and(|h| dot(h.normal, n) <= -COS_15 && h.distance * reach >= cfg.depth - 0.05)
        {
            continue;
        }
        normals[t] = Some(n);
        let tri = mesh.triangles[t];
        for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
            edges.entry((a.min(b), a.max(b))).or_default().push(t);
        }
    }
    let mut neighbours = vec![Vec::new(); normals.len()];
    for ts in edges.values().filter(|ts| ts.len() == 2) {
        neighbours[ts[0]].push(ts[1]);
        neighbours[ts[1]].push(ts[0]);
    }
    let mut seen = vec![false; normals.len()];
    let mut patches = Vec::new();
    for t in 0..normals.len() {
        if seen[t] {
            continue;
        }
        let Some(n) = normals[t] else {
            continue;
        };
        let mut group = vec![t];
        seen[t] = true;
        let mut i = 0;
        while i < group.len() {
            work.check()?;
            for &next in &neighbours[group[i]] {
                if !seen[next] && normals[next].is_some_and(|m| dot(n, m) >= COS_15) {
                    seen[next] = true;
                    group.push(next);
                }
            }
            i += 1;
        }
        patches.push((n, group));
    }
    Ok(patches)
}

fn reject(d: &mut PegDiagnostic, reason: &'static str) {
    *d.rejection_counts.entry(reason).or_default() += 1;
}

// A centre ray is an explanatory measurement, never a substitute for the guard volume.
// Unknown/no exit within 100 mm remains absent rather than claiming infinite thickness.
fn measure(
    d: &mut PegDiagnostic,
    best_stage: &mut usize,
    stage: usize,
    p: Vec3,
    n: Vec3,
    group: &[usize],
    mesh: &Mesh,
    base: &Manifold,
    gap: f64,
) {
    let origin = add(p, scale(n, gap + EPS));
    let hit = base
        .ray_cast(origin, add(origin, scale(n, 100.0)))
        .into_iter()
        .filter(|h| h.distance > 0.0)
        .min_by(|a, b| a.distance.total_cmp(&b.distance));
    let thickness = hit.map(|h| {
        if dot(h.normal, n) > 0.0 {
            h.distance * 100.0 + EPS
        } else {
            0.0
        }
    });
    if stage < *best_stage
        || (stage == *best_stage
            && d.position.is_some()
            && thickness.unwrap_or(-1.0) <= d.base_thickness_mm.unwrap_or(-1.0))
    {
        return;
    }
    *best_stage = stage;
    d.position = Some(p);
    d.base_thickness_mm = thickness;
    d.normal_deviation_deg = Some(
        group
            .iter()
            .map(|&t| {
                let [a, b, c] = mesh.corners(t);
                dot(n, normalize(cross(sub(b, a), sub(c, a))))
                    .clamp(-1.0, 1.0)
                    .acos()
                    .to_degrees()
            })
            .fold(0.0, f64::max),
    );
}

type PegBuild = (Manifold, Vec<(u32, Manifold)>, usize, Vec<PegDiagnostic>);

pub(super) fn build(
    base: &Manifold,
    kept: &[(u32, Manifold)],
    model: &Manifold,
    runs: &crate::manifold_kernel::RunMap,
    cfg: &LayerConfig,
    gap: f64,
    work: &LayerWork<'_>,
) -> Result<PegBuild, KernelError> {
    let mut holes = Vec::new();
    let mut result = Vec::new();
    let mut occupied: Vec<(Vec3, Vec3)> = Vec::new();
    let mut diagnostics = Vec::new();
    let mut candidates = 0;
    let radius = cfg.peg_diameter / 2.0;
    let hole_radius = radius + cfg.peg_clearance;
    for (color, colour) in kept {
        let mut pins = Vec::new();
        for (island_index, island) in solids(colour).into_iter().enumerate() {
            let mut diagnostic = PegDiagnostic {
                color: *color,
                island: island_index,
                ..Default::default()
            };
            let mut best_stage = 0;
            let mut centres: Vec<Vec3> = Vec::new();
            let before = pins.len();
            // Reduce coplanar tessellation only for placement; the colour geometry stays nominal.
            let placement = work.eval(island.simplify(0.0))?;
            let piece = from_manifold(&placement, runs)?;
            let mesh = &piece.mesh;
            let mut patches = floors(&piece, model, cfg, work)?;
            let area = |group: &[usize]| group.iter().map(|&t| mesh.triangle_area(t)).sum::<f64>();
            patches.sort_by(|a, b| area(&b.1).total_cmp(&area(&a.1)));
            if patches.is_empty() {
                reject(&mut diagnostic, "no_floor");
                // No eligible floor: report the largest cap as a representative, not a
                // fictitious accepted candidate. No cap means measurements stay unavailable.
                if let Some(t) = (0..piece.faces.len())
                    .filter(|&t| !piece.faces[t].is_surface())
                    .max_by(|&a, &b| mesh.triangle_area(a).total_cmp(&mesh.triangle_area(b)))
                {
                    let [a, b, c] = mesh.corners(t);
                    let p = scale(add(add(a, b), c), 1.0 / 3.0);
                    let n = normalize(cross(sub(b, a), sub(c, a)));
                    measure(
                        &mut diagnostic,
                        &mut best_stage,
                        0,
                        p,
                        n,
                        &[t],
                        mesh,
                        base,
                        gap,
                    );
                    // A singleton cap cannot establish patch flatness.
                    diagnostic.normal_deviation_deg = None;
                }
            }
            for (n, group) in patches {
                let (u, v) = frame(n);
                let project = |p: Vec3| [dot(p, u), dot(p, v)];
                let mut edges = BTreeMap::<(u32, u32), usize>::new();
                let mut lo = [f64::INFINITY; 2];
                let mut hi = [f64::NEG_INFINITY; 2];
                for &t in &group {
                    for p in mesh.corners(t) {
                        let q = project(p);
                        for k in 0..2 {
                            lo[k] = lo[k].min(q[k]);
                            hi[k] = hi[k].max(q[k]);
                        }
                    }
                    let tri = mesh.triangles[t];
                    for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                        *edges.entry((a.min(b), a.max(b))).or_default() += 1;
                    }
                }
                let boundary: Vec<_> = edges
                    .into_iter()
                    .filter(|(_, count)| *count == 1)
                    .map(|((a, b), _)| {
                        (
                            project(mesh.positions[a as usize]),
                            project(mesh.positions[b as usize]),
                        )
                    })
                    .collect();
                let margin = (radius + cfg.peg_diameter).max(hole_radius + cfg.min_wall);
                if (0..2).any(|k| hi[k] - lo[k] < 2.0 * margin) {
                    reject(&mut diagnostic, "too_small");
                    let cs = mesh.corners(group[0]);
                    let p = scale(add(add(cs[0], cs[1]), cs[2]), 1.0 / 3.0);
                    measure(
                        &mut diagnostic,
                        &mut best_stage,
                        1,
                        p,
                        n,
                        &group,
                        mesh,
                        base,
                        gap,
                    );
                    continue;
                }
                // Centre the grid on each patch so a small eligible island still gets a pin.
                let count = [
                    ((hi[0] - lo[0] - 2.0 * margin) / cfg.peg_spacing).floor() as usize + 1,
                    ((hi[1] - lo[1] - 2.0 * margin) / cfg.peg_spacing).floor() as usize + 1,
                ];
                if count[0].saturating_mul(count[1]) > MAX_CANDIDATES {
                    return Err(KernelError::ResourceLimit("peg_grid_limit".into()));
                }
                for ix in 0..count[0] {
                    for iy in 0..count[1] {
                        work.check()?;
                        candidates += 1;
                        if candidates > MAX_CANDIDATES {
                            return Err(KernelError::ResourceLimit("peg_grid_limit".into()));
                        }
                        let q = [
                            0.5 * (lo[0] + hi[0])
                                + (ix as f64 - (count[0] - 1) as f64 / 2.0) * cfg.peg_spacing,
                            0.5 * (lo[1] + hi[1])
                                + (iy as f64 - (count[1] - 1) as f64 / 2.0) * cfg.peg_spacing,
                        ];
                        let Some(p) = group.iter().find_map(|&t| {
                            let cs = mesh.corners(t);
                            barycentric(q, cs.map(project)).map(|w| {
                                add(
                                    add(scale(cs[0], w[0]), scale(cs[1], w[1])),
                                    scale(cs[2], w[2]),
                                )
                            })
                        }) else {
                            reject(&mut diagnostic, "no_floor");
                            continue;
                        };
                        measure(
                            &mut diagnostic,
                            &mut best_stage,
                            1,
                            p,
                            n,
                            &group,
                            mesh,
                            base,
                            gap,
                        );
                        // The entire footprint, plus one diameter, must be clear of every rim or hole.
                        if boundary
                            .iter()
                            .any(|&(a, b)| distance_segment(q, a, b) < margin)
                        {
                            reject(&mut diagnostic, "edge_distance");
                            continue;
                        }
                        measure(
                            &mut diagnostic,
                            &mut best_stage,
                            2,
                            p,
                            n,
                            &group,
                            mesh,
                            base,
                            gap,
                        );
                        if centres.iter().any(|&c| {
                            length(sub(c, p))
                                < (2.0 * hole_radius + cfg.min_wall).max(cfg.peg_spacing) - EPS
                        }) {
                            continue;
                        }
                        // Bound the floor height over the whole guard footprint, not just its centre.
                        let guard_radius =
                            (hole_radius + cfg.min_wall) / (std::f64::consts::PI / 32.0).cos();
                        let mut low: f64 = 0.0;
                        let mut high: f64 = 0.0;
                        for &t in &group {
                            let cs = mesh.corners(t);
                            let qs = cs.map(project);
                            let overlaps = barycentric(q, qs).is_some()
                                || (0..3).any(|k| {
                                    distance_segment(q, qs[k], qs[(k + 1) % 3]) <= guard_radius
                                });
                            if overlaps {
                                for c in cs {
                                    let h = dot(sub(c, p), n);
                                    low = low.min(h);
                                    high = high.max(h);
                                }
                            }
                        }
                        let end = gap + cfg.peg_length;
                        if high + gap + EPS >= end {
                            reject(&mut diagnostic, "not_flat");
                            continue;
                        }
                        let guard = cylinder(
                            p,
                            n,
                            guard_radius,
                            low + gap + EPS,
                            end + cfg.peg_clearance + cfg.min_wall,
                        );
                        let mut outside = work.eval(guard.difference(base))?;
                        if outside.volume() > 1e-6 {
                            // On a slightly sloping patch, only the space above its actual floor
                            // may be empty. A translated nominal island bounds that space exactly.
                            let offset = scale(n, gap);
                            let above_floor = island.translate(offset[0], offset[1], offset[2]);
                            outside = work.eval(outside.difference(&above_floor))?;
                        }
                        let missing = outside.volume();
                        if !missing.is_finite() || missing.abs() > 1e-6 {
                            reject(&mut diagnostic, "base_too_thin");
                            continue;
                        }
                        // Expanded boxes select nearby sockets; only the actual solids can
                        // decide collision and wall thickness independently of world orientation.
                        let a = add(p, scale(n, low - EPS));
                        let b = add(p, scale(n, end + cfg.peg_clearance));
                        let padding = [0, 1, 2].map(|k| {
                            hole_radius * (1.0 - n[k] * n[k]).max(0.0).sqrt() + cfg.min_wall / 2.0
                        });
                        let lo = [0, 1, 2].map(|k| a[k].min(b[k]) - padding[k]);
                        let hi = [0, 1, 2].map(|k| a[k].max(b[k]) + padding[k]);
                        let hole = work.eval(cylinder(
                            p,
                            n,
                            hole_radius,
                            low - EPS,
                            end + cfg.peg_clearance,
                        ))?;
                        let mut conflict = false;
                        for ((l, h), other) in occupied.iter().zip(&holes) {
                            if (0..3).all(|k| lo[k] < h[k] && l[k] < hi[k])
                                && sockets_conflict(&hole, other, cfg.min_wall, work)?
                            {
                                conflict = true;
                                break;
                            }
                        }
                        if conflict {
                            reject(&mut diagnostic, "hole_collision");
                            continue;
                        }
                        occupied.push((lo, hi));
                        let pin = cylinder(p, n, radius, low - EPS, end);
                        pins.push(pin);
                        holes.push(hole);
                        centres.push(p);
                        if holes.len() > MAX_PEGS {
                            return Err(KernelError::ResourceLimit("peg_count_limit".into()));
                        }
                    }
                }
                // One insertion direction per island: pins on opposing roof slopes could lock
                // each other. Use the largest eligible patch that actually accepts a pin.
                if pins.len() > before {
                    break;
                }
            }
            if pins.len() == before {
                // Prefer the furthest eligibility gate reached, rather than tessellation counts.
                diagnostic.reason = [
                    "hole_collision",
                    "base_too_thin",
                    "not_flat",
                    "edge_distance",
                    "too_small",
                    "no_floor",
                ]
                .into_iter()
                .find(|r| diagnostic.rejection_counts.contains_key(r))
                .unwrap_or("no_floor");
                diagnostics.push(diagnostic);
            }
        }
        if pins.is_empty() {
            result.push((*color, colour.clone()));
        } else {
            pins.push(colour.clone());
            let joined = work.union(&pins)?;
            if solids(&joined).len() != solids(colour).len() {
                return Err(failed("disconnected peg"));
            }
            result.push((*color, joined));
        }
    }
    if holes.is_empty() {
        return Ok((base.clone(), result, 0, diagnostics));
    }
    let tools = work.union(&holes)?;
    let cut = work.eval(base.difference(&tools))?;
    if cut.is_empty() {
        return Err(failed("empty peg base"));
    }
    Ok((cut, result, holes.len(), diagnostics))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn socket_collision_uses_solids_and_preserves_the_wall_after_rotation() {
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            for angle in [0.0_f64, 0.7] {
                let (sin, cos) = angle.sin_cos();
                let rotate = |p: Vec3| [cos * p[0] - sin * p[2], p[1], sin * p[0] + cos * p[2]];
                let a = work.eval(cylinder(
                    rotate([20.0, 20.0, 1.2]),
                    rotate([0.0, 0.0, 1.0]),
                    1.65,
                    -EPS,
                    2.15,
                ))?;
                // Same sockets as the integration regression: their tips are 3.3 mm apart.
                let b = work.eval(cylinder(
                    rotate([20.0, 20.0, 8.8]),
                    rotate([0.0, 0.0, -1.0]),
                    1.65,
                    -EPS,
                    2.15,
                ))?;
                assert!(!sockets_conflict(&a, &b, 0.8, work)?);
                assert!((a.min_gap(&b, 10.0) - 3.3).abs() < 1e-6);
                // An actual 0.4 mm gap cannot leave the requested 0.8 mm wall.
                let thin = work.eval(cylinder(
                    rotate([20.0, 20.0, 5.9]),
                    rotate([0.0, 0.0, -1.0]),
                    1.65,
                    -EPS,
                    2.15,
                ))?;
                assert!(sockets_conflict(&a, &thin, 0.8, work)?);
                assert!(!sockets_conflict(&a, &thin, 0.0, work)?);
                // Overlap must still be rejected even when no minimum wall was requested.
                assert!(sockets_conflict(&a, &a, 0.0, work)?);
            }
            Ok(())
        })
        .unwrap();
    }
}
