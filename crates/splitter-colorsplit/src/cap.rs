//! Cut faces: surfaces that span border loops.
//!
//! All faces are built for the *region side*: for every border half-edge `a -> b` of the
//! region the face contains the half-edge `b -> a`, so region plus face is closed. The other
//! side uses the same triangles reversed.

use std::collections::{HashMap, HashSet};

use splitter_mesh::math::{add, cross, dist, dot, length, normalize, scale, sub, Vec3};

/// Shape figures of one closed loop.
#[derive(Debug, Clone)]
pub(crate) struct LoopGeom {
    pub centroid: Vec3,
    /// Unit normal by Newell's method (zero if the loop spans no area). For a border loop of
    /// a region it points to the side the region bulges to.
    pub normal: Vec3,
    /// Area spanned in the direction of `normal`.
    pub area: f64,
    /// Largest distance of a loop vertex from the plane through `centroid`.
    pub deviation: f64,
    /// Diagonal of the bounding box.
    pub diameter: f64,
    pub length: f64,
    pub lo: Vec3,
    pub hi: Vec3,
}

pub(crate) fn loop_geom(pos: &[Vec3], verts: &[u32]) -> LoopGeom {
    let n = verts.len().max(1) as f64;
    let mut c = [0.0; 3];
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &v in verts {
        let p = pos[v as usize];
        c = add(c, p);
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    c = scale(c, 1.0 / n);
    let mut nv = [0.0; 3];
    let mut len = 0.0;
    for i in 0..verts.len() {
        let p = pos[verts[i] as usize];
        let q = pos[verts[(i + 1) % verts.len()] as usize];
        nv = add(nv, cross(sub(p, c), sub(q, c)));
        len += dist(p, q);
    }
    let area = 0.5 * length(nv);
    let normal = normalize(nv);
    let deviation = verts
        .iter()
        .map(|&v| dot(sub(pos[v as usize], c), normal).abs())
        .fold(0.0, f64::max);
    LoopGeom {
        centroid: c,
        normal,
        area,
        deviation,
        diameter: if verts.is_empty() { 0.0 } else { dist(lo, hi) },
        length: len,
        lo,
        hi,
    }
}

/// Orthonormal frame of a plane; `u x v = n`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frame {
    pub o: Vec3,
    pub u: Vec3,
    pub v: Vec3,
    pub n: Vec3,
}

impl Frame {
    pub fn new(o: Vec3, n: Vec3) -> Self {
        let k = (0..3)
            .min_by(|&a, &b| n[a].abs().total_cmp(&n[b].abs()))
            .unwrap_or(0);
        let mut axis = [0.0; 3];
        axis[k] = 1.0;
        let u = normalize(cross(axis, n));
        let v = cross(n, u);
        Self { o, u, v, n }
    }
    pub fn to2(&self, p: Vec3) -> [f64; 2] {
        let d = sub(p, self.o);
        [dot(d, self.u), dot(d, self.v)]
    }
    pub fn to3(&self, p: [f64; 2]) -> Vec3 {
        add(self.o, add(scale(self.u, p[0]), scale(self.v, p[1])))
    }
    pub fn height(&self, p: Vec3) -> f64 {
        dot(sub(p, self.o), self.n)
    }
}

fn area2(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    0.5 * ((b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]))
}

pub(crate) fn polygon_area2(p: &[[f64; 2]]) -> f64 {
    let mut s = 0.0;
    for i in 0..p.len() {
        let (a, b) = (p[i], p[(i + 1) % p.len()]);
        s += a[0] * b[1] - b[0] * a[1];
    }
    0.5 * s
}

