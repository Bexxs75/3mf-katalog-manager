//! The narrow cutting interface the planner is written against, plus a simple reference
//! implementation for tests. The production cut (robust cap, holes, colours) comes from the
//! geometry engine (decision E3) and only has to implement [`Slicer`].

use crate::geom::Plane;
use crate::section::{self, EdgeKey, SectionError};
use crate::triangulate::ear_clip;
use splitter_mesh::Mesh;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CutError {
    /// The section is not closed (mesh not watertight along the plane).
    OpenSection,
    /// The section has holes; the reference slicer only caps simply connected regions.
    HolesUnsupported,
    /// Cap triangulation failed (self-intersecting section).
    CapFailed,
}

impl From<SectionError> for CutError {
    fn from(_: SectionError) -> Self {
        CutError::OpenSection
    }
}

impl std::fmt::Display for CutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self {
            CutError::OpenSection => "section is not closed",
            CutError::HolesUnsupported => "section with holes is not supported by this slicer",
            CutError::CapFailed => "cap triangulation failed",
        };
        f.write_str(s)
    }
}
impl std::error::Error for CutError {}

/// Cuts a closed mesh with a plane and closes both halves.
///
/// Contract the planner relies on:
/// * returns `(negative, positive)`: the part behind the normal (side "A") first;
/// * both halves are closed and outward oriented; either may be empty;
/// * triangles of the input keep their `tri_attr`; cap triangles get `cap_attr`
///   (`tri_attr` may stay empty only when the input has none and `cap_attr == 0`);
/// * a half may consist of several connected components (the planner splits them).
pub trait Slicer {
    fn cut(&self, mesh: &Mesh, plane: &Plane, cap_attr: u32) -> Result<(Mesh, Mesh), CutError>;
}

/// Reference slicer: exact edge-plane intersection, ear-clipped caps per section loop.
/// Requires a welded, closed input; supports any number of section regions but no holes.
#[derive(Debug, Clone, Copy, Default)]
pub struct ReferenceSlicer;

struct HalfBuilder {
    map: Vec<u32>,
    mesh: Mesh,
}

impl HalfBuilder {
    fn new(n: usize) -> Self {
        Self {
            map: vec![u32::MAX; n],
            mesh: Mesh::default(),
        }
    }
    fn v(&mut self, i: u32, all: &[[f64; 3]]) -> u32 {
        let slot = &mut self.map[i as usize];
        if *slot == u32::MAX {
            *slot = self.mesh.positions.len() as u32;
            self.mesh.positions.push(all[i as usize]);
        }
        *slot
    }
    fn tri(&mut self, t: [u32; 3], all: &[[f64; 3]], attr: u32) {
        let t = [self.v(t[0], all), self.v(t[1], all), self.v(t[2], all)];
        self.mesh.triangles.push(t);
        self.mesh.tri_attr.push(attr);
    }
}

