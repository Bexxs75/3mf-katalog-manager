//! Planar face extraction: connected groups of coplanar triangles with their boundary loops.
//! Cut faces of split parts are such faces; they are what gets matched and mated.

use crate::math::{add, dot, norm, normalize, plane_basis, scale, sub, tri_normal2, Transform, V3};
use crate::topo::weld;
use splitter_mesh::Mesh;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FaceOptions {
    /// Largest angle between a triangle normal and the face normal, degrees.
    pub angle_tol_deg: f64,
    /// Largest distance of a triangle vertex from the face plane, mm.
    pub dist_tol: f64,
    /// Faces smaller than this are dropped, mm².
    pub min_area: f64,
    /// Faces smaller than this share of the part's surface area are dropped as well (keeps single
    /// large triangles of coarse curved surfaces out of the candidates).
    pub min_rel_area: f64,
    /// Faces smaller than this share of the part's largest planar face are dropped as well
    /// (a facet of a curved surface is no credible cut face next to a real one).
    pub min_rel_largest: f64,
    /// Keep at most this many faces per part (largest first).
    pub max_faces: usize,
}

impl Default for FaceOptions {
    fn default() -> Self {
        Self {
            angle_tol_deg: 1.0,
            dist_tol: 0.01,
            min_area: 4.0,
            min_rel_area: 0.002,
            min_rel_largest: 0.02,
            max_faces: 64,
        }
    }
}

/// Closed boundary loop of a planar face.
#[derive(Debug, Clone, PartialEq)]
pub struct Loop {
    /// Loop vertices in part coordinates; counter-clockwise about the face normal for the outer
    /// loop, clockwise for holes.
    pub points: Vec<V3>,
    /// Signed area in the face plane (negative for holes), mm².
    pub area: f64,
    /// Centroid of the enclosed polygon.
    pub centroid: V3,
}

/// A planar face of a part.
#[derive(Debug, Clone, PartialEq)]
pub struct PlanarFace {
    /// Unit outward normal.
    pub normal: V3,
    /// Area centroid, lies in the face plane.
    pub centroid: V3,
    pub area: f64,
    /// Length of the outer loop.
    pub perimeter: f64,
    /// In-plane principal second moments of area about the centroid (ascending), mm⁴.
    pub moments: [f64; 2],
    /// Triangle indices (into the part mesh) that make up the face.
    pub triangles: Vec<u32>,
    /// Boundary loops, outer loop first (largest area), then holes. Inner loops mark connector
    /// bores / pegs and are used as markers by the matcher.
    pub loops: Vec<Loop>,
}

impl PlanarFace {
    /// In-plane axes `(u, v)` with `u x v = normal`.
    pub fn basis(&self) -> (V3, V3) {
        plane_basis(self.normal)
    }

    /// 2D coordinates of `p` in the face frame (origin = centroid).
    pub fn to_plane(&self, p: V3) -> [f64; 2] {
        let (u, v) = self.basis();
        let d = sub(p, self.centroid);
        [dot(d, u), dot(d, v)]
    }

    pub fn outer(&self) -> Option<&Loop> {
        self.loops.first().filter(|l| l.area > 0.0)
    }

    pub fn holes(&self) -> impl Iterator<Item = &Loop> {
        self.loops.iter().filter(|l| l.area < 0.0)
    }

    /// Holes large enough to serve as markers (connector bores / pegs): at least 0.2 mm² and
    /// 0.01 % of the face. Smaller ones are tessellation artefacts.
    pub fn markers(&self) -> impl Iterator<Item = &Loop> {
        let min = (1e-4 * self.area).max(0.2);
        self.holes().filter(move |l| -l.area >= min)
    }

