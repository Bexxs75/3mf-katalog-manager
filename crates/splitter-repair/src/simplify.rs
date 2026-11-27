//! Simplification by edge collapse with quadric error metrics (Garland–Heckbert).
//!
//! * Mesh borders and attribute (colour) borders get perpendicular penalty quadrics, and
//!   an edge between two border vertices that is not itself a border edge is never
//!   collapsed, so borders and colour regions keep their shape and topology.
//! * Collapses that would break manifoldness (link condition), flip a triangle or create
//!   slivers are rejected.
//! * Deterministic: quadrics and initial costs are computed in parallel (rayon), the
//!   collapse loop is sequential with a total order (cost, vertex ids).

use crate::bvh::Bvh;
use crate::geom::*;
use crate::topo;
use rayon::prelude::*;
use splitter_mesh::Mesh;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SimplifyOptions {
    /// Share of triangles to keep, 0..=1 (e.g. 0.25 = keep 25 %).
    pub keep_ratio: f64,
    /// Stop early once the estimated error of the next collapse exceeds this (mm).
    pub max_error: Option<f64>,
    /// Keep mesh-border vertices fixed instead of letting them slide along the border.
    pub lock_border: bool,
    /// Protect borders between different triangle attributes (colours).
    pub protect_attributes: bool,
    /// Weight of the border penalty quadrics.
    pub border_weight: f64,
    /// Measure the deviation (vertex-sampled two-sided Hausdorff estimate) afterwards.
    pub measure: bool,
}

impl Default for SimplifyOptions {
    fn default() -> Self {
        SimplifyOptions {
            keep_ratio: 0.5,
            max_error: None,
            lock_border: false,
            protect_attributes: true,
            border_weight: 1000.0,
            measure: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct SimplifyReport {
    pub triangles_before: usize,
    pub triangles_after: usize,
    pub collapses: usize,
    /// Rejected collapse candidates (topology, flips, protected borders).
    pub rejected: usize,
    /// Largest quadric error estimate of an executed collapse (mm).
    pub max_quadric_error: f64,
    /// Two-sided, vertex-sampled distance between input and result (mm), if measured.
    pub hausdorff: Option<f64>,
    pub mean_deviation: Option<f64>,
    pub volume_before: f64,
    pub volume_after: f64,
    /// True if the target was not reached (error limit or nothing collapsible left).
    pub stopped_early: bool,
}

#[derive(Debug, Clone)]
pub struct SimplifyResult {
    pub mesh: Mesh,
    pub report: SimplifyReport,
}

/// Symmetric 4×4 quadric: a00 a01 a02 a03 a11 a12 a13 a22 a23 a33.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn plane(n: V3, d: f64, w: f64) -> Self {
        let [a, b, c] = n;
        Quadric([
            w * a * a,
            w * a * b,
            w * a * c,
            w * a * d,
            w * b * b,
            w * b * c,
            w * b * d,
            w * c * c,
            w * c * d,
            w * d * d,
        ])
    }
    fn add(&mut self, o: &Quadric) {
        for i in 0..10 {
            self.0[i] += o.0[i];
        }
    }
    fn sum(a: &Quadric, b: &Quadric) -> Quadric {
        let mut q = *a;
        q.add(b);
        q
    }
    fn eval(&self, p: V3) -> f64 {
        let q = &self.0;
        let [x, y, z] = p;
        let v = q[0] * x * x
            + 2.0 * q[1] * x * y
            + 2.0 * q[2] * x * z
            + 2.0 * q[3] * x
            + q[4] * y * y
            + 2.0 * q[5] * y * z
            + 2.0 * q[6] * y
            + q[7] * z * z
            + 2.0 * q[8] * z
            + q[9];
        v.max(0.0)
    }
    fn optimum(&self) -> Option<V3> {
        let q = &self.0;
        solve3(
            [[q[0], q[1], q[2]], [q[1], q[4], q[5]], [q[2], q[5], q[7]]],
            [-q[3], -q[6], -q[8]],
        )
    }
}

const FEATURE: u8 = 1;
const LOCKED: u8 = 2;

#[derive(PartialEq)]
struct Cand {
    cost: f64,
    u: u32,
    v: u32,
    ver_u: u32,
    ver_v: u32,
    pos: V3,
}
impl Eq for Cand {}
impl Ord for Cand {
    fn cmp(&self, o: &Self) -> Ordering {
        // Min-heap on cost; ties broken by vertex ids (deterministic).
        o.cost
            .total_cmp(&self.cost)
            .then(o.u.cmp(&self.u))
            .then(o.v.cmp(&self.v))
    }
}
impl PartialOrd for Cand {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

struct State {
    pos: Vec<V3>,
    tris: Vec<[u32; 3]>,
    attr: Vec<u32>,
    alive: Vec<bool>,
    vfaces: Vec<Vec<u32>>,
    quad: Vec<Quadric>,
    flags: Vec<u8>,
    ver: Vec<u32>,
    valive: Vec<bool>,
    /// Component per vertex and enclosed volume per closed component (NaN = open).
    vcomp: Vec<u32>,
    comp_vol: Vec<f64>,
}

impl State {
    /// Exact change of enclosed volume if v → u moves to `p`.
    fn volume_change(&self, u: u32, v: u32, p: V3, shared: &[u32]) -> f64 {
        let tet = |a: V3, b: V3, c: V3| dot(sub(a, p), cross(sub(b, p), sub(c, p))) / 6.0;
        let mut dv = 0.0;
        let mut seen: Vec<u32> = Vec::new();
        for &x in [u, v].iter() {
            for &f in &self.vfaces[x as usize] {
                if !self.alive[f as usize] || seen.contains(&f) {
                    continue;
                }
                seen.push(f);
                let t = self.tris[f as usize];
                let old = t.map(|i| self.pos[i as usize]);
                dv -= tet(old[0], old[1], old[2]);
                if !shared.contains(&f) {
                    let new = t.map(|i| {
                        if i == u || i == v {
                            p
                        } else {
                            self.pos[i as usize]
                        }
                    });
                    dv += tet(new[0], new[1], new[2]);
                }
            }
        }
        dv
    }