pub(crate) fn point_in_polygon(p: [f64; 2], poly: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let mut j = poly.len().wrapping_sub(1);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn dist_point_segment2(p: [f64; 2], a: [f64; 2], b: [f64; 2]) -> f64 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dy * dy;
    let t = if l2 > 0.0 {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let (x, y) = (a[0] + t * dx - p[0], a[1] + t * dy - p[1]);
    (x * x + y * y).sqrt()
}

/// A point inside the polygon far from its outline (best of the given candidates) and its
/// distance to the outline. `None` if no candidate lies inside.
pub(crate) fn inner_point(
    rings: &[Vec<[f64; 2]>],
    candidates: &[[f64; 2]],
) -> Option<([f64; 2], f64)> {
    let edges: usize = rings.iter().map(Vec::len).sum();
    // Keep the work bounded for very long outlines.
    let step = ((candidates.len() * edges) / 20_000_000 + 1).max(1);
    let mut best: Option<([f64; 2], f64)> = None;
    for c in candidates.iter().step_by(step) {
        let inside =
            point_in_polygon(*c, &rings[0]) && rings[1..].iter().all(|h| !point_in_polygon(*c, h));
        if !inside {
            continue;
        }
        let mut d = f64::INFINITY;
        for ring in rings {
            for i in 0..ring.len() {
                d = d.min(dist_point_segment2(*c, ring[i], ring[(i + 1) % ring.len()]));
                if best.is_some_and(|b| d <= b.1) {
                    break;
                }
            }
        }
        if best.is_none_or(|b| d > b.1) {
            best = Some((*c, d));
        }
    }
    best
}

/// Result of [`planar_cap`].
pub(crate) struct PlanarCap {
    pub tris: Vec<[u32; 3]>,
    /// Zero-area triangles that had to be added for vertices the ear clipping dropped.
    pub filled: usize,
}

/// Triangulates the polygon `rings[0]` with the holes `rings[1..]` in the plane of `frame`,
/// using only the ring vertices.
///
/// `rings[..rings.len() - free_rings]` are border loops in region direction: the result
/// contains each of their edges reversed, exactly once. The last `free_rings` rings are holes
/// whose edges stay open, all in one direction (the caller attaches walls there).
///
/// Returns `None` unless the result is a clean triangulation: every other edge is shared by
/// exactly two triangles in opposite directions, and the triangles neither overlap nor leave
/// gaps in the plane (the loop may be a self-crossing curve when projected).
pub(crate) fn planar_cap(
    pos: &[Vec3],
    frame: &Frame,
    rings: &[&[u32]],
    free_rings: usize,
) -> Option<PlanarCap> {
    if rings.is_empty() || rings.iter().any(|r| r.len() < 3) {
        return None;
    }
    let mut ids: Vec<u32> = Vec::new();
    let mut p2: Vec<[f64; 2]> = Vec::new();
    let mut holes: Vec<u32> = Vec::new();
    let mut ring_p2: Vec<Vec<[f64; 2]>> = Vec::new();
    for (i, ring) in rings.iter().enumerate() {
        if i > 0 {
            holes.push(ids.len() as u32);
        }
        let pts: Vec<[f64; 2]> = ring.iter().map(|&v| frame.to2(pos[v as usize])).collect();
        ids.extend_from_slice(ring);
        p2.extend_from_slice(&pts);
        ring_p2.push(pts);
    }
    let outer_area = polygon_area2(&ring_p2[0]).abs();
    let hole_area: f64 = ring_p2[1..].iter().map(|r| polygon_area2(r).abs()).sum();
    let expect = outer_area - hole_area;
    if expect.is_nan() || expect <= 0.0 || !expect.is_finite() {
        return None;
    }
    let at: HashMap<u32, [f64; 2]> = ids.iter().copied().zip(p2.iter().copied()).collect();
    if at.len() != ids.len() {
        return None; // a vertex occurs twice
    }
    let mut idx: Vec<u32> = Vec::new();
    earcut::Earcut::new().earcut(p2.iter().copied(), &holes, &mut idx);
    if idx.is_empty() {
        return None;
    }
    let mut tris: Vec<[u32; 3]> = idx
        .as_chunks::<3>()
        .0
        .iter()
        .map(|c| c.map(|i| ids[i as usize]))
        .collect();
    let tri_area = |t: &[u32; 3]| area2(at[&t[0]], at[&t[1]], at[&t[2]]);
    // The frame normal is the loop normal, so the outline runs counter-clockwise; the face has
    // to run clockwise to contain the outline reversed.
    if tris.iter().map(tri_area).sum::<f64>() > 0.0 {
        for t in &mut tris {
            t.swap(1, 2);
        }
    }
    let n_required = rings.len() - free_rings;
    let mut required: HashSet<(u32, u32)> = HashSet::new();
    for ring in &rings[..n_required] {
        for i in 0..ring.len() {
            required.insert((ring[(i + 1) % ring.len()], ring[i]));
        }
    }
    let free: HashSet<u32> = rings[n_required..]
        .iter()
        .flat_map(|r| r.iter().copied())
        .collect();

    let mut dir: HashSet<(u32, u32)> = HashSet::with_capacity(tris.len() * 3);
    for t in &tris {
        if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
            return None;
        }
        for k in 0..3 {
            if !dir.insert((t[k], t[(k + 1) % 3])) {
                return None;
            }
        }
    }
    let demands = |dir: &HashSet<(u32, u32)>| -> Option<Vec<(u32, u32)>> {
        let mut out = Vec::new();
        for &(x, y) in dir {
            if required.contains(&(x, y)) {
                if dir.contains(&(y, x)) {
                    return None;
                }
            } else if !dir.contains(&(y, x)) && !(free.contains(&x) && free.contains(&y)) {
                out.push((y, x));
            }
        }
        for r in &required {
            if !dir.contains(r) {
                out.push(*r);
            }
        }
        out.sort_unstable();
        Some(out)
    };
    // The ear clipping drops vertices that lie exactly on a line with their neighbours. That
    // leaves slits of zero area; close each with a fan of zero-area triangles.
    let open = demands(&dir)?;
    let mut filled = 0;
    if !open.is_empty() {
        let mut next: HashMap<u32, u32> = HashMap::with_capacity(open.len());
        for &(a, b) in &open {
            if next.insert(a, b).is_some() {
                return None;
            }
        }
        let scale2 = outer_area.max(f64::MIN_POSITIVE);
        let mut seen: HashSet<u32> = HashSet::new();
        for &(start, _) in &open {
            if seen.contains(&start) {
                continue;
            }
            let mut cycle = vec![start];
            seen.insert(start);
            let mut cur = *next.get(&start)?;
            while cur != start {
                if !seen.insert(cur) || cycle.len() > open.len() {
                    return None;
                }
                cycle.push(cur);
                cur = *next.get(&cur)?;
            }
            if cycle.len() < 3 {
                return None;
            }
            for i in 1..cycle.len() - 1 {
                let t = [cycle[0], cycle[i], cycle[i + 1]];
                if tri_area(&t).abs() > 1e-12 * scale2 {
                    return None;
                }
                for k in 0..3 {
                    if !dir.insert((t[k], t[(k + 1) % 3])) {
                        return None;
                    }
                }
                tris.push(t);
                filled += 1;
            }
        }
        if !demands(&dir)?.is_empty() {
            return None;
        }
    }
    // Open edges of the free rings must run one way round.
    for ring in &rings[n_required..] {
        let fwd = (0..ring.len())
            .filter(|&i| dir.contains(&(ring[i], ring[(i + 1) % ring.len()])))
            .count();
        let back = (0..ring.len())
            .filter(|&i| dir.contains(&(ring[(i + 1) % ring.len()], ring[i])))
            .count();
        if !((fwd == ring.len() && back == 0) || (back == ring.len() && fwd == 0)) {
            return None;
        }
    }
    let covered: f64 = tris.iter().map(|t| tri_area(t).abs()).sum();
    if (covered - expect).abs() > 1e-9 * outer_area {
        return None;
    }
    Some(PlanarCap { tris, filled })
}

