//! Carries out the subdivision of painted triangles: every leaf of a paint
//! tree becomes a real triangle with one state.
//!
//! Geometry of a split, with `a, b, c` the corners of the triangle rotated so
//! that `a` is corner number `special` (corner order and winding are kept):
//!
//! ```text
//! one side:    m = mid(b, c)
//!              children  (a, b, m)  (m, c, a)
//! two sides:   m1 = mid(a, b), m2 = mid(c, a)
//!              children  (a, m1, m2)  (m1, b, m2)  (b, c, m2)
//! three sides: m1 = mid(a, b), m2 = mid(b, c), m3 = mid(c, a)
//!              children  (a, m1, m3)  (m1, b, m2)  (m2, c, m3)  (m1, m2, m3)
//! ```
//!
//! Midpoints are shared through the pair of vertex numbers of their edge, so
//! two triangles that both split a common edge meet in the same new vertex.
//!
//! A paint tree only splits a side when the slicer's brush asked for it. The
//! slicers do not always split the neighbour to match, so one triangle can
//! have a midpoint on an edge that its neighbour keeps whole (a T-junction).
//! With `close_t_junctions` every such neighbour leaf is split further, with
//! the same patterns and without changing its state, until all triangles meet
//! edge to edge. Only then is edge neighbourhood a complete picture of which
//! areas touch.

use crate::tree::{Node, State};
use std::collections::HashMap;

/// Indexed triangle mesh. Triangles that touch must share vertex numbers; see
/// [`Mesh::weld`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Mesh {
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
}

impl Mesh {
    /// Joins vertices with exactly equal coordinates. Returns how many
    /// vertices went away.
    pub fn weld(&mut self) -> usize {
        let mut seen: HashMap<[u64; 3], u32> = HashMap::with_capacity(self.vertices.len());
        let mut kept = Vec::with_capacity(self.vertices.len());
        let mut renumber = Vec::with_capacity(self.vertices.len());
        for v in &self.vertices {
            // -0.0 and 0.0 are the same place.
            let key = v.map(|c| (c + 0.0).to_bits());
            let id = *seen.entry(key).or_insert_with(|| {
                kept.push(*v);
                (kept.len() - 1) as u32
            });
            renumber.push(id);
        }
        let removed = self.vertices.len() - kept.len();
        self.vertices = kept;
        for t in &mut self.triangles {
            *t = t.map(|v| renumber[v as usize]);
        }
        removed
    }
}

pub fn triangle_area(vertices: &[[f64; 3]], t: [u32; 3]) -> f64 {
    let [a, b, c] = t.map(|v| vertices[v as usize]);
    let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
    let n = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt()
}

/// A mesh whose triangles each carry exactly one paint state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FlatMesh {
    /// The input vertices in their order, then the new midpoints.
    pub vertices: Vec<[f64; 3]>,
    pub triangles: Vec<[u32; 3]>,
    /// Paint state per triangle.
    pub states: Vec<State>,
    /// Number of the input triangle each triangle is a piece of.
    pub source: Vec<u32>,
    /// Leaves that had to be split further to remove T-junctions.
    pub t_junction_leaves: usize,
}

impl FlatMesh {
    /// Gives the unpainted area (state 0) the filament of its part.
    pub fn resolve_unpainted(&mut self, extruder: State) {
        for state in &mut self.states {
            if *state == 0 {
                *state = extruder;
            }
        }
    }

    /// The shared mesh type of the splitter crates: same vertices and triangles, the paint
    /// state as `tri_attr`. Call [`FlatMesh::resolve_unpainted`] first if state 0 should
    /// become the filament of the part.
    pub fn to_mesh(&self) -> splitter_mesh::Mesh {
        splitter_mesh::Mesh {
            positions: self.vertices.clone(),
            triangles: self.triangles.clone(),
            tri_attr: self.states.iter().map(|&s| u32::from(s)).collect(),
        }
    }

    /// Surface area per state, ascending by state.
    pub fn area_by_state(&self) -> Vec<(State, f64)> {
        let mut areas: Vec<(State, f64)> = Vec::new();
        for (t, state) in self.triangles.iter().zip(&self.states) {
            let area = triangle_area(&self.vertices, *t);
            match areas.iter_mut().find(|(s, _)| s == state) {
                Some((_, total)) => *total += area,
                None => areas.push((*state, area)),
            }
        }
        areas.sort_by_key(|(state, _)| *state);
        areas
    }
}

struct Subdivider {
    vertices: Vec<[f64; 3]>,
    midpoints: HashMap<(u32, u32), u32>,
}

fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b {
        (a, b)
    } else {
        (b, a)
    }
}

impl Subdivider {
    fn midpoint(&mut self, a: u32, b: u32) -> u32 {
        let vertices = &mut self.vertices;
        *self.midpoints.entry(edge_key(a, b)).or_insert_with(|| {
            let (p, q) = (vertices[a as usize], vertices[b as usize]);
            vertices.push([
                (p[0] + q[0]) * 0.5,
                (p[1] + q[1]) * 0.5,
                (p[2] + q[2]) * 0.5,
            ]);
            (vertices.len() - 1) as u32
        })
    }

    fn known_midpoint(&self, a: u32, b: u32) -> Option<u32> {
        self.midpoints.get(&edge_key(a, b)).copied()
    }