    /// Alive faces around `u` that also contain `v`.
    fn shared(&self, u: u32, v: u32) -> Vec<u32> {
        self.vfaces[u as usize]
            .iter()
            .copied()
            .filter(|&f| self.alive[f as usize] && self.tris[f as usize].contains(&v))
            .collect()
    }

    fn neighbours(&self, u: u32) -> Vec<u32> {
        let mut n: Vec<u32> = Vec::with_capacity(12);
        for &f in &self.vfaces[u as usize] {
            if self.alive[f as usize] {
                for &w in &self.tris[f as usize] {
                    if w != u {
                        n.push(w);
                    }
                }
            }
        }
        n.sort_unstable();
        n.dedup();
        n
    }

    fn edge_is_feature(&self, shared: &[u32]) -> bool {
        shared.len() != 2 || self.attr[shared[0] as usize] != self.attr[shared[1] as usize]
    }

    /// Survivor, position and cost for collapsing edge (u, v), or None if not allowed.
    fn plan(&self, a: u32, b: u32) -> Option<(u32, u32, V3, f64)> {
        let (fa, fb) = (self.flags[a as usize], self.flags[b as usize]);
        if fa & LOCKED != 0 && fb & LOCKED != 0 {
            return None;
        }
        let q = Quadric::sum(&self.quad[a as usize], &self.quad[b as usize]);
        let (pa, pb) = (self.pos[a as usize], self.pos[b as usize]);
        // Survivor u, removed v.
        let (u, v, p) = if fa & LOCKED != 0 {
            (a, b, pa)
        } else if fb & LOCKED != 0 {
            (b, a, pb)
        } else if (fa & FEATURE) != (fb & FEATURE) {
            if fa & FEATURE != 0 {
                (a, b, pa)
            } else {
                (b, a, pb)
            }
        } else {
            let (u, v) = if a < b { (a, b) } else { (b, a) };
            let len2 = dist2(pa, pb);
            let mid = lerp(pa, pb, 0.5);
            let opt = q.optimum().filter(|o| dist2(*o, mid) <= 4.0 * len2);
            let mut best = (q.eval(mid), mid);
            for c in [pa, pb] {
                let e = q.eval(c);
                if e < best.0 {
                    best = (e, c);
                }
            }
            if let Some(o) = opt {
                let e = q.eval(o);
                if e <= best.0 {
                    best = (e, o);
                }
            }
            (u, v, best.1)
        };
        Some((u, v, p, q.eval(p)))
    }

    fn candidate(&self, a: u32, b: u32) -> Option<Cand> {
        let (u, v, pos, cost) = self.plan(a, b)?;
        Some(Cand {
            cost,
            u,
            v,
            ver_u: self.ver[u as usize],
            ver_v: self.ver[v as usize],
            pos,
        })
    }

