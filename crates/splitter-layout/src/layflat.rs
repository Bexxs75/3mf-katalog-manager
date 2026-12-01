//! "Lay flat": rotate a model so a chosen face (or the best automatic face) rests on the bed.

use crate::geom2d::{convex_hull, point_in_convex};
use crate::math::{add, cross, dot, normalize, rotation_between, scale3, sub, Mat4, Vec3};
use crate::transform::{apply, Transformed};
use crate::LayoutError;
use rayon::prelude::*;
use splitter_mesh::Mesh;
use std::collections::HashMap;

const DOWN: Vec3 = [0.0, 0.0, -1.0];

/// Unit normal and area of every triangle (zero normal for degenerate triangles).
fn tri_normals_areas(mesh: &Mesh) -> Vec<(Vec3, f64)> {
    (0..mesh.triangles.len())
        .into_par_iter()
        .map(|t| {
            let [a, b, c] = mesh.corners(t);
            let n = cross(sub(b, a), sub(c, a));
            let len = dot(n, n).sqrt();
            if len > 0.0 && len.is_finite() {
                (scale3(n, 1.0 / len), 0.5 * len)
            } else {
                ([0.0; 3], 0.0)
            }
        })
        .collect()
}

/// Matrix rotating the model so that the outward direction `normal` points straight down,
/// about the bounding-box centre, then dropping it onto Z = 0.
pub fn lay_flat_matrix(mesh: &Mesh, normal: Vec3) -> Result<Mat4, LayoutError> {
    let n = normalize(normal).ok_or(LayoutError::DegenerateNormal)?;
    let (lo, hi) = mesh.bounding_box().ok_or(LayoutError::EmptyMesh)?;
    let c = scale3(add(lo, hi), 0.5);
    let r = rotation_between(n, DOWN).about(c);
    let max_d = mesh
        .positions
        .par_iter()
        .map(|&p| dot(p, n))
        .reduce(|| f64::NEG_INFINITY, f64::max);
    // z' = -(dot(p,n) - dot(c,n)) + c.z, minimum at max dot.
    let zmin = -(max_d - dot(c, n)) + c[2];
    Ok(Mat4::translation([0.0, 0.0, -zmin]).mul(&r))
}

/// Puts the face with outward `normal` onto the bed.
pub fn lay_flat_on_normal(mesh: &Mesh, normal: Vec3) -> Result<Transformed, LayoutError> {
    let matrix = lay_flat_matrix(mesh, normal)?;
    Ok(Transformed {
        mesh: apply(mesh, &matrix),
        matrix,
    })
}

/// Puts the selected triangle (its plane) onto the bed.
pub fn lay_flat_on_triangle(mesh: &Mesh, tri: usize) -> Result<Transformed, LayoutError> {
    if tri >= mesh.triangles.len() {
        return Err(LayoutError::TriangleOutOfRange(tri));
    }
    let [a, b, c] = mesh.corners(tri);
    lay_flat_on_normal(mesh, cross(sub(b, a), sub(c, a)))
}

/// Edge-connected triangles coplanar with `tri` (normal within `angle_tol_deg`):
/// the flat region a UI highlights when the user hovers a face.
pub fn coplanar_region(mesh: &Mesh, tri: usize, angle_tol_deg: f64) -> Vec<usize> {
    if tri >= mesh.triangles.len() {
        return Vec::new();
    }
    let na = tri_normals_areas(mesh);
    let n0 = na[tri].0;
    let cos_tol = angle_tol_deg.to_radians().cos();
    let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (i, t) in mesh.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(i);
        }
    }
    let mut seen = vec![false; mesh.triangles.len()];
    let mut stack = vec![tri];
    seen[tri] = true;
    let mut out = Vec::new();
    while let Some(i) = stack.pop() {
        out.push(i);
        let t = mesh.triangles[i];
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            for &j in &edges[&(a.min(b), a.max(b))] {
                if !seen[j] && dot(na[j].0, n0) >= cos_tol {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
    }
    out.sort_unstable();
    out
}

/// Weights of the automatic rest-face score (higher score = better).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestWeights {
    /// Contact area, normalised by the largest candidate contact.
    pub contact: f64,
    /// Overhang area needing support, normalised by total surface area.
    pub overhang: f64,
    /// Print height, normalised by the bounding-box diagonal.
    pub height: f64,
    /// Penalty if the centre of mass lies outside the contact hull.
    pub unstable: f64,
}