    /// The same face after moving the part with `t`.
    pub fn transformed(&self, t: &Transform) -> PlanarFace {
        let flip = t.mirrors();
        let n = normalize(t.apply_vec(self.normal));
        let mut f = self.clone();
        // A mirror maps the outward normal to the mirrored outward normal; loop orientation flips.
        f.normal = n;
        f.centroid = t.apply(self.centroid);
        for l in &mut f.loops {
            for p in &mut l.points {
                *p = t.apply(*p);
            }
            l.centroid = t.apply(l.centroid);
            if flip {
                l.points.reverse();
            }
        }
        f
    }
}

struct Prep {
    pos: Vec<V3>,
    tris: Vec<[u32; 3]>,
    /// Neighbour triangle across edge k (k: v[k] -> v[k+1]), or u32::MAX.
    adj: Vec<[u32; 3]>,
    normal: Vec<V3>,
    area: Vec<f64>,
    /// Smallest altitude of every triangle, mm (slivers have unreliable normals).
    altitude: Vec<f64>,
}

const NONE: u32 = u32::MAX;

fn prepare(mesh: &Mesh) -> Prep {
    let (map, pos) = weld(&mesh.positions, 1e-7);
    let tris: Vec<[u32; 3]> = mesh
        .triangles
        .iter()
        .map(|t| [map[t[0] as usize], map[t[1] as usize], map[t[2] as usize]])
        .collect();
    let mut edges: Vec<(u32, u32, u32, u8)> = Vec::with_capacity(tris.len() * 3);
    for (ti, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a != b {
                edges.push((a.min(b), a.max(b), ti as u32, k as u8));
            }
        }
    }
    edges.sort_unstable();
    let mut adj = vec![[NONE; 3]; tris.len()];
    let mut i = 0;
    while i < edges.len() {
        let mut j = i + 1;
        while j < edges.len() && edges[j].0 == edges[i].0 && edges[j].1 == edges[i].1 {
            j += 1;
        }
        // Pair up triangles around the edge (ring for non-manifold edges).
        if j - i >= 2 {
            for k in i..j {
                let other = if k + 1 < j { k + 1 } else { i };
                adj[edges[k].2 as usize][edges[k].3 as usize] = edges[other].2;
            }
        }
        i = j;
    }
    let mut normal = Vec::with_capacity(tris.len());
    let mut area = Vec::with_capacity(tris.len());
    let mut altitude = Vec::with_capacity(tris.len());
    for t in &tris {
        let c = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
        let n2 = tri_normal2(&c);
        let longest = norm(sub(c[1], c[0]))
            .max(norm(sub(c[2], c[1])))
            .max(norm(sub(c[0], c[2])));
        altitude.push(if longest > 0.0 {
            norm(n2) / longest
        } else {
            0.0
        });
        area.push(0.5 * norm(n2));
        normal.push(normalize(n2));
    }
    Prep {
        pos,
        tris,
        adj,
        normal,
        area,
        altitude,
    }
}

struct Grower<'a> {
    p: &'a Prep,
    opts: FaceOptions,
    cos_tol: f64,
    tan_tol: f64,
    stamp: Vec<u32>,
    cur: u32,
}

