//! Reference meshes and damage functions for the tests (own generators until
//! `splitter-testkit` is available on main).
#![allow(dead_code)]

use splitter_mesh::Mesh;
use std::collections::HashMap;

/// Icosphere (radius r, `sub` subdivisions), attribute 1 for z > 0, else 0.
pub fn icosphere(r: f64, sub: u32) -> Mesh {
    let t = (1.0 + 5f64.sqrt()) / 2.0;
    let mut pos: Vec<[f64; 3]> = vec![
        [-1., t, 0.],
        [1., t, 0.],
        [-1., -t, 0.],
        [1., -t, 0.],
        [0., -1., t],
        [0., 1., t],
        [0., -1., -t],
        [0., 1., -t],
        [t, 0., -1.],
        [t, 0., 1.],
        [-t, 0., -1.],
        [-t, 0., 1.],
    ];
    let mut tris: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..sub {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut next = Vec::with_capacity(tris.len() * 4);
        let mut m = |a: u32, b: u32, pos: &mut Vec<[f64; 3]>| -> u32 {
            *mid.entry((a.min(b), a.max(b))).or_insert_with(|| {
                let (p, q) = (pos[a as usize], pos[b as usize]);
                pos.push([(p[0] + q[0]) / 2., (p[1] + q[1]) / 2., (p[2] + q[2]) / 2.]);
                (pos.len() - 1) as u32
            })
        };
        for &[a, b, c] in &tris {
            let ab = m(a, b, &mut pos);
            let bc = m(b, c, &mut pos);
            let ca = m(c, a, &mut pos);
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        tris = next;
    }
    for p in &mut pos {
        let l = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        *p = [p[0] / l * r, p[1] / l * r, p[2] / l * r];
    }
    let mut m = Mesh::new(pos, tris);
    m.tri_attr = (0..m.triangles.len())
        .map(|t| {
            let c = m.corners(t);
            u32::from(c[0][2] + c[1][2] + c[2][2] > 0.0)
        })
        .collect();
    m
}

/// Torus (major R, minor r) with nu × nv quads; attribute = quadrant index.
pub fn torus(big: f64, small: f64, nu: u32, nv: u32) -> Mesh {
    let mut pos = Vec::new();
    for i in 0..nu {
        let u = i as f64 / nu as f64 * std::f64::consts::TAU;
        for j in 0..nv {
            let v = j as f64 / nv as f64 * std::f64::consts::TAU;
            pos.push([
                (big + small * v.cos()) * u.cos(),
                (big + small * v.cos()) * u.sin(),
                small * v.sin(),
            ]);
        }
    }
    let id = |i: u32, j: u32| (i % nu) * nv + (j % nv);
    let mut tris = Vec::new();
    let mut attr = Vec::new();
    for i in 0..nu {
        for j in 0..nv {
            let (a, b, c, d) = (id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1));
            tris.push([a, b, c]);
            tris.push([a, c, d]);
            let q = 4 * i / nu;
            attr.push(q);
            attr.push(q);
        }
    }
    Mesh {
        positions: pos,
        triangles: tris,
        tri_attr: attr,
    }
}

/// Axis-aligned box [0,s]³ with n×n quads per face, welded.
pub fn cube(s: f64, n: u32) -> Mesh {
    let mut pos: Vec<[f64; 3]> = Vec::new();
    let mut tris = Vec::new();
    let mut key: HashMap<[i64; 3], u32> = HashMap::new();
    let mut vid = |p: [f64; 3], pos: &mut Vec<[f64; 3]>| -> u32 {
        let k = p.map(|x| (x * 1e6).round() as i64);
        *key.entry(k).or_insert_with(|| {
            pos.push(p);
            (pos.len() - 1) as u32
        })
    };
    // (origin, u axis, v axis) with u × v pointing outward
    let faces: [([f64; 3], [f64; 3], [f64; 3]); 6] = [
        ([0., 0., 0.], [0., 1., 0.], [1., 0., 0.]), // z = 0, normal -z
        ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]), // z = 1, +z
        ([0., 0., 0.], [1., 0., 0.], [0., 0., 1.]), // y = 0, -y
        ([0., 1., 0.], [0., 0., 1.], [1., 0., 0.]), // y = 1, +y
        ([0., 0., 0.], [0., 0., 1.], [0., 1., 0.]), // x = 0, -x
        ([1., 0., 0.], [0., 1., 0.], [0., 0., 1.]), // x = 1, +x
    ];
    for (o, u, v) in faces {
        for i in 0..n {
            for j in 0..n {
                let p = |a: u32, b: u32| {
                    let (fa, fb) = (a as f64 / n as f64, b as f64 / n as f64);
                    [0, 1, 2].map(|k| (o[k] + u[k] * fa + v[k] * fb) * s)
                };
                let a = vid(p(i, j), &mut pos);
                let b = vid(p(i + 1, j), &mut pos);
                let c = vid(p(i + 1, j + 1), &mut pos);
                let d = vid(p(i, j + 1), &mut pos);
                tris.push([a, b, c]);
                tris.push([a, c, d]);
            }
        }
    }
    let mut m = Mesh::new(pos, tris);
    m.tri_attr = vec![2; m.triangles.len()];
    m
}

pub fn translate(m: &Mesh, d: [f64; 3]) -> Mesh {
    let mut o = m.clone();
    for p in &mut o.positions {
        *p = [p[0] + d[0], p[1] + d[1], p[2] + d[2]];
    }
    o
}

pub fn merge(a: &Mesh, b: &Mesh) -> Mesh {
    let mut o = a.clone();
    let off = o.positions.len() as u32;
    o.positions.extend_from_slice(&b.positions);
    o.triangles
        .extend(b.triangles.iter().map(|t| t.map(|v| v + off)));
    let mut aa = if a.tri_attr.is_empty() {
        vec![0; a.triangles.len()]
    } else {
        a.tri_attr.clone()
    };
    aa.extend(if b.tri_attr.is_empty() {
        vec![0; b.triangles.len()]
    } else {
        b.tri_attr.clone()
    });
    o.tri_attr = aa;
    o
}

pub fn inverted(m: &Mesh) -> Mesh {
    let mut o = m.clone();
    for t in &mut o.triangles {
        t.swap(1, 2);
    }
    o
}

/// Every triangle gets its own three vertices (like an STL file).
pub fn unweld(m: &Mesh) -> Mesh {
    let mut o = Mesh {
        positions: Vec::new(),
        triangles: Vec::new(),
        tri_attr: m.tri_attr.clone(),
    };
    for t in 0..m.triangles.len() {
        let c = m.corners(t);
        let b = o.positions.len() as u32;
        o.positions.extend_from_slice(&c);
        o.triangles.push([b, b + 1, b + 2]);
    }
    o
}

pub fn remove_tris(m: &Mesh, drop: &[usize]) -> Mesh {
    let mut o = m.clone();
    let mut keep = vec![true; m.triangles.len()];
    for &d in drop {
        keep[d] = false;
    }
    o.triangles = m
        .triangles
        .iter()
        .enumerate()
        .filter(|(i, _)| keep[*i])
        .map(|(_, t)| *t)
        .collect();
    o.tri_attr = m
        .tri_attr
        .iter()
        .enumerate()
        .filter(|(i, _)| keep[*i])
        .map(|(_, a)| *a)
        .collect();
    o
}

pub fn flip_tris(m: &Mesh, which: &[usize]) -> Mesh {
    let mut o = m.clone();
    for &t in which {
        o.triangles[t].swap(1, 2);
    }
    o
}

pub fn rel(a: f64, b: f64) -> f64 {
    ((a - b) / b).abs()
}