/// Fan around a new vertex at the mean of the loop. Always a valid disc topologically.
pub(crate) fn fan_cap(pos: &mut Vec<Vec3>, ring: &[u32]) -> Vec<[u32; 3]> {
    let mut c = [0.0; 3];
    for &v in ring {
        c = add(c, pos[v as usize]);
    }
    let centre = pos.len() as u32;
    pos.push(scale(c, 1.0 / ring.len().max(1) as f64));
    (0..ring.len())
        .map(|i| [centre, ring[(i + 1) % ring.len()], ring[i]])
        .collect()
}

/// `true` if a fan around the loop's mean overlaps itself when projected on the loop plane.
pub(crate) fn fan_folds(pos: &[Vec3], ring: &[u32], geom: &LoopGeom) -> bool {
    if geom.area <= 0.0 {
        return true;
    }
    let frame = Frame::new(geom.centroid, geom.normal);
    let p: Vec<[f64; 2]> = ring.iter().map(|&v| frame.to2(pos[v as usize])).collect();
    let covered: f64 = (0..p.len())
        .map(|i| area2([0.0, 0.0], p[i], p[(i + 1) % p.len()]).abs())
        .sum();
    covered > polygon_area2(&p).abs() * (1.0 + 1e-6)
}

/// Sinks a face in: every vertex of `flat` gets a copy moved by `offset`; the result is the
/// walls along the rings plus the face on the copies.
pub(crate) fn sunk_cap(
    pos: &mut Vec<Vec3>,
    flat: &[[u32; 3]],
    rings: &[&[u32]],
    offset: Vec3,
) -> Vec<[u32; 3]> {
    let mut copy: HashMap<u32, u32> = HashMap::new();
    let mut copy_of = |pos: &mut Vec<Vec3>, v: u32| -> u32 {
        *copy.entry(v).or_insert_with(|| {
            pos.push(add(pos[v as usize], offset));
            (pos.len() - 1) as u32
        })
    };
    let mut out = Vec::with_capacity(flat.len() + 2 * rings.iter().map(|r| r.len()).sum::<usize>());
    for ring in rings {
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (a2, b2) = (copy_of(pos, a), copy_of(pos, b));
            out.push([b, a, a2]);
            out.push([b, a2, b2]);
        }
    }
    for t in flat {
        out.push([copy_of(pos, t[0]), copy_of(pos, t[1]), copy_of(pos, t[2])]);
    }
    out
}

