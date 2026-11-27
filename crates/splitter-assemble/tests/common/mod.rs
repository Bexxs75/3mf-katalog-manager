//! Shared helpers: split reference models, scatter the parts, measure the reassembly.
#![allow(dead_code)]

use splitter_assemble::bvh::Bvh;
use splitter_assemble::math::{normalize, Transform, V3};
use splitter_assemble::refslice::{cut_plane, transformed};
use splitter_assemble::topo::mesh_topology;
use splitter_assemble::{Mesh, Origin, Part};

/// Small deterministic generator (tests must not depend on a global RNG).
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
    }
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }
    pub fn unit(&mut self) -> V3 {
        loop {
            let v = [
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
                self.range(-1.0, 1.0),
            ];
            let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            if n > 0.2 && n <= 1.0 {
                return normalize(v);
            }
        }
    }
    /// Random rigid motion: any rotation, translation up to `spread` mm per axis.
    pub fn rigid(&mut self, spread: f64) -> Transform {
        let axis = self.unit();
        let rot = Transform::rotation(axis, self.range(-3.1, 3.1));
        Transform::translation([
            self.range(-spread, spread),
            self.range(-spread, spread),
            self.range(-spread, spread),
        ])
        .after(&rot)
    }
}

/// Cuts every current piece with every plane in turn; empty halves are dropped.
pub fn split(model: &Mesh, planes: &[(V3, V3)]) -> Vec<Mesh> {
    let mut pieces = vec![model.clone()];
    for &(point, normal) in planes {
        let mut next = Vec::new();
        for p in &pieces {
            let (a, b) = cut_plane(p, point, normal);
            next.extend([a, b].into_iter().filter(|m| !m.triangles.is_empty()));
        }
        pieces = next;
    }
    pieces
}

/// Parallel cuts along `normal` at the given offsets from `origin` (slabs, 1:1 seams).
pub fn slabs(model: &Mesh, origin: V3, normal: V3, offsets: &[f64]) -> Vec<Mesh> {
    let n = normalize(normal);
    let planes: Vec<(V3, V3)> = offsets
        .iter()
        .map(|&o| {
            (
                [
                    origin[0] + n[0] * o,
                    origin[1] + n[1] * o,
                    origin[2] + n[2] * o,
                ],
                n,
            )
        })
        .collect();
    split(model, &planes)
}

pub struct Scattered {
    pub parts: Vec<Part>,
    /// Scatter transform per part (original frame -> where the part lies now).
    pub scatter: Vec<Transform>,
}

/// Moves every piece somewhere else. With `metadata` the parts carry `splitter:origin` records
/// (written and re-read as JSON, as the 3MF layer would).
pub fn scatter(pieces: &[Mesh], rng: &mut Rng, metadata: bool) -> Scattered {
    let mut out = Scattered {
        parts: Vec::new(),
        scatter: Vec::new(),
    };
    for (i, m) in pieces.iter().enumerate() {
        let s = rng.rigid(150.0);
        let moved = transformed(m, &s);
        let mut part = if metadata {
            let mut o = Origin::for_part(
                "job-test",
                format!("piece-{i}"),
                i as u32,
                pieces.len() as u32,
                &s.inverse().unwrap(),
                &moved,
            );
            o.filament = Some(i as u32 + 1);
            let parsed = Origin::parse(&o.to_json()).expect("own record parses");
            let (p, fresh) = Part::with_origin(format!("piece {i}"), moved, &parsed);
            assert!(fresh);
            p
        } else {
            Part::new(format!("piece {i}"), moved)
        };
        part.plate = Some(i as u32 + 1);
        part.filament = Some(i as u32 + 1);
        out.parts.push(part);
        out.scatter.push(s);
    }
    out
}

/// One-sided Hausdorff distance: farthest vertex of `a` from the surface of `b`.
pub fn one_sided(a: &Mesh, b: &Bvh) -> f64 {
    a.positions
        .iter()
        .map(|&p| {
            b.closest(p, f64::INFINITY)
                .map(|c| c.dist)
                .unwrap_or(f64::INFINITY)
        })
        .fold(0.0, f64::max)
}

/// Farthest vertex of the original from the result's surface and vice versa. Seam faces inside the
/// result (separate bodies) are ignored by measuring result vertices only if `welded`.
pub fn hausdorff(result: &Mesh, original: &Mesh, both: bool) -> f64 {
    let d1 = one_sided(original, &Bvh::build(result));
    if both {
        d1.max(one_sided(result, &Bvh::build(original)))
    } else {
        d1
    }
}

pub fn watertight(m: &Mesh) -> bool {
    mesh_topology(m, 1e-9).is_watertight()
}

/// Largest deviation of the proposed placements from the ground truth, after aligning both on
/// part `anchor`: placement_i o scatter_i must equal placement_anchor o scatter_anchor.
pub fn placement_error(
    pieces: &[Mesh],
    sc: &Scattered,
    placements: &[Option<Transform>],
    anchor: usize,
) -> f64 {
    let reference = placements[anchor]
        .expect("anchor placed")
        .after(&sc.scatter[anchor]);
    let mut worst: f64 = 0.0;
    for (i, m) in pieces.iter().enumerate() {
        let Some(p) = placements[i] else { continue };
        let got = p.after(&sc.scatter[i]);
        for &v in &m.positions {
            let (a, b) = (got.apply(v), reference.apply(v));
            worst = worst.max(
                ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt(),
            );
        }
    }
    worst
}