    /// Checks topology and geometry of the collapse v → u at `p`.
    fn allowed(&self, u: u32, v: u32, p: V3, shared: &[u32]) -> bool {
        if shared.is_empty() || shared.len() > 2 {
            return false;
        }
        // Protected borders: never collapse across a region between two border vertices.
        let both_feature =
            self.flags[u as usize] & FEATURE != 0 && self.flags[v as usize] & FEATURE != 0;
        if both_feature && !self.edge_is_feature(shared) {
            return false;
        }
        // Link condition.
        let nu = self.neighbours(u);
        let nv = self.neighbours(v);
        let common = nu.iter().filter(|w| nv.binary_search(w).is_ok()).count();
        if common != shared.len() {
            return false;
        }
        // Resulting valence: closed pieces (e.g. a tetrahedron) must not fold flat.
        let valence = nu.len() + nv.len() - 2 - common;
        if valence < if shared.len() == 2 { 3 } else { 2 } || nu.len() < 2 || nv.len() < 2 {
            return false;
        }
        // No flips and no slivers in the faces that survive.
        let mut moved: Vec<(u32, [u32; 3], V3)> = Vec::new();
        for &x in [u, v].iter() {
            for &f in &self.vfaces[x as usize] {
                if !self.alive[f as usize] || shared.contains(&f) || moved.iter().any(|m| m.0 == f)
                {
                    continue;
                }
                let t = self.tris[f as usize];
                let old = [
                    self.pos[t[0] as usize],
                    self.pos[t[1] as usize],
                    self.pos[t[2] as usize],
                ];
                let mut new = old;
                let mut nt = t;
                for i in 0..3 {
                    if t[i] == u || t[i] == v {
                        new[i] = p;
                        nt[i] = u;
                    }
                }
                let n0 = tri_normal(old[0], old[1], old[2]);
                let n1 = tri_normal(new[0], new[1], new[2]);
                if dot(n0, n1) <= 0.5 * norm(n0) * norm(n1) {
                    return false;
                }
                if tri_quality(new[0], new[1], new[2]) < 0.02
                    && tri_quality(old[0], old[1], old[2]) >= 0.02
                {
                    return false;
                }
                moved.push((f, nt, normalize(n1)));
            }
        }
        // No fold-over: a moved face must not lie back onto a neighbour (opposite normals),
        // which would flatten thin parts to zero volume.
        for (i, &(f, t, n)) in moved.iter().enumerate() {
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let other = if a == u || b == u {
                    moved
                        .iter()
                        .enumerate()
                        .find(|(j, m)| *j != i && m.1.contains(&a) && m.1.contains(&b))
                        .map(|(_, m)| m.2)
                } else {
                    self.vfaces[a as usize]
                        .iter()
                        .copied()
                        .find(|&g| {
                            g != f
                                && self.alive[g as usize]
                                && !shared.contains(&g)
                                && self.tris[g as usize].contains(&b)
                        })
                        .map(|g| {
                            let tg = self.tris[g as usize];
                            normalize(tri_normal(
                                self.pos[tg[0] as usize],
                                self.pos[tg[1] as usize],
                                self.pos[tg[2] as usize],
                            ))
                        })
                };
                if other.is_some_and(|m| dot(n, m) < -0.985) {
                    return false;
                }
            }
        }
        true
    }

    fn collapse(&mut self, u: u32, v: u32, p: V3, shared: &[u32]) -> usize {
        for &f in shared {
            self.alive[f as usize] = false;
        }
        let vf = std::mem::take(&mut self.vfaces[v as usize]);
        for &f in &vf {
            if !self.alive[f as usize] {
                continue;
            }
            for x in self.tris[f as usize].iter_mut() {
                if *x == v {
                    *x = u;
                }
            }
            self.vfaces[u as usize].push(f);
        }
        let alive = &self.alive;
        self.vfaces[u as usize].retain(|&f| alive[f as usize]);
        self.vfaces[u as usize].sort_unstable();
        self.vfaces[u as usize].dedup();
        self.pos[u as usize] = p;
        let qv = self.quad[v as usize];
        self.quad[u as usize].add(&qv);
        self.flags[u as usize] |= self.flags[v as usize];
        self.valive[v as usize] = false;
        self.ver[u as usize] += 1;
        self.ver[v as usize] += 1;
        shared.len()
    }
}

/// Simplifies `mesh` to about `keep_ratio` of its triangles.
pub fn simplify(mesh: &Mesh, opt: &SimplifyOptions) -> SimplifyResult {
    let (m, _, _) = topo::weld(mesh, 0.0);
    let nt = m.triangles.len();
    let nv = m.positions.len();
    let attr: Vec<u32> = if m.tri_attr.len() == nt {
        m.tri_attr.clone()
    } else {
        vec![0; nt]
    };
    let target = ((nt as f64) * opt.keep_ratio.clamp(0.0, 1.0)).round() as usize;

    // Vertex → faces (CSR, then per-vertex vectors for the dynamic phase).
    let mut vfaces: Vec<Vec<u32>> = vec![Vec::new(); nv];
    for (f, t) in m.triangles.iter().enumerate() {
        for &v in t {
            if vfaces[v as usize].last() != Some(&(f as u32)) {
                vfaces[v as usize].push(f as u32);
            }
        }
    }
    let alive: Vec<bool> = m
        .triangles
        .iter()
        .map(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2])
        .collect();

