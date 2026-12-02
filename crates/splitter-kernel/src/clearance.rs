//! Kernel-independent pocket profiles, direction classification and dust filtering.

use splitter_mesh::math::{add, cross, dot, length, normalize, scale, sub, Vec3};

pub(crate) const MAX_CLUSTER_ANGLE: f64 = 5.0 * std::f64::consts::PI / 180.0;

/// Pocket debris must be below 0.1% of the largest body, capped at the nominal layer's
/// default `min_volume` (50 mm³), so larger detached islands remain real parts.
pub(crate) fn retain_pocket_components<T>(components: &mut Vec<(f64, T)>) {
    let largest = components.iter().map(|(v, _)| *v).fold(0.0, f64::max);
    let threshold = 50.0_f64.min(0.001 * largest);
    // Keep inward shells (negative signed volume): removing one would fill a cavity.
    components.retain(|(volume, _)| *volume < 0.0 || *volume >= threshold && *volume > 0.0);
}

#[derive(Clone, Debug)]
pub(crate) struct Direction {
    pub normal: Vec3,
    pub tangent: Vec3,
    pub angle: f64,
}

/// Deterministic first-fit clusters. The representative stays fixed: angular errors cannot
/// accumulate through a chain of neighbouring faces. Positions are never clustered.
pub(crate) fn classify(
    groups: &mut Vec<Direction>,
    normal: Vec3,
    tangent: Vec3,
    limit: usize,
) -> Option<usize> {
    if let Some((i, group)) = groups
        .iter_mut()
        .enumerate()
        .find(|(_, g)| dot(g.normal, normal) >= MAX_CLUSTER_ANGLE.cos())
    {
        // Chord length is accurate near zero, unlike acos(dot).
        group.angle = group
            .angle
            .max(2.0 * (length(sub(normal, group.normal)) / 2.0).min(1.0).asin());
        return Some(i);
    }
    if groups.len() >= limit {
        return None;
    }
    groups.push(Direction {
        normal,
        tangent: normalize(sub(tangent, scale(normal, dot(tangent, normal)))),
        angle: 0.0,
    });
    Some(groups.len() - 1)
}

pub(crate) struct Profile {
    pub radius: f64,
    pub outward: f64,
    pub inward: f64,
}

#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    lo: Vec3,
    hi: Vec3,
}

impl Bounds {
    pub fn points(points: &[Vec3]) -> Self {
        Self {
            lo: [0, 1, 2].map(|k| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min)),
            hi: [0, 1, 2].map(|k| {
                points
                    .iter()
                    .map(|p| p[k])
                    .fold(f64::NEG_INFINITY, f64::max)
            }),
        }
    }

    pub fn swept(self, offsets: Self) -> Self {
        Self {
            lo: add(self.lo, offsets.lo),
            hi: add(self.hi, offsets.hi),
        }
    }

    fn overlaps(self, other: Self) -> bool {
        (0..3).all(|k| self.lo[k] <= other.hi[k] + 1e-8 && other.lo[k] <= self.hi[k] + 1e-8)
    }
}

/// Conservative broad phase: only sweeps near the base's boundary can remove base material.
/// Leaves contain up to eight triangle boxes; false positives are safe.
pub(crate) struct SurfaceBounds {
    bounds: Bounds,
    children: Option<Box<[SurfaceBounds; 2]>>,
}

