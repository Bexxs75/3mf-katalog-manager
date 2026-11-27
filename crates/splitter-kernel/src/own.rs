//! Own plane cut (pure Rust): tolerant of open and non-manifold input, exact for attributes.
//!
//! Vertices closer than `snap · bbox diagonal` to the plane snap onto it, all others are
//! classified with an exact predicate (`robust::orient3d`). Triangles crossing the plane are
//! split along it, every sub-triangle inherits attribute and tag of its source triangle. The
//! caps are triangulated from the directed boundary edges in the plane (constrained Delaunay),
//! so holes and nested loops need no special handling. When loops of different input shells
//! cross (overlapping shells), caps are built per shell instead.
//!
//! It cannot do booleans and does not repair the input: defects of the input stay in the output,
//! but no new ones are added (except where the cap triangulation reports conflicts).

use std::collections::{BTreeMap, HashMap};

use splitter_mesh::math::{cross, dot, sub};
use splitter_mesh::Mesh;

use crate::cap::triangulate_boundary;
use crate::kernel::{BoolOp, GeomKernel, KernelError, RawSplit, SplitDiagnostics};
use crate::plane::Classifier;
use crate::{FaceTag, Piece, Plane};

/// Default snap tolerance relative to the bounding-box diagonal.
pub const DEFAULT_SNAP: f64 = 1e-9;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OwnPlaneKernel {
    /// Vertices with `|distance| <= snap * bbox_diagonal` count as on the plane.
    pub snap: f64,
}

impl Default for OwnPlaneKernel {
    fn default() -> Self {
        OwnPlaneKernel { snap: DEFAULT_SNAP }
    }
}

impl GeomKernel for OwnPlaneKernel {
    fn name(&self) -> &'static str {
        "own"
    }

    fn plane_split(&self, piece: &Piece, plane: &Plane) -> Result<RawSplit, KernelError> {
        if !piece.is_consistent() {
            return Err(KernelError::Rejected(
                "inconsistent piece (index range or attribute/tag lengths)".into(),
            ));
        }
        if piece
            .mesh
            .positions
            .iter()
            .any(|p| !p.iter().all(|c| c.is_finite()))
        {
            return Err(KernelError::Rejected("non-finite coordinates".into()));
        }
        Ok(cut(piece, plane, self.snap))
    }

    fn boolean(&self, _a: &Piece, _b: &Piece, _op: BoolOp) -> Result<Piece, KernelError> {
        Err(KernelError::Unsupported("the own kernel has no booleans"))
    }
}

/// A triangle of one side: vertex indices into the shared position array, source triangle.
type SideTri = ([u32; 3], u32);