/// Adds a prism on the open ring `key` of `ring_face` (see `free_rings` of [`planar_cap`]):
/// walls from `key` to a copy moved by `offset`, and a lid on the copy.
pub(crate) fn add_key(
    pos: &mut Vec<Vec3>,
    ring_face: &mut Vec<[u32; 3]>,
    key: &[u32],
    offset: Vec3,
) {
    let n = key.len();
    let forward = ring_face
        .iter()
        .any(|t| (0..3).any(|k| t[k] == key[0] && t[(k + 1) % 3] == key[1]));
    let first = pos.len() as u32;
    for &v in key {
        pos.push(add(pos[v as usize], offset));
    }
    for i in 0..n {
        let j = (i + 1) % n;
        // The face holds x -> y on the key; the wall needs y -> x.
        let (x, y, x2, y2) = if forward {
            (key[i], key[j], first + i as u32, first + j as u32)
        } else {
            (key[j], key[i], first + j as u32, first + i as u32)
        };
        ring_face.push([y, x, x2]);
        ring_face.push([y, x2, y2]);
    }
    for i in 1..n - 1 {
        let (a, b, c) = (first, first + i as u32, first + i as u32 + 1);
        // Walls hold x2 -> y2; the lid needs y2 -> x2.
        ring_face.push(if forward { [a, c, b] } else { [a, b, c] });
    }
}

