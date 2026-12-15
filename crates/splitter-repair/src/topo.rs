//! Internal topology helpers with a deliberately narrow interface.
//!
//! Half-edge `h = 3·t + i` runs from `triangles[t][i]` to `triangles[t][(i + 1) % 3]`.
//! `opp[h]` is the paired half-edge on the neighbouring triangle or [`NONE`].
//! Once `splitter-mesh` ships its own topology module these helpers can be
//! replaced behind the same functions.

use crate::geom::*;
use rayon::prelude::*;
use splitter_mesh::Mesh;
use std::collections::HashMap;

pub const NONE: u32 = u32::MAX;

#[inline]
pub fn he_from(m: &Mesh, h: u32) -> u32 {
    m.triangles[(h / 3) as usize][(h % 3) as usize]
}
#[inline]
pub fn he_to(m: &Mesh, h: u32) -> u32 {
    m.triangles[(h / 3) as usize][((h % 3 + 1) % 3) as usize]
}

/// Merges vertices closer than `tol` (exact duplicates for `tol == 0`).
/// Returns the welded mesh, the number of merged vertices and the largest shift.
/// Deterministic: the first vertex (by index) of a cluster is the representative.
pub fn weld(mesh: &Mesh, tol: f64) -> (Mesh, usize, f64) {
    let n = mesh.positions.len();
    let mut remap = vec![0u32; n];
    let mut positions: Vec<V3> = Vec::with_capacity(n);
    let mut max_shift = 0.0f64;
    if tol <= 0.0 {
        let mut map: HashMap<[u64; 3], u32> = HashMap::with_capacity(n);
        for (i, p) in mesh.positions.iter().enumerate() {
            // +0.0 and -0.0 are the same point.
            let key = p.map(|x| if x == 0.0 { 0u64 } else { x.to_bits() });
            let id = *map.entry(key).or_insert_with(|| {
                positions.push(*p);
                (positions.len() - 1) as u32
            });
            remap[i] = id;
        }
    } else {
        let inv = 1.0 / tol;
        let tol2 = tol * tol;
        let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::with_capacity(n);
        for (i, p) in mesh.positions.iter().enumerate() {
            let c = p.map(|x| (x * inv).floor() as i64);
            let mut found = NONE;
            let mut best = f64::INFINITY;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(list) = grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) {
                            for &r in list {
                                let d = dist2(*p, positions[r as usize]);
                                if d <= tol2 && (d < best || (d == best && r < found)) {
                                    best = d;
                                    found = r;
                                }
                            }
                        }
                    }
                }
            }
            if found == NONE {
                positions.push(*p);
                found = (positions.len() - 1) as u32;
                grid.entry(c).or_default().push(found);
            } else {
                max_shift = max_shift.max(best.sqrt());
            }
            remap[i] = found;
        }
    }
    let triangles = mesh
        .triangles
        .iter()
        .map(|t| t.map(|v| remap[v as usize]))
        .collect();
    let merged = n - positions.len();
    (
        Mesh {
            positions,
            triangles,
            tri_attr: mesh.tri_attr.clone(),
        },
        merged,
        max_shift,
    )
}

/// Removes vertices that no triangle references (keeps order).
pub fn compact(mesh: &mut Mesh) {
    let mut used = vec![NONE; mesh.positions.len()];
    let mut positions = Vec::new();
    for t in &mut mesh.triangles {
        for v in t.iter_mut() {
            if used[*v as usize] == NONE {
                used[*v as usize] = positions.len() as u32;
                positions.push(mesh.positions[*v as usize]);
            }
            *v = used[*v as usize];
        }
    }
    mesh.positions = positions;
}

pub struct Adjacency {
    pub opp: Vec<u32>,
    /// Undirected edges used by more than two triangles: `(a, b, uses)`.
    pub nonmanifold: Vec<(u32, u32, u32)>,
}

