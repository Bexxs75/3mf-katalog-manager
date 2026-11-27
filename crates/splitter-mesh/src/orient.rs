//! Consistent, outward orientation of triangle meshes and point containment (winding number).
//!
//! Algorithm: triangles are grouped into *patches* (connected through manifold edges). Inside a
//! patch, orientation is propagated breadth-first from its lowest-index triangle. A patch is then
//! flipped as a whole if its signed volume is negative. Finally, closed patches nested inside an
//! odd number of other closed patches (inner walls of hollow bodies) are turned inward.

use std::collections::VecDeque;

use crate::math::{add, cross, dot, length, scale, sub, Vec3};
use crate::topology::{Topology, NONE};
use crate::Mesh;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct OrientResult {
    /// Triangles whose winding was reversed.
    pub flipped: usize,
    /// Manifold edges where propagation met a contradiction (non-orientable surface, e.g. a
    /// Moebius strip, or two shells glued inconsistently).
    pub conflicts: usize,
    /// Number of manifold-connected patches.
    pub patches: usize,
    /// Closed patches that were classified as inner walls (oriented inward).
    pub inner_shells: usize,
}

/// Plan which triangles must be flipped for a consistent outward orientation.
/// Returns one flag per triangle (`true` = reverse it).
pub fn plan_orientation(mesh: &Mesh, topo: &Topology) -> (Vec<bool>, OrientResult) {
    let nt = mesh.triangles.len();
    let mut flip = vec![false; nt];
    let mut patch = vec![NONE; nt];
    let mut res = OrientResult::default();
    let mut patch_tris: Vec<Vec<u32>> = Vec::new();
    let mut queue = VecDeque::new();
    for seed in 0..nt as u32 {
        if patch[seed as usize] != NONE || topo.half_edge_edge(3 * seed) == NONE {
            continue;
        }
        let pid = patch_tris.len() as u32;
        let mut members = vec![seed];
        patch[seed as usize] = pid;
        queue.push_back(seed);
        while let Some(t) = queue.pop_front() {
            for k in 0..3 {
                let h = 3 * t + k;
                let Some(g) = topo.twin(h) else { continue };
                let n = g / 3;
                if n == t {
                    continue;
                }
                let same_dir = topo.half_edge_vertices(h) == topo.half_edge_vertices(g);
                let want = flip[t as usize] ^ same_dir;
                if patch[n as usize] == NONE {
                    patch[n as usize] = pid;
                    flip[n as usize] = want;
                    members.push(n);
                    queue.push_back(n);
                } else if flip[n as usize] != want && t < n {
                    res.conflicts += 1;
                }
            }
        }
        patch_tris.push(members);
    }
    res.patches = patch_tris.len();

    // Orient each patch so that its signed volume (about its own centroid) is positive.
    let corners = |t: u32, flip: &[bool]| -> [Vec3; 3] {
        let [a, b, c] = mesh.corners(t as usize);
        if flip[t as usize] {
            [a, c, b]
        } else {
            [a, b, c]
        }
    };
    let mut closed = vec![false; patch_tris.len()];
    for (pid, members) in patch_tris.iter().enumerate() {
        let reference = patch_reference(mesh, members);
        let mut vol = 0.0;
        for &t in members {
            let [a, b, c] = corners(t, &flip);
            vol += dot(
                sub(a, reference),
                cross(sub(b, reference), sub(c, reference)),
            );
        }
        if vol < 0.0 {
            for &t in members {
                flip[t as usize] = !flip[t as usize];
            }
        }
        closed[pid] = members
            .iter()
            .all(|&t| (0..3).all(|k| topo.twin(3 * t + k).is_some()));
    }

    // Nesting of closed patches: inner walls get inward orientation.
    let closed_ids: Vec<usize> = (0..patch_tris.len()).filter(|&p| closed[p]).collect();
    if closed_ids.len() > 1 {
        let boxes: Vec<([f64; 3], [f64; 3])> = closed_ids
            .iter()
            .map(|&p| tri_bbox(mesh, &patch_tris[p]))
            .collect();
        let mut to_flip = Vec::new();
        for (i, &p) in closed_ids.iter().enumerate() {
            let [a, b, c] = mesh.corners(patch_tris[p][0] as usize);
            let sample = scale(add(add(a, b), c), 1.0 / 3.0);
            let mut depth = 0;
            for (j, &q) in closed_ids.iter().enumerate() {
                if i == j || !inside_box(sample, &boxes[j]) {
                    continue;
                }
                let w = winding_of(sample, patch_tris[q].iter().map(|&t| corners(t, &flip)));
                if w > 0.5 {
                    depth += 1;
                }
            }
            if depth % 2 == 1 {
                to_flip.push(p);
            }
        }
        res.inner_shells = to_flip.len();
        for p in to_flip {
            for &t in &patch_tris[p] {
                flip[t as usize] = !flip[t as usize];
            }
        }
    }
    res.flipped = flip.iter().filter(|&&f| f).count();
    (flip, res)
}