impl SurfaceBounds {
    pub fn build<E>(boxes: &mut [Bounds], check: &impl Fn() -> Result<(), E>) -> Result<Self, E> {
        check()?;
        let bounds = Bounds {
            lo: [0, 1, 2].map(|k| boxes.iter().map(|b| b.lo[k]).fold(f64::INFINITY, f64::min)),
            hi: [0, 1, 2].map(|k| {
                boxes
                    .iter()
                    .map(|b| b.hi[k])
                    .fold(f64::NEG_INFINITY, f64::max)
            }),
        };
        let children = if boxes.len() > 8 {
            let axis = (0..3)
                .max_by(|&a, &b| {
                    (bounds.hi[a] - bounds.lo[a]).total_cmp(&(bounds.hi[b] - bounds.lo[b]))
                })
                .unwrap();
            let mid = boxes.len() / 2;
            boxes.select_nth_unstable_by(mid, |a, b| {
                (a.lo[axis] + a.hi[axis]).total_cmp(&(b.lo[axis] + b.hi[axis]))
            });
            let (left, right) = boxes.split_at_mut(mid);
            Some(Box::new([
                Self::build(left, check)?,
                Self::build(right, check)?,
            ]))
        } else {
            None
        };
        Ok(Self { bounds, children })
    }

    pub fn overlaps(&self, bounds: Bounds) -> bool {
        self.bounds.overlaps(bounds)
            && self
                .children
                .as_ref()
                .is_none_or(|c| c.iter().any(|child| child.overlaps(bounds)))
    }
}

impl Direction {
    /// For every member normal, the requested disk + inward segment lies inside this
    /// cylinder. Padding also encloses the ball of the pocket simplification tolerance.
    pub fn profile(&self, lateral: f64, depth: f64, tolerance: f64) -> Profile {
        let sin = self.angle.sin();
        Profile {
            radius: (lateral + depth * sin + tolerance) / (std::f64::consts::PI / 16.0).cos(),
            outward: lateral * sin + tolerance,
            inward: depth + lateral * sin + tolerance,
        }
    }

