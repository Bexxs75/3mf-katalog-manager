//! Mesh helpers the planner needs that `splitter-mesh` does not (yet) provide:
//! exact welding, connected components, closedness check, mass properties.
//! Candidates for moving into `splitter-mesh` once its topology module exists.

use crate::geom::{add, cross, dot, norm, scale, sub, Mat3, V3};
use splitter_mesh::Mesh;
use std::collections::HashMap;

fn key(p: V3) -> [u64; 3] {
    // -0.0 and 0.0 weld together.
    p.map(|c| if c == 0.0 { 0u64 } else { c.to_bits() })
}

/// Merges vertices with bit-identical coordinates (STL triangle soup -> indexed mesh) and
/// drops triangles that become degenerate in index space. Vertex order = first use.
pub fn weld_exact(m: &Mesh) -> Mesh {
    let mut map: HashMap<[u64; 3], u32> = HashMap::with_capacity(m.positions.len());
    let mut positions = Vec::new();
    let mut remap = Vec::with_capacity(m.positions.len());
    for &p in &m.positions {
        let id = *map.entry(key(p)).or_insert_with(|| {
            positions.push(p);
            (positions.len() - 1) as u32
        });
        remap.push(id);
    }
    let mut triangles = Vec::with_capacity(m.triangles.len());
    let mut tri_attr = Vec::new();
    for (i, t) in m.triangles.iter().enumerate() {
        let t = t.map(|v| remap[v as usize]);
        if t[0] == t[1] || t[1] == t[2] || t[0] == t[2] {
            continue;
        }
        triangles.push(t);
        if !m.tri_attr.is_empty() {
            tri_attr.push(m.tri_attr[i]);
        }
    }
    Mesh {
        positions,
        triangles,
        tri_attr,
    }
}

fn find(parent: &mut [u32], mut x: u32) -> u32 {
    while parent[x as usize] != x {
        let p = parent[x as usize];
        parent[x as usize] = parent[p as usize];
        x = p;
    }
    x
}

/// Splits a mesh into vertex-connected components. Components are ordered by their first
/// triangle; vertices within a component by first use. `tri_attr` is carried along.
pub fn components(m: &Mesh) -> Vec<Mesh> {
    let n = m.positions.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    for t in &m.triangles {
        let a = find(&mut parent, t[0]);
        for &v in &t[1..] {
            let b = find(&mut parent, v);
            if a != b {
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                parent[hi as usize] = lo;
            }
        }
    }
    let mut comp_of_root: HashMap<u32, usize> = HashMap::new();
    let mut out: Vec<Mesh> = Vec::new();
    let mut vmap = vec![u32::MAX; n];
    let has_attr = !m.tri_attr.is_empty();
    for (ti, t) in m.triangles.iter().enumerate() {
        let r = find(&mut parent, t[0]);
        let c = *comp_of_root.entry(r).or_insert_with(|| {
            out.push(Mesh::default());
            out.len() - 1
        });
        let mesh = &mut out[c];
        let mut nt = [0u32; 3];
        for k in 0..3 {
            let v = t[k] as usize;
            if vmap[v] == u32::MAX {
                vmap[v] = mesh.positions.len() as u32;
                mesh.positions.push(m.positions[v]);
            }
            nt[k] = vmap[v];
        }
        mesh.triangles.push(nt);
        if has_attr {
            mesh.tri_attr.push(m.tri_attr[ti]);
        }
    }
    out
}

/// True when every directed edge has exactly one opposite partner (closed, oriented 2-manifold
/// in the edge sense).
pub fn is_closed(m: &Mesh) -> bool {
    let mut edges: HashMap<(u32, u32), i32> = HashMap::with_capacity(m.triangles.len() * 3);
    for t in &m.triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *edges.entry((a, b)).or_insert(0) += 1;
        }
    }
    edges
        .iter()
        .all(|(&(a, b), &c)| c == 1 && edges.get(&(b, a)) == Some(&1))
}

pub fn triangle_area(m: &Mesh, t: usize) -> f64 {
    let [a, b, c] = m.corners(t);
    0.5 * norm(cross(sub(b, a), sub(c, a)))
}

/// Surface area of all triangles whose attribute satisfies `keep`.
pub fn surface_area_where(m: &Mesh, keep: impl Fn(u32) -> bool) -> f64 {
    (0..m.triangles.len())
        .filter(|&t| keep(m.attr(t)))
        .map(|t| triangle_area(m, t))
        .sum()
}

/// `(volume, centroid)` of a closed outward-oriented mesh (tetrahedra from the origin).
/// Falls back to the vertex mean when the volume is ~0.
pub fn volume_centroid(m: &Mesh) -> (f64, V3) {
    let mut vol = 0.0;
    let mut c = [0.0; 3];
    for t in 0..m.triangles.len() {
        let [a, b, d] = m.corners(t);
        let v = dot(a, cross(b, d)) / 6.0;
        vol += v;
        c = add(c, scale(add(add(a, b), d), v / 4.0));
    }
    if vol.abs() > 1e-12 {
        (vol, scale(c, 1.0 / vol))
    } else {
        let n = m.positions.len().max(1) as f64;
        (
            vol,
            scale(
                m.positions.iter().fold([0.0; 3], |s, &p| add(s, p)),
                1.0 / n,
            ),
        )
    }
}

/// Rotated copy (about the origin).
pub fn rotated(m: &Mesh, r: &Mat3) -> Mesh {
    Mesh {
        positions: m
            .positions
            .iter()
            .map(|&p| crate::geom::apply(r, p))
            .collect(),
        triangles: m.triangles.clone(),
        tri_attr: m.tri_attr.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testmodels::cuboid;

    #[test]
    fn weld_soup_and_components() {
        let a = cuboid([0.0; 3], [1.0, 1.0, 1.0]);
        let b = cuboid([5.0, 0.0, 0.0], [6.0, 2.0, 1.0]);
        // Triangle soup of both boxes.
        let mut soup = Mesh::default();
        for m in [&a, &b] {
            for t in 0..m.triangles.len() {
                let base = soup.positions.len() as u32;
                soup.positions.extend(m.corners(t));
                soup.triangles.push([base, base + 1, base + 2]);
            }
        }
        let w = weld_exact(&soup);
        assert_eq!(w.positions.len(), 16);
        assert!(is_closed(&w));
        let comps = components(&w);
        assert_eq!(comps.len(), 2);
        assert!((volume_centroid(&comps[0]).0 - 1.0).abs() < 1e-12);
        let (v, c) = volume_centroid(&comps[1]);
        assert!(
            (v - 2.0).abs() < 1e-12 && (c[0] - 5.5).abs() < 1e-12 && (c[1] - 1.0).abs() < 1e-12
        );
    }
}
