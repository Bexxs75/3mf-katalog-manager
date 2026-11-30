//! A lighter copy of a model for a 3D view that cannot draw every triangle.
//!
//! Vertex clustering on a uniform grid: every vertex moves to the mean of the vertices in its grid
//! cell, triangles that collapse or repeat are dropped. It keeps the outline and the colour ranges of
//! a mesh, is linear in its size and needs no closed or clean mesh. The result is only for looking at;
//! whoever cuts or exports reads the original again.

use std::collections::{HashMap, HashSet};

use crate::geometry::{RenderGroup, RenderMesh};

/// What [`simplify_to_budget`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Simplification {
    /// Triangles of the meshes as they were read.
    pub source_triangles: usize,
    /// Triangles left for the view.
    pub shown_triangles: usize,
}

impl Simplification {
    pub fn simplified(&self) -> bool {
        self.shown_triangles < self.source_triangles
    }
}

/// Coarser grids tried before giving up on reaching the budget.
const MAX_PASSES: usize = 12;
/// Grid cells per axis that fit into the packed cell key.
const AXIS_CELLS: i64 = (1 << 21) - 1;

/// Reduces `meshes` to at most `budget` triangles in total (as near below it as the grid allows).
/// Meshes within the budget are left untouched. Normals are dropped once positions move; the view
/// computes its own.
pub fn simplify_to_budget(meshes: &mut [RenderMesh], budget: usize) -> Simplification {
    let source_triangles: usize = meshes.iter().map(|m| m.indices.len()).sum();
    let unchanged = Simplification {
        source_triangles,
        shown_triangles: source_triangles,
    };
    if source_triangles <= budget || budget == 0 {
        return unchanged;
    }
    let Some((origin, diagonal, area)) = measure(meshes) else {
        return unchanged;
    };
    // About two triangles per occupied cell of a surface: cell² ≈ 2 · area / budget.
    let mut cell = if area > 0.0 {
        (2.0 * area / budget as f64).sqrt()
    } else {
        diagonal / (budget as f64).cbrt()
    };
    // Enough cells for the key, and never a zero or non-finite cell.
    cell = cell
        .max(diagonal / AXIS_CELLS as f64)
        .max(f64::MIN_POSITIVE);
    if !cell.is_finite() {
        return unchanged;
    }
    let mut best: Option<Vec<RenderMesh>> = None;
    for _ in 0..MAX_PASSES {
        let candidate: Vec<RenderMesh> = meshes.iter().map(|m| cluster(m, origin, cell)).collect();
        let count: usize = candidate.iter().map(|m| m.indices.len()).sum();
        best = Some(candidate);
        if count <= budget {
            break;
        }
        // Triangles fall roughly with the square of the cell size.
        cell *= (count as f64 / budget as f64).sqrt().max(1.1);
    }
    let Some(best) = best else { return unchanged };
    for (mesh, simplified) in meshes.iter_mut().zip(best) {
        *mesh = simplified;
    }
    Simplification {
        source_triangles,
        shown_triangles: meshes.iter().map(|m| m.indices.len()).sum(),
    }
}

/// Lower corner, length of the diagonal and surface area of all meshes; `None` without any vertex.
fn measure(meshes: &[RenderMesh]) -> Option<([f64; 3], f64, f64)> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    let mut area = 0.0;
    for mesh in meshes {
        for p in &mesh.positions {
            for k in 0..3 {
                let v = f64::from(p[k]);
                if v.is_finite() {
                    min[k] = min[k].min(v);
                    max[k] = max[k].max(v);
                }
            }
        }
        for tri in &mesh.indices {
            let [Some(a), Some(b), Some(c)] = tri.map(|i| mesh.positions.get(i as usize)) else {
                continue;
            };
            let u = [0, 1, 2].map(|k| f64::from(b[k]) - f64::from(a[k]));
            let v = [0, 1, 2].map(|k| f64::from(c[k]) - f64::from(a[k]));
            let cross = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let twice = (cross[0] * cross[0] + cross[1] * cross[1] + cross[2] * cross[2]).sqrt();
            if twice.is_finite() {
                area += twice / 2.0;
            }
        }
    }
    if min[0] > max[0] {
        return None;
    }
    let diagonal = ((0..3).map(|k| (max[k] - min[k]).powi(2)).sum::<f64>()).sqrt();
    Some((min, diagonal, area))
}