fn cut(piece: &Piece, plane: &Plane, snap: f64) -> RawSplit {
    let m = &piece.mesh;
    let Some((lo, hi)) = m.bounding_box() else {
        return RawSplit::default();
    };
    let diag = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
    let eps = snap * diag;
    let c = Classifier::new(*plane);
    let s: Vec<i8> = m.positions.iter().map(|p| c.sign(*p, eps)).collect();
    let mut pos = m.positions.clone();
    for (i, p) in pos.iter_mut().enumerate() {
        if s[i] == 0 {
            *p = c.project(*p);
        }
    }
    let mut on_plane: Vec<bool> = s.iter().map(|&x| x == 0).collect();
    let mut xs: HashMap<(u32, u32), u32> = HashMap::new();
    let mut lower: Vec<SideTri> = Vec::new();
    let mut upper: Vec<SideTri> = Vec::new();
    let (mut lower_mat, mut upper_mat) = (false, false);
    let n = plane.normal;
    for (ti, t) in m.triangles.iter().enumerate() {
        let src = ti as u32;
        let ss = [s[t[0] as usize], s[t[1] as usize], s[t[2] as usize]];
        let neg = ss.iter().any(|&x| x < 0);
        let posv = ss.iter().any(|&x| x > 0);
        if !neg && !posv {
            // coplanar face: the side the material is on decides
            let [a, b, cc] = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
            let d = dot(cross(sub(b, a), sub(cc, a)), n);
            if d > 0.0 {
                lower.push((*t, src))
            } else if d < 0.0 {
                upper.push((*t, src))
            }
            continue;
        }
        if !posv {
            lower.push((*t, src));
            lower_mat = true;
            continue;
        }
        if !neg {
            upper.push((*t, src));
            upper_mat = true;
            continue;
        }
        lower_mat = true;
        upper_mat = true;
        let mut lp: Vec<u32> = Vec::with_capacity(4);
        let mut up: Vec<u32> = Vec::with_capacity(4);
        for k in 0..3 {
            let (va, vb) = (t[k], t[(k + 1) % 3]);
            let (sa, sb) = (ss[k], ss[(k + 1) % 3]);
            if sa <= 0 {
                lp.push(va)
            }
            if sa >= 0 {
                up.push(va)
            }
            if sa as i32 * sb as i32 == -1 {
                let key = (va.min(vb), va.max(vb));
                let x = *xs.entry(key).or_insert_with(|| {
                    // interpolate from the lower index so both triangles get the same point
                    let (pa, pb) = (pos[key.0 as usize], pos[key.1 as usize]);
                    let (da, db) = (plane.distance(pa), plane.distance(pb));
                    let t = da / (da - db);
                    let p = [
                        pa[0] + t * (pb[0] - pa[0]),
                        pa[1] + t * (pb[1] - pa[1]),
                        pa[2] + t * (pb[2] - pa[2]),
                    ];
                    pos.push(c.project_if_axis(p));
                    on_plane.push(true);
                    (pos.len() - 1) as u32
                });
                lp.push(x);
                up.push(x);
            }
        }
        for i in 1..lp.len() - 1 {
            lower.push(([lp[0], lp[i], lp[i + 1]], src));
        }
        for i in 1..up.len() - 1 {
            upper.push(([up[0], up[i], up[i + 1]], src));
        }
    }
    // Weld on-plane vertices with identical coordinates (degenerate input triangles can yield
    // the same cut point from different edges) and drop triangles that collapse.
    let mut canon: Vec<u32> = (0..pos.len() as u32).collect();
    let mut seen: HashMap<[u64; 3], u32> = HashMap::new();
    for (i, p) in pos.iter().enumerate() {
        if on_plane[i] {
            let k = [
                (p[0] + 0.0).to_bits(),
                (p[1] + 0.0).to_bits(),
                (p[2] + 0.0).to_bits(),
            ];
            canon[i] = *seen.entry(k).or_insert(i as u32);
        }
    }
    for list in [&mut lower, &mut upper] {
        for (t, _) in list.iter_mut() {
            for v in t.iter_mut() {
                *v = canon[*v as usize];
            }
        }
        list.retain(|(t, _)| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]);
    }
    let mut diag_out = SplitDiagnostics::default();
    let mut shells: Option<Vec<u32>> = None;
    let mut sides = Vec::with_capacity(2);
    for (tris, mirror, has_mat) in [(lower, false, lower_mat), (upper, true, upper_mat)] {
        if !has_mat || tris.is_empty() {
            sides.push(Piece::default());
            continue;
        }
        let to2d = |v: u32| c.to2d(pos[v as usize], mirror);
        let near: Vec<[u32; 3]> = tris
            .iter()
            .filter(|(t, _)| t.iter().filter(|&&v| on_plane[v as usize]).count() >= 2)
            .map(|(t, _)| *t)
            .collect();
        let (mut caps, mut conf) = triangulate_boundary(&boundary(&near, &on_plane), to2d);
        if conf > 0 {
            // loops of different shells may cross: cap each input shell on its own
            let sh = shells.get_or_insert_with(|| shell_ids(m));
            let mut by_shell: BTreeMap<u32, Vec<[u32; 3]>> = BTreeMap::new();
            for (t, src) in &tris {
                if t.iter().filter(|&&v| on_plane[v as usize]).count() >= 2 {
                    by_shell.entry(sh[*src as usize]).or_default().push(*t);
                }
            }
            if by_shell.len() > 1 {
                let mut caps2 = Vec::new();
                let mut conf2 = 0;
                for st in by_shell.values() {
                    let (cs, cf) = triangulate_boundary(&boundary(st, &on_plane), to2d);
                    caps2.extend(cs);
                    conf2 += cf;
                }
                if conf2 < conf {
                    caps = caps2;
                    conf = conf2;
                    diag_out.shell_fallbacks += 1;
                }
            }
        }
        diag_out.cap_conflicts += conf;
        let mut side = assemble(piece, &pos, &tris, &caps);
        resolve_pinches(&mut side, plane);
        sides.push(side);
    }
    let above = sides.pop().unwrap_or_default();
    let below = sides.pop().unwrap_or_default();
    RawSplit {
        below,
        above,
        diagnostics: diag_out,
    }
}

