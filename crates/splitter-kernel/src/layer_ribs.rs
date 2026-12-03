//! Straight ribs and blind sockets, accepted only after full-volume support and withdrawal checks.
use super::rebate::{border, conflict, sweep, Built};
use super::*;

const EPS: f64 = 1e-6;
const AXIAL: f64 = 0.1;

pub(super) fn valid(c: &LayerConfig) -> bool {
    c.rib_count <= 64
        && [
            (c.rib_spacing_mm, 1.0, 100.0),
            (c.rib_width_mm, 0.2, 10.0),
            (c.rib_thickness_mm, 0.2, 10.0),
            (c.rib_reach_mm, 0.1, 50.0),
            (c.rib_clearance_mm, 0.0, 1.0),
        ]
        .into_iter()
        .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
}

const MIN_BACKING: f64 = 0.4;

fn prism(p: Vec3, n: Vec3, width: f64, thickness: f64, start: f64, end: f64) -> Manifold {
    let axis = if n[0].abs() < 0.8 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(n, axis));
    let v = cross(n, u);
    let mut points = Vec::new();
    for z in [start, end] {
        for x in [-width / 2.0, width / 2.0] {
            for y in [-thickness / 2.0, thickness / 2.0] {
                points.push(add(p, add(scale(n, z), add(scale(u, x), scale(v, y)))));
            }
        }
    }
    Manifold::hull_pts(&points)
}

fn supported(body: &Manifold, base: &Manifold, work: &LayerWork<'_>) -> Result<bool, KernelError> {
    Ok(work.eval(body.difference(base))?.volume().abs() <= EPS)
}