fn cell_key(p: &[f32; 3], origin: [f64; 3], cell: f64) -> u64 {
    let axis = |k: usize| {
        let v = ((f64::from(p[k]) - origin[k]) / cell).floor();
        // NaN and out-of-range values land in the border cells.
        (if v.is_nan() { 0.0 } else { v }).clamp(0.0, AXIS_CELLS as f64) as u64
    };
    (axis(0) << 42) | (axis(1) << 21) | axis(2)
}

/// One mesh on the grid: merged vertices, without collapsed or repeated triangles, colour ranges kept.
fn cluster(mesh: &RenderMesh, origin: [f64; 3], cell: f64) -> RenderMesh {
    let mut slots: HashMap<u64, u32> = HashMap::new();
    let mut sums: Vec<[f64; 3]> = Vec::new();
    let mut counts: Vec<u32> = Vec::new();
    let remap: Vec<u32> = mesh
        .positions
        .iter()
        .map(|p| {
            let next = sums.len() as u32;
            let slot = *slots.entry(cell_key(p, origin, cell)).or_insert(next);
            if slot == next {
                sums.push([0.0; 3]);
                counts.push(0);
            }
            let sum = &mut sums[slot as usize];
            for k in 0..3 {
                sum[k] += f64::from(p[k]);
            }
            counts[slot as usize] += 1;
            slot
        })
        .collect();

    // Triangle ranges: the colour groups in their order, then whatever they leave out.
    let total = mesh.indices.len();
    let mut ranges: Vec<(usize, usize, Option<Option<usize>>)> = Vec::new();
    let mut covered = 0;
    for group in &mesh.groups {
        let start = (group.start / 3).min(total);
        let end = ((group.start + group.count) / 3).min(total);
        if start != covered || end < start {
            // Groups that do not tile the triangle list in order: keep the triangles, drop the colours.
            ranges.clear();
            covered = 0;
            break;
        }
        ranges.push((start, end, Some(group.color_index)));
        covered = end;
    }
    if covered < total {
        ranges.push((covered, total, None));
    }

    let mut indices = Vec::new();
    let mut groups = Vec::new();
    let mut seen: HashSet<[u32; 3]> = HashSet::new();
    for (start, end, color) in ranges {
        let first = indices.len();
        for tri in &mesh.indices[start..end] {
            let Some(t) = tri
                .iter()
                .map(|&i| remap.get(i as usize).copied())
                .collect::<Option<Vec<u32>>>()
            else {
                continue;
            };
            let (a, b, c) = (t[0], t[1], t[2]);
            if a == b || b == c || a == c {
                continue;
            }
            // Same corners in the same turning order count once; the opposite face stays.
            let canonical = if a < b && a < c {
                [a, b, c]
            } else if b < c {
                [b, c, a]
            } else {
                [c, a, b]
            };
            if seen.insert(canonical) {
                indices.push([a, b, c]);
            }
        }
        if let Some(color_index) = color {
            if indices.len() > first {
                groups.push(RenderGroup {
                    start: first * 3,
                    count: (indices.len() - first) * 3,
                    color_index,
                });
            }
        }
    }

    // Only the vertices some triangle still uses, in first-use order.
    let mut used = vec![u32::MAX; sums.len()];
    let mut positions = Vec::new();
    for tri in &mut indices {
        for i in tri.iter_mut() {
            let slot = *i as usize;
            if used[slot] == u32::MAX {
                used[slot] = positions.len() as u32;
                let n = f64::from(counts[slot].max(1));
                positions.push(sums[slot].map(|s| (s / n) as f32));
            }
            *i = used[slot];
        }
    }

    RenderMesh {
        positions,
        indices,
        normals: None,
        groups,
        object_name: mesh.object_name.clone(),
        build_object: mesh.build_object,
        plate: mesh.plate,
        plate_name: mesh.plate_name.clone(),
        palette: mesh.palette.clone(),
        colors_unresolved: mesh.colors_unresolved,
        paint_simplified: mesh.paint_simplified,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::RenderColor;

    /// A flat `n` × `n` square grid of 2·n² triangles, `size` mm wide.
    fn sheet(n: u32, size: f32) -> RenderMesh {
        let mut positions = Vec::new();
        for y in 0..=n {
            for x in 0..=n {
                positions.push([x as f32 * size / n as f32, y as f32 * size / n as f32, 0.0]);
            }
        }
        let mut indices = Vec::new();
        let at = |x: u32, y: u32| y * (n + 1) + x;
        for y in 0..n {
            for x in 0..n {
                indices.push([at(x, y), at(x + 1, y), at(x + 1, y + 1)]);
                indices.push([at(x, y), at(x + 1, y + 1), at(x, y + 1)]);
            }
        }
        RenderMesh {
            positions,
            indices,
            ..Default::default()
        }
    }

    #[test]
    fn a_mesh_within_the_budget_stays_as_it_is() {
        let mut meshes = vec![sheet(10, 10.0)];
        let before = meshes[0].clone();
        let done = simplify_to_budget(&mut meshes, 1_000);
        assert_eq!(done.source_triangles, 200);
        assert_eq!(done.shown_triangles, 200);
        assert!(!done.simplified());
        assert_eq!(meshes[0], before);
    }

    #[test]
    fn a_large_mesh_comes_down_to_the_budget_and_keeps_its_size() {
        let mut meshes = vec![sheet(300, 100.0)];
        let done = simplify_to_budget(&mut meshes, 10_000);
        assert_eq!(done.source_triangles, 180_000);
        assert!(done.simplified());
        assert!(done.shown_triangles <= 10_000, "{}", done.shown_triangles);
        // Not thrown away either: the view still has a recognisable surface.
        assert!(done.shown_triangles >= 2_000, "{}", done.shown_triangles);
        let mesh = &meshes[0];
        assert_eq!(mesh.indices.len(), done.shown_triangles);
        assert!(mesh.normals.is_none());
        // Every index points at a vertex, and the outline still spans the sheet (within a cell).
        assert!(mesh
            .indices
            .iter()
            .flatten()
            .all(|&i| (i as usize) < mesh.positions.len()));
        let max_x = mesh.positions.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
        let min_x = mesh.positions.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
        assert!(max_x > 95.0 && min_x < 5.0, "{min_x}..{max_x}");
    }

    #[test]
    fn colour_ranges_survive_with_their_colours() {
        let mut mesh = sheet(200, 50.0);
        let half = mesh.indices.len() / 2;
        mesh.palette = vec![RenderColor {
            name: "Rot".into(),
            color: "#ff0000".into(),
            filament: Some(2),
        }];
        mesh.groups = vec![
            RenderGroup {
                start: 0,
                count: half * 3,
                color_index: None,
            },
            RenderGroup {
                start: half * 3,
                count: (mesh.indices.len() - half) * 3,
                color_index: Some(0),
            },
        ];
        let mut meshes = vec![mesh];
        let done = simplify_to_budget(&mut meshes, 5_000);
        assert!(done.simplified());
        let mesh = &meshes[0];
        assert_eq!(mesh.groups.len(), 2);
        assert_eq!(mesh.groups[0].start, 0);
        assert_eq!(mesh.groups[0].color_index, None);
        assert_eq!(mesh.groups[1].start, mesh.groups[0].count);
        assert_eq!(mesh.groups[1].color_index, Some(0));
        assert_eq!(
            mesh.groups[0].count + mesh.groups[1].count,
            mesh.indices.len() * 3
        );
        assert_eq!(mesh.palette.len(), 1);
    }

    #[test]
    fn the_budget_counts_all_meshes_together() {
        let mut meshes = vec![sheet(150, 40.0), sheet(150, 40.0)];
        for p in &mut meshes[1].positions {
            p[0] += 100.0;
        }
        let done = simplify_to_budget(&mut meshes, 8_000);
        assert_eq!(done.source_triangles, 90_000);
        assert!(done.shown_triangles <= 8_000);
        assert!(meshes.iter().all(|m| !m.indices.is_empty()));
    }

    #[test]
    fn broken_groups_and_indices_do_not_panic() {
        let mut mesh = sheet(100, 10.0);
        mesh.groups = vec![RenderGroup {
            start: 300,
            count: 30,
            color_index: Some(0),
        }];
        mesh.indices.push([0, 1, 999_999]);
        let mut meshes = vec![mesh];
        let done = simplify_to_budget(&mut meshes, 1_000);
        assert!(done.shown_triangles <= 1_000);
        assert!(meshes[0].groups.is_empty());
    }
}
