//! Independent checks of a split result. They do not use the bookkeeping of the split, only
//! the meshes of the parts.

use std::collections::HashMap;

use splitter_mesh::{Mesh, Topology};

use crate::islands::Islands;
use crate::split::{winding, SplitResult};

/// Result of [`check_partition`]. All counters are 0 for a correct split.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PartitionCheck {
    /// Split parts with an edge that is not shared by exactly two triangles in opposite
    /// directions.
    pub open_parts: usize,
    /// Input triangles that are in no part.
    pub missing_outer: usize,
    /// Input triangles that are in more than one part.
    pub duplicate_outer: usize,
    /// Outer triangles whose corners are not where the input triangle has them, or whose
    /// colour differs.
    pub altered_outer: usize,
    /// Cut-face triangles without the same triangle, reversed, in the parts. Not 0 when keys
    /// have play.
    pub unmatched_cut_triangles: usize,
    /// `|input volume - (parts + clearance)|` relative to the input volume.
    pub volume_error: f64,
    /// Largest relative difference of the outer area of one colour.
    pub area_error: f64,
    /// Parts with cut faces and clearly negative volume (a cut face outside the body).
    pub negative_parts: usize,
}

impl PartitionCheck {
    /// The parts are closed, contain the input surface exactly once and their cut faces
    /// cancel in pairs: put together they are the input again.
    pub fn is_exact(&self) -> bool {
        self.open_parts == 0
            && self.missing_outer == 0
            && self.duplicate_outer == 0
            && self.altered_outer == 0
            && self.unmatched_cut_triangles == 0
            && self.negative_parts == 0
            && self.volume_error < 1e-9
            && self.area_error < 1e-9
    }
}

type TriKey = [u64; 9];

fn tri_key(mesh: &Mesh, t: usize, reversed: bool) -> TriKey {
    let mut c = mesh.corners(t);
    if reversed {
        c.swap(1, 2);
    }
    let bits = |p: [f64; 3]| p.map(|x| (x + 0.0).to_bits());
    let b = [bits(c[0]), bits(c[1]), bits(c[2])];
    let first = (0..3).min_by_key(|&k| b[k]).unwrap_or(0);
    let mut key = [0u64; 9];
    for k in 0..3 {
        key[3 * k..3 * k + 3].copy_from_slice(&b[(first + k) % 3]);
    }
    key
}

/// Checks that the parts of `result` are a partition of `mesh` (painted with the colours of
/// `islands`). Pieces passed through unsplit are checked for their triangles only.
pub fn check_partition(mesh: &Mesh, islands: &Islands, result: &SplitResult) -> PartitionCheck {
    let mut out = PartitionCheck::default();
    let nt = mesh.triangles.len();
    let mut seen = vec![0u32; nt];
    let mut cut: HashMap<TriKey, i64> = HashMap::new();
    let mut area_in: HashMap<u32, f64> = HashMap::new();
    let mut area_out: HashMap<u32, f64> = HashMap::new();
    for t in 0..nt {
        *area_in.entry(islands.colors[t]).or_default() += mesh.triangle_area(t);
    }
    let mut split_volume = 0.0;
    for part in &result.parts {
        let m = &part.mesh;
        if !part.unsplit {
            let topo = Topology::build(m);
            let closed = (0..topo.edge_count() as u32)
                .all(|e| topo.edge_valence(e) == 2 && !topo.is_inconsistent(e));
            if !closed || !m.is_valid_indexing() {
                out.open_parts += 1;
            }
            let v = m.signed_volume();
            split_volume += v;
            // A part without cut faces is a piece of the input as it was.
            if part.outer_triangles < m.triangles.len()
                && v < -crate::split::flat_tolerance(m.surface_area())
            {
                out.negative_parts += 1;
            }
        }
        for (i, &s) in part.source_triangles.iter().enumerate() {
            let Some(count) = seen.get_mut(s as usize) else {
                out.altered_outer += 1;
                continue;
            };
            *count += 1;
            if tri_key(m, i, false) != tri_key(mesh, s as usize, false)
                || m.attr(i) != islands.colors[s as usize]
            {
                out.altered_outer += 1;
            }
            *area_out.entry(m.attr(i)).or_default() += m.triangle_area(i);
        }
        for i in part.outer_triangles..m.triangles.len() {
            *cut.entry(tri_key(m, i, false)).or_default() += 1;
            *cut.entry(tri_key(m, i, true)).or_default() -= 1;
        }
    }
    out.missing_outer = seen.iter().filter(|&&c| c == 0).count();
    out.duplicate_outer = seen.iter().filter(|&&c| c > 1).count();
    out.unmatched_cut_triangles = cut.values().filter(|&&c| c > 0).map(|&c| c as usize).sum();
    let target = result.report.input_volume;
    out.volume_error = (target - split_volume - result.report.clearance_volume).abs()
        / target.abs().max(f64::MIN_POSITIVE);
    for (c, a) in &area_in {
        let b = area_out.get(c).copied().unwrap_or(0.0);
        out.area_error = out.area_error.max((a - b).abs() / a.max(f64::MIN_POSITIVE));
    }
    out
}