    // Face plane quadrics (parallel).
    let face_q: Vec<Quadric> = (0..nt)
        .into_par_iter()
        .map(|f| {
            let [a, b, c] = m.corners(f);
            let n = normalize(tri_normal(a, b, c));
            Quadric::plane(n, -dot(n, a), 1.0)
        })
        .collect();

    // Feature edges (borders, attribute borders, non-manifold) from the edge table.
    let adj = topo::adjacency(&m);
    let mut flags = vec![0u8; nv];
    let mut border_q: Vec<(u32, Quadric)> = Vec::new();
    let mut uses: std::collections::HashMap<(u32, u32), u32> = std::collections::HashMap::new();
    for &(a, b, n) in &adj.nonmanifold {
        uses.insert((a, b), n);
        flags[a as usize] |= LOCKED | FEATURE;
        flags[b as usize] |= LOCKED | FEATURE;
    }
    for h in 0..3 * nt {
        let f = h / 3;
        if !alive[f] {
            continue;
        }
        let o = adj.opp[h];
        let (a, b) = (topo::he_from(&m, h as u32), topo::he_to(&m, h as u32));
        let is_border = o == topo::NONE && !uses.contains_key(&(a.min(b), a.max(b)));
        let is_attr =
            o != topo::NONE && opt.protect_attributes && attr[f] != attr[(o / 3) as usize];
        if !(is_border || is_attr) || (o != topo::NONE && (o as usize) < h) {
            continue;
        }
        flags[a as usize] |= FEATURE;
        flags[b as usize] |= FEATURE;
        if is_border && opt.lock_border {
            flags[a as usize] |= LOCKED;
            flags[b as usize] |= LOCKED;
        }
        let [pa, pb, pc] = m.corners(f);
        let fnrm = normalize(tri_normal(pa, pb, pc));
        let pa = m.positions[a as usize];
        let pb = m.positions[b as usize];
        let e = sub(pb, pa);
        let n = normalize(cross(e, fnrm));
        let q = Quadric::plane(n, -dot(n, pa), opt.border_weight);
        border_q.push((a, q));
        border_q.push((b, q));
    }

    // Vertex quadrics (parallel gather).
    let mut quad: Vec<Quadric> = (0..nv)
        .into_par_iter()
        .map(|v| {
            let mut q = Quadric::default();
            for &f in &vfaces[v] {
                if alive[f as usize] {
                    q.add(&face_q[f as usize]);
                }
            }
            q
        })
        .collect();
    for (v, q) in &border_q {
        quad[*v as usize].add(q);
    }

    // Closed components and their volumes (guard against flattening / inverting parts).
    let (tcomp, ncomp) = topo::components(&m, &adj.opp);
    let mut comp_vol = topo::component_volumes(&m, &tcomp, ncomp);
    for (h, &o) in adj.opp.iter().enumerate() {
        if o == topo::NONE {
            comp_vol[tcomp[h / 3] as usize] = f64::NAN;
        }
    }
    let mut vcomp = vec![0u32; nv];
    for (t, tri) in m.triangles.iter().enumerate() {
        for &v in tri {
            vcomp[v as usize] = tcomp[t];
        }
    }
    let mut st = State {
        pos: m.positions.clone(),
        tris: m.triangles.clone(),
        attr,
        alive,
        vfaces,
        quad,
        flags,
        ver: vec![0; nv],
        valive: vec![true; nv],
        vcomp,
        comp_vol,
    };

