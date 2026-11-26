//! Extracting sub-meshes and merging meshes.

use crate::topology::{Topology, NONE};
use crate::Mesh;

/// Mesh made of the given triangles (in the given order), with only the vertices they use
/// (in order of first use). `tri_attr` is carried over. Out-of-range triangles are skipped.
pub fn submesh(mesh: &Mesh, tris: &[u32]) -> Mesh {
    let nv = mesh.positions.len();
    let has_attr = mesh.tri_attr.len() == mesh.triangles.len() && !mesh.tri_attr.is_empty();
    let mut map = vec![NONE; nv];
    let mut out = Mesh::default();
    for &t in tris {
        let Some(tri) = mesh.triangles.get(t as usize) else {
            continue;
        };
        if tri.iter().any(|&i| i as usize >= nv) {
            continue;
        }
        let mut nt = [0u32; 3];
        for k in 0..3 {
            let v = tri[k] as usize;
            if map[v] == NONE {
                map[v] = out.positions.len() as u32;
                out.positions.push(mesh.positions[v]);
            }
            nt[k] = map[v];
        }
        out.triangles.push(nt);
        if has_attr {
            out.tri_attr.push(mesh.tri_attr[t as usize]);
        }
    }
    out
}

/// One mesh per edge-connected component, ordered by the component's smallest triangle index.
pub fn split_components(mesh: &Mesh) -> Vec<Mesh> {
    let comps = Topology::build(mesh).components();
    comps
        .triangles_per_component()
        .iter()
        .map(|ts| submesh(mesh, ts))
        .collect()
}

/// One mesh per distinct `tri_attr` value, ascending by value. A mesh without attributes yields
/// a single entry with value 0.
pub fn split_by_attr(mesh: &Mesh) -> Vec<(u32, Mesh)> {
    let mut groups: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
    for t in 0..mesh.triangles.len() {
        groups.entry(mesh.attr(t)).or_default().push(t as u32);
    }
    groups
        .into_iter()
        .map(|(a, ts)| (a, submesh(mesh, &ts)))
        .collect()
}

/// Concatenates meshes (no welding). If any input has attributes, the result has attributes and
/// inputs without them contribute 0.
pub fn merge(meshes: &[Mesh]) -> Mesh {
    let mut out = Mesh::default();
    for m in meshes {
        out.append(m);
    }
    out
}

impl Mesh {
    /// Appends `other` (indices offset, attributes handled like [`merge`]).
    pub fn append(&mut self, other: &Mesh) {
        let off = self.positions.len() as u32;
        let self_attr = !self.tri_attr.is_empty();
        let other_attr = !other.tri_attr.is_empty();
        if !self_attr && other_attr {
            self.tri_attr = vec![0; self.triangles.len()];
        }
        self.positions.extend_from_slice(&other.positions);
        self.triangles.extend(
            other
                .triangles
                .iter()
                .map(|t| [t[0] + off, t[1] + off, t[2] + off]),
        );
        if self_attr || other_attr {
            for t in 0..other.triangles.len() {
                self.tri_attr.push(other.attr(t));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Mat4;
    use crate::test_util::unit_cube;

    #[test]
    fn split_and_merge_roundtrip() {
        let a = unit_cube();
        let mut b = unit_cube();
        b.transform(&Mat4::translation([5.0, 0.0, 0.0]));
        b.tri_attr = vec![3; 12];
        let m = merge(&[a.clone(), b.clone()]);
        assert_eq!(m.tri_attr.len(), 24);
        assert_eq!(m.attr(0), 0);
        let parts = split_components(&m);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].positions.len(), 8);
        assert!((parts[0].signed_volume() - 1.0).abs() < 1e-12);
        assert_eq!(parts[1].bounding_box().unwrap().0, [5.0, 0.0, 0.0]);
        assert_eq!(parts[1].tri_attr, vec![3; 12]);
        assert!(parts[0].tri_attr.iter().all(|&x| x == 0));
        let by_attr = split_by_attr(&m);
        assert_eq!(
            by_attr
                .iter()
                .map(|(a, m)| (*a, m.triangles.len()))
                .collect::<Vec<_>>(),
            vec![(0, 12), (3, 12)]
        );
    }
}