/// Unmatched directed edges `u -> v` in the plane, sorted.
fn boundary(tris: &[[u32; 3]], on: &[bool]) -> Vec<(u32, u32)> {
    let mut de: HashMap<(u32, u32), i32> = HashMap::new();
    for t in tris {
        for k in 0..3 {
            let (u, v) = (t[k], t[(k + 1) % 3]);
            if on[u as usize] && on[v as usize] {
                *de.entry((u, v)).or_insert(0) += 1;
                *de.entry((v, u)).or_insert(0) -= 1;
            }
        }
    }
    let mut b: Vec<(u32, u32)> = de
        .into_iter()
        .filter(|(_, c)| *c > 0)
        .map(|(e, _)| e)
        .collect();
    b.sort_unstable();
    b
}

fn assemble(src: &Piece, pos: &[[f64; 3]], tris: &[SideTri], caps: &[[u32; 3]]) -> Piece {
    let mut remap: HashMap<u32, u32> = HashMap::with_capacity(tris.len());
    let mut mesh = Mesh::default();
    let mut faces = Vec::with_capacity(tris.len() + caps.len());
    let mut map = |v: u32, mesh: &mut Mesh| -> u32 {
        *remap.entry(v).or_insert_with(|| {
            mesh.positions.push(pos[v as usize]);
            (mesh.positions.len() - 1) as u32
        })
    };
    for (t, s) in tris {
        let nt = [
            map(t[0], &mut mesh),
            map(t[1], &mut mesh),
            map(t[2], &mut mesh),
        ];
        mesh.triangles.push(nt);
        mesh.tri_attr.push(src.mesh.tri_attr[*s as usize]);
        faces.push(src.faces[*s as usize]);
    }
    for t in caps {
        let nt = [
            map(t[0], &mut mesh),
            map(t[1], &mut mesh),
            map(t[2], &mut mesh),
        ];
        mesh.triangles.push(nt);
        mesh.tri_attr.push(0);
        faces.push(FaceTag::NEW_CAP);
    }
    Piece { mesh, faces }
}