/// Builds half-edge pairing. Edges with two uses are paired; edges with more uses are
/// paired geometrically (each face with the next face on its inner side, see below).
pub fn adjacency(m: &Mesh) -> Adjacency {
    let nh = m.triangles.len() * 3;
    let mut keys: Vec<(u64, u32)> = (0..nh as u32)
        .into_par_iter()
        .map(|h| {
            let a = he_from(m, h);
            let b = he_to(m, h);
            let (lo, hi) = if a < b { (a, b) } else { (b, a) };
            (((lo as u64) << 32) | hi as u64, h)
        })
        .collect();
    keys.par_sort_unstable();
    let mut opp = vec![NONE; nh];
    let mut nonmanifold = Vec::new();
    let mut nm_runs: Vec<(u32, u32, Vec<u32>)> = Vec::new();
    let mut i = 0;
    while i < keys.len() {
        let mut j = i + 1;
        while j < keys.len() && keys[j].0 == keys[i].0 {
            j += 1;
        }
        let run = &keys[i..j];
        let a = (run[0].0 >> 32) as u32;
        let b = run[0].0 as u32;
        if a != b {
            if run.len() == 2 {
                opp[run[0].1 as usize] = run[1].1;
                opp[run[1].1 as usize] = run[0].1;
            } else if run.len() > 2 {
                nonmanifold.push((a, b, run.len() as u32));
                nm_runs.push((a, b, run.iter().map(|x| x.1).collect::<Vec<u32>>()));
            }
        }
        i = j;
    }
    if !nm_runs.is_empty() {
        // Sheets connected through manifold edges belong together: pair inside each sheet
        // first (robust when bodies interpenetrate near the edge), then across sheets.
        let mut dsu = Dsu::new(m.triangles.len());
        for (h, &o) in opp.iter().enumerate() {
            if o != NONE {
                dsu.union((h / 3) as u32, o / 3);
            }
        }
        for (a, b, hs) in nm_runs {
            // Keep first-seen sheet order: it determines the reference angle.
            let mut indices = HashMap::new();
            let mut groups: Vec<Vec<u32>> = Vec::new();
            for &h in &hs {
                let index = *indices.entry(dsu.find(h / 3)).or_insert_with(|| {
                    groups.push(Vec::new());
                    groups.len() - 1
                });
                groups[index].push(h);
            }
            let mut rest = Vec::new();
            let mut pairs = Vec::new();
            for g in &groups {
                let (p, r) = pair_fan(m, a, b, g);
                pairs.extend(p);
                rest.extend(r);
            }
            let (p, r) = pair_fan(m, a, b, &rest);
            pairs.extend(p);
            // Last resort: neighbours in angular order.
            for k in (0..r.len().saturating_sub(1)).step_by(2) {
                pairs.push((r[k], r[k + 1]));
            }
            for (x, y) in pairs {
                opp[x as usize] = y;
                opp[y as usize] = x;
            }
        }
    }
    Adjacency { opp, nonmanifold }
}

