#![allow(dead_code)]

pub mod real;

use splitter_colorsplit::{
    check_partition, find_islands, split_by_color, IslandConfig, Islands, SplitConfig, SplitResult,
};
use splitter_mesh::Mesh;

pub fn centroid(m: &Mesh, t: usize) -> [f64; 3] {
    let [a, b, c] = m.corners(t);
    [
        (a[0] + b[0] + c[0]) / 3.0,
        (a[1] + b[1] + c[1]) / 3.0,
        (a[2] + b[2] + c[2]) / 3.0,
    ]
}

pub fn paint(mut m: Mesh, f: impl Fn([f64; 3]) -> u32) -> Mesh {
    m.tri_attr = (0..m.triangles.len()).map(|t| f(centroid(&m, t))).collect();
    m
}

pub fn keep_all() -> IslandConfig {
    IslandConfig {
        min_island_area: 0.0,
        ..Default::default()
    }
}

/// Islands without crumb merging, split, and the exact partition check.
pub fn split_exact(mesh: &Mesh, cfg: &SplitConfig) -> (Islands, SplitResult) {
    let islands = find_islands(mesh, &keep_all());
    let result = split_by_color(mesh, &islands, cfg).expect("split");
    let check = check_partition(mesh, &islands, &result);
    assert!(check.is_exact(), "{check:?}\n{:?}", result.report);
    for (i, p) in result.parts.iter().enumerate() {
        assert!(p.watertight && !p.unsplit, "part {i}");
        assert_eq!(p.source_triangles.len(), p.outer_triangles);
        assert_eq!(p.cut_ids.len(), p.mesh.triangles.len() - p.outer_triangles);
        assert!((p.mesh.signed_volume() - p.volume).abs() <= 1e-9 * p.volume.abs().max(1.0));
    }
    (islands, result)
}

/// Deterministic pseudo-random numbers in 0..1.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
}