/// Makes the orientation consistent and outward (inner walls of hollow bodies inward).
pub fn orient_outward(mesh: &mut Mesh) -> OrientResult {
    let topo = Topology::build(mesh);
    let (flip, res) = plan_orientation(mesh, &topo);
    for (t, f) in mesh.triangles.iter_mut().zip(flip) {
        if f {
            t.swap(1, 2);
        }
    }
    res
}

fn patch_reference(mesh: &Mesh, members: &[u32]) -> Vec3 {
    let (lo, hi) = tri_bbox(mesh, members);
    scale(add(lo, hi), 0.5)
}

fn tri_bbox(mesh: &Mesh, tris: &[u32]) -> ([f64; 3], [f64; 3]) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for &t in tris {
        for p in mesh.corners(t as usize) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    (lo, hi)
}

fn inside_box(p: Vec3, b: &([f64; 3], [f64; 3])) -> bool {
    (0..3).all(|k| p[k] >= b.0[k] && p[k] <= b.1[k])
}

/// Solid angle of triangle `abc` seen from `p` (Van Oosterom & Strackee), signed.
fn solid_angle(p: Vec3, a: Vec3, b: Vec3, c: Vec3) -> f64 {
    let (a, b, c) = (sub(a, p), sub(b, p), sub(c, p));
    let (la, lb, lc) = (length(a), length(b), length(c));
    let num = dot(a, cross(b, c));
    let den = la * lb * lc + dot(a, b) * lc + dot(a, c) * lb + dot(b, c) * la;
    2.0 * num.atan2(den)
}

fn winding_of(p: Vec3, tris: impl Iterator<Item = [Vec3; 3]>) -> f64 {
    let mut s = 0.0;
    for [a, b, c] in tris {
        s += solid_angle(p, a, b, c);
    }
    s / (4.0 * std::f64::consts::PI)
}

/// Generalised winding number of `p` with respect to the mesh: ~1 inside an outward closed
/// mesh, ~0 outside, fractional for open meshes. O(triangles).
pub fn winding_number(mesh: &Mesh, p: Vec3) -> f64 {
    let n = mesh.positions.len() as u32;
    winding_of(
        p,
        mesh.triangles
            .iter()
            .filter(|t| t.iter().all(|&i| i < n))
            .map(|t| {
                [
                    mesh.positions[t[0] as usize],
                    mesh.positions[t[1] as usize],
                    mesh.positions[t[2] as usize],
                ]
            }),
    )
}

/// `true` if `p` lies inside the (closed, outward) mesh (winding number > 0.5).
pub fn contains_point(mesh: &Mesh, p: Vec3) -> bool {
    winding_number(mesh, p) > 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::unit_cube;

    #[test]
    fn repairs_flipped_faces() {
        let mut m = unit_cube();
        m.triangles[0].swap(1, 2);
        m.triangles[7].swap(0, 1);
        let r = orient_outward(&mut m);
        assert_eq!(r.flipped, 2);
        assert_eq!(r.conflicts, 0);
        let c = unit_cube();
        assert_eq!(m.triangles[0], c.triangles[0]);
        assert_eq!(m.triangles[7], [6, 5, 1]); // cyclic rotation of the original [1, 6, 5]
        assert!((m.signed_volume() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn inverted_cube_and_hollow() {
        let mut m = unit_cube();
        m.flip_orientation();
        assert!(m.signed_volume() < 0.0);
        let r = orient_outward(&mut m);
        assert_eq!(r.flipped, 12);
        assert!((m.signed_volume() - 1.0).abs() < 1e-12);

        // hollow: outer cube size 3, inner cube size 1 inside, both outward -> inner must flip
        let mut outer = unit_cube();
        outer.transform(&crate::math::Mat4::uniform_scaling(3.0));
        let mut inner = unit_cube();
        inner.transform(&crate::math::Mat4::translation([1.0, 1.0, 1.0]));
        let mut h = crate::merge(&[outer, inner]);
        let r = orient_outward(&mut h);
        assert_eq!(r.inner_shells, 1);
        assert!((h.signed_volume() - 26.0).abs() < 1e-9);
        assert!(contains_point(&h, [0.5, 0.5, 0.5]));
        assert!(!contains_point(&h, [1.5, 1.5, 1.5]));
    }
}