/// Which loops are capped together: an outline with the loops that are holes in it.
#[derive(Debug, Clone)]
pub(crate) struct CapGroup {
    pub outer: usize,
    pub holes: Vec<usize>,
}

/// Groups loops that lie in a common plane, one inside the other with opposite sense, into
/// outline plus holes. Everything else stays alone.
pub(crate) fn group_loops(pos: &[Vec3], loops: &[Vec<u32>], geoms: &[LoopGeom]) -> Vec<CapGroup> {
    let n = loops.len();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| geoms[b].area.total_cmp(&geoms[a].area).then(a.cmp(&b)));
    let mut parent: Vec<Option<usize>> = vec![None; n];
    if n > 1 {
        let mut poly_cache: HashMap<usize, Vec<[f64; 2]>> = HashMap::new();
        for (oi, &j) in order.iter().enumerate() {
            let gj = &geoms[j];
            if gj.area <= 0.0 {
                continue;
            }
            // Candidates are larger loops; the smallest that contains `j` is its parent.
            for &i in order[..oi].iter().rev() {
                let gi = &geoms[i];
                if gi.area <= 0.0 || dot(gi.normal, gj.normal).abs() < 0.966 {
                    continue;
                }
                let tol = gi.deviation + gj.deviation + 0.02 * gi.diameter;
                if dot(sub(gj.centroid, gi.centroid), gi.normal).abs() > tol {
                    continue;
                }
                if (0..3).any(|k| gj.lo[k] < gi.lo[k] - tol || gj.hi[k] > gi.hi[k] + tol) {
                    continue;
                }
                let frame = Frame::new(gi.centroid, gi.normal);
                let poly = poly_cache.entry(i).or_insert_with(|| {
                    loops[i]
                        .iter()
                        .map(|&v| frame.to2(pos[v as usize]))
                        .collect()
                });
                if loops[j]
                    .iter()
                    .all(|&v| point_in_polygon(frame.to2(pos[v as usize]), poly))
                {
                    parent[j] = Some(i);
                    break;
                }
            }
        }
    }
    let mut is_hole = vec![false; n];
    let mut holes_of: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &j in &order {
        if let Some(p) = parent[j] {
            if !is_hole[p] && dot(geoms[p].normal, geoms[j].normal) < 0.0 {
                is_hole[j] = true;
                holes_of[p].push(j);
            }
        }
    }
    (0..n)
        .filter(|&i| !is_hole[i])
        .map(|i| {
            let mut holes = holes_of[i].clone();
            holes.sort_unstable();
            CapGroup { outer: i, holes }
        })
        .collect()
}

