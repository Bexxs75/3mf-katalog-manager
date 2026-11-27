//! Conforming edge splits. A split edge gets one new vertex that every
//! triangle on that edge uses, so a closed mesh stays closed and the surface
//! does not change (new vertices lie on old edges, new triangles in the plane
//! of their parent). Children inherit the attribute of the parent.

use crate::edit::Recorder;
use crate::hash::{ekey, FastMap};
use crate::vec3::{dist2, lerp};

/// Edges to split in one pass and the new vertex of each.
#[derive(Default)]
pub(crate) struct SplitPlan {
    map: FastMap<u64, u32>,
    /// Per vertex that existed when the plan was made: end of a split edge.
    touched: Vec<bool>,
}

impl SplitPlan {
    pub fn new(rec: &Recorder) -> Self {
        Self {
            map: FastMap::default(),
            touched: vec![false; rec.mesh.positions.len()],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn get(&self, a: u32, b: u32) -> Option<u32> {
        self.map.get(&ekey(a, b)).copied()
    }

    /// Splits the edge `a..b` at parameter `t` (from `a`). Returns the new
    /// vertex and whether this call created it.
    pub fn add(&mut self, rec: &mut Recorder, a: u32, b: u32, t: f64) -> (u32, bool) {
        if let Some(v) = self.get(a, b) {
            return (v, false);
        }
        let p = lerp(
            rec.mesh.positions[a as usize],
            rec.mesh.positions[b as usize],
            t,
        );
        let v = rec.push_vertex(p);
        self.map.insert(ekey(a, b), v);
        self.touched[a as usize] = true;
        self.touched[b as usize] = true;
        (v, true)
    }

    fn lookup(&self, a: u32, b: u32) -> Option<u32> {
        if self.touched.get(a as usize).copied().unwrap_or(false)
            && self.touched.get(b as usize).copied().unwrap_or(false)
        {
            self.get(a, b)
        } else {
            None
        }
    }

    /// Replaces every edge of the list that the plan splits by its two halves.
    pub fn update_edges(&self, edges: &mut Vec<(u32, u32)>) {
        if self.is_empty() {
            return;
        }
        let n = edges.len();
        for i in 0..n {
            let (a, b) = edges[i];
            if let Some(m) = self.lookup(a, b) {
                edges[i] = (a, m);
                edges.push((m, b));
            }
        }
    }
}

/// Carries out the plan on every triangle of the mesh. The first child takes
/// the place of its parent, the others are appended; the returned list names
/// the parent of every appended triangle, in order.
pub(crate) fn apply_splits(rec: &mut Recorder, plan: &SplitPlan) -> Vec<u32> {
    let mut parents = Vec::new();
    if plan.is_empty() {
        return parents;
    }
    let n = rec.mesh.triangles.len();
    for i in 0..n {
        let [v0, v1, v2] = rec.mesh.triangles[i];
        let m = [
            plan.lookup(v0, v1),
            plan.lookup(v1, v2),
            plan.lookup(v2, v0),
        ];
        let attr = rec.mesh.tri_attr[i];
        let mut children: [[u32; 3]; 4] = [[0; 3]; 4];
        let count = match m {
            [None, None, None] => continue,
            [Some(m01), Some(m12), Some(m20)] => {
                children = [
                    [v0, m01, m20],
                    [m01, v1, m12],
                    [m20, m12, v2],
                    [m01, m12, m20],
                ];
                4
            }
            [Some(x), None, None] => one(&mut children, v0, v1, v2, x),
            [None, Some(x), None] => one(&mut children, v1, v2, v0, x),
            [None, None, Some(x)] => one(&mut children, v2, v0, v1, x),
            [Some(x), Some(y), None] => two(rec, &mut children, v0, v1, v2, x, y),
            [None, Some(x), Some(y)] => two(rec, &mut children, v1, v2, v0, x, y),
            [Some(y), None, Some(x)] => two(rec, &mut children, v2, v0, v1, x, y),
        };
        rec.replace(i, children[0]);
        for child in &children[1..count] {
            rec.push_tri(*child, attr);
            parents.push(i as u32);
        }
    }
    parents
}

/// Edge `a..b` split at `m`, `c` opposite.
fn one(out: &mut [[u32; 3]; 4], a: u32, b: u32, c: u32, m: u32) -> usize {
    out[0] = [a, m, c];
    out[1] = [m, b, c];
    2
}

/// Edges `a..b` (at `mab`) and `b..c` (at `mbc`) split; `b` is the corner
/// that is cut off. The remaining quad is divided along its shorter diagonal.
fn two(
    rec: &Recorder,
    out: &mut [[u32; 3]; 4],
    a: u32,
    b: u32,
    c: u32,
    mab: u32,
    mbc: u32,
) -> usize {
    let p = |v: u32| rec.mesh.positions[v as usize];
    out[0] = [mab, b, mbc];
    if dist2(p(a), p(mbc)) <= dist2(p(mab), p(c)) {
        out[1] = [a, mab, mbc];
        out[2] = [a, mbc, c];
    } else {
        out[1] = [a, mab, c];
        out[2] = [mab, mbc, c];
    }
    3
}

/// Extends a per-triangle list for the triangles a pass appended.
pub(crate) fn inherit<T: Copy>(list: &mut Vec<T>, parents: &[u32]) {
    list.reserve(parents.len());
    for &p in parents {
        let v = list[p as usize];
        list.push(v);
    }
}

/// One refinement pass: halves every edge longer than `max_edge` of the
/// listed triangles. Returns `None` when nothing was split.
pub(crate) fn refine_pass(
    rec: &mut Recorder,
    max_edge: f64,
    candidates: &[u32],
) -> Option<(SplitPlan, Vec<u32>)> {
    let mut plan = SplitPlan::new(rec);
    let limit2 = max_edge * max_edge;
    for &i in candidates {
        let tri = rec.mesh.triangles[i as usize];
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            if dist2(
                rec.mesh.positions[a as usize],
                rec.mesh.positions[b as usize],
            ) > limit2
            {
                plan.add(rec, a, b, 0.5);
            }
        }
    }
    if plan.is_empty() {
        return None;
    }
    let parents = apply_splits(rec, &plan);
    Some((plan, parents))
}

/// Cuts the triangles of a region along the zero level of a vertex field.
///
/// `values` holds the field per vertex (only read for vertices of region
/// triangles), `region[t] != NONE` marks the region. An edge whose ends have
/// opposite signs is split where `root` says the field is zero (parameter from
/// the first vertex); a crossing closer than `snap` (share of the edge) to a
/// vertex moves into that vertex instead, i.e. its value becomes 0. New
/// vertices get the value 0. `values` and `region` are extended for the new
/// vertices and triangles. Returns the plan and the new vertices.
pub(crate) fn cut_zero_level(
    rec: &mut Recorder,
    values: &mut Vec<f64>,
    region: &mut Vec<u32>,
    snap: f64,
    mut root: impl FnMut(&Recorder, u32, u32, f64, f64) -> f64,
) -> (SplitPlan, Vec<u32>) {
    let n = rec.mesh.triangles.len();
    let crossing = |a: f64, b: f64| (a > 0.0 && b < 0.0) || (a < 0.0 && b > 0.0);
    // Pass 1: find crossings next to a vertex and move them into it.
    let mut cuts: Vec<(u32, u32, f64)> = Vec::new();
    let mut seen: FastMap<u64, ()> = FastMap::default();
    let mut snapped: Vec<u32> = Vec::new();
    for i in 0..n {
        if region[i] == crate::topo::NONE {
            continue;
        }
        let tri = rec.mesh.triangles[i];
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            let (sa, sb) = (values[a as usize], values[b as usize]);
            if !crossing(sa, sb) || seen.insert(ekey(a, b), ()).is_some() {
                continue;
            }
            // Always evaluate an edge from its lower vertex: both triangles
            // on it then get the same number.
            let (a, b, sa, sb) = if a < b {
                (a, b, sa, sb)
            } else {
                (b, a, sb, sa)
            };
            let t = root(rec, a, b, sa, sb);
            if t < snap {
                snapped.push(a);
            } else if t > 1.0 - snap {
                snapped.push(b);
            } else {
                cuts.push((a, b, t));
            }
        }
    }
    for &v in &snapped {
        values[v as usize] = 0.0;
    }
    // Pass 2: split what still crosses.
    let mut plan = SplitPlan::new(rec);
    let mut new_vertices = Vec::new();
    for (a, b, t) in cuts {
        if crossing(values[a as usize], values[b as usize]) {
            let (v, created) = plan.add(rec, a, b, t);
            if created {
                new_vertices.push(v);
            }
        }
    }
    values.resize(rec.mesh.positions.len(), 0.0);
    let parents = apply_splits(rec, &plan);
    inherit(region, &parents);
    (plan, new_vertices)
}
