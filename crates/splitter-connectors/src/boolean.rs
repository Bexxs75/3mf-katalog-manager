//! The narrow boolean interface the connector code needs, plus a deliberately limited
//! reference implementation for convex tools against planar cut faces.

use crate::convex::{ConvexError, ConvexSolid};
use crate::frame::Frame;
use crate::geom2::{dist_segment_convex, signed_area, triangulate, Region2, TriangulateError, P2};
use crate::v3::{cross, dot, norm, normalize, sub, V3};
use splitter_mesh::Mesh;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// Boolean operations on closed triangle meshes.
///
/// This is everything `apply_connectors` asks of a geometry backend. Contract:
///
/// * **Input `a`**: one closed, outward oriented, indexed (welded) manifold mesh, possibly with
///   a million triangles and with per-triangle attributes.
/// * **Input `b`**: one or more closed convex solids in a single mesh, pairwise disjoint and at
///   least `min_spacing` apart. Each has 8 to about 400 triangles, crosses exactly one planar
///   region of `a` (the cut face) and overshoots it by `TOOL_OVERSHOOT_MM`, so no face of `b`
///   is coplanar with a face of `a`. The intersection curve stays inside the cut face with a
///   margin of at least `min_wall`.
/// * **Output**: closed, outward oriented, indexed manifold mesh without degenerate triangles
///   and without T-junctions, deterministic for identical input.
/// * **Attributes**: surviving triangles of `a` (also when split) keep their `tri_attr`;
///   surface taken from `b` carries `b`'s `tri_attr`. If both inputs have empty `tri_attr`
///   the output may have empty `tri_attr`.
/// * **Locality**: triangles of `a` that the tool does not touch should come back unchanged
///   (same positions, no re-meshing), so colours and painted regions stay intact.
/// * **Accuracy**: new vertices within 1e-6 mm of the exact intersection; `union` adds exactly
///   the tool volume outside `a`, `difference` removes exactly the tool volume inside `a`.
/// * **Errors** instead of silently wrong output when the result would not be manifold.
pub trait BooleanOps {
    type Error: std::error::Error;

    /// `a ∪ b`.
    fn union(&self, a: &Mesh, b: &Mesh) -> Result<Mesh, Self::Error>;

    /// `a \ b`.
    fn difference(&self, a: &Mesh, b: &Mesh) -> Result<Mesh, Self::Error>;
}

/// Reference backend for tests and demos. **Not** a general boolean library.
///
/// Supported: every connected component of `b` is a closed convex solid that crosses the
/// surface of `a` only within a single planar face and stays clear of that face's outline.
/// Then the affected patch of the face is re-triangulated around the tool's cross-section and
/// the part of the tool on the right side of the plane is stitched in. Everything else is
/// reported as an error. `a` must be indexed (shared vertices); triangle soups do not work.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlanarConvexBoolean;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefBooleanError {
    /// An input mesh has out-of-range indices or a mismatched attribute array.
    InvalidIndexing,
    /// Tool component is not a closed convex solid.
    ToolNotConvex { component: usize },
    /// Tool component does not cross the surface of `a` (fully inside or fully outside).
    NoContact { component: usize },
    /// Tool component crosses triangles of `a` that are not in one common plane.
    NonPlanarContact { component: usize },
    /// Tool component touches or leaves the outline of the planar face.
    ToolLeavesFace { component: usize },
    /// The face patch around the tool is not a simple polygon with holes.
    Topology { component: usize },
    Triangulation {
        component: usize,
        error: TriangulateError,
    },
}

impl std::fmt::Display for RefBooleanError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidIndexing => write!(f, "invalid mesh indexing"),
            Self::ToolNotConvex { component } => {
                write!(f, "tool {component} is not a closed convex solid")
            }
            Self::NoContact { component } => {
                write!(f, "tool {component} does not cross the part surface")
            }
            Self::NonPlanarContact { component } => {
                write!(f, "tool {component} crosses more than one planar face")
            }
            Self::ToolLeavesFace { component } => {
                write!(f, "tool {component} reaches the outline of the face")
            }
            Self::Topology { component } => write!(
                f,
                "face patch around tool {component} is not a simple polygon"
            ),
            Self::Triangulation { component, error } => write!(f, "tool {component}: {error}"),
        }
    }
}

impl std::error::Error for RefBooleanError {}

impl BooleanOps for PlanarConvexBoolean {
    type Error = RefBooleanError;

    fn union(&self, a: &Mesh, b: &Mesh) -> Result<Mesh, RefBooleanError> {
        run(a, b, Op::Union)
    }