/// Pairs the faces around a non-manifold edge `a–b`: every face is matched with the next
/// face reached by rotating about the edge into the face's inner side (the side opposite
/// to its normal). Mutual choices become pairs; the rest is returned in angular order.
fn pair_fan(m: &Mesh, a: u32, b: u32, hs: &[u32]) -> (Vec<(u32, u32)>, Vec<u32>) {
    if hs.len() < 2 {
        return (Vec::new(), hs.to_vec());
    }
    let pa = m.positions[a as usize];
    let pb = m.positions[b as usize];
    let u = normalize(sub(pb, pa));
    let third = |h: u32| m.triangles[(h / 3) as usize][((h % 3 + 2) % 3) as usize];
    let perp = |h: u32| {
        let w = sub(m.positions[third(h) as usize], pa);
        sub(w, scale(u, dot(w, u)))
    };
    let w0 = normalize(perp(hs[0]));
    let v0 = cross(u, w0);
    // (angle, direction sign, half-edge)
    let mut fan: Vec<(f64, i32, u32)> = hs
        .iter()
        .map(|&h| {
            let w = perp(h);
            let ang = dot(w, v0).atan2(dot(w, w0));
            let s = if he_from(m, h) == a { 1 } else { -1 };
            (ang, s, h)
        })
        .collect();
    fan.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.2.cmp(&y.2)));
    let n = fan.len();
    // Normal of a face is s·(u × w): rotating by +angle moves towards the normal, so the
    // inner side lies in direction −s.
    // First face on the inner side that runs the opposite way (a consistent partner);
    // if there is none, simply the next face on the inner side.
    // Seed both sweeps across the wrap-around. If the opposite direction
    // is absent, use the immediate neighbour in the same rotation direction.
    let mut choice = vec![0; n];
    let mut previous_negative = fan.iter().rposition(|f| f.1 < 0);
    for i in 0..n {
        if fan[i].1 < 0 {
            previous_negative = Some(i);
        } else {
            choice[i] = previous_negative.unwrap_or((i + n - 1) % n);
        }
    }
    let mut next_positive = fan.iter().position(|f| f.1 > 0);
    for i in (0..n).rev() {
        if fan[i].1 > 0 {
            next_positive = Some(i);
        } else {
            choice[i] = next_positive.unwrap_or((i + 1) % n);
        }
    }
    let mut used = vec![false; n];
    let mut pairs = Vec::new();
    for i in 0..n {
        let j = choice[i];
        if !used[i] && !used[j] && i != j && choice[j] == i {
            used[i] = true;
            used[j] = true;
            pairs.push((fan[i].2, fan[j].2));
        }
    }
    let rest: Vec<u32> = (0..n).filter(|&i| !used[i]).map(|i| fan[i].2).collect();
    (pairs, rest)
}

/// Simple union-find.
pub struct Dsu(pub Vec<u32>);
impl Dsu {
    pub fn new(n: usize) -> Self {
        Dsu((0..n as u32).collect())
    }
    pub fn find(&mut self, mut x: u32) -> u32 {
        while self.0[x as usize] != x {
            let p = self.0[self.0[x as usize] as usize];
            self.0[x as usize] = p;
            x = p;
        }
        x
    }
    pub fn union(&mut self, a: u32, b: u32) {
        let (ra, rb) = (self.find(a), self.find(b));
        if ra != rb {
            // Smaller root wins: deterministic.
            if ra < rb {
                self.0[rb as usize] = ra;
            } else {
                self.0[ra as usize] = rb;
            }
        }
    }
}

/// Number of corner fans per vertex beyond the first (= non-manifold vertex excess),
/// and the corner → fan-root assignment.
fn corner_fans(m: &Mesh, opp: &[u32]) -> Dsu {
    let nh = m.triangles.len() * 3;
    let mut dsu = Dsu::new(nh); // corner c = 3t+i ↔ vertex triangles[t][i]
    let corner_of = |t: usize, v: u32| -> Option<u32> {
        m.triangles[t]
            .iter()
            .position(|&x| x == v)
            .map(|i| (3 * t + i) as u32)
    };
    for h in 0..nh as u32 {
        let o = opp[h as usize];
        if o == NONE || o < h {
            continue;
        }
        let t = (h / 3) as usize;
        let to = (o / 3) as usize;
        for v in [he_from(m, h), he_to(m, h)] {
            if let (Some(c1), Some(c2)) = (corner_of(t, v), corner_of(to, v)) {
                dsu.union(c1, c2);
            }
        }
    }
    dsu
}

/// Vertices whose incident triangles form more than one fan.
pub fn nonmanifold_vertices(m: &Mesh, opp: &[u32]) -> Vec<u32> {
    let mut dsu = corner_fans(m, opp);
    let mut first_root = vec![NONE; m.positions.len()];
    let mut bad = vec![false; m.positions.len()];
    for c in 0..m.triangles.len() * 3 {
        let v = m.triangles[c / 3][c % 3] as usize;
        let r = dsu.find(c as u32);
        if first_root[v] == NONE {
            first_root[v] = r;
        } else if first_root[v] != r {
            bad[v] = true;
        }
    }
    (0..m.positions.len() as u32)
        .filter(|&v| bad[v as usize])
        .collect()
}