/// Where the surface touches the plane along an edge between two cap regions (e.g. a tube
/// tangent to the plane), that edge ends up with two surface and two cap triangles. Each cap
/// triangle is glued to the surface triangle on the same side of the edge, and the vertex fans
/// at the edge's ends are split into separate vertex copies, so the piece stays edge-manifold
/// (the copies coincide geometrically: the material really touches along that line).
fn resolve_pinches(p: &mut Piece, plane: &Plane) {
    let m = &p.mesh;
    let mut edges: HashMap<(u32, u32), Vec<u32>> = HashMap::with_capacity(m.triangles.len() * 2);
    for (t, tv) in m.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (tv[k], tv[(k + 1) % 3]);
            edges
                .entry((a.min(b), a.max(b)))
                .or_default()
                .push(t as u32);
        }
    }
    let third = |t: u32, a: u32, b: u32| -> u32 {
        *m.triangles[t as usize]
            .iter()
            .find(|&&x| x != a && x != b)
            .expect("triangle with three vertices")
    };
    // glued triangle pairs across pinch edges
    let mut glue: HashMap<(u32, u32), Vec<(u32, u32)>> = HashMap::new();
    let mut pinch: Vec<(u32, u32)> = edges
        .iter()
        .filter(|(_, ts)| {
            ts.len() == 4
                && ts
                    .iter()
                    .filter(|&&t| p.faces[t as usize] == FaceTag::NEW_CAP)
                    .count()
                    == 2
        })
        .map(|(e, _)| *e)
        .collect();
    if pinch.is_empty() {
        return;
    }
    pinch.sort_unstable();
    for &(a, b) in &pinch {
        let ts = &edges[&(a, b)];
        // order the four triangles by their angle around the edge; the pieces of material
        // lie between angular neighbours, so glue neighbours (one cap, one surface triangle,
        // opposite edge directions)
        let (pa, pb) = (m.positions[a as usize], m.positions[b as usize]);
        let e = sub(pb, pa);
        let el = dot(e, e).sqrt();
        if el == 0.0 {
            continue;
        }
        let e = [e[0] / el, e[1] / el, e[2] / el];
        let w = cross(plane.normal, e);
        let ang = |t: u32| {
            let d = sub(m.positions[third(t, a, b) as usize], pa);
            let de = dot(d, e);
            let d = sub(d, [e[0] * de, e[1] * de, e[2] * de]);
            dot(d, plane.normal)
                .atan2(dot(d, w))
                .rem_euclid(std::f64::consts::TAU)
        };
        let forward = |t: u32| {
            let v = m.triangles[t as usize];
            (0..3).any(|k| v[k] == a && v[(k + 1) % 3] == b)
        };
        let is_cap = |t: u32| p.faces[t as usize] == FaceTag::NEW_CAP;
        let mut ord: Vec<u32> = ts.clone();
        ord.sort_by(|x, y| ang(*x).total_cmp(&ang(*y)).then(x.cmp(y)));
        let ok = |x: u32, y: u32| is_cap(x) != is_cap(y) && forward(x) != forward(y);
        let pairs = if ok(ord[0], ord[1]) && ok(ord[2], ord[3]) {
            vec![(ord[0], ord[1]), (ord[2], ord[3])]
        } else if ok(ord[1], ord[2]) && ok(ord[3], ord[0]) {
            vec![(ord[1], ord[2]), (ord[3], ord[0])]
        } else {
            continue; // not the simple tangent configuration
        };
        glue.insert((a, b), pairs);
    }
    if glue.is_empty() {
        return;
    }
    let mut verts: Vec<u32> = glue.keys().flat_map(|&(a, b)| [a, b]).collect();
    verts.sort_unstable();
    verts.dedup();
    let mut vtris: HashMap<u32, Vec<u32>> = HashMap::new();
    for (t, tv) in m.triangles.iter().enumerate() {
        for &v in tv {
            if verts.binary_search(&v).is_ok() {
                vtris.entry(v).or_default().push(t as u32);
            }
        }
    }
    let mut renames: Vec<(u32, u32, u32)> = Vec::new(); // (triangle, old vertex, component)
    for &v in &verts {
        let ts = &vtris[&v];
        let idx: HashMap<u32, usize> = ts.iter().enumerate().map(|(i, &t)| (t, i)).collect();
        let mut uf: Vec<usize> = (0..ts.len()).collect();
        fn root(uf: &mut [usize], mut x: usize) -> usize {
            while uf[x] != x {
                uf[x] = uf[uf[x]];
                x = uf[x];
            }
            x
        }
        let join = |uf: &mut Vec<usize>, a: u32, b: u32| {
            let (x, y) = (root(uf, idx[&a]), root(uf, idx[&b]));
            uf[x.max(y)] = x.min(y);
        };
        for &t in ts {
            let tv = m.triangles[t as usize];
            for &w in tv.iter().filter(|&&w| w != v) {
                let e = (v.min(w), v.max(w));
                if let Some(pairs) = glue.get(&e) {
                    for &(c, s) in pairs {
                        join(&mut uf, c, s);
                    }
                } else if let Some(et) = edges.get(&e) {
                    if et.len() == 2 {
                        join(&mut uf, et[0], et[1]);
                    }
                }
            }
        }
        for (i, &t) in ts.iter().enumerate() {
            let r = root(&mut uf, i);
            if r != 0 && root(&mut uf, 0) != r {
                renames.push((t, v, r as u32));
            }
        }
    }
    let mut copies: HashMap<(u32, u32), u32> = HashMap::new();
    for (t, v, comp) in renames {
        let nv = *copies.entry((v, comp)).or_insert_with(|| {
            p.mesh.positions.push(p.mesh.positions[v as usize]);
            (p.mesh.positions.len() - 1) as u32
        });
        for x in p.mesh.triangles[t as usize].iter_mut() {
            if *x == v {
                *x = nv;
            }
        }
    }
}