    // Unique edges and initial candidates (parallel).
    let mut edges: Vec<(u32, u32)> = st
        .tris
        .iter()
        .enumerate()
        .filter(|(f, _)| st.alive[*f])
        .flat_map(|(_, t)| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .map(|(a, b)| (a.min(b), a.max(b)))
        .collect();
    edges.par_sort_unstable();
    edges.dedup();
    let cands: Vec<Cand> = edges
        .par_iter()
        .filter_map(|&(a, b)| st.candidate(a, b))
        .collect();
    let mut heap = BinaryHeap::from(cands);

    let mut faces = st.alive.iter().filter(|a| **a).count();
    let (mut collapses, mut rejected) = (0usize, 0usize);
    let mut max_err: f64 = 0.0;
    let max_cost = opt.max_error.map(|e| e * e);
    let mut stopped_early = false;
    while faces > target {
        let Some(c) = heap.pop() else {
            stopped_early = true;
            break;
        };
        if !st.valive[c.u as usize]
            || !st.valive[c.v as usize]
            || st.ver[c.u as usize] != c.ver_u
            || st.ver[c.v as usize] != c.ver_v
        {
            continue;
        }
        if max_cost.is_some_and(|mc| c.cost > mc) {
            stopped_early = true;
            break;
        }
        let shared = st.shared(c.u, c.v);
        if !st.allowed(c.u, c.v, c.pos, &shared) {
            rejected += 1;
            continue;
        }
        let comp = st.vcomp[c.u as usize] as usize;
        let cv = st.comp_vol[comp];
        if !cv.is_nan() {
            let dv = st.volume_change(c.u, c.v, c.pos, &shared);
            // One collapse must never change a part's volume by a quarter or flip its sign.
            if dv.abs() > 0.25 * cv.abs() || (cv + dv) * cv <= 0.0 {
                rejected += 1;
                continue;
            }
            st.comp_vol[comp] = cv + dv;
        }
        faces -= st.collapse(c.u, c.v, c.pos, &shared);
        collapses += 1;
        max_err = max_err.max(c.cost.sqrt());
        for w in st.neighbours(c.u) {
            if let Some(nc) = st.candidate(c.u, w) {
                heap.push(nc);
            }
        }
    }

    // Compact.
    let mut remap = vec![u32::MAX; nv];
    let mut out = Mesh::default();
    let keep_attr = mesh.tri_attr.len() == nt;
    for f in 0..nt {
        if !st.alive[f] {
            continue;
        }
        let t = st.tris[f].map(|v| {
            if remap[v as usize] == u32::MAX {
                remap[v as usize] = out.positions.len() as u32;
                out.positions.push(st.pos[v as usize]);
            }
            remap[v as usize]
        });
        out.triangles.push(t);
        if keep_attr {
            out.tri_attr.push(st.attr[f]);
        }
    }

    let (hausdorff, mean_deviation) = if opt.measure {
        let (h, mn) = deviation(&m, &out);
        (Some(h), Some(mn))
    } else {
        (None, None)
    };
    let report = SimplifyReport {
        triangles_before: nt,
        triangles_after: out.triangles.len(),
        collapses,
        rejected,
        max_quadric_error: max_err,
        hausdorff,
        mean_deviation,
        volume_before: m.signed_volume(),
        volume_after: out.signed_volume(),
        stopped_early,
    };
    SimplifyResult { mesh: out, report }
}

/// Two-sided, vertex-sampled distance estimate between two meshes: (max, mean).
/// At most ~200k samples per side are used.
pub fn deviation(a: &Mesh, b: &Mesh) -> (f64, f64) {
    fn one_side(from: &Mesh, to: &Bvh) -> (f64, f64, usize) {
        let n = from.positions.len();
        let step = n.div_ceil(200_000).max(1);
        let ds: Vec<f64> = (0..n)
            .into_par_iter()
            .step_by(step)
            .map(|i| {
                to.nearest(from.positions[i], f64::INFINITY)
                    .map(|x| x.0.sqrt())
                    .unwrap_or(0.0)
            })
            .collect();
        let max = ds.iter().copied().fold(0.0, f64::max);
        let sum: f64 = ds.iter().sum();
        (max, sum, ds.len())
    }
    if a.triangles.is_empty() || b.triangles.is_empty() {
        return (0.0, 0.0);
    }
    let ba = Bvh::from_mesh(a);
    let bb = Bvh::from_mesh(b);
    let (m1, s1, n1) = one_side(a, &bb);
    let (m2, s2, n2) = one_side(b, &ba);
    (m1.max(m2), (s1 + s2) / ((n1 + n2).max(1) as f64))
}
