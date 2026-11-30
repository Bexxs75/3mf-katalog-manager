//! 2D geometry in the local coordinates of a cut face: polygons with holes, distances,
//! convex offsetting and an ear-clipping triangulator.

/// Point in the local (u, v) coordinates of a cut face, millimetres.
pub type P2 = [f64; 2];

/// Twice-area threshold below which a triangle counts as degenerate (mm²).
const AREA_EPS: f64 = 1e-10;

/// Twice the signed area of triangle `a b c` (positive if counter-clockwise).
pub fn orient(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Signed area of a closed loop (positive if counter-clockwise).
pub fn signed_area(l: &[P2]) -> f64 {
    let n = l.len();
    let mut s = 0.0;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        s += a[0] * b[1] - a[1] * b[0];
    }
    0.5 * s
}

pub fn dist(a: P2, b: P2) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

/// Distance from point `p` to the closed segment `a b`.
pub fn dist_point_segment(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let len2 = dx * dx + dy * dy;
    let t = if len2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    dist(p, [a[0] + t * dx, a[1] + t * dy])
}

fn on_segment(p: P2, a: P2, b: P2) -> bool {
    p[0] >= a[0].min(b[0])
        && p[0] <= a[0].max(b[0])
        && p[1] >= a[1].min(b[1])
        && p[1] <= a[1].max(b[1])
}

/// Whether the closed segments `a b` and `c d` share at least one point.
pub fn segments_intersect(a: P2, b: P2, c: P2, d: P2) -> bool {
    let (o1, o2, o3, o4) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    if ((o1 > 0.0 && o2 < 0.0) || (o1 < 0.0 && o2 > 0.0))
        && ((o3 > 0.0 && o4 < 0.0) || (o3 < 0.0 && o4 > 0.0))
    {
        return true;
    }
    (o1 == 0.0 && on_segment(c, a, b))
        || (o2 == 0.0 && on_segment(d, a, b))
        || (o3 == 0.0 && on_segment(a, c, d))
        || (o4 == 0.0 && on_segment(b, c, d))
}

/// Distance between the closed segments `a b` and `c d` (0 if they intersect).
pub fn dist_segment_segment(a: P2, b: P2, c: P2, d: P2) -> f64 {
    if segments_intersect(a, b, c, d) {
        return 0.0;
    }
    dist_point_segment(a, c, d)
        .min(dist_point_segment(b, c, d))
        .min(dist_point_segment(c, a, b))
        .min(dist_point_segment(d, a, b))
}

/// Whether `p` lies in the closed convex counter-clockwise polygon `poly`.
pub fn point_in_convex(p: P2, poly: &[P2]) -> bool {
    let n = poly.len();
    n >= 3 && (0..n).all(|i| orient(poly[i], poly[(i + 1) % n], p) >= 0.0)
}

/// Distance between the segment `a b` and the filled convex polygon `poly` (0 if they overlap).
pub fn dist_segment_convex(a: P2, b: P2, poly: &[P2]) -> f64 {
    if point_in_convex(a, poly) || point_in_convex(b, poly) {
        return 0.0;
    }
    let n = poly.len();
    (0..n)
        .map(|i| dist_segment_segment(a, b, poly[i], poly[(i + 1) % n]))
        .fold(f64::INFINITY, f64::min)
}

/// Distance between two filled convex polygons (0 if they overlap).
pub fn dist_convex_convex(p: &[P2], q: &[P2]) -> f64 {
    if p.iter().any(|&x| point_in_convex(x, q)) || q.iter().any(|&x| point_in_convex(x, p)) {
        return 0.0;
    }
    let n = p.len();
    (0..n)
        .map(|i| dist_segment_convex(p[i], p[(i + 1) % n], q))
        .fold(f64::INFINITY, f64::min)
}

