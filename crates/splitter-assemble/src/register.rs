//! Registration of two planar faces: find the rigid motion that lays face B onto face A
//! (antiparallel normals, matching outlines). The in-plane part is a 2D contour registration:
//! arclength resampling, exhaustive cyclic-shift Procrustes for the start values, point-to-polyline
//! ICP for refinement, hole centroids (connector bores / pegs) as markers.

use crate::faces::PlanarFace;
use crate::math::{add, scale, sub, Transform, V3};

type P2 = [f64; 2];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegisterOptions {
    /// Outline deviation (RMS, mm) at which the quality drops to about 0.6.
    pub match_tol: f64,
    /// Number of resampled outline points.
    pub samples: usize,
    /// Also try the mirrored hypothesis and report it if it fits better.
    pub try_mirror: bool,
}

impl Default for RegisterOptions {
    fn default() -> Self {
        Self {
            match_tol: 0.2,
            samples: 128,
            try_mirror: true,
        }
    }
}

/// Result of registering face B onto face A.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceFit {
    /// Moves part B (its own coordinates) into the coordinates of part A so the faces touch.
    pub transform: Transform,
    /// Symmetric outline deviation, mm.
    pub rms: f64,
    pub max_dev: f64,
    /// RMS distance of matched marker (hole) centroids, if both faces have holes.
    pub marker_rms: Option<f64>,
    /// Number of marker pairs matched / markers without a partner.
    pub markers_matched: usize,
    pub markers_unmatched: usize,
    /// Number of clearly different in-plane rotations that fit equally well (1 = unique).
    /// Circular outlines without markers report the number of start values tried.
    pub symmetry_order: usize,
    /// The fit needs a mirrored part B (transform has determinant -1).
    pub mirrored: bool,
    /// 0..1, see README ("Gütezahl").
    pub quality: f64,
    /// In-plane rotation of the solution, radians (relative to the canonical face frames).
    pub angle: f64,
    /// In-plane offset of the solution in A's face axes, mm (see [`mate_transform`]).
    pub shift: [f64; 2],
}

#[derive(Clone, Copy)]
struct Rigid2 {
    c: f64,
    s: f64,
    t: P2,
}

impl Rigid2 {
    fn apply(&self, p: P2) -> P2 {
        [
            self.c * p[0] - self.s * p[1] + self.t[0],
            self.s * p[0] + self.c * p[1] + self.t[1],
        ]
    }
    fn angle(&self) -> f64 {
        self.s.atan2(self.c)
    }
}

/// Least-squares rigid motion mapping `src[i]` to `dst[i]`.
fn procrustes(src: &[P2], dst: &[P2]) -> Rigid2 {
    let n = src.len() as f64;
    let ms = src
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
    let md = dst
        .iter()
        .fold([0.0, 0.0], |a, p| [a[0] + p[0] / n, a[1] + p[1] / n]);
    let (mut sd, mut sc) = (0.0, 0.0);
    for (p, q) in src.iter().zip(dst) {
        let (a, b) = ([p[0] - ms[0], p[1] - ms[1]], [q[0] - md[0], q[1] - md[1]]);
        sd += a[0] * b[0] + a[1] * b[1];
        sc += a[0] * b[1] - a[1] * b[0];
    }
    let h = sd.hypot(sc);
    let (c, s) = if h > 1e-300 {
        (sd / h, sc / h)
    } else {
        (1.0, 0.0)
    };
    Rigid2 {
        c,
        s,
        t: [
            md[0] - (c * ms[0] - s * ms[1]),
            md[1] - (s * ms[0] + c * ms[1]),
        ],
    }
}