    fn difference(&self, a: &Mesh, b: &Mesh) -> Result<Mesh, RefBooleanError> {
        run(a, b, Op::Difference)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Op {
    Union,
    Difference,
}

/// Overlap tolerance for "tool crosses triangle" (mm).
const HIT_EPS: f64 = 1e-9;
/// Distance up to which a vertex counts as lying on the face plane (mm).
const PLANE_EPS: f64 = 1e-7;
/// The tool's cross-section must keep this distance from the patch outline (mm).
const RIM_EPS: f64 = 1e-7;

fn run(a: &Mesh, b: &Mesh, op: Op) -> Result<Mesh, RefBooleanError> {
    if !a.is_valid_indexing() || !b.is_valid_indexing() {
        return Err(RefBooleanError::InvalidIndexing);
    }
    let with_attr = !a.tri_attr.is_empty() || !b.tri_attr.is_empty();
    let mut cur = a.clone();
    if with_attr && cur.tri_attr.is_empty() {
        cur.tri_attr = vec![0; cur.triangles.len()];
    }
    for (component, tool) in components(b).iter().enumerate() {
        cur = apply_one(&cur, tool, op, component, with_attr)?;
    }
    Ok(compact(cur))
}

/// Splits a mesh into its connected components (by shared vertices), in order of first triangle.
fn components(m: &Mesh) -> Vec<Mesh> {
    let mut parent: Vec<u32> = (0..m.positions.len() as u32).collect();
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    for t in &m.triangles {
        let r = find(&mut parent, t[0]);
        for &v in &t[1..] {
            let s = find(&mut parent, v);
            parent[s as usize] = r;
        }
    }
    let mut ids: BTreeMap<u32, usize> = BTreeMap::new();
    let mut tris: Vec<Vec<usize>> = Vec::new();
    for (i, t) in m.triangles.iter().enumerate() {
        let r = find(&mut parent, t[0]);
        let next = tris.len();
        let id = *ids.entry(r).or_insert(next);
        if id == tris.len() {
            tris.push(Vec::new());
        }
        tris[id].push(i);
    }
    tris.iter()
        .map(|list| {
            let mut out = Mesh::default();
            let mut map: HashMap<u32, u32> = HashMap::new();
            for &i in list {
                let t = m.triangles[i].map(|old| {
                    *map.entry(old).or_insert_with(|| {
                        out.positions.push(m.positions[old as usize]);
                        out.positions.len() as u32 - 1
                    })
                });
                out.triangles.push(t);
                if !m.tri_attr.is_empty() {
                    out.tri_attr.push(m.tri_attr[i]);
                }
            }
            out
        })
        .collect()
}

/// Drops unreferenced vertices.
fn compact(m: Mesh) -> Mesh {
    let mut map = vec![u32::MAX; m.positions.len()];
    let mut positions = Vec::new();
    let mut triangles = Vec::with_capacity(m.triangles.len());
    for t in &m.triangles {
        let mut n = [0u32; 3];
        for k in 0..3 {
            let old = t[k] as usize;
            if map[old] == u32::MAX {
                map[old] = positions.len() as u32;
                positions.push(m.positions[old]);
            }
            n[k] = map[old];
        }
        triangles.push(n);
    }
    Mesh {
        positions,
        triangles,
        tri_attr: m.tri_attr,
    }
}

/// Part of a closed mesh on one side of a plane, with the open rim as an ordered vertex loop.
struct Clipped {
    positions: Vec<V3>,
    triangles: Vec<[u32; 3]>,
    attr: Vec<u32>,
    rim: Vec<u32>,
}

/// Keeps the part of `m` with `sign * (n · x - d) > 0`. Returns `None` if the cut is not a single loop.
fn clip_mesh(m: &Mesh, n: V3, d: f64, sign: f64) -> Option<Clipped> {
    let side: Vec<f64> = m
        .positions
        .iter()
        .map(|p| {
            let s = sign * (dot(n, *p) - d);
            if s.abs() <= HIT_EPS {
                0.0
            } else {
                s
            }
        })
        .collect();
    let mut out = Clipped {
        positions: Vec::new(),
        triangles: Vec::new(),
        attr: Vec::new(),
        rim: Vec::new(),
    };
    let mut vmap: Vec<u32> = vec![u32::MAX; m.positions.len()];
    let mut cuts: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for (ti, t) in m.triangles.iter().enumerate() {
        let s = [
            side[t[0] as usize],
            side[t[1] as usize],
            side[t[2] as usize],
        ];
        if !s.iter().any(|&x| x > 0.0) {
            continue;
        }
        let mut poly: Vec<u32> = Vec::with_capacity(4);
        for e in 0..3 {
            let (i, j) = (t[e], t[(e + 1) % 3]);
            let (si, sj) = (s[e], s[(e + 1) % 3]);
            if si >= 0.0 {
                if vmap[i as usize] == u32::MAX {
                    vmap[i as usize] = out.positions.len() as u32;
                    out.positions.push(m.positions[i as usize]);
                }
                poly.push(vmap[i as usize]);
            }
            if si * sj < 0.0 {
                // Interpolate from the lower index so both neighbours get the identical point.
                let (lo, hi, sl, sh) = if i < j {
                    (i, j, si, sj)
                } else {
                    (j, i, sj, si)
                };
                let id = *cuts.entry((lo, hi)).or_insert_with(|| {
                    let (p, q) = (m.positions[lo as usize], m.positions[hi as usize]);
                    let w = sl / (sl - sh);
                    out.positions.push([
                        p[0] + w * (q[0] - p[0]),
                        p[1] + w * (q[1] - p[1]),
                        p[2] + w * (q[2] - p[2]),
                    ]);
                    out.positions.len() as u32 - 1
                });
                poly.push(id);
            }
        }
        for k in 1..poly.len() - 1 {
            out.triangles.push([poly[0], poly[k], poly[k + 1]]);
            out.attr.push(m.attr(ti));
        }
    }
    // Rim: directed edges without a partner, chained into one loop.
    let all: BTreeSet<(u32, u32)> = out
        .triangles
        .iter()
        .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
        .collect();
    let mut next: BTreeMap<u32, u32> = BTreeMap::new();
    for &(a, b) in &all {
        if !all.contains(&(b, a)) && next.insert(a, b).is_some() {
            return None;
        }
    }
    let (&start, _) = next.iter().next()?;
    let mut v = start;
    loop {
        out.rim.push(v);
        v = *next.get(&v)?;
        if v == start {
            break;
        }
        if out.rim.len() > next.len() {
            return None;
        }
    }
    (out.rim.len() == next.len() && out.rim.len() >= 3).then_some(out)
}

/// Boundary loops of a triangle patch as vertex index loops, or the vertex where the
/// boundary pinches (touches itself).
fn patch_loops(
    m: &Mesh,
    patch: &BTreeSet<usize>,
    edge_owner: &HashMap<(u32, u32), usize>,
) -> Result<Vec<Vec<u32>>, Option<u32>> {
    let mut next: BTreeMap<u32, u32> = BTreeMap::new();
    for &t in patch {
        let tri = m.triangles[t];
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            let inner = edge_owner.get(&(b, a)).is_some_and(|o| patch.contains(o));
            if !inner && next.insert(a, b).is_some() {
                return Err(Some(a));
            }
        }
    }
    let mut loops = Vec::new();
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let total = next.len();
    for &start in next.keys() {
        if seen.contains(&start) {
            continue;
        }
        let mut l = Vec::new();
        let mut v = start;
        loop {
            if !seen.insert(v) {
                return Err(None);
            }
            l.push(v);
            v = *next.get(&v).ok_or(None)?;
            if v == start {
                break;
            }
            if l.len() > total {
                return Err(None);
            }
        }
        loops.push(l);
    }
    Ok(loops)
}

fn apply_one(
    a: &Mesh,
    tool: &Mesh,
    op: Op,
    component: usize,
    with_attr: bool,
) -> Result<Mesh, RefBooleanError> {
    let solid = ConvexSolid::from_mesh(tool)
        .map_err(|_: ConvexError| RefBooleanError::ToolNotConvex { component })?;

    // 1. Triangles of `a` crossed by the tool; they must share one plane.
    let hits: Vec<usize> = (0..a.triangles.len())
        .filter(|&t| solid.hits_triangle(a.corners(t), HIT_EPS))
        .collect();
    // The plane comes from the largest hit triangle: slivers have unreliable normals.
    let area2 = |t: usize| {
        let c = a.corners(t);
        norm(cross(sub(c[1], c[0]), sub(c[2], c[0])))
    };
    let mut first = *hits
        .first()
        .ok_or(RefBooleanError::NoContact { component })?;
    for &t in &hits {
        if area2(t) > area2(first) {
            first = t;
        }
    }
    let [p0, p1, p2] = a.corners(first);
    let n = normalize(cross(sub(p1, p0), sub(p2, p0)))
        .ok_or(RefBooleanError::Topology { component })?;
    let d = dot(n, p0);
    let on_plane = |t: usize| {
        let c = a.corners(t);
        c.iter().all(|p| (dot(n, *p) - d).abs() <= PLANE_EPS)
            && dot(cross(sub(c[1], c[0]), sub(c[2], c[0])), n) > 0.0
    };
    if !hits.iter().all(|&t| on_plane(t)) {
        return Err(RefBooleanError::NonPlanarContact { component });
    }

    // 2. Patch to re-triangulate: the hit triangles, one ring of coplanar neighbours, and more
    //    neighbours wherever the patch outline would touch itself.
    let mut edge_owner: HashMap<(u32, u32), usize> = HashMap::new();
    let mut vertex_tris: HashMap<u32, Vec<usize>> = HashMap::new();
    for t in 0..a.triangles.len() {
        if on_plane(t) {
            let tri = a.triangles[t];
            for k in 0..3 {
                edge_owner.insert((tri[k], tri[(k + 1) % 3]), t);
                vertex_tris.entry(tri[k]).or_default().push(t);
            }
        }
    }
    let mut patch: BTreeSet<usize> = hits.iter().copied().collect();
    for &t in &hits {
        let tri = a.triangles[t];
        for k in 0..3 {
            if let Some(&o) = edge_owner.get(&(tri[(k + 1) % 3], tri[k])) {
                patch.insert(o);
            }
        }
    }
    let loops = loop {
        match patch_loops(a, &patch, &edge_owner) {
            Ok(l) => break l,
            Err(Some(pinch)) => {
                let before = patch.len();
                patch.extend(vertex_tris.get(&pinch).into_iter().flatten().copied());
                if patch.len() == before {
                    return Err(RefBooleanError::Topology { component });
                }
            }
            Err(None) => return Err(RefBooleanError::Topology { component }),
        }
    };

    // 3. The tool on the side that survives, with its rim on the plane.
    let (sign, flip) = match op {
        Op::Union => (1.0, false),
        Op::Difference => (-1.0, true),
    };
    let clipped = clip_mesh(tool, n, d, sign).ok_or(RefBooleanError::NoContact { component })?;

    // 4. In the plane: the tool's cross-section must lie strictly inside the patch.
    let frame = Frame::from_normal(p0, n).ok_or(RefBooleanError::Topology { component })?;
    let to2 = |p: V3| frame.to_local(p).0;
    let loops2: Vec<Vec<P2>> = loops
        .iter()
        .map(|l| l.iter().map(|&v| to2(a.positions[v as usize])).collect())
        .collect();
    let mut rim2: Vec<P2> = clipped
        .rim
        .iter()
        .map(|&v| to2(clipped.positions[v as usize]))
        .collect();
    if signed_area(&rim2) < 0.0 {
        rim2.reverse();
    }
    let outer: Vec<usize> = (0..loops2.len())
        .filter(|&i| signed_area(&loops2[i]) > 0.0)
        .collect();
    if outer.len() != 1 {
        return Err(RefBooleanError::Topology { component });
    }
    let holes: Vec<Vec<P2>> = (0..loops2.len())
        .filter(|&i| i != outer[0])
        .map(|i| loops2[i].clone())
        .collect();
    let region = Region2::new(loops2[outer[0]].clone(), holes)
        .map_err(|_| RefBooleanError::Topology { component })?;
    let inside = rim2.iter().all(|&q| region.contains(q))
        && region
            .segments()
            .all(|(s, e)| dist_segment_convex(s, e, &rim2) > RIM_EPS);
    if !inside {
        return Err(RefBooleanError::ToolLeavesFace { component });
    }

    // 5. Triangulate patch minus cross-section. Loop order: outline, patch holes, tool rim.
    let rim_points: Vec<P2> = clipped
        .rim
        .iter()
        .map(|&v| to2(clipped.positions[v as usize]))
        .collect();
    let base = a.positions.len() as u32;
    let mut order: Vec<&[P2]> = vec![&loops2[outer[0]]];
    let mut ids: Vec<u32> = loops[outer[0]].clone();
    for i in (0..loops2.len()).filter(|&i| i != outer[0]) {
        order.push(&loops2[i]);
        ids.extend_from_slice(&loops[i]);
    }
    order.push(&rim_points);
    ids.extend(clipped.rim.iter().map(|&v| base + v));
    let cap =
        triangulate(&order).map_err(|error| RefBooleanError::Triangulation { component, error })?;

    // 6. Assemble: untouched triangles, new cap, tool surface.
    let patch_attr = a.attr(*patch.iter().next().unwrap_or(&first));
    let mut out = Mesh {
        positions: a.positions.clone(),
        triangles: Vec::new(),
        tri_attr: Vec::new(),
    };
    out.positions.extend_from_slice(&clipped.positions);
    for (t, tri) in a.triangles.iter().enumerate() {
        if !patch.contains(&t) {
            out.triangles.push(*tri);
            if with_attr {
                out.tri_attr.push(a.attr(t));
            }
        }
    }
    for t in &cap {
        out.triangles.push([ids[t[0]], ids[t[1]], ids[t[2]]]);
        if with_attr {
            out.tri_attr.push(patch_attr);
        }
    }
    for (i, t) in clipped.triangles.iter().enumerate() {
        let (x, y, z) = (base + t[0], base + t[1], base + t[2]);
        out.triangles.push(if flip { [x, z, y] } else { [x, y, z] });
        if with_attr {
            out.tri_attr.push(clipped.attr[i]);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::check::is_watertight;
    use crate::shape::chamfered_prism;
    use crate::solid::extrude_region;

    fn block() -> Mesh {
        let r = Region2::new(vec![[0., 0.], [20., 0.], [20., 20.], [0., 20.]], vec![]).unwrap();
        extrude_region(&r, &Frame::xy(0.0), -10.0, 0.0, 2).unwrap()
    }

    fn tool(x: f64, y: f64, z0: f64, z1: f64) -> Mesh {
        let p: Vec<P2> = vec![
            [x - 2., y - 2.],
            [x + 2., y - 2.],
            [x + 2., y + 2.],
            [x - 2., y + 2.],
        ];
        chamfered_prism(&p, z0, z1, 0.0, 0.0).unwrap()
    }

    fn merge(a: &Mesh, b: &Mesh) -> Mesh {
        let mut m = a.clone();
        let base = m.positions.len() as u32;
        m.positions.extend_from_slice(&b.positions);
        m.triangles.extend(
            b.triangles
                .iter()
                .map(|t| [t[0] + base, t[1] + base, t[2] + base]),
        );
        m
    }

    #[test]
    fn union_and_difference_volumes() {
        let a = block();
        let ops = PlanarConvexBoolean;
        let u = ops.union(&a, &tool(10., 10., -0.05, 5.0)).unwrap();
        assert!(is_watertight(&u));
        assert!((u.signed_volume() - (4000.0 + 80.0)).abs() < 1e-9);
        let d = ops.difference(&a, &tool(10., 10., -5.0, 0.05)).unwrap();
        assert!(is_watertight(&d));
        assert!((d.signed_volume() - (4000.0 - 80.0)).abs() < 1e-9);
        // Two tools in one mesh, second call on an already modified face.
        let two = merge(&tool(5., 5., -3.0, 0.05), &tool(15., 15., -3.0, 0.05));
        let d2 = ops.difference(&d, &two).unwrap();
        assert!(is_watertight(&d2));
        assert!((d2.signed_volume() - (4000.0 - 80.0 - 96.0)).abs() < 1e-9);
    }

    #[test]
    fn attributes_follow_their_source() {
        let mut a = block();
        a.tri_attr = vec![3; a.triangles.len()];
        let mut t = tool(10., 10., -5.0, 0.05);
        t.tri_attr = vec![9; t.triangles.len()];
        let d = PlanarConvexBoolean.difference(&a, &t).unwrap();
        assert_eq!(d.tri_attr.len(), d.triangles.len());
        assert_eq!(d.tri_attr.iter().filter(|&&x| x == 9).count(), 14);
        assert!(d.tri_attr.iter().all(|&x| x == 3 || x == 9));
    }

    #[test]
    fn unsupported_cases_are_errors() {
        let a = block();
        let ops = PlanarConvexBoolean;
        assert_eq!(
            ops.difference(&a, &tool(10., 10., -5.0, -1.0)),
            Err(RefBooleanError::NoContact { component: 0 })
        );
        // Pokes through the side wall as well.
        assert_eq!(
            ops.difference(&a, &tool(19., 10., -5.0, 0.05)),
            Err(RefBooleanError::NonPlanarContact { component: 0 })
        );
        // Through hole: crosses top and bottom.
        assert_eq!(
            ops.difference(&a, &tool(10., 10., -11.0, 0.05)),
            Err(RefBooleanError::NonPlanarContact { component: 0 })
        );
        let l: Vec<P2> = vec![
            [8., 8.],
            [12., 8.],
            [12., 9.],
            [9., 9.],
            [9., 12.],
            [8., 12.],
        ];
        let r = Region2::new(l, vec![]).unwrap();
        let concave = extrude_region(&r, &Frame::xy(0.0), -3.0, 0.05, 1).unwrap();
        assert_eq!(
            ops.difference(&a, &concave),
            Err(RefBooleanError::ToolNotConvex { component: 0 })
        );
    }
}