impl Default for RestWeights {
    fn default() -> Self {
        Self {
            contact: 1.0,
            overhang: 1.0,
            height: 0.2,
            unstable: 2.0,
        }
    }
}

impl RestWeights {
    /// Prefer the largest flat contact face.
    pub fn largest_face() -> Self {
        Self {
            contact: 1.0,
            overhang: 0.0,
            height: 0.0,
            unstable: 2.0,
        }
    }
    /// Prefer the smallest overhang (least support material).
    pub fn least_overhang() -> Self {
        Self {
            contact: 0.1,
            overhang: 1.0,
            height: 0.0,
            unstable: 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RestOptions {
    /// Triangles whose normal deviates up to this angle count as the same flat face.
    pub angle_tolerance_deg: f64,
    /// Vertices up to this distance (mm) above the bed count as touching.
    pub plane_tolerance_mm: f64,
    /// Overhangs steeper than this angle from vertical need support (slicer default 45°).
    pub support_angle_deg: f64,
    /// Number of candidate directions examined (largest flat areas first).
    pub max_candidates: usize,
    /// Faces with less contact than this (mm²) are not offered.
    pub min_contact_mm2: f64,
    pub weights: RestWeights,
}

impl Default for RestOptions {
    fn default() -> Self {
        Self {
            angle_tolerance_deg: 1.0,
            plane_tolerance_mm: 0.05,
            support_angle_deg: 45.0,
            max_candidates: 48,
            min_contact_mm2: 0.5,
            weights: RestWeights::default(),
        }
    }
}

/// One possible resting face with its evaluation.
#[derive(Debug, Clone, PartialEq)]
pub struct RestCandidate {
    /// Outward normal (original model coordinates) that will point down.
    pub normal: Vec3,
    /// Area touching the bed, mm².
    pub contact_area: f64,
    /// Downward-facing area steeper than the support angle (excluding the contact), mm².
    pub overhang_area: f64,
    /// Print height after laying flat, mm.
    pub height: f64,
    /// Centre of mass projects into the convex hull of the contact.
    pub stable: bool,
    pub score: f64,
    /// Matrix that lays the model on this face (see [`lay_flat_matrix`]).
    pub matrix: Mat4,
}

fn volume_centroid(mesh: &Mesh) -> Vec3 {
    let (mut v, mut c) = (0.0, [0.0; 3]);
    for t in 0..mesh.triangles.len() {
        let [a, b, d] = mesh.corners(t);
        let vol = dot(a, cross(b, d)) / 6.0;
        v += vol;
        c = add(c, scale3(add(add(a, b), d), vol / 4.0));
    }
    if v.abs() > 1e-12 {
        scale3(c, 1.0 / v)
    } else {
        let n = mesh.positions.len().max(1) as f64;
        scale3(
            mesh.positions.iter().fold([0.0; 3], |s, &p| add(s, p)),
            1.0 / n,
        )
    }
}

fn basis(n: Vec3) -> (Vec3, Vec3) {
    let helper = if n[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let u = normalize(cross(n, helper)).unwrap_or([1.0, 0.0, 0.0]);
    (u, cross(n, u))
}

/// Candidate resting faces, best first. Candidates are the largest groups of
/// equally oriented triangles that lie on the model's outer support plane.
pub fn rest_candidates(mesh: &Mesh, opts: &RestOptions) -> Result<Vec<RestCandidate>, LayoutError> {
    candidates(mesh, opts, &[])
}

fn candidates(
    mesh: &Mesh,
    opts: &RestOptions,
    support_normals: &[Vec3],
) -> Result<Vec<RestCandidate>, LayoutError> {
    if mesh.triangles.is_empty() {
        return Err(LayoutError::EmptyMesh);
    }
    let na = tri_normals_areas(mesh);
    let total_area: f64 = na.iter().map(|x| x.1).sum();
    let (lo, hi) = mesh.bounding_box().ok_or(LayoutError::EmptyMesh)?;
    let diag = crate::math::norm(sub(hi, lo)).max(1e-9);

    // Bin normals (~1° cells) and sum area-weighted normals per bin.
    const K: f64 = 57.0;
    let mut bins: HashMap<[i32; 3], (Vec3, f64)> = HashMap::new();
    for &(n, a) in &na {
        if a <= 0.0 {
            continue;
        }
        let key = [
            (n[0] * K).round() as i32,
            (n[1] * K).round() as i32,
            (n[2] * K).round() as i32,
        ];
        let e = bins.entry(key).or_insert(([0.0; 3], 0.0));
        e.0 = add(e.0, scale3(n, a));
        e.1 += a;
    }
    let mut dirs: Vec<([i32; 3], Vec3, f64)> = bins
        .into_iter()
        .filter_map(|(k, (s, a))| normalize(s).map(|n| (k, n, a)))
        .collect();
    // Deterministic order: area desc, then key.
    dirs.sort_by(|a, b| b.2.total_cmp(&a.2).then(a.0.cmp(&b.0)));
    dirs.truncate(opts.max_candidates.max(1));
    dirs.extend(support_normals.iter().map(|&n| ([0; 3], n, 0.0)));

    let centroid = volume_centroid(mesh);
    let cos_tol = opts.angle_tolerance_deg.to_radians().cos();
    let sin_support = opts.support_angle_deg.to_radians().sin();

    let evals: Vec<Option<RestCandidate>> = dirs
        .par_iter()
        .map(|&(_, n, _)| {
            let (min_d, max_d) = mesh
                .positions
                .iter()
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), &p| {
                    (a.min(dot(p, n)), b.max(dot(p, n)))
                });
            let on_bed = |p: Vec3| dot(p, n) >= max_d - opts.plane_tolerance_mm;
            let (u, w) = basis(n);
            let mut contact_area = 0.0;
            let mut overhang = 0.0;
            // Ribs and separate contact vertices also support the centre of mass.
            let contact_pts: Vec<[f64; 2]> = mesh
                .positions
                .iter()
                .filter(|&&p| on_bed(p))
                .map(|&p| [dot(p, u), dot(p, w)])
                .collect();
            for (t, &(tn, a)) in na.iter().enumerate() {
                if a <= 0.0 {
                    continue;
                }
                let c = mesh.corners(t);
                let all_on_bed = c.iter().all(|&p| on_bed(p));
                let d = dot(tn, n);
                if all_on_bed {
                    if d >= cos_tol {
                        contact_area += a;
                    }
                } else if d > sin_support {
                    overhang += a;
                }
            }
            if contact_area < opts.min_contact_mm2 {
                return None;
            }
            let hull = convex_hull(&contact_pts);
            let stable = point_in_convex(&hull, [dot(centroid, u), dot(centroid, w)], 1e-9);
            Some(RestCandidate {
                normal: n,
                contact_area,
                overhang_area: overhang,
                height: max_d - min_d,
                stable,
                score: 0.0,
                matrix: Mat4::IDENTITY,
            })
        })
        .collect();

    let mut cands: Vec<RestCandidate> = Vec::new();
    for c in evals.into_iter().flatten() {
        // Merge duplicates (same face split over neighbouring bins): keep the larger contact.
        if let Some(prev) = cands.iter_mut().find(|p| {
            dot(p.normal, c.normal)
                >= if support_normals.is_empty() {
                    cos_tol
                } else {
                    1.0 - 1e-12
                }
        }) {
            if c.contact_area > prev.contact_area {
                *prev = c;
            }
        } else {
            cands.push(c);
        }
    }
    let max_contact = cands
        .iter()
        .map(|c| c.contact_area)
        .fold(0.0, f64::max)
        .max(1e-12);
    let wts = opts.weights;
    for c in &mut cands {
        c.score = wts.contact * c.contact_area / max_contact
            - wts.overhang * c.overhang_area / total_area.max(1e-12)
            - wts.height * c.height / diag
            - if c.stable { 0.0 } else { wts.unstable };
        c.matrix = lay_flat_matrix(mesh, c.normal)?;
    }
    cands.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then(b.contact_area.total_cmp(&a.contact_area))
    });
    Ok(cands)
}