fn resample(poly: &[P2], n: usize) -> Vec<P2> {
    let m = poly.len();
    let seg: Vec<f64> = (0..m)
        .map(|i| (poly[(i + 1) % m][0] - poly[i][0]).hypot(poly[(i + 1) % m][1] - poly[i][1]))
        .collect();
    let total: f64 = seg.iter().sum();
    let mut out = Vec::with_capacity(n);
    let (mut i, mut acc) = (0usize, 0.0);
    for k in 0..n {
        let target = total * k as f64 / n as f64;
        while i + 1 < m && acc + seg[i] < target {
            acc += seg[i];
            i += 1;
        }
        let f = if seg[i] > 0.0 {
            ((target - acc) / seg[i]).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (a, b) = (poly[i], poly[(i + 1) % m]);
        out.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
    }
    out
}

/// Closest point on a closed polyline: `(squared distance, point, segment index)`.
fn closest_on_polyline(p: P2, poly: &[P2]) -> (f64, P2, usize) {
    let m = poly.len();
    let mut best = (f64::INFINITY, p, 0);
    for i in 0..m {
        let (a, b) = (poly[i], poly[(i + 1) % m]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let l2 = dx * dx + dy * dy;
        let t = if l2 > 0.0 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let q = [a[0] + dx * t, a[1] + dy * t];
        let d2 = (p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]);
        if d2 < best.0 {
            best = (d2, q, i);
        }
    }
    best
}

struct Outline {
    /// Outer loop polyline (counter-clockwise), capped in length for the ICP.
    poly: Vec<P2>,
    samples: Vec<P2>,
    /// Original outline vertices (at most 1024, evenly thinned).
    verts: Vec<P2>,
    markers: Vec<P2>,
}

fn outline(face: &PlanarFace, flip_y: bool, n: usize) -> Option<Outline> {
    let outer = face.outer()?;
    let f = |p: V3| {
        let q = face.to_plane(p);
        if flip_y {
            [q[0], -q[1]]
        } else {
            q
        }
    };
    let mut poly: Vec<P2> = outer.points.iter().map(|&p| f(p)).collect();
    if flip_y {
        poly.reverse();
    }
    let stride = poly.len().div_ceil(1024).max(1);
    let verts: Vec<P2> = poly.iter().step_by(stride).copied().collect();
    if poly.len() > 1024 {
        poly = resample(&poly, 1024);
    }
    let samples = resample(&poly, n);
    let markers = face.markers().map(|h| f(h.centroid)).collect();
    Some(Outline {
        poly,
        samples,
        verts,
        markers,
    })
}

struct Scored {
    rigid: Rigid2,
    rms: f64,
    max: f64,
    marker_rms: Option<f64>,
    matched: usize,
    unmatched: usize,
    cost: f64,
}

fn score(a: &Outline, b: &Outline, r: Rigid2, tol: f64) -> Scored {
    let inv = Rigid2 {
        c: r.c,
        s: -r.s,
        t: [
            -(r.c * r.t[0] + r.s * r.t[1]),
            -(-r.s * r.t[0] + r.c * r.t[1]),
        ],
    };
    let (mut sum, mut max, mut cnt) = (0.0, 0.0f64, 0usize);
    for &p in &b.samples {
        let d2 = closest_on_polyline(r.apply(p), &a.poly).0;
        sum += d2;
        max = max.max(d2);
        cnt += 1;
    }
    for &p in &a.samples {
        let d2 = closest_on_polyline(inv.apply(p), &b.poly).0;
        sum += d2;
        max = max.max(d2);
        cnt += 1;
    }
    let rms = (sum / cnt.max(1) as f64).sqrt();
    // Markers: greedy nearest pairs.
    let mut free: Vec<P2> = a.markers.clone();
    let (mut msum, mut matched) = (0.0, 0usize);
    let limit = 5.0 * tol;
    for &m in &b.markers {
        let q = r.apply(m);
        let best = free
            .iter()
            .enumerate()
            .map(|(i, f)| ((f[0] - q[0]).hypot(f[1] - q[1]), i))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        if let Some((d, i)) = best {
            if d <= limit {
                msum += d * d;
                matched += 1;
                free.swap_remove(i);
            }
        }
    }
    let unmatched = a.markers.len() + b.markers.len() - 2 * matched;
    let marker_rms = (matched > 0).then(|| (msum / matched as f64).sqrt());
    let cost = rms + marker_rms.unwrap_or(0.0) + unmatched as f64 * tol;
    Scored {
        rigid: r,
        rms,
        max: max.sqrt(),
        marker_rms,
        matched,
        unmatched,
        cost,
    }
}

fn icp(a: &Outline, b: &Outline, start: Rigid2) -> Rigid2 {
    // Phase 1: point-to-point (wide basin).
    let mut r = start;
    for _ in 0..12 {
        let dst: Vec<P2> = b
            .samples
            .iter()
            .map(|&p| closest_on_polyline(r.apply(p), &a.poly).1)
            .collect();
        r = procrustes(&b.samples, &dst);
    }
    // Phase 2: point-to-line Gauss-Newton. Sliding along the outline costs nothing here, so the
    // rotation of nearly round outlines converges instead of creeping.
    let m = a.poly.len();
    for _ in 0..40 {
        let mut h = [[0.0f64; 3]; 3];
        let mut g = [0.0f64; 3];
        for &p in &b.samples {
            let x = r.apply(p);
            let (_, q, i) = closest_on_polyline(x, &a.poly);
            let (s0, s1) = (a.poly[i], a.poly[(i + 1) % m]);
            let len = (s1[0] - s0[0]).hypot(s1[1] - s0[1]);
            if len <= 0.0 {
                continue;
            }
            let n = [(s1[1] - s0[1]) / len, -(s1[0] - s0[0]) / len];
            let res = n[0] * (x[0] - q[0]) + n[1] * (x[1] - q[1]);
            let j = [n[0] * -x[1] + n[1] * x[0], n[0], n[1]];
            for u in 0..3 {
                g[u] += j[u] * res;
                for v in 0..3 {
                    h[u][v] += j[u] * j[v];
                }
            }
        }
        let damp = 1e-9 * (h[0][0] + h[1][1] + h[2][2]).max(1e-300);
        for (u, row) in h.iter_mut().enumerate() {
            row[u] += damp;
        }
        let Some(d) = solve3(h, [-g[0], -g[1], -g[2]]) else {
            break;
        };
        // Compose the small motion (rotation d[0] about the origin, then translation) with r.
        let (sn, cs) = d[0].sin_cos();
        r = Rigid2 {
            c: cs * r.c - sn * r.s,
            s: sn * r.c + cs * r.s,
            t: [
                cs * r.t[0] - sn * r.t[1] + d[1],
                sn * r.t[0] + cs * r.t[1] + d[2],
            ],
        };
        if d[0].abs() + d[1].abs() + d[2].abs() < 1e-14 {
            break;
        }
    }
    r
}

fn solve3(m: [[f64; 3]; 3], b: [f64; 3]) -> Option<[f64; 3]> {
    let det = |m: &[[f64; 3]; 3]| {
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
            - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    };
    let d = det(&m);
    if !d.is_finite() || d.abs() < 1e-300 {
        return None;
    }
    let mut out = [0.0; 3];
    for (k, o) in out.iter_mut().enumerate() {
        let mut mk = m;
        for (row, bv) in mk.iter_mut().zip(b) {
            row[k] = bv;
        }
        *o = det(&mk) / d;
    }
    out.iter().all(|x| x.is_finite()).then_some(out)
}

/// Vertex-to-vertex polish: if the outlines share their vertices (parts cut from the same mesh),
/// a few Procrustes steps on mutually nearest vertex pairs give the exact pose. For outlines with
/// different vertices the result is no better and the caller keeps the ICP pose.
fn polish(a: &Outline, b: &Outline, start: Rigid2) -> Option<Rigid2> {
    let d2 = |p: P2, q: P2| (p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]);
    let mut r = start;
    for _ in 0..4 {
        let moved: Vec<P2> = b.verts.iter().map(|&p| r.apply(p)).collect();
        let nearest_a: Vec<usize> = moved
            .iter()
            .map(|&q| {
                (0..a.verts.len())
                    .min_by(|&i, &j| d2(a.verts[i], q).total_cmp(&d2(a.verts[j], q)))
                    .unwrap_or(0)
            })
            .collect();
        let nearest_b: Vec<usize> = a
            .verts
            .iter()
            .map(|&q| {
                (0..moved.len())
                    .min_by(|&i, &j| d2(moved[i], q).total_cmp(&d2(moved[j], q)))
                    .unwrap_or(0)
            })
            .collect();
        let (mut src, mut dst) = (Vec::new(), Vec::new());
        for (bi, &ai) in nearest_a.iter().enumerate() {
            if nearest_b[ai] == bi {
                src.push(b.verts[bi]);
                dst.push(a.verts[ai]);
            }
        }
        if src.len() < 3 || src.len() * 2 < b.verts.len().min(a.verts.len()) {
            return None;
        }
        r = procrustes(&src, &dst);
    }
    Some(r)
}

