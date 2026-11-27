//! Connected areas of one paint state ("islands").
//!
//! Two triangles belong to the same island when they share an edge (the same
//! two vertex numbers) and have the same state. Touching in a single vertex
//! does not connect. The input should come from
//! [`crate::subdivide`] with closed T-junctions, otherwise areas that touch
//! along a partly split edge count as separate.

use crate::subdivide::{triangle_area, FlatMesh};
use crate::tree::State;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Island {
    pub state: State,
    pub triangles: usize,
    pub area: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Islands {
    /// Island number per triangle of the flat mesh.
    pub island_of: Vec<u32>,
    /// Ordered by their first triangle.
    pub islands: Vec<Island>,
    /// Edges used by exactly one triangle (holes or open surfaces).
    pub open_edges: usize,
    /// Edges used by more than two triangles.
    pub non_manifold_edges: usize,
    /// Edges between two triangles of different states: the paint borders.
    pub border_edges: usize,
}

fn find(parent: &mut [u32], mut i: u32) -> u32 {
    while parent[i as usize] != i {
        parent[i as usize] = parent[parent[i as usize] as usize];
        i = parent[i as usize];
    }
    i
}

pub fn islands(flat: &FlatMesh) -> Islands {
    let count = flat.triangles.len();
    let mut parent: Vec<u32> = (0..count as u32).collect();
    // First triangle seen per edge, and how many triangles use the edge.
    let mut edges: HashMap<(u32, u32), (u32, u32)> = HashMap::with_capacity(count * 3 / 2);
    let mut result = Islands::default();
    for (i, t) in flat.triangles.iter().enumerate() {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if a == b {
                continue;
            }
            let key = if a < b { (a, b) } else { (b, a) };
            match edges.get_mut(&key) {
                None => {
                    edges.insert(key, (i as u32, 1));
                }
                Some((first, uses)) => {
                    // On an edge with more than two triangles each one is
                    // compared with the first only.
                    *uses += 1;
                    if flat.states[*first as usize] == flat.states[i] {
                        let (x, y) = (find(&mut parent, *first), find(&mut parent, i as u32));
                        if x != y {
                            parent[x.max(y) as usize] = x.min(y);
                        }
                    } else if *uses == 2 {
                        result.border_edges += 1;
                    }
                }
            }
        }
    }
    for (_, uses) in edges.values() {
        match uses {
            1 => result.open_edges += 1,
            2 => {}
            _ => result.non_manifold_edges += 1,
        }
    }
    let mut number: HashMap<u32, u32> = HashMap::new();
    result.island_of = Vec::with_capacity(count);
    for i in 0..count {
        let root = find(&mut parent, i as u32);
        let next = result.islands.len() as u32;
        let id = *number.entry(root).or_insert(next);
        if id == next {
            result.islands.push(Island {
                state: flat.states[i],
                triangles: 0,
                area: 0.0,
            });
        }
        let island = &mut result.islands[id as usize];
        island.triangles += 1;
        island.area += triangle_area(&flat.vertices, flat.triangles[i]);
        result.island_of.push(id);
    }
    result
}