/// Miter offset of a convex counter-clockwise polygon.
///
/// Every edge with outward unit normal `(nx, ny)` is moved outward by `h(nx, ny)` (negative values
/// move it inward). Returns `None` if the result degenerates (an edge collapses or flips).
pub fn offset_convex(poly: &[P2], h: impl Fn(f64, f64) -> f64) -> Option<Vec<P2>> {
    let n = poly.len();
    if n < 3 {
        return None;
    }
    // Offset line of edge i: normal · x = c.
    let mut lines = Vec::with_capacity(n);
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt();
        if len <= 1e-12 {
            return None;
        }
        let (nx, ny) = (dy / len, -dx / len);
        lines.push((nx, ny, nx * a[0] + ny * a[1] + h(nx, ny)));
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let (n1x, n1y, c1) = lines[(i + n - 1) % n];
        let (n2x, n2y, c2) = lines[i];
        let det = n1x * n2y - n1y * n2x;
        if det.abs() < 1e-12 {
            // Collinear neighbours: move the vertex straight along the shared normal.
            let d = c2 - (n2x * poly[i][0] + n2y * poly[i][1]);
            out.push([poly[i][0] + n2x * d, poly[i][1] + n2y * d]);
        } else {
            out.push([(c1 * n2y - c2 * n1y) / det, (n1x * c2 - n2x * c1) / det]);
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        let old = [poly[j][0] - poly[i][0], poly[j][1] - poly[i][1]];
        let new = [out[j][0] - out[i][0], out[j][1] - out[i][1]];
        if old[0] * new[0] + old[1] * new[1] <= 1e-9 {
            return None;
        }
    }
    Some(out)
}

/// Rounded offset of a convex counter-clockwise polygon: the polygon grown by a disc of radius
/// `r`, with every corner arc approximated by points on the arc at most 15 degrees apart.
/// The result lies inside the exact rounded offset and contains the polygon.
pub fn round_offset_convex(poly: &[P2], r: f64) -> Vec<P2> {
    let n = poly.len();
    let normal = |i: usize| -> (f64, f64) {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
        let len = (dx * dx + dy * dy).sqrt().max(1e-300);
        (dy / len, -dx / len)
    };
    let mut out = Vec::with_capacity(2 * n);
    for (i, v) in poly.iter().enumerate() {
        let (px, py) = normal((i + n - 1) % n);
        let (qx, qy) = normal(i);
        let turn = (px * qy - py * qx).atan2(px * qx + py * qy).max(0.0);
        let steps = (turn / (std::f64::consts::PI / 12.0)).ceil().max(1.0) as usize;
        for k in 0..=steps {
            let (s, c) = (turn * k as f64 / steps as f64).sin_cos();
            out.push([v[0] + r * (c * px - s * py), v[1] + r * (s * px + c * py)]);
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionError {
    /// A loop has fewer than three distinct vertices.
    TooFewVertices,
    /// A loop encloses (almost) no area.
    ZeroArea,
    /// A coordinate is NaN or infinite.
    NonFinite,
}

impl std::fmt::Display for RegionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooFewVertices => "a loop has fewer than three distinct vertices",
            Self::ZeroArea => "a loop encloses no area",
            Self::NonFinite => "a coordinate is not finite",
        })
    }
}

impl std::error::Error for RegionError {}

/// Planar face with holes in local 2D coordinates: one outer loop and any number of holes.
///
/// The constructor normalises the orientation (outer counter-clockwise, holes clockwise), so the
/// material is always on the left of every edge. Loops are expected to be simple and mutually
/// disjoint with every hole inside the outer loop; [`Region2::is_simple`] checks that in O(n²).
#[derive(Debug, Clone, PartialEq)]
pub struct Region2 {
    outer: Vec<P2>,
    holes: Vec<Vec<P2>>,
}

fn clean_loop(mut l: Vec<P2>, ccw: bool) -> Result<Vec<P2>, RegionError> {
    if l.iter().any(|p| !p[0].is_finite() || !p[1].is_finite()) {
        return Err(RegionError::NonFinite);
    }
    l.dedup();
    while l.len() > 1 && l.first() == l.last() {
        l.pop();
    }
    if l.len() < 3 {
        return Err(RegionError::TooFewVertices);
    }
    let a = signed_area(&l);
    if a.abs() <= 1e-9 {
        return Err(RegionError::ZeroArea);
    }
    if (a > 0.0) != ccw {
        l.reverse();
    }
    Ok(l)
}

impl Region2 {
    pub fn new(outer: Vec<P2>, holes: Vec<Vec<P2>>) -> Result<Self, RegionError> {
        let outer = clean_loop(outer, true)?;
        let holes = holes
            .into_iter()
            .map(|h| clean_loop(h, false))
            .collect::<Result<_, _>>()?;
        Ok(Self { outer, holes })
    }