fn angle_diff(a: f64, b: f64) -> f64 {
    let mut d = (a - b) % std::f64::consts::TAU;
    if d > std::f64::consts::PI {
        d -= std::f64::consts::TAU;
    }
    if d < -std::f64::consts::PI {
        d += std::f64::consts::TAU;
    }
    d.abs()
}

/// Best 2D fit of outline `b` onto `a`, plus the number of equally good distinct rotations.
fn fit2(
    a: &Outline,
    b: &Outline,
    opts: &RegisterOptions,
    prefer_angle: Option<f64>,
) -> (Scored, usize) {
    let n = a.samples.len();
    let mean = |s: &[P2]| {
        s.iter().fold([0.0, 0.0], |m, p| {
            [m[0] + p[0] / n as f64, m[1] + p[1] / n as f64]
        })
    };
    let (ma, mb) = (mean(&a.samples), mean(&b.samples));
    let ca: Vec<P2> = a
        .samples
        .iter()
        .map(|p| [p[0] - ma[0], p[1] - ma[1]])
        .collect();
    let cb: Vec<P2> = b
        .samples
        .iter()
        .map(|p| [p[0] - mb[0], p[1] - mb[1]])
        .collect();
    let energy: f64 = ca
        .iter()
        .chain(&cb)
        .map(|p| p[0] * p[0] + p[1] * p[1])
        .sum();
    // Residual of the best rotation for every cyclic shift.
    let mut shifts: Vec<(f64, f64)> = (0..n)
        .map(|s| {
            let (mut sd, mut sc) = (0.0, 0.0);
            for i in 0..n {
                let (p, q) = (cb[i], ca[(i + s) % n]);
                sd += p[0] * q[0] + p[1] * q[1];
                sc += p[0] * q[1] - p[1] * q[0];
            }
            (
                ((energy - 2.0 * sd.hypot(sc)) / n as f64).max(0.0),
                sc.atan2(sd),
            )
        })
        .collect();
    shifts.sort_by(|x, y| x.0.total_cmp(&y.0));
    let min_sep = 3.0f64.to_radians();
    let mut starts: Vec<f64> = Vec::new();
    for &(_, ang) in &shifts {
        if starts.len() >= 8 {
            break;
        }
        if starts.iter().all(|&s| angle_diff(s, ang) > min_sep) {
            starts.push(ang);
        }
    }
    // Marker-derived start angles (disambiguate rotationally symmetric outlines).
    for &ha in a.markers.iter().take(6) {
        for &hb in b.markers.iter().take(6) {
            let (ra, rb) = (
                (ha[0] - ma[0]).hypot(ha[1] - ma[1]),
                (hb[0] - mb[0]).hypot(hb[1] - mb[1]),
            );
            if ra > 10.0 * opts.match_tol && (ra - rb).abs() <= 5.0 * opts.match_tol {
                let ang =
                    (ha[1] - ma[1]).atan2(ha[0] - ma[0]) - (hb[1] - mb[1]).atan2(hb[0] - mb[0]);
                if starts
                    .iter()
                    .all(|&s| angle_diff(s, ang) > 0.2f64.to_radians())
                {
                    starts.push(ang);
                }
            }
        }
    }
    if let Some(p) = prefer_angle {
        starts.push(p);
    }
    let mut scored: Vec<Scored> = starts
        .iter()
        .map(|&ang| {
            let (s, c) = ang.sin_cos();
            let start = Rigid2 {
                c,
                s,
                t: [
                    ma[0] - (c * mb[0] - s * mb[1]),
                    ma[1] - (s * mb[0] + c * mb[1]),
                ],
            };
            let coarse = score(a, b, icp(a, b, start), opts.match_tol);
            match polish(a, b, coarse.rigid) {
                Some(fine) => {
                    let fine = score(a, b, fine, opts.match_tol);
                    if fine.cost <= coarse.cost {
                        fine
                    } else {
                        coarse
                    }
                }
                None => coarse,
            }
        })
        .collect();
    scored.sort_by(|x, y| x.cost.total_cmp(&y.cost));
    let best_cost = scored[0].cost;
    let band = best_cost + (0.05 * opts.match_tol).max(0.1 * best_cost);
    let mut distinct: Vec<f64> = Vec::new();
    for s in scored.iter().filter(|s| s.cost <= band) {
        let ang = s.rigid.angle();
        if distinct.iter().all(|&d| angle_diff(d, ang) > min_sep) {
            distinct.push(ang);
        }
    }
    let order = distinct.len();
    let pick = match prefer_angle {
        // Among equally good solutions take the one closest to the requested angle.
        Some(p) => scored
            .iter()
            .enumerate()
            .filter(|(_, s)| s.cost <= band)
            .min_by(|x, y| {
                angle_diff(x.1.rigid.angle(), p).total_cmp(&angle_diff(y.1.rigid.angle(), p))
            })
            .map(|x| x.0)
            .unwrap_or(0),
        None => 0,
    };
    (scored.swap_remove(pick), order)
}