/// Lays the model on its best automatic face.
pub fn best_rest(
    mesh: &Mesh,
    opts: &RestOptions,
) -> Result<(RestCandidate, Transformed), LayoutError> {
    let best = rest_candidates(mesh, opts)?
        .into_iter()
        .next()
        .ok_or(LayoutError::NoFlatFace)?;
    let t = Transformed {
        mesh: apply(mesh, &best.matrix),
        matrix: best.matrix,
    };
    Ok((best, t))
}

/// How much more a face must carry than the current footing before a part is turned onto it.
/// Below this, the part keeps the orientation it was modelled in.
const SETTLE_GAIN: f64 = 1.5;

/// Matrix that lays a loose part (one solid) on its largest flat, stable face, or `None` when the
/// part already stands well. A roof plate cut out of a model stands on its narrow edge at the
/// pitch of the roof; on the bed it belongs flat on its broad side. A part whose current footing
/// carries at least 1/[`SETTLE_GAIN`] of the best face keeps its orientation, unless a stable
/// thin-shell orientation at least halves its height. Convex-hull support planes also qualify
/// when they lower the height by at least 25% and the current face does not already carry well,
/// including spatial shells that cannot lie thin.
/// Surface details can make the broad side have less actual contact than its narrow edge.
pub fn settle_flat(mesh: &Mesh) -> Option<Mat4> {
    let opts = RestOptions {
        min_contact_mm2: 0.0,
        weights: RestWeights::largest_face(),
        ..RestOptions::default()
    };
    let support_normals = crate::support_hull::normals(&mesh.positions, opts.max_candidates);
    let cands = candidates(mesh, &opts, &support_normals).ok()?;
    let (lo, hi) = mesh.bounding_box()?;
    let height = hi[2] - lo[2];
    let thin = cands
        .iter()
        .filter(|c| c.stable && c.height < height * 0.5)
        .filter(|c| {
            let mut lo = [f64::INFINITY; 2];
            let mut hi = [f64::NEG_INFINITY; 2];
            for &p in &mesh.positions {
                let q = c.matrix.transform_point(p);
                for k in 0..2 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
            c.height * 4.0 <= (hi[0] - lo[0]).min(hi[1] - lo[1])
        })
        .min_by(|a, b| {
            a.height
                .total_cmp(&b.height)
                .then(b.contact_area.total_cmp(&a.contact_area))
        });
    if let Some(thin) = thin {
        return Some(thin.matrix);
    }
    let best = cands.iter().find(|c| c.stable)?;
    let cos_tol = opts.angle_tolerance_deg.to_radians().cos();
    let current = cands
        .iter()
        .filter(|c| dot(c.normal, DOWN) >= cos_tol)
        .max_by(|a, b| a.contact_area.total_cmp(&b.contact_area));
    let current_contact = current.map_or(0.0, |c| c.contact_area);
    // Keep a broad roof side on the bed even when resting on its eaves would be lower.
    if best.contact_area <= current_contact * SETTLE_GAIN && current_contact > 0.0 {
        return None;
    }
    if let Some(lower) = cands
        .iter()
        .filter(|c| c.stable && c.height <= height * 0.75)
        .min_by(|a, b| {
            a.height
                .total_cmp(&b.height)
                .then(b.contact_area.total_cmp(&a.contact_area))
        })
    {
        return Some(lower.matrix);
    }
    // Preserve thin slabs and stable hull-only footings, but let a gable turn off its eaves
    // onto a much broader side even though that increases its bounding-box height.
    let already_thin = height * 4.0 <= (hi[0] - lo[0]).min(hi[1] - lo[1]);
    let hull_only = current.is_some_and(|c| c.stable && c.contact_area == 0.0);
    if best.height > height + opts.plane_tolerance_mm && (already_thin || hull_only) {
        return None;
    }
    if dot(best.normal, DOWN) >= cos_tol {
        return None;
    }
    (best.contact_area > current_contact * SETTLE_GAIN).then_some(best.matrix)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testshapes::{cuboid, pyramid};
    use crate::transform::{rotate, Pivot, Rotation};

    #[test]
    fn cube_on_triangle_face() {
        let m = cuboid([0.0; 3], [10.0, 20.0, 30.0]);
        // triangle 4 is on the +Y side? use the x=10 face (triangles 6/7).
        let t = lay_flat_on_triangle(&m, 6).unwrap();
        let (lo, hi) = t.mesh.bounding_box().unwrap();
        assert!(lo[2].abs() < 1e-9);
        assert!((hi[2] - lo[2] - 10.0).abs() < 1e-9);
        assert!((t.mesh.signed_volume() - m.signed_volume()).abs() < 1e-6);
    }

    #[test]
    fn auto_prefers_largest_stable_face() {
        let m = cuboid([0.0; 3], [10.0, 20.0, 30.0]);
        let tilted = rotate(&m, Rotation::EulerDeg([33.0, 12.0, 70.0]), Pivot::BoxCenter).mesh;
        let (best, t) = best_rest(&tilted, &RestOptions::default()).unwrap();
        assert!((best.contact_area - 600.0).abs() < 1e-6, "{best:?}");
        let (lo, hi) = t.mesh.bounding_box().unwrap();
        assert!((hi[2] - lo[2] - 10.0).abs() < 1e-6);
        assert!(best.stable);
    }

    #[test]
    fn pyramid_rests_on_base() {
        let m = rotate(
            &pyramid(20.0, 30.0),
            Rotation::EulerDeg([180.0, 0.0, 0.0]),
            Pivot::BoxCenter,
        )
        .mesh;
        let (best, t) = best_rest(&m, &RestOptions::default()).unwrap();
        assert!((best.contact_area - 400.0).abs() < 1e-6);
        assert!(best.overhang_area < 1e-9);
        let (_, hi) = t.mesh.bounding_box().unwrap();
        assert!((hi[2] - 30.0).abs() < 1e-6);
    }

    #[test]
    fn a_tilted_roof_plate_settles_on_its_broad_side() {
        // 30 x 20 mm plate, 1.7 mm thick, standing at a roof pitch of 40°.
        let plate = cuboid([0.0; 3], [30.0, 20.0, 1.7]);
        let tilted = rotate(
            &plate,
            Rotation::EulerDeg([40.0, 0.0, 0.0]),
            Pivot::BoxCenter,
        )
        .mesh;
        let (lo, hi) = tilted.bounding_box().unwrap();
        assert!(hi[2] - lo[2] > 10.0);
        let m = settle_flat(&tilted).expect("the plate is turned");
        let flat = apply(&tilted, &m);
        let (lo, hi) = flat.bounding_box().unwrap();
        assert!(
            lo[2].abs() < 1e-9 && (hi[2] - lo[2] - 1.7).abs() < 1e-6,
            "{lo:?} {hi:?}"
        );
        assert!((flat.signed_volume() - plate.signed_volume()).abs() < 1e-6);
        // It stays where it was on the bed (turned about its own centre).
        let centre = |m: &Mesh| {
            let (lo, hi) = m.bounding_box().unwrap();
            [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
        };
        let (a, b) = (centre(&tilted), centre(&flat));
        assert!((a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    }

    #[test]
    fn joined_gable_roof_rests_on_a_broad_side_and_stays_there() {
        // Analytic 1.2 mm inward shell of color_tests::gable(&[4, 5, 6, 7]):
        // 40 mm wide, 20 mm high, 30 mm long, joined at the ridge.
        let inset = 1.2 * 2.0_f64.sqrt();
        let mut shell = crate::testshapes::prism(
            &[
                [0.0, 0.0],
                [20.0, 20.0],
                [40.0, 0.0],
                [40.0 - inset, 0.0],
                [20.0, 20.0 - inset],
                [inset, 0.0],
            ],
            0.0,
            30.0,
        );
        shell.tri_attr = vec![2; shell.triangles.len()];
        let roof = rotate(&shell, Rotation::EulerDeg([90.0, 0.0, 0.0]), Pivot::Origin).mesh;
        for angles in [[0.0; 3], [0.0, 0.0, 37.0], [7.0, -9.0, 37.0]] {
            let roof = rotate(&roof, Rotation::EulerDeg(angles), Pivot::BoxCenter).mesh;
            let flat = apply(&roof, &settle_flat(&roof).unwrap_or(Mat4::IDENTITY));
            let (lo, hi) = flat.bounding_box().unwrap();
            let contact: f64 = (0..flat.triangles.len())
                .filter(|&t| flat.corners(t).iter().all(|p| p[2].abs() < 1e-6))
                .map(|t| {
                    let [a, b, c] = flat.corners(t);
                    crate::math::norm(cross(sub(b, a), sub(c, a))) * 0.5
                })
                .sum();
            assert!(lo[2].abs() < 1e-6);
            assert!(
                contact > 700.0,
                "{angles:?}: height {}, contact {contact}",
                hi[2] - lo[2]
            );
            assert!((flat.signed_volume() - roof.signed_volume()).abs() < 1e-6);
            assert_eq!(flat.triangles, roof.triangles);
            assert_eq!(flat.tri_attr, roof.tri_attr);
            assert_eq!(settle_flat(&flat), None, "{angles:?}");
        }
    }

    #[test]
    fn spatial_roof_shell_rests_on_hull_plane_between_its_tips() {
        // A connected pitched shell: the two tips support it, but no surface face spans them.
        // Like the chapel it cannot become a thin slab just by turning it.
        let mut shell = crate::testshapes::prism(
            &[
                [-23.4, 0.0],
                [0.0, 35.3],
                [23.4, 0.0],
                [22.0, 1.5],
                [0.0, 33.3],
                [-22.0, 1.5],
            ],
            0.0,
            47.9,
        );
        shell.tri_attr = vec![3; shell.triangles.len()];
        let opts = RestOptions {
            min_contact_mm2: 0.0,
            ..Default::default()
        };
        assert!(rest_candidates(&shell, &opts)
            .unwrap()
            .iter()
            .all(|c| !c.stable || c.height > 47.9 * 0.75));
        let matrix = settle_flat(&shell).expect("hull plane lowers the shell by over 25%");
        let flat = apply(&shell, &matrix);
        let (lo, hi) = flat.bounding_box().unwrap();
        assert!(lo[2].abs() < 1e-9);
        assert!((hi[2] - 35.3).abs() < 1e-6, "{lo:?} {hi:?}");
        assert!((flat.signed_volume() - shell.signed_volume()).abs() < 1e-6);
        assert_eq!(flat.triangles, shell.triangles);
        assert_eq!(flat.tri_attr, shell.tri_attr);
        assert_eq!(settle_flat(&flat), None);

        // Rotating the same shell in XY must not hide that support plane.
        let turned = rotate(
            &shell,
            Rotation::EulerDeg([0.0, 0.0, 37.0]),
            Pivot::BoxCenter,
        )
        .mesh;
        let flat = apply(&turned, &settle_flat(&turned).unwrap());
        let (lo, hi) = flat.bounding_box().unwrap();
        assert!((hi[2] - lo[2] - 35.3).abs() < 1e-6);
    }

    #[test]
    fn ribbed_facade_settles_despite_smaller_contact_area() {
        // Both broad sides are recessed; only two short ribs touch the bed.
        let outline = [
            [0.0, 0.0],
            [1.5, 0.0],
            [1.5, 1.0],
            [1.3, 1.0],
            [1.3, 71.9],
            [1.5, 71.9],
            [1.5, 72.9],
            [0.0, 72.9],
            [0.0, 71.9],
            [0.2, 71.9],
            [0.2, 1.0],
            [0.0, 1.0],
        ];
        let upright = rotate(
            &crate::testshapes::prism(&outline, 0.0, 30.0),
            Rotation::EulerDeg([90.0, 0.0, 0.0]),
            Pivot::BoxCenter,
        )
        .mesh;
        let flat = apply(
            &upright,
            &settle_flat(&upright).expect("thin facade must lie flat"),
        );
        let (lo, hi) = flat.bounding_box().unwrap();
        assert!(lo[2].abs() < 1e-8 && (hi[2] - 1.5).abs() < 1e-8);
        assert!((flat.signed_volume() - upright.signed_volume()).abs() < 1e-6);
        assert_eq!(settle_flat(&flat), None);
    }

    #[test]
    fn isolated_contact_vertices_can_support_a_recessed_face() {
        let mut mesh = cuboid([0.0; 3], [30.0, 1.5, 72.9]);
        // Recess both broad faces at their centres, keeping their four corners on the bed.
        for (triangles, corners, center) in [
            ([4, 5], [0, 1, 5, 4], [15.0, 0.2, 36.45]),
            ([8, 9], [2, 3, 7, 6], [15.0, 1.3, 36.45]),
        ] {
            let index = mesh.positions.len() as u32;
            mesh.positions.push(center);
            mesh.triangles[triangles[0]] = [corners[0], corners[1], index];
            mesh.triangles[triangles[1]] = [corners[1], corners[2], index];
            mesh.triangles.push([corners[2], corners[3], index]);
            mesh.triangles.push([corners[3], corners[0], index]);
        }
        let flat = apply(
            &mesh,
            &settle_flat(&mesh).expect("corner contacts support the shell"),
        );
        let (lo, hi) = flat.bounding_box().unwrap();
        assert!(lo[2].abs() < 1e-8 && hi[2] < 2.0, "{lo:?} {hi:?}");
    }

    #[test]
    fn parts_that_already_stand_well_are_not_turned() {
        // A plate lying flat, and a box standing on a footing as large as its largest side.
        assert_eq!(settle_flat(&cuboid([0.0; 3], [30.0, 20.0, 1.7])), None);
        assert_eq!(settle_flat(&cuboid([0.0; 3], [20.0, 20.0, 25.0])), None);
        // An upright wall on its narrow edge lies down.
        assert!(settle_flat(&cuboid([0.0; 3], [30.0, 2.0, 20.0])).is_some());
    }

    #[test]
    fn coplanar_region_of_box_face() {
        let m = cuboid([0.0; 3], [1.0; 3]);
        assert_eq!(coplanar_region(&m, 0, 1.0), vec![0, 1]);
    }
}