    pub fn offsets(&self, lateral: f64, depth: f64, tolerance: f64) -> Vec<Vec3> {
        let p = self.profile(lateral, depth, tolerance);
        let v = cross(self.normal, self.tangent);
        let mut offsets = Vec::with_capacity(32);
        for i in 0..16 {
            let angle = std::f64::consts::TAU * i as f64 / 16.0;
            let side = add(
                scale(self.tangent, p.radius * angle.cos()),
                scale(v, p.radius * angle.sin()),
            );
            offsets.push(add(side, scale(self.normal, p.outward)));
            offsets.push(sub(side, scale(self.normal, p.inward)));
        }
        offsets
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pocket_dust_filter_keeps_islands_and_threshold_boundary() {
        let mut components = vec![
            (0.012, "dust"),
            (436.0, "island"),
            (0.005, "numerical dust"),
            (1.185, "larger dust"),
            (90_000.0, "main"),
            (50.0, "boundary"),
            (-0.01, "cavity"),
        ];
        retain_pocket_components(&mut components);
        assert_eq!(
            components,
            vec![
                (436.0, "island"),
                (90_000.0, "main"),
                (50.0, "boundary"),
                (-0.01, "cavity")
            ]
        );
    }

    #[test]
    fn pocket_dust_filter_scales_down_and_never_removes_the_main_body() {
        let mut components = vec![(100.0, ()), (0.1, ()), (0.099, ())];
        retain_pocket_components(&mut components);
        assert_eq!(components, vec![(100.0, ()), (0.1, ())]);
        let mut tiny = vec![(0.005, ()), (0.0, ())];
        retain_pocket_components(&mut tiny);
        assert_eq!(tiny, vec![(0.005, ())]);
        let mut empty: Vec<(f64, ())> = Vec::new();
        retain_pocket_components(&mut empty);
        assert!(empty.is_empty());
    }

    #[test]
    fn surface_bounds_never_reject_a_possible_contact() {
        let boxes: Vec<_> = (0..1000)
            .map(|i| {
                let p = [(i % 31) as f64, (i % 17) as f64, (i % 7) as f64];
                Bounds::points(&[p, add(p, [0.2, 0.3, 0.4])])
            })
            .collect();
        let tree = SurfaceBounds::build(&mut boxes.clone(), &|| Ok::<_, ()>(())).unwrap();
        for b in &boxes {
            assert!(tree.overlaps(*b));
            assert!(tree.overlaps(b.swept(Bounds::points(&[[-0.1; 3], [0.1; 3]]))));
        }
        assert!(!tree.overlaps(Bounds::points(&[[100.0; 3], [101.0; 3]])));
        let empty = SurfaceBounds::build(&mut [], &|| Ok::<_, ()>(())).unwrap();
        assert!(!empty.overlaps(boxes[0]));
        assert!(SurfaceBounds::build(&mut boxes.clone(), &|| Err(())).is_err());
    }

    #[test]
    fn curved_cap_with_thousands_of_directions_has_bounded_clusters() {
        let mesh = splitter_testkit::models::icosphere(10.0, 5);
        let mut groups = Vec::new();
        let mut normals = std::collections::BTreeSet::new();
        for t in 0..mesh.triangles.len() {
            let [a, b, c] = mesh.corners(t);
            let n = normalize(cross(sub(b, a), sub(c, a)));
            if n[2] < 0.5 {
                continue;
            }
            normals.insert(n.map(|v| (v * 1e9).round() as i64));
            let i = classify(&mut groups, n, normalize(sub(b, a)), 1024).unwrap();
            assert!(dot(n, groups[i].normal) >= MAX_CLUSTER_ANGLE.cos() - 1e-12);
        }
        assert!(normals.len() > 1024, "{}", normals.len());
        assert!(groups.len() < 300, "{}", groups.len());
        assert!(groups.iter().all(|g| g.angle <= MAX_CLUSTER_ANGLE + 1e-12));
        assert!(classify(&mut groups, [0.0, 0.0, -1.0], [1.0, 0.0, 0.0], 0).is_none());
    }

    #[test]
    fn profile_encloses_requested_play_and_has_a_bounded_excess() {
        let dir = Direction {
            normal: [0.0, 0.0, 1.0],
            tangent: [1.0, 0.0, 0.0],
            angle: MAX_CLUSTER_ANGLE,
        };
        for (lateral, depth) in [(0.15_f64, 0.15_f64), (0.2, 0.0), (0.0, 0.1), (1.0, 1.0)] {
            let tolerance = if lateral > 0.0 && depth > 0.0 {
                lateral.min(depth)
            } else {
                lateral.max(depth)
            } / 20.0;
            let offsets = dir.offsets(lateral, depth, tolerance);
            let p = dir.profile(lateral, depth, tolerance);
            // Hausdorff upper bound, including simplification error in both directions.
            let bound = 2.0 * (dir.angle / 2.0).sin() * lateral.hypot(depth)
                + (p.radius - lateral).hypot(p.outward)
                + tolerance;
            if lateral == 0.15 && depth == 0.15 {
                assert!(bound < 0.0576);
            }
            for tilt in [0.0, MAX_CLUSTER_ANGLE / 2.0, MAX_CLUSTER_ANGLE] {
                for azimuth in 0..24 {
                    let a = std::f64::consts::TAU * azimuth as f64 / 24.0;
                    let n = [tilt.sin() * a.cos(), tilt.sin() * a.sin(), tilt.cos()];
                    // Support functions test all extrema of the continuous disk and segment,
                    // rather than just their sampled vertices.
                    for j in 0..1000 {
                        let z = 1.0 - 2.0 * (j as f64 + 0.5) / 1000.0;
                        let a = j as f64 * 2.399963229728653;
                        let r = (1.0 - z * z).sqrt();
                        let q = [r * a.cos(), r * a.sin(), z];
                        let d = dot(q, n).clamp(-1.0, 1.0);
                        let requested = lateral * (1.0 - d * d).sqrt() + depth * (-d).max(0.0);
                        let actual = offsets
                            .iter()
                            .map(|p| dot(*p, q))
                            .fold(f64::NEG_INFINITY, f64::max);
                        assert!(actual + 1e-12 >= requested + tolerance);
                        assert!(actual + tolerance <= requested + bound + 1e-12);
                    }
                }
            }
        }
    }
}