/// Rigid motion that maps face `b` (frame of part B) onto face `a` with antiparallel normals,
/// in-plane rotation `angle` (radians) and in-plane offset `shift` (in A's face axes), leaving
/// a `gap` (mm) between the faces. `mirrored` produces the reflecting variant.
pub fn mate_transform(
    a: &PlanarFace,
    b: &PlanarFace,
    angle: f64,
    shift: [f64; 2],
    gap: f64,
    mirrored: bool,
) -> Transform {
    let (ua, va) = a.basis();
    let (ub, vb) = b.basis();
    let (s, c) = angle.sin_cos();
    // Rows that produce the 2D coordinates in A's frame from a vector in B's part frame.
    let (rx, ry) = if mirrored {
        (
            sub(scale(ub, c), scale(vb, s)),
            add(scale(ub, s), scale(vb, c)),
        )
    } else {
        (
            add(scale(ub, c), scale(vb, s)),
            sub(scale(ub, s), scale(vb, c)),
        )
    };
    let mut m = [[0.0; 3]; 3];
    for (i, row) in m.iter_mut().enumerate() {
        for (j, x) in row.iter_mut().enumerate() {
            *x = ua[i] * rx[j] + va[i] * ry[j] - a.normal[i] * b.normal[j];
        }
    }
    let lin = Transform { m, t: [0.0; 3] };
    let target = add(
        add(a.centroid, add(scale(ua, shift[0]), scale(va, shift[1]))),
        scale(a.normal, gap),
    );
    Transform {
        m,
        t: sub(target, lin.apply_vec(b.centroid)),
    }
}

