//! Adjacency inside a subset of triangles and the border loops of that subset.
//!
//! Local half-edge `h = 3 * i + k` runs from `tris[i][k]` to `tris[i][(k + 1) % 3]`.

use crate::islands::UnionFind;
use crate::NONE;

pub(crate) struct LocalAdj {
    /// Twin half-edge per half-edge, [`NONE`] on the border of the subset.
    pub twin: Vec<u32>,
    /// Edges that are not a clean pair of opposite half-edges (three or more half-edges, or
    /// two in the same direction). Their half-edges are treated as border.
    pub defects: usize,
}

pub(crate) fn next(h: u32) -> u32 {
    h - h % 3 + (h % 3 + 1) % 3
}

pub(crate) fn ends(tris: &[[u32; 3]], h: u32) -> (u32, u32) {
    let t = tris[(h / 3) as usize];
    let k = (h % 3) as usize;
    (t[k], t[(k + 1) % 3])
}

pub(crate) fn local_adjacency(tris: &[[u32; 3]]) -> LocalAdj {
    let mut keys: Vec<(u64, u32)> = Vec::with_capacity(tris.len() * 3);
    for (i, t) in tris.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            keys.push((((lo as u64) << 32) | hi as u64, (3 * i + k) as u32));
        }
    }
    keys.sort_unstable();
    let mut twin = vec![NONE; tris.len() * 3];
    let mut defects = 0;
    let mut i = 0;
    while i < keys.len() {
        let mut j = i + 1;
        while j < keys.len() && keys[j].0 == keys[i].0 {
            j += 1;
        }
        match j - i {
            1 => {}
            2 => {
                let (x, y) = (keys[i].1, keys[i + 1].1);
                if ends(tris, x).0 == ends(tris, y).1 && ends(tris, x).0 != ends(tris, x).1 {
                    twin[x as usize] = y;
                    twin[y as usize] = x;
                } else {
                    defects += 1;
                }
            }
            _ => defects += 1,
        }
        i = j;
    }
    LocalAdj { twin, defects }
}

/// Component label per triangle (labels ordered by the first triangle) and their number.
pub(crate) fn components(tri_count: usize, adj: &LocalAdj) -> (Vec<u32>, usize) {
    let mut uf = UnionFind::new(tri_count);
    for (h, &t) in adj.twin.iter().enumerate() {
        if t != NONE && (h as u32) < t {
            uf.union(h as u32 / 3, t / 3);
        }
    }
    let mut label = vec![NONE; tri_count];
    let mut root_label = vec![NONE; tri_count];
    let mut count = 0;
    for t in 0..tri_count {
        let r = uf.find(t as u32) as usize;
        if root_label[r] == NONE {
            root_label[r] = count as u32;
            count += 1;
        }
        label[t] = root_label[r];
    }
    (label, count)
}

pub(crate) struct BorderLoop {
    /// Vertices in the direction of the subset's border half-edges (the subset lies to the
    /// left when seen from outside).
    pub verts: Vec<u32>,
    /// A triangle (local index) of the subset on this loop.
    pub tri: u32,
    /// `false` if the walk did not return to its start (only possible on defective input).
    pub closed: bool,
}

/// Border loops of the subset, ordered by their smallest half-edge. At a vertex where the
/// border touches itself the walk turns inside the subset's triangle fan, so loops never
/// cross each other.
pub(crate) fn border_loops(tris: &[[u32; 3]], adj: &LocalAdj) -> Vec<BorderLoop> {
    let n = adj.twin.len();
    let mut used = vec![false; n];
    let mut loops = Vec::new();
    for start in 0..n as u32 {
        if adj.twin[start as usize] != NONE || used[start as usize] {
            continue;
        }
        let mut verts = Vec::new();
        let mut cur = start;
        let mut closed = true;
        loop {
            used[cur as usize] = true;
            verts.push(ends(tris, cur).0);
            // Turn around the end vertex of `cur` until the next border half-edge.
            let mut nx = next(cur);
            let mut guard = 0usize;
            while adj.twin[nx as usize] != NONE {
                nx = next(adj.twin[nx as usize]);
                guard += 1;
                if guard > n {
                    closed = false;
                    break;
                }
            }
            if !closed {
                break;
            }
            if nx == start {
                break;
            }
            if used[nx as usize] {
                closed = false;
                break;
            }
            cur = nx;
        }
        loops.push(BorderLoop {
            verts,
            tri: start / 3,
            closed,
        });
    }
    loops
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_triangles_have_one_loop() {
        let tris = [[0, 1, 2], [0, 2, 3]];
        let adj = local_adjacency(&tris);
        assert_eq!(adj.defects, 0);
        let loops = border_loops(&tris, &adj);
        assert_eq!(loops.len(), 1);
        assert_eq!(loops[0].verts, vec![0, 1, 2, 3]);
        assert!(loops[0].closed);
        assert_eq!(components(2, &adj).1, 1);
    }

    #[test]
    fn pinched_border_gives_two_loops() {
        // Two triangles that only share vertex 0.
        let tris = [[0, 1, 2], [0, 3, 4]];
        let adj = local_adjacency(&tris);
        let loops = border_loops(&tris, &adj);
        assert_eq!(loops.len(), 2);
        assert!(loops.iter().all(|l| l.closed && l.verts.len() == 3));
        assert_eq!(components(2, &adj).1, 2);
    }

    #[test]
    fn same_direction_pair_is_a_defect() {
        let tris = [[0, 1, 2], [0, 1, 3]];
        assert_eq!(local_adjacency(&tris).defects, 1);
    }
}