/// Splits every vertex into one copy per corner fan, which resolves non-manifold
/// vertices and (together with the pairing in [`adjacency`]) non-manifold edges.
/// Returns the number of vertices added.
pub fn split_fans(m: &mut Mesh, opp: &[u32]) -> usize {
    let mut dsu = corner_fans(m, opp);
    let nv = m.positions.len();
    let mut first_root = vec![NONE; nv];
    let mut extra: HashMap<u32, u32> = HashMap::new();
    let mut added = 0;
    for c in 0..m.triangles.len() * 3 {
        let (t, i) = (c / 3, c % 3);
        let v = m.triangles[t][i];
        let r = dsu.find(c as u32);
        if first_root[v as usize] == NONE {
            first_root[v as usize] = r;
        } else if first_root[v as usize] != r {
            let id = *extra.entry(r).or_insert_with(|| {
                m.positions.push(m.positions[v as usize]);
                added += 1;
                (m.positions.len() - 1) as u32
            });
            m.triangles[t][i] = id;
        }
    }
    added
}

/// Edge-connected components: `(component id per triangle, number of components)`.
/// Components are numbered by their smallest triangle index.
pub fn components(m: &Mesh, opp: &[u32]) -> (Vec<u32>, usize) {
    let nt = m.triangles.len();
    let mut dsu = Dsu::new(nt);
    for (h, &o) in opp.iter().enumerate() {
        if o != NONE {
            dsu.union((h / 3) as u32, o / 3);
        }
    }
    let mut id = vec![NONE; nt];
    let mut comp = vec![0u32; nt];
    let mut count = 0u32;
    for t in 0..nt {
        let r = dsu.find(t as u32) as usize;
        if id[r] == NONE {
            id[r] = count;
            count += 1;
        }
        comp[t] = id[r];
    }
    (comp, count as usize)
}

/// Makes orientation consistent inside each component (BFS). Returns per-triangle
/// flip flags (not applied) and the number of conflicts (non-orientable pairs).
pub fn orientation_flips(m: &Mesh, opp: &[u32]) -> (Vec<bool>, usize) {
    let nt = m.triangles.len();
    let mut flip = vec![false; nt];
    let mut seen = vec![false; nt];
    let mut conflicts = 0;
    let mut queue = std::collections::VecDeque::new();
    for start in 0..nt {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        queue.push_back(start);
        while let Some(t) = queue.pop_front() {
            for i in 0..3 {
                let h = (3 * t + i) as u32;
                let o = opp[h as usize];
                if o == NONE {
                    continue;
                }
                let t2 = (o / 3) as usize;
                if t2 == t {
                    continue;
                }
                // Consistent if the paired half-edges run in opposite directions.
                let same_dir = he_from(m, h) == he_from(m, o);
                let want = flip[t] ^ same_dir;
                if !seen[t2] {
                    seen[t2] = true;
                    flip[t2] = want;
                    queue.push_back(t2);
                } else if flip[t2] != want && h < o {
                    conflicts += 1;
                }
            }
        }
    }
    // Per component keep the majority orientation (fewest flips).
    let (comp, ncomp) = components(m, opp);
    let mut count = vec![(0usize, 0usize); ncomp];
    for t in 0..nt {
        let c = &mut count[comp[t] as usize];
        c.0 += 1;
        c.1 += flip[t] as usize;
    }
    for t in 0..nt {
        let (n, f) = count[comp[t] as usize];
        if 2 * f > n {
            flip[t] = !flip[t];
        }
    }
    (flip, conflicts)
}

pub fn flip_triangle(t: &mut [u32; 3]) {
    t.swap(1, 2);
}

/// Signed volume per component.
pub fn component_volumes(m: &Mesh, comp: &[u32], ncomp: usize) -> Vec<f64> {
    let mut v = vec![0.0; ncomp];
    for t in 0..m.triangles.len() {
        let [a, b, c] = m.corners(t);
        v[comp[t] as usize] += dot(a, cross(b, c)) / 6.0;
    }
    v
}

/// A boundary loop: vertex chain and, per loop edge `k → k+1`, the triangle owning it.
pub struct Loop {
    pub verts: Vec<u32>,
    pub tris: Vec<u32>,
    pub closed: bool,
}