impl Grower<'_> {
    /// A triangle belongs to the plane `(n, o)` if all its vertices are within `tau` and its normal
    /// agrees - unless it is so thin that `tau` alone could tilt its normal beyond the angle
    /// tolerance (sliver), in which case the normal carries no information.
    fn fits(&self, t: usize, n: V3, o: V3, tau: f64) -> bool {
        let tri = self.p.tris[t];
        if tri
            .iter()
            .any(|&v| dot(sub(self.p.pos[v as usize], o), n).abs() > tau)
        {
            return false;
        }
        // Vertices may sit anywhere in the slab of thickness 2 * tau: a triangle with an altitude
        // below 2 * tau / tan(angle_tol) can be tilted beyond the angle tolerance by that alone.
        self.p.altitude[t] * self.tan_tol <= 2.0 * tau.max(1e-7)
            || dot(self.p.normal[t], n) >= self.cos_tol
    }

    /// Region of triangles reachable from `seed` that lie in the plane `(n, o)`; skips `taken`.
    fn grow(&mut self, seed: usize, n: V3, o: V3, tau: f64, taken: &[bool]) -> Vec<u32> {
        self.cur += 1;
        let mut out = vec![seed as u32];
        self.stamp[seed] = self.cur;
        let mut head = 0;
        while head < out.len() {
            let t = out[head] as usize;
            head += 1;
            for k in 0..3 {
                let nb = self.p.adj[t][k];
                if nb == NONE || self.stamp[nb as usize] == self.cur || taken[nb as usize] {
                    continue;
                }
                self.stamp[nb as usize] = self.cur;
                if self.fits(nb as usize, n, o, tau) {
                    out.push(nb);
                }
            }
        }
        out
    }

    /// A strict pass (normals of all non-degenerate triangles must agree) estimates the plane and
    /// how flat the face really is; then the region is regrown against the fitted plane with a slab
    /// just thick enough for that flatness. Exact data therefore keeps exact outlines (no wall
    /// slivers absorbed), noisy data does not fall apart at sliver triangles.
    fn face_region(&mut self, seed: usize, taken: &[bool]) -> (Vec<u32>, V3, V3, f64) {
        let o = self.p.pos[self.p.tris[seed][0] as usize];
        let core = self.grow_strict(seed, self.p.normal[seed], o, taken);
        let (cn, cc, ca) = self.plane_of(&core);
        let mut best = (core, cn, cc, ca);
        // Refit and regrow until the region is stable: a small core gives a tilted plane on noisy
        // data, every round extends the reach of the fit.
        for _ in 0..6 {
            let (n, c) = (best.1, best.2);
            let flat = best
                .0
                .iter()
                .flat_map(|&t| self.p.tris[t as usize])
                .map(|v| dot(sub(self.p.pos[v as usize], c), n).abs())
                .fold(0.0, f64::max);
            let tau = (3.0 * flat + 1e-9).min(self.opts.dist_tol);
            let region = self.grow(seed, n, c, tau, taken);
            let (n2, c2, a2) = self.plane_of(&region);
            if a2 <= best.3 {
                break;
            }
            best = (region, n2, c2, a2);
        }
        best
    }

    /// First pass: vertices within `dist_tol`, normal test for everything but degenerate triangles.
    fn grow_strict(&mut self, seed: usize, n: V3, o: V3, taken: &[bool]) -> Vec<u32> {
        self.cur += 1;
        let mut out = vec![seed as u32];
        self.stamp[seed] = self.cur;
        let mut head = 0;
        let tol = self.opts.dist_tol;
        while head < out.len() {
            let t = out[head] as usize;
            head += 1;
            for k in 0..3 {
                let nb = self.p.adj[t][k];
                if nb == NONE || self.stamp[nb as usize] == self.cur || taken[nb as usize] {
                    continue;
                }
                self.stamp[nb as usize] = self.cur;
                let tri = self.p.tris[nb as usize];
                let in_slab = tri
                    .iter()
                    .all(|&v| dot(sub(self.p.pos[v as usize], o), n).abs() <= tol);
                if in_slab
                    && (self.p.altitude[nb as usize] <= 1e-7
                        || dot(self.p.normal[nb as usize], n) >= self.cos_tol)
                {
                    out.push(nb);
                }
            }
        }
        out
    }

    fn plane_of(&self, tris: &[u32]) -> (V3, V3, f64) {
        let (mut n, mut c, mut a) = ([0.0; 3], [0.0; 3], 0.0);
        for &t in tris {
            let t = t as usize;
            let w = self.p.area[t];
            n = add(n, scale(self.p.normal[t], w));
            let tri = self.p.tris[t];
            let cc = scale(
                add(
                    add(self.p.pos[tri[0] as usize], self.p.pos[tri[1] as usize]),
                    self.p.pos[tri[2] as usize],
                ),
                1.0 / 3.0,
            );
            c = add(c, scale(cc, w));
            a += w;
        }
        (normalize(n), if a > 0.0 { scale(c, 1.0 / a) } else { c }, a)
    }
}