/// Result of [`sample_winding`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WindingCheck {
    pub samples: usize,
    /// Samples inside the input that lie in exactly one part.
    pub inside_ok: usize,
    /// Samples outside the input that lie in no part.
    pub outside_ok: usize,
    /// Samples too close to a surface to judge.
    pub skipped: usize,
    /// Samples inside the input that lie in no part or in several, or outside and in a part:
    /// a cut face has left the solid or folds over itself there.
    pub bad: usize,
}

/// Geometric spot check: random points in the bounding box must lie in exactly one part if
/// they are inside the input and in none otherwise. This finds cut faces that leave the
/// solid, which the exact bookkeeping of [`check_partition`] cannot see. Slow: every sample
/// visits every triangle. Unsplit pieces must not be present.
pub fn sample_winding(
    mesh: &Mesh,
    result: &SplitResult,
    samples: usize,
    seed: u64,
) -> WindingCheck {
    let mut out = WindingCheck {
        samples,
        ..Default::default()
    };
    let Some((lo, hi)) = mesh.bounding_box() else {
        return out;
    };
    // 10 % margin on every side, so that box-shaped models also get points outside.
    let pad = [0, 1, 2].map(|k| 0.1 * (hi[k] - lo[k]));
    let lo = [0, 1, 2].map(|k| lo[k] - pad[k]);
    let hi = [0, 1, 2].map(|k| hi[k] + pad[k]);
    let mut state = seed | 1;
    let mut rnd = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let clear = |w: f64| (w - w.round()).abs() < 0.2;
    for _ in 0..samples {
        let p = [0, 1, 2].map(|k| lo[k] + (hi[k] - lo[k]) * rnd());
        let w0 = winding(&mesh.positions, mesh.triangles.iter().copied(), p);
        if !clear(w0) {
            out.skipped += 1;
            continue;
        }
        let mut in_parts = 0;
        let mut judged = true;
        let mut proper = true;
        for part in result.parts.iter().filter(|p| !p.unsplit) {
            let w = winding(&part.mesh.positions, part.mesh.triangles.iter().copied(), p);
            if !clear(w) {
                judged = false;
                break;
            }
            match w.round() as i64 {
                0 => {}
                1 => in_parts += 1,
                _ => proper = false,
            }
        }
        if !judged {
            out.skipped += 1;
            continue;
        }
        let inside = w0.round() as i64 == 1;
        if proper && inside && in_parts == 1 {
            out.inside_ok += 1;
        } else if proper && !inside && in_parts == 0 {
            out.outside_ok += 1;
        } else {
            out.bad += 1;
        }
    }
    out
}