/// Traces directed boundary loops (half-edges without a partner). On an oriented
/// manifold mesh each loop runs along its boundary in the triangles' direction.
pub fn boundary_loops(m: &Mesh, opp: &[u32]) -> Vec<Loop> {
    let mut out_he: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut bnd: Vec<u32> = Vec::new();
    for (h, &o) in opp.iter().enumerate() {
        if o == NONE {
            let h = h as u32;
            if he_from(m, h) == he_to(m, h) {
                continue;
            }
            out_he.entry(he_from(m, h)).or_default().push(h);
            bnd.push(h);
        }
    }
    // Pop in original order. Each half-edge is examined at most once.
    for list in out_he.values_mut() {
        list.reverse();
    }
    let mut used = vec![false; opp.len()];
    let mut loops = Vec::new();
    for &start in &bnd {
        if used[start as usize] {
            continue;
        }
        let mut verts = Vec::new();
        let mut tris = Vec::new();
        let mut h = start;
        let mut closed = false;
        loop {
            used[h as usize] = true;
            verts.push(he_from(m, h));
            tris.push(h / 3);
            let v = he_to(m, h);
            if v == he_from(m, start) {
                closed = true;
                break;
            }
            let next = out_he
                .get_mut(&v)
                .and_then(|list| std::iter::from_fn(|| list.pop()).find(|&x| !used[x as usize]));
            match next {
                Some(nh) => h = nh,
                None => break,
            }
        }
        loops.push(Loop {
            verts,
            tris,
            closed,
        });
    }
    loops
}