fn build_face(p: &Prep, tris: Vec<u32>, n: V3, c: V3, area: f64) -> PlanarFace {
    let (u, v) = plane_basis(n);
    let to2 = |q: V3| {
        let d = sub(q, c);
        [dot(d, u), dot(d, v)]
    };
    // Second moments.
    let (mut sxx, mut sxy, mut syy) = (0.0, 0.0, 0.0);
    let in_face: HashSet<u32> = tris.iter().copied().collect();
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    for &t in &tris {
        let tri = p.tris[t as usize];
        let q = [
            to2(p.pos[tri[0] as usize]),
            to2(p.pos[tri[1] as usize]),
            to2(p.pos[tri[2] as usize]),
        ];
        let a = p.area[t as usize];
        let s = [q[0][0] + q[1][0] + q[2][0], q[0][1] + q[1][1] + q[2][1]];
        sxx += a / 12.0 * (q.iter().map(|r| r[0] * r[0]).sum::<f64>() + s[0] * s[0]);
        syy += a / 12.0 * (q.iter().map(|r| r[1] * r[1]).sum::<f64>() + s[1] * s[1]);
        sxy += a / 12.0 * (q.iter().map(|r| r[0] * r[1]).sum::<f64>() + s[0] * s[1]);
        for k in 0..3 {
            let (a0, b0) = (tri[k], tri[(k + 1) % 3]);
            if a0 == b0 {
                continue;
            }
            let nb = p.adj[t as usize][k];
            if nb == NONE || !in_face.contains(&nb) {
                next.entry(a0).or_default().push(b0);
            }
        }
    }
    let mean = 0.5 * (sxx + syy);
    let dev = (0.25 * (sxx - syy) * (sxx - syy) + sxy * sxy).sqrt();
    // Chain boundary half-edges into loops.
    let mut starts: Vec<u32> = next.keys().copied().collect();
    starts.sort_unstable();
    let mut loops = Vec::new();
    for s in starts {
        loop {
            let mut ids = Vec::new();
            let mut cur = s;
            let mut closed = false;
            while let Some(nx) = next.get_mut(&cur).and_then(|x| x.pop()) {
                ids.push(cur);
                cur = nx;
                if cur == s {
                    closed = true;
                    break;
                }
            }
            if ids.is_empty() {
                break;
            }
            if !closed || ids.len() < 3 {
                continue;
            }
            let pts: Vec<V3> = ids.iter().map(|&i| p.pos[i as usize]).collect();
            let p2: Vec<[f64; 2]> = pts.iter().map(|&q| to2(q)).collect();
            let (mut a2, mut cx, mut cy) = (0.0, 0.0, 0.0);
            for i in 0..p2.len() {
                let (q, r) = (p2[i], p2[(i + 1) % p2.len()]);
                let w = q[0] * r[1] - r[0] * q[1];
                a2 += w;
                cx += (q[0] + r[0]) * w;
                cy += (q[1] + r[1]) * w;
            }
            let la = 0.5 * a2;
            if la.abs() < 1e-12 {
                continue;
            }
            let (cx, cy) = (cx / (3.0 * a2), cy / (3.0 * a2));
            loops.push(Loop {
                points: pts,
                area: la,
                centroid: add(c, add(scale(u, cx), scale(v, cy))),
            });
        }
    }
    loops.sort_by(|a, b| b.area.total_cmp(&a.area));
    let perimeter = loops.first().map(|l| loop_length(&l.points)).unwrap_or(0.0);
    PlanarFace {
        normal: n,
        centroid: c,
        area,
        perimeter,
        moments: [mean - dev, mean + dev],
        triangles: tris,
        loops,
    }
}