    /// Outer loop, counter-clockwise.
    pub fn outer(&self) -> &[P2] {
        &self.outer
    }

    /// Holes, each clockwise.
    pub fn holes(&self) -> &[Vec<P2>] {
        &self.holes
    }

    /// Outer loop followed by the holes.
    pub fn loops(&self) -> impl Iterator<Item = &[P2]> {
        std::iter::once(self.outer.as_slice()).chain(self.holes.iter().map(Vec::as_slice))
    }

    /// All boundary segments.
    pub fn segments(&self) -> impl Iterator<Item = (P2, P2)> + '_ {
        self.loops()
            .flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()])))
    }

    /// Area in mm² (outer loop minus holes).
    pub fn area(&self) -> f64 {
        self.loops().map(signed_area).sum()
    }

    /// Area centroid (outer loop minus holes); the first outline point for a degenerate region.
    pub fn centroid(&self) -> P2 {
        let (mut a, mut cx, mut cy) = (0.0, 0.0, 0.0);
        for l in self.loops() {
            for i in 0..l.len() {
                let (p, q) = (l[i], l[(i + 1) % l.len()]);
                let k = p[0] * q[1] - q[0] * p[1];
                a += k;
                cx += (p[0] + q[0]) * k;
                cy += (p[1] + q[1]) * k;
            }
        }
        if a.abs() < 1e-12 || !a.is_finite() {
            return self.outer[0];
        }
        [cx / (3.0 * a), cy / (3.0 * a)]
    }

    pub fn bbox(&self) -> (P2, P2) {
        let mut lo = self.outer[0];
        let mut hi = self.outer[0];
        for p in &self.outer {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        (lo, hi)
    }

    /// Even-odd point test over all loops (points exactly on the boundary may go either way).
    pub fn contains(&self, p: P2) -> bool {
        let mut inside = false;
        for (a, b) in self.segments() {
            if (a[1] > p[1]) != (b[1] > p[1]) {
                let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
                if x > p[0] {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Distance from `p` to the nearest boundary segment (outline or hole), always ≥ 0.
    pub fn boundary_distance(&self, p: P2) -> f64 {
        self.segments()
            .map(|(a, b)| dist_point_segment(p, a, b))
            .fold(f64::INFINITY, f64::min)
    }

    /// Distance to the boundary, positive inside the material and negative outside.
    pub fn signed_distance(&self, p: P2) -> f64 {
        let d = self.boundary_distance(p);
        if self.contains(p) {
            d
        } else {
            -d
        }
    }

    /// O(n²) check: no two boundary edges touch except neighbours at their shared vertex,
    /// and every hole lies inside the outer loop and outside all other holes.
    pub fn is_simple(&self) -> bool {
        let loops: Vec<&[P2]> = self.loops().collect();
        let mut edges = Vec::new();
        for (li, l) in loops.iter().enumerate() {
            for i in 0..l.len() {
                edges.push((li, i, l.len(), l[i], l[(i + 1) % l.len()]));
            }
        }
        for (x, &(l1, i1, n1, a, b)) in edges.iter().enumerate() {
            for &(l2, i2, _, c, d) in &edges[x + 1..] {
                let adjacent = l1 == l2 && ((i1 + 1) % n1 == i2 || (i2 + 1) % n1 == i1);
                if adjacent {
                    // Neighbours may only share the common vertex.
                    let (s, e, f) = if (i1 + 1) % n1 == i2 {
                        (b, a, d)
                    } else {
                        (a, b, c)
                    };
                    if orient(s, e, f) == 0.0
                        && (e[0] - s[0]) * (f[0] - s[0]) + (e[1] - s[1]) * (f[1] - s[1]) > 0.0
                    {
                        return false;
                    }
                } else if segments_intersect(a, b, c, d) {
                    return false;
                }
            }
        }
        let outer_only = Region2 {
            outer: self.outer.clone(),
            holes: Vec::new(),
        };
        for (i, h) in self.holes.iter().enumerate() {
            if !outer_only.contains(h[0]) {
                return false;
            }
            for (j, o) in self.holes.iter().enumerate() {
                if i != j
                    && (Region2 {
                        outer: o.iter().rev().copied().collect(),
                        holes: Vec::new(),
                    })
                    .contains(h[0])
                {
                    return false;
                }
            }
        }
        true
    }

    /// Approximate pole of inaccessibility: the interior point farthest from the boundary
    /// (the widest spot of the medial axis). Deterministic grid search with local refinement.
    pub fn pole_of_inaccessibility(&self) -> (P2, f64) {
        let (lo, hi) = self.bbox();
        let mut centre = [(lo[0] + hi[0]) * 0.5, (lo[1] + hi[1]) * 0.5];
        let mut half = [(hi[0] - lo[0]) * 0.5, (hi[1] - lo[1]) * 0.5];
        let mut best = (self.outer[0], 0.0);
        const N: usize = 24;
        for _ in 0..8 {
            for iy in 0..=N {
                for ix in 0..=N {
                    let p = [
                        centre[0] - half[0] + 2.0 * half[0] * ix as f64 / N as f64,
                        centre[1] - half[1] + 2.0 * half[1] * iy as f64 / N as f64,
                    ];
                    let d = self.signed_distance(p);
                    if d > best.1 {
                        best = (p, d);
                    }
                }
            }
            centre = best.0;
            half = [half[0] * 0.25, half[1] * 0.25];
        }
        best
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriangulateError {
    /// A loop has fewer than three vertices.
    TooFewVertices,
    /// No bridge from a hole to the outer loop was found (invalid nesting or self-intersection).
    NoBridge,
    /// Ear clipping got stuck (self-intersecting or degenerate input).
    NoEar,
}

impl std::fmt::Display for TriangulateError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::TooFewVertices => "a loop has fewer than three vertices",
            Self::NoBridge => "no bridge between a hole and the outline",
            Self::NoEar => "ear clipping failed on degenerate input",
        })
    }
}

impl std::error::Error for TriangulateError {}

fn same(a: P2, b: P2) -> bool {
    a[0] == b[0] && a[1] == b[1]
}

/// Whether `p` lies strictly inside the interior angle at `b` of the counter-clockwise chain `a b c`.
fn in_cone(a: P2, b: P2, c: P2, p: P2) -> bool {
    if orient(a, b, c) > 0.0 {
        orient(a, b, p) > AREA_EPS && orient(b, c, p) > AREA_EPS
    } else {
        orient(a, b, p) > AREA_EPS || orient(b, c, p) > AREA_EPS
    }
}

/// Whether the edge `c d` blocks the bridge `a b`.
fn blocks(a: P2, b: P2, c: P2, d: P2) -> bool {
    let (ca, cb, da, db) = (same(c, a), same(c, b), same(d, a), same(d, b));
    if (ca || cb) && (da || db) {
        return true;
    }
    if ca || cb || da || db {
        let (s, f, e) = if ca {
            (a, b, d)
        } else if cb {
            (b, a, d)
        } else if da {
            (a, b, c)
        } else {
            (b, a, c)
        };
        return orient(s, f, e).abs() <= AREA_EPS
            && (f[0] - s[0]) * (e[0] - s[0]) + (f[1] - s[1]) * (e[1] - s[1]) > 0.0;
    }
    segments_intersect(a, b, c, d)
}

fn bridge_blocked(a: P2, b: P2, ring: &[usize], pts: &[P2]) -> bool {
    let n = ring.len();
    (0..n).any(|i| blocks(a, b, pts[ring[i]], pts[ring[(i + 1) % n]]))
}

fn in_triangle_closed(p: P2, a: P2, b: P2, c: P2) -> bool {
    orient(a, b, p) >= -AREA_EPS && orient(b, c, p) >= -AREA_EPS && orient(c, a, p) >= -AREA_EPS
}

fn in_triangle_strict(p: P2, a: P2, b: P2, c: P2) -> bool {
    orient(a, b, p) > AREA_EPS && orient(b, c, p) > AREA_EPS && orient(c, a, p) > AREA_EPS
}

fn is_ear(v: &[usize], i: usize, pts: &[P2]) -> bool {
    let n = v.len();
    let (ia, ic) = ((i + n - 1) % n, (i + 1) % n);
    let (a, b, c) = (pts[v[ia]], pts[v[i]], pts[v[ic]]);
    if orient(a, b, c) <= AREA_EPS {
        return false;
    }
    for j in 0..n {
        if j == ia || j == i || j == ic {
            continue;
        }
        let p = pts[v[j]];
        if same(p, a) || same(p, b) || same(p, c) {
            // Second visit of a bridge vertex: its edges must not run through the candidate ear.
            for nb in [(j + n - 1) % n, (j + 1) % n] {
                let q = pts[v[nb]];
                if in_triangle_strict([(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5], a, b, c) {
                    return false;
                }
            }
        } else if in_triangle_closed(p, a, b, c) {
            return false;
        }
    }
    true
}

/// Triangulates a polygon with holes by ear clipping, without adding vertices.
///
/// `loops[0]` is the outline, the remaining loops are holes; orientation does not matter.
/// The result indexes the concatenation of all loops in the given order and every triangle is
/// counter-clockwise with positive area. Loops must be simple and disjoint; collinear vertices
/// are fine. Runs in O(n²) for typical input, which is plenty for cut-face outlines.
pub fn triangulate(loops: &[&[P2]]) -> Result<Vec<[usize; 3]>, TriangulateError> {
    if loops.is_empty() || loops.iter().any(|l| l.len() < 3) {
        return Err(TriangulateError::TooFewVertices);
    }
    let mut pts: Vec<P2> = Vec::new();
    let mut rings: Vec<Vec<usize>> = Vec::new();
    for (li, l) in loops.iter().enumerate() {
        let mut r: Vec<usize> = (pts.len()..pts.len() + l.len()).collect();
        if (signed_area(l) > 0.0) != (li == 0) {
            r.reverse();
        }
        pts.extend_from_slice(l);
        rings.push(r);
    }
    let mut poly = rings.remove(0);
    let mut holes = rings;
    // Start every hole at its right-most vertex and merge holes from right to left.
    for h in &mut holes {
        let mut m = 0;
        for (i, &g) in h.iter().enumerate() {
            let (p, q) = (pts[g], pts[h[m]]);
            if p[0] > q[0] || (p[0] == q[0] && p[1] < q[1]) {
                m = i;
            }
        }
        h.rotate_left(m);
    }
    holes.sort_by(|a, b| {
        let (p, q) = (pts[a[0]], pts[b[0]]);
        q[0].total_cmp(&p[0])
            .then(p[1].total_cmp(&q[1]))
            .then(a[0].cmp(&b[0]))
    });
    for hi in 0..holes.len() {
        let hole = &holes[hi];
        let m = pts[hole[0]];
        let (hp, hn) = (pts[hole[hole.len() - 1]], pts[hole[1]]);
        let n = poly.len();
        let mut best: Option<(f64, usize)> = None;
        for k in 0..n {
            let p = pts[poly[k]];
            let d2 = (p[0] - m[0]).powi(2) + (p[1] - m[1]).powi(2);
            if d2 == 0.0 || best.is_some_and(|(bd, _)| d2 >= bd) {
                continue;
            }
            if !in_cone(pts[poly[(k + n - 1) % n]], p, pts[poly[(k + 1) % n]], m)
                || !in_cone(hp, m, hn, p)
            {
                continue;
            }
            if bridge_blocked(m, p, &poly, &pts)
                || holes[hi..].iter().any(|h| bridge_blocked(m, p, h, &pts))
            {
                continue;
            }
            best = Some((d2, k));
        }
        let k = best.ok_or(TriangulateError::NoBridge)?.1;
        let mut merged = Vec::with_capacity(n + hole.len() + 2);
        merged.extend_from_slice(&poly[..=k]);
        merged.extend_from_slice(hole);
        merged.push(hole[0]);
        merged.extend_from_slice(&poly[k..]);
        poly = merged;
    }

    let mut v = poly;
    let mut out = Vec::with_capacity(v.len());
    let mut i = 0;
    let mut fails = 0;
    while v.len() > 3 {
        let n = v.len();
        if is_ear(&v, i, &pts) {
            out.push([v[(i + n - 1) % n], v[i], v[(i + 1) % n]]);
            v.remove(i);
            fails = 0;
            if i >= v.len() {
                i = 0;
            }
        } else {
            i = (i + 1) % n;
            fails += 1;
            if fails > n {
                return Err(TriangulateError::NoEar);
            }
        }
    }
    if orient(pts[v[0]], pts[v[1]], pts[v[2]]) <= AREA_EPS {
        return Err(TriangulateError::NoEar);
    }
    out.push([v[0], v[1], v[2]]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(c: P2, h: f64) -> Vec<P2> {
        vec![
            [c[0] - h, c[1] - h],
            [c[0] + h, c[1] - h],
            [c[0] + h, c[1] + h],
            [c[0] - h, c[1] + h],
        ]
    }

    fn tri_area(loops: &[&[P2]]) -> f64 {
        let pts: Vec<P2> = loops.iter().flat_map(|l| l.iter().copied()).collect();
        triangulate(loops)
            .unwrap()
            .iter()
            .map(|t| {
                let a = orient(pts[t[0]], pts[t[1]], pts[t[2]]) * 0.5;
                assert!(a > 0.0);
                a
            })
            .sum()
    }

    #[test]
    fn region_area_contains_distance() {
        let r = Region2::new(square([0., 0.], 10.), vec![square([2., 2.], 2.)]).unwrap();
        assert!((r.area() - (400.0 - 16.0)).abs() < 1e-9);
        assert!(r.contains([-5., -5.]) && !r.contains([2., 2.]) && !r.contains([11., 0.]));
        assert!((r.boundary_distance([-5., -5.]) - 5.0).abs() < 1e-12);
        assert!((r.signed_distance([2., 2.]) + 2.0).abs() < 1e-12);
        assert!(r.is_simple());
        let (_, d) = r.pole_of_inaccessibility();
        assert!(d > 4.5, "pole distance {d}");
    }

    #[test]
    fn not_simple_is_detected() {
        let bow = Region2::new(vec![[0., 0.], [10., 10.], [10., 0.], [0., 10.5]], vec![]).unwrap();
        assert!(!bow.is_simple());
        let hole_outside = Region2::new(square([0., 0.], 5.), vec![square([20., 0.], 1.)]).unwrap();
        assert!(!hole_outside.is_simple());
    }

    #[test]
    fn offset_square_and_collapse() {
        let s = square([0., 0.], 1.);
        let o = offset_convex(&s, |_, _| 0.5).unwrap();
        assert!((signed_area(&o) - 9.0).abs() < 1e-12);
        let a = offset_convex(&s, |nx, _| if nx.abs() > 0.5 { 1.0 } else { 0.0 }).unwrap();
        assert!((signed_area(&a) - 8.0).abs() < 1e-12);
        assert!(offset_convex(&s, |_, _| -1.0).is_none());
        let r = round_offset_convex(&s, 0.5);
        let exact = 4.0 + 4.0 * 2.0 * 0.5 + std::f64::consts::PI * 0.25;
        assert!(signed_area(&r) <= exact && signed_area(&r) > exact - 0.01);
        assert!(r.iter().all(|p| p[0].abs().max(p[1].abs()) <= 1.5 + 1e-12));
    }

    #[test]
    fn triangulate_with_holes_and_collinear_points() {
        let outer = vec![
            [0., 0.],
            [5., 0.],
            [10., 0.],
            [10., 5.],
            [10., 10.],
            [5., 10.],
            [0., 10.],
            [0., 5.],
        ];
        let h1 = square([3., 3.], 1.);
        let h2 = square([7., 7.], 1.);
        let h3 = square([7., 3.], 1.);
        let a = tri_area(&[&outer, &h1, &h2, &h3]);
        assert!((a - (100.0 - 12.0)).abs() < 1e-9, "area {a}");
        // L shape (concave)
        let l = vec![[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 4.], [0., 4.]];
        assert!((tri_area(&[&l]) - 7.0).abs() < 1e-12);
    }

    #[test]
    fn distances() {
        let s = square([0., 0.], 1.);
        assert_eq!(dist_segment_convex([0., 0.], [5., 0.], &s), 0.0);
        assert!((dist_segment_convex([3., -5.], [3., 5.], &s) - 2.0).abs() < 1e-12);
        assert!((dist_convex_convex(&s, &square([4., 0.], 1.)) - 2.0).abs() < 1e-12);
        assert_eq!(dist_convex_convex(&s, &square([0., 0.], 0.1)), 0.0);
    }
}