/// Undirected boundary chains (for reporting on meshes that may be mis-oriented).
pub fn boundary_chains(m: &Mesh, opp: &[u32]) -> Vec<(Vec<u32>, bool)> {
    let mut adj: HashMap<u32, Vec<u32>> = HashMap::new();
    for (h, &o) in opp.iter().enumerate() {
        if o == NONE {
            let (a, b) = (he_from(m, h as u32), he_to(m, h as u32));
            if a != b {
                adj.entry(a).or_default().push(b);
                adj.entry(b).or_default().push(a);
            }
        }
    }
    let mut keys: Vec<u32> = adj.keys().copied().collect();
    keys.sort_unstable();
    let mut used_edge: std::collections::HashSet<(u32, u32)> = std::collections::HashSet::new();
    let key = |a: u32, b: u32| if a < b { (a, b) } else { (b, a) };
    // The outer and inner walks both consume the first remaining neighbour.
    for list in adj.values_mut() {
        list.reverse();
    }
    let mut chains = Vec::new();
    for &s in &keys {
        while let Some(first) = adj.get_mut(&s).unwrap().pop() {
            if used_edge.contains(&key(s, first)) {
                continue;
            }
            let mut chain = vec![s];
            let mut cur = first;
            used_edge.insert(key(s, cur));
            let mut closed = true;
            while cur != s {
                chain.push(cur);
                let list = adj.get_mut(&cur).unwrap();
                let next =
                    std::iter::from_fn(|| list.pop()).find(|&n| !used_edge.contains(&key(cur, n)));
                match next {
                    Some(n) => {
                        used_edge.insert(key(cur, n));
                        cur = n;
                    }
                    None => {
                        closed = false;
                        break;
                    }
                }
            }
            chains.push((chain, closed));
        }
    }
    chains
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundary_walks_match_first_unused_scan() {
        // Triangles share vertices but no edges. Rotate their starts so that
        // directed walks and walks starting at the smallest vertex can differ.
        let mesh = Mesh::new(
            vec![[0.; 3]; 129],
            (0..64)
                .map(|i| {
                    let mut t = [2 * i, 128, 2 * i + 1];
                    t.rotate_left(i as usize % 3);
                    t
                })
                .collect(),
        );
        let opp = vec![NONE; mesh.triangles.len() * 3];
        let reference = |directed: bool| {
            let mut edges: Vec<_> = (0..opp.len() as u32)
                .map(|h| (he_from(&mesh, h), he_to(&mesh, h)))
                .collect();
            let mut walks = Vec::new();
            while !edges.is_empty() {
                let start = if directed {
                    edges[0].0
                } else {
                    edges.iter().map(|&(a, b)| a.min(b)).min().unwrap()
                };
                let mut walk = Vec::new();
                let mut v = start;
                loop {
                    walk.push(v);
                    let i = edges
                        .iter()
                        .position(|&(a, b)| a == v || (!directed && b == v))
                        .unwrap();
                    let (a, b) = edges.remove(i);
                    v = if a == v { b } else { a };
                    if v == start {
                        break;
                    }
                }
                walks.push((walk, true));
            }
            walks
        };
        let directed = reference(true);
        assert_eq!(
            boundary_loops(&mesh, &opp)
                .into_iter()
                .map(|l| (l.verts, l.closed))
                .collect::<Vec<_>>(),
            directed
        );
        assert_eq!(
            mesh.topology()
                .boundary_loops()
                .into_iter()
                .map(|l| (l.vertices, l.closed))
                .collect::<Vec<_>>(),
            directed
        );
        assert_eq!(boundary_chains(&mesh, &opp), reference(false));
    }

    #[test]
    fn many_boundaries_through_one_vertex() {
        let n = 50_000;
        let hub = 2 * n;
        let mesh = Mesh::new(
            vec![[0.; 3]; hub as usize + 1],
            (0..n).map(|i| [2 * i, hub, 2 * i + 1]).collect(),
        );
        let opp = vec![NONE; mesh.triangles.len() * 3];
        let loops = boundary_loops(&mesh, &opp);
        let chains = boundary_chains(&mesh, &opp);
        assert_eq!(loops.len(), n as usize);
        assert_eq!(chains.len(), n as usize);
        for (i, (l, (chain, closed))) in (0..n).zip(loops.into_iter().zip(chains)) {
            assert_eq!(l.verts, [2 * i, hub, 2 * i + 1]);
            assert_eq!(l.tris, [i; 3]);
            assert_eq!(chain, l.verts);
            assert!(l.closed && closed);
        }
    }

    // Coincident radial directions put the fan in half-edge order (angle ties).
    fn fan_mesh(signs: &[bool]) -> Mesh {
        let mut positions = vec![[0., 0., 0.], [1., 0., 0.]];
        positions.resize(signs.len() + 2, [0., 1., 0.]);
        Mesh::new(
            positions,
            signs
                .iter()
                .zip(2..)
                .map(|(&forward, v)| if forward { [0, 1, v] } else { [1, 0, v] })
                .collect(),
        )
    }

    #[test]
    fn fan_matches_circular_scan() {
        let n = 8;
        for mask in 0..1 << n {
            let signs: Vec<_> = (0..n).map(|i| mask & (1 << i) != 0).collect();
            let hs: Vec<_> = (0..n as u32).map(|i| 3 * i).collect();
            let choice = |i: usize| {
                let step = |k| {
                    if signs[i] {
                        (i + n - k) % n
                    } else {
                        (i + k) % n
                    }
                };
                (1..n)
                    .map(step)
                    .find(|&j| signs[i] != signs[j])
                    .unwrap_or(step(1))
            };
            let mut pairs = Vec::new();
            let mut rest = Vec::new();
            for i in 0..n {
                let j = choice(i);
                if choice(j) != i {
                    rest.push(hs[i]);
                } else if i < j {
                    pairs.push((hs[i], hs[j]));
                }
            }
            assert_eq!(pair_fan(&fan_mesh(&signs), 0, 1, &hs), (pairs, rest));
        }
    }

    #[test]
    fn many_sheets_in_one_fan() {
        let n = 50_000;
        let mesh = fan_mesh(&vec![true; n]);
        let adj = adjacency(&mesh);
        assert_eq!(adj.nonmanifold, [(0, 1, n as u32)]);
        for i in 0..n {
            assert_eq!(adj.opp[3 * i], (3 * (i ^ 1)) as u32);
        }
    }
}