pub(crate) fn loop_length(p: &[V3]) -> f64 {
    (0..p.len())
        .map(|i| norm(sub(p[(i + 1) % p.len()], p[i])))
        .sum()
}

fn grower<'a>(p: &'a Prep, opts: &FaceOptions) -> Grower<'a> {
    Grower {
        p,
        opts: *opts,
        cos_tol: opts.angle_tol_deg.to_radians().cos(),
        tan_tol: opts.angle_tol_deg.to_radians().tan(),
        stamp: vec![0; p.tris.len()],
        cur: 0,
    }
}

/// All planar faces of `mesh` with at least `opts.min_area`, largest first.
pub fn extract_planar_faces(mesh: &Mesh, opts: &FaceOptions) -> Vec<PlanarFace> {
    let p = prepare(mesh);
    let mut g = grower(&p, opts);
    let mut order: Vec<u32> = (0..p.tris.len() as u32)
        .filter(|&t| p.area[t as usize] > 0.0)
        .collect();
    order.sort_unstable_by(|&a, &b| p.area[b as usize].total_cmp(&p.area[a as usize]));
    let mut taken = vec![false; p.tris.len()];
    let min_area = opts
        .min_area
        .max(opts.min_rel_area * p.area.iter().sum::<f64>());
    let mut regions: Vec<(Vec<u32>, V3, V3, f64)> = Vec::new();
    for &seed in &order {
        let seed = seed as usize;
        if taken[seed] {
            continue;
        }
        let region = g.face_region(seed, &taken);
        for &t in &region.0 {
            taken[t as usize] = true;
        }
        regions.push(region);
    }
    let mut faces = Vec::new();
    for (region, n, c, a) in merge_fragments(&g, regions, opts) {
        if a >= min_area {
            let f = build_face(&p, region, n, c, a);
            if f.outer().is_some() {
                faces.push(f);
            }
        }
    }
    faces.sort_by(|a, b| b.area.total_cmp(&a.area));
    let largest = faces.first().map(|f| f.area).unwrap_or(0.0);
    faces.retain(|f| f.area >= opts.min_rel_largest * largest);
    faces.truncate(opts.max_faces);
    faces
}

/// Joins neighbouring regions that lie in the same plane. On noisy data an early seed can get a
/// slab that is too thin for the noise (its core was a few large triangles that happen to fit a
/// plane almost exactly), claim only part of the face and cut the rest into several pieces; the
/// pieces still touch each other and agree in plane, so they are one face.
fn merge_fragments(
    g: &Grower,
    regions: Vec<(Vec<u32>, V3, V3, f64)>,
    opts: &FaceOptions,
) -> Vec<(Vec<u32>, V3, V3, f64)> {
    let mut owner = vec![usize::MAX; g.p.tris.len()];
    for (i, r) in regions.iter().enumerate() {
        for &t in &r.0 {
            owner[t as usize] = i;
        }
    }
    let mut root: Vec<usize> = (0..regions.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i {
            root[i] = root[root[i]];
            i = root[i];
        }
        i
    }
    let same_plane = |a: &(Vec<u32>, V3, V3, f64), b: &(Vec<u32>, V3, V3, f64)| {
        dot(a.1, b.1) >= g.cos_tol
            && dot(sub(b.2, a.2), a.1).abs() <= opts.dist_tol
            && dot(sub(a.2, b.2), b.1).abs() <= opts.dist_tol
    };
    for (i, r) in regions.iter().enumerate() {
        for &t in &r.0 {
            for k in 0..3 {
                let nb = g.p.adj[t as usize][k];
                if nb == NONE {
                    continue;
                }
                let j = owner[nb as usize];
                if j == usize::MAX || j == i {
                    continue;
                }
                let (ri, rj) = (find(&mut root, i), find(&mut root, j));
                if ri != rj && same_plane(&regions[i], &regions[j]) {
                    root[ri.max(rj)] = ri.min(rj);
                }
            }
        }
    }
    let mut groups: HashMap<usize, Vec<u32>> = HashMap::new();
    let mut singles = Vec::new();
    for (i, r) in regions.into_iter().enumerate() {
        let k = find(&mut root, i);
        if k == i {
            singles.push((i, r));
        } else {
            groups.entry(k).or_default().extend(r.0);
        }
    }
    singles
        .into_iter()
        .map(|(i, r)| match groups.remove(&i) {
            Some(more) => {
                let mut tris = r.0;
                tris.extend(more);
                let (n, c, a) = g.plane_of(&tris);
                (tris, n, c, a)
            }
            None => r,
        })
        .collect()
}