    fn split(&mut self, t: [u32; 3], node: &Node, out: &mut Vec<([u32; 3], State)>, limit: usize) -> Option<()> {
        if out.len() >= limit { return None; }
        let (special, children) = match node {
            Node::Leaf(state) => { out.push((t, *state)); return Some(()); },
            Node::Split { special, children } => (usize::from(*special), children),
        };
        let (a, b, c) = (t[special % 3], t[(special + 1) % 3], t[(special + 2) % 3]);
        match children.len() {
            2 => {
                let m = self.midpoint(b, c);
                self.split([a, b, m], &children[0], out, limit)?;
                self.split([m, c, a], &children[1], out, limit)?;
            }
            3 => {
                let (m1, m2) = (self.midpoint(a, b), self.midpoint(c, a));
                self.split([a, m1, m2], &children[0], out, limit)?;
                self.split([m1, b, m2], &children[1], out, limit)?;
                self.split([b, c, m2], &children[2], out, limit)?;
            }
            _ => {
                let (m1, m2, m3) = (
                    self.midpoint(a, b),
                    self.midpoint(b, c),
                    self.midpoint(c, a),
                );
                self.split([a, m1, m3], &children[0], out, limit)?;
                self.split([m1, b, m2], &children[1], out, limit)?;
                self.split([m2, c, m3], &children[2], out, limit)?;
                self.split([m1, m2, m3], &children[3], out, limit)?;
            }
        }
        Some(())
    }

    /// Splits `t` along every midpoint that already lies on one of its
    /// sides. Returns whether anything was split.
    fn close(&self, t: [u32; 3], out: &mut Vec<[u32; 3]>, limit: usize) -> Option<bool> {
        if out.len() >= limit { return None; }
        let mids = [
            self.known_midpoint(t[0], t[1]),
            self.known_midpoint(t[1], t[2]),
            self.known_midpoint(t[2], t[0]),
        ];
        // Rotate so that the pattern starts at corner `a` as in `split`.
        let rotated = |first: usize| (t[first], t[(first + 1) % 3], t[(first + 2) % 3]);
        match mids {
            [None, None, None] => {
                out.push(t);
                return Some(false);
            }
            [Some(m1), Some(m2), Some(m3)] => {
                let (a, b, c) = rotated(0);
                for child in [[a, m1, m3], [m1, b, m2], [m2, c, m3], [m1, m2, m3]] {
                    self.close(child, out, limit)?;
                }
            }
            _ => {
                let count = mids.iter().flatten().count();
                if count == 1 {
                    // The split side is opposite corner `a`.
                    let side = mids.iter().position(Option::is_some).unwrap_or(0);
                    let (a, b, c) = rotated((side + 2) % 3);
                    let m = mids[side].unwrap_or(a);
                    self.close([a, b, m], out, limit)?;
                    self.close([m, c, a], out, limit)?;
                } else {
                    // The whole side is opposite corner `a`.
                    let side = mids.iter().position(Option::is_none).unwrap_or(0);
                    let first = (side + 2) % 3;
                    let (a, b, c) = rotated(first);
                    let (m1, m2) = (mids[first].unwrap_or(a), mids[(first + 2) % 3].unwrap_or(a));
                    self.close([a, m1, m2], out, limit)?;
                    self.close([m1, b, m2], out, limit)?;
                    self.close([b, c, m2], out, limit)?;
                }
            }
        }
        Some(true)
    }
}

/// Subdivides every painted triangle of `mesh`.
///
/// `paint[i]` belongs to `mesh.triangles[i]`; `None` and missing entries are
/// unpainted (state 0). With `close_t_junctions` the result meets edge to
/// edge wherever the input did.
pub fn subdivide(mesh: &Mesh, paint: &[Option<Node>], close_t_junctions: bool) -> FlatMesh {
    subdivide_limited(mesh, paint, close_t_junctions, usize::MAX).expect("unlimited subdivision")
}

/// Stops before emitting more than `max_triangles`, including T-junction closure.
pub fn subdivide_limited(mesh: &Mesh, paint: &[Option<Node>], close_t_junctions: bool, max_triangles: usize) -> Option<FlatMesh> {
    if mesh.triangles.len() > max_triangles { return None; }
    let mut sub = Subdivider {
        vertices: mesh.vertices.clone(),
        midpoints: HashMap::new(),
    };
    let mut leaves: Vec<([u32; 3], State)> = Vec::with_capacity(mesh.triangles.len());
    let mut source: Vec<u32> = Vec::with_capacity(mesh.triangles.len());
    for (i, t) in mesh.triangles.iter().enumerate() {
        if leaves.len() >= max_triangles { return None; }
        match paint.get(i).and_then(Option::as_ref) {
            Some(node) => sub.split(*t, node, &mut leaves, max_triangles)?,
            None => leaves.push((*t, 0)),
        }
        source.resize(leaves.len(), i as u32);
    }
    let mut flat = FlatMesh::default();
    if close_t_junctions && !sub.midpoints.is_empty() {
        let mut pieces = Vec::new();
        for ((t, state), src) in leaves.iter().zip(&source) {
            pieces.clear();
            if sub.close(*t, &mut pieces, max_triangles - flat.triangles.len())? {
                flat.t_junction_leaves += 1;
            }
            flat.triangles.extend_from_slice(&pieces);
            flat.states.resize(flat.triangles.len(), *state);
            flat.source.resize(flat.triangles.len(), *src);
        }
    } else {
        flat.triangles = leaves.iter().map(|(t, _)| *t).collect();
        flat.states = leaves.iter().map(|(_, state)| *state).collect();
        flat.source = source;
    }
    flat.vertices = sub.vertices;
    Some(flat)
}