/// Splits a closed walk that visits a vertex more than once into simple loops.
pub(crate) fn simple_loops(walk: &[u32]) -> Vec<Vec<u32>> {
    let mut out = Vec::new();
    let mut stack: Vec<u32> = Vec::with_capacity(walk.len());
    let mut at: HashMap<u32, usize> = HashMap::with_capacity(walk.len());
    for &v in walk {
        if let Some(&i) = at.get(&v) {
            let cycle: Vec<u32> = stack.drain(i..).collect();
            for c in &cycle {
                at.remove(c);
            }
            out.push(cycle);
        }
        at.insert(v, stack.len());
        stack.push(v);
    }
    if !stack.is_empty() {
        out.push(stack);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Vec<Vec3> {
        vec![
            [0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [0.0, 2.0, 0.0],
        ]
    }

    #[test]
    fn newell_normal_and_area() {
        let pos = square();
        let g = loop_geom(&pos, &[0, 1, 2, 3]);
        assert!((g.area - 4.0).abs() < 1e-12);
        assert!((g.normal[2] - 1.0).abs() < 1e-12);
        assert!(g.deviation < 1e-12);
        assert!((g.length - 8.0).abs() < 1e-12);
    }

    #[test]
    fn planar_cap_contains_outline_reversed() {
        let pos = square();
        let g = loop_geom(&pos, &[0, 1, 2, 3]);
        let frame = Frame::new(g.centroid, g.normal);
        let cap = planar_cap(&pos, &frame, &[&[0, 1, 2, 3]], 0).unwrap();
        assert_eq!(cap.tris.len(), 2);
        let has = |a: u32, b: u32| {
            cap.tris
                .iter()
                .any(|t| (0..3).any(|k| t[k] == a && t[(k + 1) % 3] == b))
        };
        assert!(has(1, 0) && has(2, 1) && has(3, 2) && has(0, 3));
    }

    #[test]
    fn collinear_vertices_are_kept() {
        // Square with extra vertices on every side and a notch-free outline.
        let mut pos = Vec::new();
        for i in 0..4 {
            pos.push([i as f64, 0.0, 0.0]);
        }
        for i in 0..4 {
            pos.push([4.0, i as f64, 0.0]);
        }
        for i in 0..4 {
            pos.push([4.0 - i as f64, 4.0, 0.0]);
        }
        for i in 0..4 {
            pos.push([0.0, 4.0 - i as f64, 0.0]);
        }
        let ring: Vec<u32> = (0..16).collect();
        let g = loop_geom(&pos, &ring);
        let frame = Frame::new(g.centroid, g.normal);
        let cap = planar_cap(&pos, &frame, &[&ring], 0).unwrap();
        assert_eq!(cap.tris.len(), 14);
    }

    #[test]
    fn hole_and_key() {
        let mut pos = square();
        pos.extend([
            [0.5, 0.5, 0.0],
            [0.5, 1.5, 0.0],
            [1.5, 1.5, 0.0],
            [1.5, 0.5, 0.0],
        ]);
        let g = loop_geom(&pos, &[0, 1, 2, 3]);
        let frame = Frame::new(g.centroid, g.normal);
        let mut cap = planar_cap(&pos, &frame, &[&[0, 1, 2, 3], &[4, 5, 6, 7]], 1)
            .unwrap()
            .tris;
        assert_eq!(cap.len(), 8);
        add_key(&mut pos, &mut cap, &[4, 5, 6, 7], [0.0, 0.0, -1.0]);
        assert_eq!(cap.len(), 8 + 8 + 2);
        // Every edge except the outline is now paired.
        let mut dir = HashSet::new();
        for t in &cap {
            for k in 0..3 {
                assert!(dir.insert((t[k], t[(k + 1) % 3])));
            }
        }
        let open = dir.iter().filter(|&&(a, b)| !dir.contains(&(b, a))).count();
        assert_eq!(open, 4);
    }

    #[test]
    fn crossing_outline_is_refused() {
        let pos = vec![
            [0.0, 0.0, 0.0],
            [2.0, 2.0, 0.0],
            [2.0, 0.0, 0.0],
            [0.0, 2.0, 0.1],
        ];
        let frame = Frame::new([1.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
        assert!(planar_cap(&pos, &frame, &[&[0, 1, 2, 3]], 0).is_none());
    }

    #[test]
    fn walk_with_repeated_vertex_splits() {
        let loops = simple_loops(&[0, 1, 2, 0, 3, 4]);
        assert_eq!(loops, vec![vec![0, 1, 2], vec![0, 3, 4]]);
    }

    #[test]
    fn nested_loops_group_as_hole() {
        let mut pos = square();
        pos.extend([
            [0.5, 0.5, 0.0],
            [0.5, 1.5, 0.0],
            [1.5, 1.5, 0.0],
            [1.5, 0.5, 0.0],
        ]);
        let loops = vec![vec![0, 1, 2, 3], vec![4, 5, 6, 7]];
        let geoms: Vec<_> = loops.iter().map(|l| loop_geom(&pos, l)).collect();
        let groups = group_loops(&pos, &loops, &geoms);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].holes, vec![1]);
    }
}