pub(super) fn build(
    base: &Manifold,
    island: &Manifold,
    others: &[Manifold],
    features: &[Manifold],
    model: &Manifold,
    runs: &crate::manifold_kernel::RunMap,
    color: u32,
    cfg: &LayerConfig,
    work: &LayerWork<'_>,
) -> Result<Result<(Built, usize), &'static str>, KernelError> {
    if cfg.rib_count == 0 {
        return Ok(Err("rib_count_zero"));
    }
    let b = border(island, color, runs, work)?;
    let n = b.inward;
    if length(n) < 0.5 {
        return Ok(Err("rib_normal_deviation"));
    }
    let mesh = from_manifold(island, runs)?.mesh;
    let mut sites = Vec::new();
    // Deterministic area sampling also visits original inside faces of through-wall layers.
    for t in 0..mesh.triangles.len() {
        work.check()?;
        let c = mesh.corners(t);
        let normal = normalize(cross(sub(c[1], c[0]), sub(c[2], c[0])));
        if dot(normal, n) < 5.0_f64.to_radians().cos() {
            continue;
        }
        let count = (mesh.triangle_area(t) / 2.0).ceil().clamp(1.0, 128.0) as usize;
        for k in 0..count {
            if sites.len() >= 4096 {
                break;
            }
            let a = ((k as f64 + 0.5) / count as f64).sqrt();
            let v = (k as f64 * 0.6180339887498949 + 0.5).fract();
            sites.push(add(
                scale(c[0], 1.0 - a),
                add(scale(c[1], a * (1.0 - v)), scale(c[2], a * v)),
            ));
        }
    }
    if sites.is_empty() {
        return Ok(Err("rib_normal_deviation"));
    }
    let mut current_base = base.clone();
    let mut current_island = island.clone();
    let mut reserved = Vec::new();
    let mut accepted: Vec<Vec3> = Vec::new();
    let mut reason = "rib_no_wall";
    let width = cfg.rib_width_mm + 2.0 * cfg.rib_clearance_mm;
    let thickness = cfg.rib_thickness_mm + 2.0 * cfg.rib_clearance_mm;
    let diagonal = model
        .bounding_box()
        .map(|b| length(b.dimensions()))
        .unwrap_or(0.0)
        + 2.0 * (cfg.rib_reach_mm + 1.0);
    let displacement = scale(n, -diagonal);
    let mut withdrawal: Option<Manifold> = None;
    for p in sites {
        work.check()?;
        if accepted.len() >= cfg.rib_count {
            break;
        }
        if accepted
            .iter()
            .any(|q| length(sub(p, *q)) < cfg.rib_spacing_mm)
        {
            continue;
        }
        let origin = add(p, scale(n, EPS));
        let hit = current_base
            .ray_cast(origin, add(origin, scale(n, cfg.rib_reach_mm)))
            .into_iter()
            .filter(|h| h.distance > 0.0)
            .min_by(|a, b| a.distance.total_cmp(&b.distance));
        let Some(hit) = hit else {
            continue;
        };
        if dot(normalize(hit.normal), n) > -30.0_f64.to_radians().cos() {
            reason = "rib_hit_angle";
            continue;
        }
        let hit_reach = dot(sub(hit.position, p), n);
        if hit_reach > cfg.rib_reach_mm {
            continue;
        }
        // On a tilted wall the footprint corners meet the surface deeper than its centre.
        let tilt = (cfg.rib_width_mm.max(cfg.rib_thickness_mm) / 2.0 + cfg.rib_clearance_mm)
            * 2.0_f64.sqrt()
            * (-dot(normalize(hit.normal), n))
                .clamp(0.0, 1.0)
                .acos()
                .tan();
        let reach = hit_reach + tilt;
        let footprint = |start, end| prism(p, n, width, thickness, start, end);
        if !supported(&footprint(reach + EPS, reach + 0.02), &current_base, work)? {
            // A thin wall or a conflict is more informative than a candidate at the border.
            if matches!(reason, "rib_no_wall" | "rib_hit_angle") {
                reason = "rib_near_edge";
            }
            continue;
        }
        // Both the full socket footprint and the wall behind its floor must be solid.
        let fits = |engagement: f64| -> Result<bool, KernelError> {
            let floor = reach + engagement + AXIAL;
            Ok(
                supported(&footprint(reach + EPS, floor), &current_base, work)?
                    // A blind socket always keeps backing material, even with min_wall = 0.
                    && supported(
                        &footprint(floor, floor + cfg.min_wall.max(MIN_BACKING)),
                        &current_base,
                        work,
                    )?,
            )
        };
        if !fits(0.4)? {
            reason = "rib_wall_too_thin";
            continue;
        }
        // The engagement varies by 2 * tilt across a tilted footprint: keep the deepest side
        // at least 0.4 mm and the shallowest side within the 0.8 mm cap.
        let mut low = 0.4;
        let mut high = 0.8 - 2.0 * tilt;
        if high < low {
            reason = "rib_hit_angle";
            continue;
        }
        if fits(high)? {
            low = high;
        } else {
            for _ in 0..12 {
                let mid = (low + high) / 2.0;
                if fits(mid)? {
                    low = mid;
                } else {
                    high = mid;
                }
            }
        }
        let socket = work.eval(footprint(
            (hit_reach - tilt - EPS).max(0.0),
            reach + low + AXIAL,
        ))?;
        let rib = work.eval(prism(
            p,
            n,
            cfg.rib_width_mm,
            cfg.rib_thickness_mm,
            -0.05,
            reach + low,
        ))?;
        let guard = work.eval(footprint(0.0, reach + low + AXIAL))?;
        let mut collides = conflict(
            &work.eval(guard.difference(&socket))?,
            &current_base,
            0.0,
            work,
        )?;
        for other in others.iter().chain(features).chain(&reserved) {
            // Enclose the other island's pocket play conservatively, including axial padding.
            let gap = cfg.lateral_clearance.max(cfg.depth_clearance) * 2.0 + EPS;
            collides |= conflict(&guard, other, gap, work)?;
        }
        if collides {
            reason = "rib_conflict";
            continue;
        }
        if withdrawal.is_none() {
            let initial = sweep(island, displacement, work)?;
            if conflict(&initial, base, 0.0, work)? {
                return Ok(Err("rib_conflict"));
            }
            for other in others {
                if conflict(&initial, other, 0.0, work)? {
                    return Ok(Err("rib_conflict"));
                }
            }
            withdrawal = Some(initial);
        }
        let next_base = work.eval(current_base.difference(&socket))?;
        let next_island = work.eval(current_island.union(&rib))?;
        if next_island.decompose().len() != 1 || next_base.is_empty() {
            reason = "rib_conflict";
            continue;
        }
        // Linear sweep distributes over union; retain the complete part's previous sweep.
        let next_withdrawal = work.eval(withdrawal.as_ref().unwrap().union(&sweep(
            &rib,
            displacement,
            work,
        )?))?;
        let mut blocked = conflict(&next_withdrawal, &next_base, 0.0, work)?;
        for other in others {
            blocked |= conflict(&next_withdrawal, other, 0.0, work)?;
        }
        if blocked {
            reason = "rib_conflict";
            continue;
        }
        let reservation = work.eval(guard.union(&rib))?;
        let floor = reach + low + AXIAL;
        let reservation =
            work.eval(reservation.union(&footprint(floor, floor + cfg.min_wall.max(MIN_BACKING))))?;
        reserved.push(reservation);
        current_base = next_base;
        current_island = next_island;
        withdrawal = Some(next_withdrawal);
        accepted.push(p);
    }
    if accepted.is_empty() {
        return Ok(Err(reason));
    }
    // Later connections must also leave this accepted withdrawal corridor free.
    let reserved = work.eval(work.union(&reserved)?.union(withdrawal.as_ref().unwrap()))?;
    Ok(Ok((
        Built {
            base: current_base,
            island: current_island,
            reserved,
            clearance_reduced: false,
        },
        accepted.len(),
    )))
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn roof() -> Mesh {
        let body = Manifold::cube(20.0, 20.0, 1.7, false).translate(0.0, 0.0, 10.0);
        let mut mesh = from_manifold(&body, &Default::default()).unwrap().mesh;
        for t in 0..mesh.triangles.len() {
            mesh.tri_attr[t] = if mesh.corners(t).iter().all(|p| (p[2] - 11.7).abs() < EPS) {
                2
            } else {
                1
            };
        }
        mesh
    }
    fn config() -> LayerConfig {
        LayerConfig {
            connection: Some(Connection::Ribs),
            min_volume: 0.0,
            base_color: Some(1),
            lateral_clearance: 0.15,
            depth_clearance: 0.15,
            ..Default::default()
        }
    }
    pub(in super::super) fn fixture(wall: f64) -> Mesh {
        let mut mesh = roof();
        let mut base = from_manifold(
            &Manifold::cube(20.0, 20.0, wall, false),
            &Default::default(),
        )
        .unwrap()
        .mesh;
        base.tri_attr.fill(1);
        mesh.append(&base);
        mesh
    }
    fn balance(split: &LayerSplit) {
        assert!(
            (split.input_volume + split.added_volume
                - split.parts.iter().map(|p| p.volume).sum::<f64>()
                - split.removed_volume)
                .abs()
                < 1e-4
        );
        assert!(split.clearance_volume >= 0.0);
    }
    #[test]
    fn thin_roof_gets_blind_ribs_and_complete_part_withdraws() {
        let cfg = config();
        let split = split_color_layers(&fixture(1.7), &cfg).unwrap();
        assert!(split.ribs_placed > 0, "{:?}", split.connection_by_island);
        assert!(split.ribs_placed <= cfg.rib_count);
        balance(&split);
        let base = to_manifold(
            &split.parts.iter().find(|p| p.base).unwrap().piece,
            &mut Default::default(),
        )
        .unwrap();
        let insert = to_manifold(
            &split.parts.iter().find(|p| !p.base).unwrap().piece,
            &mut Default::default(),
        )
        .unwrap();
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            assert!(!conflict(
                &sweep(&insert, [0.0, 0.0, 40.0], work)?,
                &base,
                0.0,
                work
            )?);
            let bottom = Manifold::cube(20.0, 20.0, cfg.min_wall, false);
            assert!(supported(&bottom, &base, work)?);
            let wall = Manifold::cube(20.0, 20.0, 1.7, false);
            assert!(work.eval(insert.intersection(&wall))?.volume() > 0.0);
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn hollow_house_with_separate_roof_and_1_7_mm_walls_gets_ribs() {
        let shell = Manifold::cube(20.0, 20.0, 8.0, false)
            .difference(&Manifold::cube(16.6, 16.6, 8.0, false).translate(1.7, 1.7, 1.7));
        let mut mesh = from_manifold(&shell, &Default::default()).unwrap().mesh;
        mesh.tri_attr.fill(1);
        mesh.append(&roof());
        let split = split_color_layers(&mesh, &config()).unwrap();
        assert!(split.ribs_placed > 0, "{:?}", split.connection_by_island);
        balance(&split);
    }

    #[test]
    fn minimum_engagement_is_inclusive_and_axial_play_consumes_wall() {
        for (wall, accept) in [(1.3, true), (1.299, false)] {
            let split = split_color_layers(&fixture(wall), &config()).unwrap();
            assert_eq!(
                split.ribs_placed > 0,
                accept,
                "wall {wall}: {:?}",
                split.connection_by_island
            );
            if !accept {
                assert_eq!(
                    split.connection_by_island[0].reason,
                    Some("rib_wall_too_thin")
                );
            }
            balance(&split);
        }
    }
    #[test]
    fn zero_min_wall_still_keeps_blind_backing() {
        let cfg = LayerConfig {
            min_wall: 0.0,
            ..config()
        };
        let split = split_color_layers(&fixture(0.5), &cfg).unwrap();
        assert_eq!(split.ribs_placed, 0);
        balance(&split);
    }

    #[test]
    fn reservation_keeps_at_least_min_backing_even_without_min_wall() {
        // R3: the wall behind a rib socket stays reserved for later connections, and its
        // thickness is max(min_wall, MIN_BACKING), also when min_wall is 0.
        let reserved_volume = |min_wall: f64| -> f64 {
            with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
                let mut runs = Default::default();
                let island = to_manifold(&Piece::from_mesh(roof()), &mut runs)?;
                let base = Manifold::cube(20.0, 20.0, 1.7, false);
                let cfg = LayerConfig {
                    min_wall,
                    ..config()
                };
                let (built, placed) = build(
                    &base,
                    &island,
                    &[],
                    &[],
                    &base.union(&island),
                    &runs,
                    2,
                    &cfg,
                    work,
                )?
                .expect("ribs fit a 1.7 mm wall");
                assert!(placed > 0);
                Ok(built.reserved.volume())
            })
            .unwrap()
        };
        let none = reserved_volume(0.0);
        let backing = reserved_volume(MIN_BACKING);
        assert!((none - backing).abs() < 1e-6, "{none} vs {backing}");
        assert!(reserved_volume(0.3) <= backing + 1e-6);
    }

    #[test]
    fn tilted_thick_wall_still_gets_ribs() {
        let slab = Manifold::cube(60.0, 60.0, 4.0, true)
            .rotate(10.0, 0.0, 0.0)
            .translate(10.0, 10.0, 5.0);
        let mut mesh = roof();
        let mut base = from_manifold(&slab, &Default::default()).unwrap().mesh;
        base.tri_attr.fill(1);
        mesh.append(&base);
        let split = split_color_layers(&mesh, &config()).unwrap();
        assert!(split.ribs_placed > 0, "{:?}", split.connection_by_island);
        balance(&split);
    }

    #[test]
    fn no_wall_and_zero_ribs_keep_pocket_balance() {
        let split = split_color_layers(&roof(), &config()).unwrap();
        assert_eq!(split.ribs_placed, 0);
        balance(&split);
        let mesh = super::super::tests::painted_box([20.0, 20.0, 10.0], 4, true);
        let split = split_color_layers(
            &mesh,
            &LayerConfig {
                rib_count: 0,
                ..config()
            },
        )
        .unwrap();
        assert_eq!(split.ribs_placed, 0);
        assert!(split.clearance_volume > 0.0);
        assert_eq!(split.connection_by_island[0].reason, Some("rib_count_zero"));
        balance(&split);
    }
    #[test]
    fn full_volume_support_detects_off_grid_void_taper_and_overhanging_footprint() {
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            let full = Manifold::cube(2.0, 2.0, 2.0, false);
            let guard = Manifold::cube(1.3, 1.3, 0.8, false).translate(0.1, 0.1, 0.5);
            let void = Manifold::cube(0.013, 2.0, 0.2, false).translate(0.373, 0.0, 0.9);
            assert!(supported(&guard, &full, work)?);
            assert!(!supported(
                &guard,
                &work.eval(full.difference(&void))?,
                work
            )?);
            let taper = Manifold::hull_pts(&[
                [0.0, 0.0, 0.0],
                [2.0, 0.0, 0.0],
                [0.0, 2.0, 0.0],
                [2.0, 2.0, 0.0],
                [0.0, 0.0, 2.0],
                [0.5, 0.0, 2.0],
                [0.0, 2.0, 2.0],
                [0.5, 2.0, 2.0],
            ]);
            assert!(!supported(&guard, &taper, work)?);
            let edge = guard.translate(1.0, 0.0, 0.0);
            assert!(!supported(&edge, &full, work)?);
            Ok(())
        })
        .unwrap();
    }
    #[test]
    fn obstacle_between_withdrawal_endpoints_rejects_ribs() {
        with_layer_work(&AtomicBool::new(false), MAX_POCKET_TIME, |work| {
            let mut runs = Default::default();
            let island = to_manifold(&Piece::from_mesh(roof()), &mut runs)?;
            let base = Manifold::cube(20.0, 20.0, 1.7, false);
            let obstruction = Manifold::cube(20.0, 20.0, 0.1, false).translate(0.0, 0.0, 15.0);
            assert!(!conflict(&island, &obstruction, 0.0, work)?);
            assert!(!conflict(
                &island.translate(0.0, 0.0, 40.0),
                &obstruction,
                0.0,
                work
            )?);
            let result = build(
                &base,
                &island,
                &[obstruction],
                &[],
                &base.union(&island),
                &runs,
                2,
                &config(),
                work,
            )?;
            assert!(matches!(result, Err("rib_conflict")));
            Ok(())
        })
        .unwrap();
    }
}