/// Quality figure 0..1 from outline deviation, area agreement, markers and ambiguity.
pub fn quality(rms: f64, area_a: f64, area_b: f64, unmatched_markers: usize, tol: f64) -> f64 {
    let shape = (-0.5 * (rms / tol) * (rms / tol)).exp();
    let area = area_a.min(area_b) / area_a.max(area_b).max(1e-300);
    shape * area * 0.8f64.powi(unmatched_markers as i32)
}

fn run(
    a: &PlanarFace,
    b: &PlanarFace,
    opts: &RegisterOptions,
    mirrored: bool,
    prefer: Option<f64>,
) -> Option<FaceFit> {
    let n = opts.samples.max(16);
    let oa = outline(a, false, n)?;
    let ob = outline(b, !mirrored, n)?;
    let (s, order) = fit2(&oa, &ob, opts, prefer);
    // 2D solution: a2 = R(angle) * b' + t, b' relative to B's centroid.
    let angle = s.rigid.angle();
    Some(FaceFit {
        transform: mate_transform(a, b, angle, s.rigid.t, 0.0, mirrored),
        rms: s.rms,
        max_dev: s.max,
        marker_rms: s.marker_rms,
        markers_matched: s.matched,
        markers_unmatched: s.unmatched,
        symmetry_order: order,
        mirrored,
        quality: quality(
            s.rms + s.marker_rms.unwrap_or(0.0),
            a.area,
            b.area,
            s.unmatched,
            opts.match_tol,
        ),
        angle,
        shift: s.rigid.t,
    })
}