impl Slicer for ReferenceSlicer {
    fn cut(&self, mesh: &Mesh, plane: &Plane, cap_attr: u32) -> Result<(Mesh, Mesh), CutError> {
        let mut d = section::distances(mesh, plane);
        // Earlier cuts can leave nominally coincident vertices on opposite sides by
        // a few ulps. Apply the section's zero-is-negative rule before clipping
        // both polygons and caps, so roundoff cannot create an isolated tiny loop.
        for (distance, point) in d.iter_mut().zip(&mesh.positions) {
            let scale = (0..3)
                .map(|k| (point[k].abs() + plane.point[k].abs()) * plane.normal[k].abs())
                .sum::<f64>();
            if distance.abs() <= 8.0 * f64::EPSILON * scale {
                *distance = 0.0;
            }
        }
        let mut all: Vec<[f64; 3]> = mesh.positions.clone();
        let mut cut_ix: HashMap<EdgeKey, u32> = HashMap::new();
        let mut cut_vertex = |k: EdgeKey, all: &mut Vec<[f64; 3]>| -> u32 {
            *cut_ix.entry(k).or_insert_with(|| {
                all.push(section::edge_point(mesh, &d, k));
                (all.len() - 1) as u32
            })
        };
        let pos = |v: u32| d[v as usize] > 0.0;
        // Pieces of split triangles, as polygons over the extended vertex array.
        let mut neg_polys: Vec<(Vec<u32>, u32)> = Vec::new();
        let mut pos_polys: Vec<(Vec<u32>, u32)> = Vec::new();
        for (ti, &t) in mesh.triangles.iter().enumerate() {
            let attr = mesh.attr(ti);
            let s = [pos(t[0]), pos(t[1]), pos(t[2])];
            if s[0] == s[1] && s[1] == s[2] {
                if s[0] {
                    pos_polys.push((t.to_vec(), attr));
                } else {
                    neg_polys.push((t.to_vec(), attr));
                }
                continue;
            }
            let mut np = Vec::with_capacity(4);
            let mut pp = Vec::with_capacity(4);
            for k in 0..3 {
                let (x, y) = (t[k], t[(k + 1) % 3]);
                if s[k] {
                    pp.push(x);
                } else {
                    np.push(x);
                }
                if s[k] != s[(k + 1) % 3] {
                    let c = cut_vertex(if x < y { (x, y) } else { (y, x) }, &mut all);
                    np.push(c);
                    pp.push(c);
                }
            }
            neg_polys.push((np, attr));
            pos_polys.push((pp, attr));
        }
        // Caps from the section loops (same keys -> same cut vertices).
        let loops = section::loops_with(mesh, plane, &d)?;
        let mut caps: Vec<[u32; 3]> = Vec::new();
        for l in &loops {
            if l.area <= 0.0 {
                return Err(CutError::HolesUnsupported);
            }
            let p2 = section::to_2d(plane, &l.points);
            let tris = ear_clip(&p2).map_err(|_| CutError::CapFailed)?;
            let ids: Vec<u32> = l.keys.iter().map(|&k| cut_vertex(k, &mut all)).collect();
            caps.extend(tris.iter().map(|t| t.map(|i| ids[i as usize])));
        }
        let mut neg = HalfBuilder::new(all.len());
        let mut posb = HalfBuilder::new(all.len());
        for (b, polys) in [(&mut neg, &neg_polys), (&mut posb, &pos_polys)] {
            for (poly, attr) in polys {
                for k in 1..poly.len() - 1 {
                    b.tri([poly[0], poly[k], poly[k + 1]], &all, *attr);
                }
            }
        }
        for &c in &caps {
            neg.tri(c, &all, cap_attr);
            posb.tri([c[0], c[2], c[1]], &all, cap_attr);
        }
        let finish = |b: HalfBuilder| {
            let mut m = b.mesh;
            if mesh.tri_attr.is_empty() && cap_attr == 0 {
                m.tri_attr.clear();
            }
            m
        };
        Ok((finish(neg), finish(posb)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh_ops::{components, is_closed, volume_centroid};
    use crate::testmodels::{cuboid, extrude};

    #[test]
    fn cube_cut_volumes_and_closed() {
        let m = cuboid([0.0; 3], [2.0, 3.0, 4.0]);
        let pl = Plane::new([0.0, 0.0, 1.0], [0.3, 0.2, 1.0]);
        let (a, b) = ReferenceSlicer.cut(&m, &pl, 7).unwrap();
        assert!(is_closed(&a) && is_closed(&b));
        let (va, _) = volume_centroid(&a);
        let (vb, _) = volume_centroid(&b);
        assert!(va > 0.0 && vb > 0.0);
        assert!((va + vb - 24.0).abs() < 1e-9, "{va} + {vb}");
        assert!(a.tri_attr.contains(&7) && b.tri_attr.contains(&7));
    }

    #[test]
    fn u_shape_cut_gives_two_components() {
        // U in XZ, extruded along Y; cut through both arms.
        let u = [
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 30.0],
            [20.0, 30.0],
            [20.0, 10.0],
            [10.0, 10.0],
            [10.0, 30.0],
            [0.0, 30.0],
        ];
        let m = extrude(&u, 0.0, 5.0);
        // extrude builds in XY; cut at y = 20 through both arms.
        let pl = Plane::new([0.0, 20.0, 0.0], [0.0, 1.0, 0.0]);
        let (a, b) = ReferenceSlicer.cut(&m, &pl, 0).unwrap();
        assert!(is_closed(&a) && is_closed(&b));
        assert_eq!(components(&a).len(), 1);
        assert_eq!(components(&b).len(), 2);
        let total = volume_centroid(&m).0;
        assert!((volume_centroid(&a).0 + volume_centroid(&b).0 - total).abs() < 1e-9);
    }
}