/// The planar face that contains triangle `tri` (for picking in a viewer); no minimum area.
pub fn face_at_triangle(mesh: &Mesh, tri: usize, opts: &FaceOptions) -> Option<PlanarFace> {
    if tri >= mesh.triangles.len() {
        return None;
    }
    let p = prepare(mesh);
    if p.area[tri] <= 0.0 {
        return None;
    }
    let mut g = grower(&p, opts);
    let taken = vec![false; p.tris.len()];
    let (region, n, c, a) = g.face_region(tri, &taken);
    let f = build_face(&p, region, n, c, a);
    f.outer().is_some().then_some(f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refslice::{cut_plane, models};

    #[test]
    fn box_has_six_faces() {
        let m = models::cuboid([0.0; 3], [10.0, 20.0, 30.0]);
        let f = extract_planar_faces(&m, &FaceOptions::default());
        assert_eq!(f.len(), 6);
        assert!((f[0].area - 600.0).abs() < 1e-9 && (f[5].area - 200.0).abs() < 1e-9);
        for face in &f {
            assert_eq!(face.loops.len(), 1);
            assert_eq!(face.loops[0].points.len(), 4);
            assert!((face.loops[0].area - face.area).abs() < 1e-9);
        }
        // 20 x 30 rectangle: moments b*h^3/12
        assert!((f[0].moments[0] - 30.0 * 8000.0 / 12.0).abs() < 1e-6);
        assert!((f[0].moments[1] - 20.0 * 27000.0 / 12.0).abs() < 1e-6);
        assert!((f[0].perimeter - 100.0).abs() < 1e-9);
    }

    #[test]
    fn sphere_cut_gives_one_cap_face_each() {
        let m = models::icosphere(20.0, 4);
        let n = normalize([0.2, 0.3, 0.9]);
        let (a, b) = cut_plane(&m, [0.3, 0.2, 4.1], n);
        let fa = extract_planar_faces(&a, &FaceOptions::default());
        let fb = extract_planar_faces(&b, &FaceOptions::default());
        assert_eq!((fa.len(), fb.len()), (1, 1));
        assert!((fa[0].area - fb[0].area).abs() < 1e-6);
        assert!(crate::math::dist(fa[0].normal, n) < 1e-9);
        assert!(crate::math::dist(fb[0].normal, scale(n, -1.0)) < 1e-9);
        assert!(crate::math::dist(fa[0].centroid, fb[0].centroid) < 1e-6);
        let pick =
            face_at_triangle(&a, fa[0].triangles[0] as usize, &FaceOptions::default()).unwrap();
        assert!((pick.area - fa[0].area).abs() < 1e-9);
    }

    #[test]
    fn hollow_cut_face_has_a_hole() {
        let m = models::hollow_box();
        let (a, _) = cut_plane(&m, [14.2, 11.1, 9.3], [0.0, 0.0, 1.0]);
        let f = extract_planar_faces(&a, &FaceOptions::default());
        let cap = f
            .iter()
            .find(|f| f.normal[2] > 0.99 && f.loops.len() == 2)
            .expect("cap with hole");
        assert_eq!(cap.holes().count(), 1);
        assert!((cap.area - (30.0 * 24.0 - 21.0 * 13.0)).abs() < 1e-9);
    }
}