/// Registers face `b` onto face `a`. Returns the better of the regular and (if enabled) the
/// mirrored hypothesis; the mirrored one only wins if it is clearly better.
pub fn register_faces(a: &PlanarFace, b: &PlanarFace, opts: &RegisterOptions) -> Option<FaceFit> {
    let regular = run(a, b, opts, false, None)?;
    if !opts.try_mirror {
        return Some(regular);
    }
    match run(a, b, opts, true, None) {
        Some(m) if m.rms + 0.25 * opts.match_tol < regular.rms && m.quality > regular.quality => {
            Some(m)
        }
        _ => Some(regular),
    }
}

/// Like [`register_faces`] (regular hypothesis only) but among equally good solutions returns the
/// one whose in-plane rotation is closest to `prefer_angle` - used for manual snapping.
pub fn register_near(
    a: &PlanarFace,
    b: &PlanarFace,
    opts: &RegisterOptions,
    prefer_angle: f64,
) -> Option<FaceFit> {
    run(a, b, opts, false, Some(prefer_angle))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::{extract_planar_faces, FaceOptions};
    use crate::math::dist;
    use crate::refslice::{cut_plane, models, transformed};

    #[test]
    fn registers_scattered_blob_halves() {
        let m = models::blob(20.0, 4);
        let (a, b) = cut_plane(&m, [0.4, -0.3, 1.2], [0.3, 0.2, 0.93]);
        let scatter = Transform::translation([70.0, -20.0, 33.0])
            .after(&Transform::rotation([0.4, -0.8, 0.3], 2.2));
        let b2 = transformed(&b, &scatter);
        let fa = extract_planar_faces(&a, &FaceOptions::default());
        let fb = extract_planar_faces(&b2, &FaceOptions::default());
        let fit = register_faces(&fa[0], &fb[0], &RegisterOptions::default()).unwrap();
        assert!(!fit.mirrored && fit.symmetry_order == 1, "{fit:?}");
        assert!(fit.rms < 1e-6 && fit.quality > 0.999, "{fit:?}");
        // transform must undo the scatter
        let back = fit.transform.after(&scatter);
        let worst = b
            .positions
            .iter()
            .map(|&p| dist(back.apply(p), p))
            .fold(0.0, f64::max);
        assert!(worst < 1e-5, "worst {worst}");
    }

    #[test]
    fn detects_mirrored_half() {
        let m = models::blob(20.0, 4);
        let (a, b) = cut_plane(&m, [0.4, -0.3, 1.2], [0.3, 0.2, 0.93]);
        let b2 = transformed(&b, &Transform::mirror([50.0, 0.0, 0.0], [1.0, 0.2, 0.0]));
        let fa = extract_planar_faces(&a, &FaceOptions::default());
        let fb = extract_planar_faces(&b2, &FaceOptions::default());
        let fit = register_faces(&fa[0], &fb[0], &RegisterOptions::default()).unwrap();
        assert!(
            fit.mirrored && fit.transform.mirrors() && fit.rms < 1e-6,
            "{fit:?}"
        );
        // Without the mirror hypothesis the fit is clearly worse (this outline is only mildly chiral).
        let no = register_faces(
            &fa[0],
            &fb[0],
            &RegisterOptions {
                try_mirror: false,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            !no.mirrored && no.rms > 1000.0 * fit.rms && no.quality < fit.quality,
            "{no:?}"
        );
    }

    #[test]
    fn circle_is_reported_as_ambiguous() {
        let m = models::icosphere(20.0, 4);
        let (a, b) = cut_plane(&m, [0.0, 0.0, 3.3], [0.0, 0.0, 1.0]);
        let fa = extract_planar_faces(&a, &FaceOptions::default());
        let fb = extract_planar_faces(&b, &FaceOptions::default());
        let fit = register_faces(&fa[0], &fb[0], &RegisterOptions::default()).unwrap();
        assert!(fit.symmetry_order > 1, "{fit:?}");
    }
}