/// Shell id per triangle: triangles connected through manifold (two-sided) edges.
fn shell_ids(m: &Mesh) -> Vec<u32> {
    let mut edge: HashMap<(u32, u32), (u32, u32)> = HashMap::with_capacity(m.triangles.len() * 2);
    for (ti, t) in m.triangles.iter().enumerate() {
        for k in 0..3 {
            let (u, v) = (t[k], t[(k + 1) % 3]);
            let e = edge.entry((u.min(v), u.max(v))).or_insert((u32::MAX, 0));
            if e.0 == u32::MAX {
                e.0 = ti as u32
            }
            e.1 += 1;
        }
    }
    let mut uf: Vec<u32> = (0..m.triangles.len() as u32).collect();
    fn find(uf: &mut [u32], mut x: u32) -> u32 {
        while uf[x as usize] != x {
            uf[x as usize] = uf[uf[x as usize] as usize];
            x = uf[x as usize];
        }
        x
    }
    for (ti, t) in m.triangles.iter().enumerate() {
        for k in 0..3 {
            let (u, v) = (t[k], t[(k + 1) % 3]);
            let e = edge[&(u.min(v), u.max(v))];
            if e.1 == 2 {
                let (a, b) = (find(&mut uf, ti as u32), find(&mut uf, e.0));
                // union towards the smaller id keeps ids deterministic
                let (a, b) = (a.min(b), a.max(b));
                uf[b as usize] = a;
            }
        }
    }
    (0..m.triangles.len() as u32)
        .map(|t| find(&mut uf, t))
        .collect()
}

impl Classifier {
    /// Exact snap of interpolated points for axis planes; general planes keep the
    /// interpolated point (its deviation is far below the snap tolerance).
    fn project_if_axis(&self, p: [f64; 3]) -> [f64; 3] {
        if self.axis().is_some() {
            self.project(p)
        } else {
            p
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use splitter_testkit::{assert_watertight, models};

    #[test]
    fn cube_mid_cut() {
        let p = Piece::from_mesh(models::cube(10.0));
        let r = OwnPlaneKernel::default()
            .plane_split(&p, &Plane::axis(2, 3.0))
            .unwrap();
        assert_eq!(r.diagnostics.cap_conflicts, 0);
        assert_watertight(&r.below.mesh);
        assert_watertight(&r.above.mesh);
        let vb = r.below.mesh.signed_volume();
        let va = r.above.mesh.signed_volume();
        assert!((vb + va - 1000.0).abs() < 1e-9, "{vb} {va}");
        assert!(r.below.faces.contains(&FaceTag::NEW_CAP));
    }

    #[test]
    fn plane_outside_keeps_one_side() {
        let p = Piece::from_mesh(models::cube(10.0));
        let (lo, hi) = p.mesh.bounding_box().unwrap();
        let k = OwnPlaneKernel::default();
        let r = k.plane_split(&p, &Plane::axis(2, hi[2] + 1.0)).unwrap();
        assert!(r.above.is_empty());
        assert_eq!(r.below.triangle_count(), 12);
        let r = k.plane_split(&p, &Plane::axis(2, lo[2])).unwrap();
        assert!(r.below.is_empty(), "plane on the bottom face");
        assert_eq!(r.above.triangle_count(), 12);
        let r = k.plane_split(&p, &Plane::axis(2, hi[2])).unwrap();
        assert!(r.above.is_empty(), "plane on the top face");
    }
}
