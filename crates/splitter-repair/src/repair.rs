//! Automatic repair with a step log and a before/after assessment.

use crate::check::{self, check, CheckOptions, CheckReport};
use crate::geom::*;
use crate::holes;
use crate::topo::{self, NONE};
use splitter_mesh::Mesh;
use std::collections::HashMap;

/// Which holes to close.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum HoleFill {
    /// Leave holes open.
    None,
    /// Close loops with at most `max_edges` edges (and, if set, at most `max_length` mm
    /// perimeter) whose patch passes the quality check (no folds, not strongly warped).
    Small {
        max_edges: usize,
        max_length: Option<f64>,
    },
    /// Close every closed loop; big loops get a centre fan, folds are only reported.
    All,
}

#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct RepairOptions {
    /// Weld vertices closer than this (mm).
    pub weld_tolerance: f64,
    pub remove_degenerate: bool,
    pub remove_duplicate_faces: bool,
    pub fix_nonmanifold: bool,
    pub fix_orientation: bool,
    pub fill_holes: HoleFill,
    /// Remove loose parts smaller than this volume (mm³).
    pub min_part_volume: Option<f64>,
    /// Remove loose parts smaller than this share (%) of the total volume.
    pub min_part_percent: Option<f64>,
    /// What to do with self-intersections that remain after the local repair.
    pub self_intersections: Intersections,
    /// Options for the before/after reports.
    pub check: CheckOptions,
}

impl Default for RepairOptions {
    fn default() -> Self {
        RepairOptions {
            weld_tolerance: 1e-5,
            remove_degenerate: true,
            remove_duplicate_faces: true,
            fix_nonmanifold: true,
            fix_orientation: true,
            fill_holes: HoleFill::Small {
                max_edges: 100,
                max_length: None,
            },
            min_part_volume: None,
            min_part_percent: None,
            self_intersections: Intersections::Keep,
            check: CheckOptions::default(),
        }
    }
}

/// Handling of self-intersections (overlapping parts or a surface piercing itself).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub enum Intersections {
    /// Only report them.
    Keep,
    /// Merge overlapping closed parts with a boolean union (needs a [`UnionKernel`], see
    /// [`repair_with`]); parts that still pierce themselves are left as they are.
    Union,
    /// Rebuild the whole model with voxels (always closed, colours transferred).
    Voxel(crate::voxel::VoxelOptions),
    /// Union first; if self-intersections remain, rebuild with voxels.
    UnionThenVoxel(crate::voxel::VoxelOptions),
}

/// Boolean union provided by the geometry kernel (e.g. `splitter-kernel` with Manifold).
/// Inputs are closed, outward-oriented parts; the result must keep triangle attributes.
pub trait UnionKernel {
    fn union_all(&self, parts: &[Mesh]) -> Result<Mesh, String>;
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct RepairStep {
    pub name: &'static str,
    /// Number of elements changed (meaning per step, see `note`).
    pub changed: usize,
    pub note: String,
}

/// How much the repair changed the model; `risky` flags results that deserve a look.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Assessment {
    pub volume_before: f64,
    pub volume_after: f64,
    /// Relative change of |volume| in percent (open input: indicative only).
    pub volume_change_percent: f64,
    /// Largest change of a bounding-box side (mm).
    pub bbox_change: f64,
    /// Largest vertex move caused by welding (mm).
    pub max_vertex_shift: f64,
    pub triangles_before: usize,
    pub triangles_after: usize,
    pub triangles_added: usize,
    pub triangles_removed: usize,
    pub holes_filled: usize,
    pub holes_skipped: usize,
    pub parts_removed: usize,
    pub watertight_after: bool,
    pub risky: bool,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct RepairResult {
    pub mesh: Mesh,
    pub before: CheckReport,
    pub after: CheckReport,
    pub steps: Vec<RepairStep>,
    pub assessment: Assessment,
}

pub(crate) fn ensure_attr(m: &mut Mesh) {
    if m.tri_attr.len() != m.triangles.len() {
        m.tri_attr = vec![0; m.triangles.len()];
    }
}

fn retain_tris(m: &mut Mesh, keep: &[bool]) -> usize {
    let mut tris = Vec::with_capacity(m.triangles.len());
    let mut attr = Vec::with_capacity(m.triangles.len());
    for t in 0..m.triangles.len() {
        if keep[t] {
            tris.push(m.triangles[t]);
            attr.push(m.tri_attr[t]);
        }
    }
    let removed = m.triangles.len() - tris.len();
    m.triangles = tris;
    m.tri_attr = attr;
    removed
}

/// Repairs a copy of `mesh`; the input stays untouched, so the caller can always
/// discard the result after looking at the [`Assessment`].
pub fn repair(mesh: &Mesh, opt: &RepairOptions) -> RepairResult {
    repair_with(mesh, opt, None)
}

/// [`repair`] with an optional union kernel for [`Intersections::Union`].
pub fn repair_with(
    mesh: &Mesh,
    opt: &RepairOptions,
    kernel: Option<&dyn UnionKernel>,
) -> RepairResult {
    let before = check(mesh, &opt.check);
    let mut steps = Vec::new();
    let mut notes = Vec::new();
    let mut added_total = 0usize;
    let mut removed_total = 0usize;

    // 1. Weld.
    let (mut m, merged, max_shift) = topo::weld(mesh, opt.weld_tolerance);
    ensure_attr(&mut m);
    steps.push(RepairStep {
        name: "weld",
        changed: merged,
        note: format!(
            "vertices merged (tolerance {} mm, max shift {:.3e} mm)",
            opt.weld_tolerance, max_shift
        ),
    });

    // 2. Degenerate triangles.
    if opt.remove_degenerate {
        let (removed, split) = fix_degenerate(&mut m, opt.weld_tolerance, opt.check.min_area);
        removed_total += removed;
        added_total += split;
        steps.push(RepairStep {
            name: "degenerate",
            changed: removed,
            note: format!("zero-area triangles removed, {split} neighbours split at T-junctions"),
        });
    }

    // 3. Duplicate faces.
    if opt.remove_duplicate_faces {
        let removed = remove_duplicates(&mut m);
        removed_total += removed;
        steps.push(RepairStep {
            name: "duplicates",
            changed: removed,
            note: "duplicate faces removed (opposite pairs = inner walls removed both)".into(),
        });
    }

    // 4. Non-manifold edges/vertices.
    if opt.fix_nonmanifold {
        let adj = topo::adjacency(&m);
        let nm_edges = adj.nonmanifold.len();
        let added = topo::split_fans(&mut m, &adj.opp);
        steps.push(RepairStep {
            name: "nonmanifold",
            changed: added,
            note: format!(
                "vertices duplicated to separate fans ({nm_edges} non-manifold edges before)"
            ),
        });
    }

    // 5. Consistent orientation.
    if opt.fix_orientation {
        let adj = topo::adjacency(&m);
        let (flip, conflicts) = topo::orientation_flips(&m, &adj.opp);
        let mut n = 0;
        for (t, f) in flip.iter().enumerate() {
            if *f {
                topo::flip_triangle(&mut m.triangles[t]);
                n += 1;
            }
        }
        steps.push(RepairStep {
            name: "orientation",
            changed: n,
            note: format!(
                "triangles flipped for consistency ({conflicts} non-orientable conflicts)"
            ),
        });
        if conflicts > 0 {
            notes.push(format!("{conflicts} non-orientable spots remain"));
        }
    }

    // 6. Holes.
    let (filled, skipped, open_chains, folds, min_q) =
        fill_holes(&mut m, &opt.fill_holes, &mut added_total);
    if opt.fill_holes != HoleFill::None {
        steps.push(RepairStep {
            name: "holes",
            changed: filled,
            note: format!(
                "holes closed, {skipped} skipped, {open_chains} open boundary chains, {folds} folded patch triangles, worst patch triangle quality {min_q:.3}"
            ),
        });
    }
    if folds > 0 {
        notes.push(format!(
            "{folds} patch triangles face against their hole normal"
        ));
    }

    // 7. Outward orientation per part (respecting nesting) and small parts.
    let mut parts_removed = 0;
    {
        let adj = topo::adjacency(&m);
        let (comp, ncomp) = topo::components(&m, &adj.opp);
        let mut comp_open = vec![false; ncomp];
        for (h, &o) in adj.opp.iter().enumerate() {
            if o == NONE {
                comp_open[comp[h / 3] as usize] = true;
            }
        }
        if opt.fix_orientation {
            let vols = topo::component_volumes(&m, &comp, ncomp);
            let containers = check::nesting(&m, &comp, ncomp, &comp_open);
            let wrong = check::inverted_parts(&vols, &containers);
            let mut n = 0;
            for t in 0..m.triangles.len() {
                if wrong[comp[t] as usize] {
                    topo::flip_triangle(&mut m.triangles[t]);
                    n += 1;
                }
            }
            steps.push(RepairStep {
                name: "outward",
                changed: wrong.iter().filter(|w| **w).count(),
                note: format!("parts turned outward ({n} triangles)"),
            });
        }
        if opt.min_part_volume.is_some() || opt.min_part_percent.is_some() {
            let vols = topo::component_volumes(&m, &comp, ncomp);
            let total: f64 = vols.iter().map(|v| v.abs()).sum();
            let mut limit = opt.min_part_volume.unwrap_or(0.0);
            if let Some(p) = opt.min_part_percent {
                limit = limit.max(total * p / 100.0);
            }
            let drop: Vec<bool> = vols.iter().map(|v| v.abs() < limit).collect();
            parts_removed = drop.iter().filter(|d| **d).count();
            if parts_removed == ncomp && ncomp > 0 {
                notes.push("all parts are below the size limit; nothing removed".into());
                parts_removed = 0;
            } else {
                let keep: Vec<bool> = (0..m.triangles.len())
                    .map(|t| !drop[comp[t] as usize])
                    .collect();
                removed_total += retain_tris(&mut m, &keep);
            }
            steps.push(RepairStep {
                name: "small_parts",
                changed: parts_removed,
                note: format!("loose parts below {limit:.4} mm³ removed"),
            });
        }
    }
    topo::compact(&mut m);
    if opt.self_intersections != Intersections::Keep {
        resolve_intersections(
            &mut m,
            &opt.self_intersections,
            kernel,
            &mut steps,
            &mut notes,
        );
    }
    if mesh.tri_attr.is_empty() && m.tri_attr.iter().all(|&a| a == 0) {
        m.tri_attr.clear();
    }

    // After-report on the result's own index topology (touching copies stay separate).
    let after_opt = CheckOptions {
        weld_tolerance: -1.0,
        ..opt.check.clone()
    };
    let after = check(&m, &after_opt);

    let vb = before.signed_volume.abs();
    let va = after.signed_volume.abs();
    let volume_change_percent = if vb > 0.0 {
        (va - vb) / vb * 100.0
    } else {
        0.0
    };
    let mut bbox_change: f64 = 0.0;
    for k in 0..3 {
        bbox_change = bbox_change
            .max((before.bbox_min[k] - after.bbox_min[k]).abs())
            .max((before.bbox_max[k] - after.bbox_max[k]).abs());
    }
    let diag = norm(sub(before.bbox_max, before.bbox_min)).max(1e-12);
    if !after.watertight {
        notes.push("result is not watertight".into());
    }
    if before.watertight && volume_change_percent.abs() > 1.0 {
        notes.push(format!("volume changed by {volume_change_percent:.2} %"));
    }
    let risky = folds > 0
        || (before.watertight && volume_change_percent.abs() > 1.0)
        || bbox_change > 0.01 * diag
        || !after.watertight;
    let assessment = Assessment {
        volume_before: vb,
        volume_after: va,
        volume_change_percent,
        bbox_change,
        max_vertex_shift: max_shift,
        triangles_before: mesh.triangles.len(),
        triangles_after: m.triangles.len(),
        triangles_added: added_total,
        triangles_removed: removed_total,
        holes_filled: filled,
        holes_skipped: skipped,
        parts_removed,
        watertight_after: after.watertight,
        risky,
        notes,
    };
    RepairResult {
        mesh: m,
        before,
        after,
        steps,
        assessment,
    }
}

/// Removes zero-area triangles. Collinear triangles whose middle corner lies on the
/// neighbour's edge (T-junction) split that neighbour instead of leaving a crack.
/// Returns (triangles removed, triangles added by splits).
fn fix_degenerate(m: &mut Mesh, tol: f64, min_area: f64) -> (usize, usize) {
    let mut removed = 0;
    let mut added = 0;
    for _pass in 0..4 {
        let nt = m.triangles.len();
        let adj = topo::adjacency(m);
        let mut keep = vec![true; nt];
        let mut touched = vec![false; nt];
        let mut collapse: Vec<(u32, u32)> = Vec::new();
        let mut new_tris: Vec<([u32; 3], u32)> = Vec::new();
        let mut any = false;
        for t in 0..nt {
            let tr = m.triangles[t];
            if tr[0] == tr[1] || tr[1] == tr[2] || tr[0] == tr[2] {
                keep[t] = false;
                any = true;
                continue;
            }
            let [a, b, c] = m.corners(t);
            if tri_area(a, b, c) >= min_area || touched[t] {
                continue;
            }
            any = true;
            let len = [dist2(a, b).sqrt(), dist2(b, c).sqrt(), dist2(c, a).sqrt()];
            let longest = (0..3)
                .max_by(|&i, &j| len[i].total_cmp(&len[j]).then(j.cmp(&i)))
                .unwrap();
            let shortest = (0..3)
                .min_by(|&i, &j| len[i].total_cmp(&len[j]).then(i.cmp(&j)))
                .unwrap();
            if len[shortest] <= tol.max(1e-9 * len[longest]) {
                // Nearly coincident corners: merge them.
                let (u, v) = (tr[shortest], tr[(shortest + 1) % 3]);
                collapse.push((u.max(v), u.min(v)));
                keep[t] = false;
                touched[t] = true;
                continue;
            }
            let h = (3 * t + longest) as u32;
            let o = adj.opp[h as usize];
            keep[t] = false;
            touched[t] = true;
            if o == NONE {
                continue;
            }
            let tn = (o / 3) as usize;
            if touched[tn] || !keep[tn] {
                // Neighbour already changed in this pass: retry next pass.
                keep[t] = true;
                touched[t] = false;
                continue;
            }
            let mid = tr[(longest + 2) % 3];
            let n = m.triangles[tn];
            let i = (o % 3) as usize;
            let (p, q, r) = (n[i], n[(i + 1) % 3], n[(i + 2) % 3]);
            keep[tn] = false;
            touched[tn] = true;
            let attr = m.tri_attr[tn];
            new_tris.push(([p, mid, r], attr));
            new_tris.push(([mid, q, r], attr));
        }
        if !any {
            break;
        }
        removed += keep.iter().filter(|k| !**k).count();
        retain_tris(m, &keep);
        for (t, a) in new_tris {
            m.triangles.push(t);
            m.tri_attr.push(a);
            added += 1;
        }
        // Net: each split replaces one neighbour by two triangles.
        if !collapse.is_empty() {
            let mut map: Vec<u32> = (0..m.positions.len() as u32).collect();
            for (from, to) in collapse {
                let mut r = to;
                while map[r as usize] != r {
                    r = map[r as usize];
                }
                if r != from {
                    map[from as usize] = r;
                }
            }
            for t in &mut m.triangles {
                for v in t.iter_mut() {
                    let mut r = *v;
                    while map[r as usize] != r {
                        r = map[r as usize];
                    }
                    *v = r;
                }
            }
        }
    }
    // Neighbours replaced by splits were counted as removed; report net values.
    let neighbours = added / 2;
    (removed - neighbours, added - neighbours)
}

/// Removes duplicate faces: same orientation → keep the first; opposite orientation
/// → drop the pair (an inner double wall between two touching solids).
pub(crate) fn remove_duplicates(m: &mut Mesh) -> usize {
    remove_duplicate_faces(m, true)
}

/// Drops back-to-back face pairs and, with `repeats`, all but one copy of faces repeated with
/// the same orientation.
pub(crate) fn remove_duplicate_faces(m: &mut Mesh, repeats: bool) -> usize {
    let nt = m.triangles.len();
    let mut groups: HashMap<[u32; 3], Vec<u32>> = HashMap::new();
    for t in 0..nt {
        let mut k = m.triangles[t];
        k.sort_unstable();
        groups.entry(k).or_default().push(t as u32);
    }
    let mut keep = vec![true; nt];
    let canon = |t: [u32; 3]| -> bool {
        // true for even permutation of the sorted key
        let i = t
            .iter()
            .position(|&x| x == *t.iter().min().unwrap())
            .unwrap();
        t[(i + 1) % 3] < t[(i + 2) % 3]
    };
    let mut keys: Vec<&[u32; 3]> = groups.keys().collect();
    keys.sort_unstable();
    for k in keys {
        let g = &groups[k];
        if g.len() < 2 {
            continue;
        }
        let (mut pos, mut neg): (Vec<u32>, Vec<u32>) =
            g.iter().partition(|&&t| canon(m.triangles[t as usize]));
        pos.sort_unstable();
        neg.sort_unstable();
        // Cancel opposite pairs.
        let pairs = pos.len().min(neg.len());
        for i in 0..pairs {
            keep[pos[i] as usize] = false;
            keep[neg[i] as usize] = false;
        }
        // Of the remaining same-orientation copies keep one.
        let rest: Vec<u32> = pos[pairs..]
            .iter()
            .chain(neg[pairs..].iter())
            .copied()
            .collect();
        if repeats {
            for &t in rest.iter().skip(1) {
                keep[t as usize] = false;
            }
        }
    }
    retain_tris(m, &keep)
}

/// Fills boundary loops. Returns (filled, skipped, open chains, folded patch triangles,
/// worst patch triangle quality).
fn fill_holes(
    m: &mut Mesh,
    mode: &HoleFill,
    added: &mut usize,
) -> (usize, usize, usize, usize, f64) {
    if *mode == HoleFill::None {
        return (0, 0, 0, 0, 1.0);
    }
    let mut min_q: f64 = 1.0;
    let adj = topo::adjacency(m);
    let loops = topo::boundary_loops(m, &adj.opp);
    let edges: std::collections::HashSet<(u32, u32)> = if loops.is_empty() {
        Default::default()
    } else {
        m.triangles
            .iter()
            .flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])])
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect()
    };
    let (mut filled, mut skipped, mut open, mut folds) = (0, 0, 0, 0);
    for lp in loops {
        if !lp.closed || lp.verts.len() < 3 {
            open += 1;
            continue;
        }
        let n = lp.verts.len();
        let length: f64 = (0..n)
            .map(|k| {
                norm(sub(
                    m.positions[lp.verts[(k + 1) % n] as usize],
                    m.positions[lp.verts[k] as usize],
                ))
            })
            .sum();
        if let HoleFill::Small {
            max_edges,
            max_length,
        } = mode
        {
            if n > *max_edges || max_length.is_some_and(|l| length > l) {
                skipped += 1;
                continue;
            }
        }
        // Patch polygon runs against the boundary direction.
        let q: Vec<u32> = lp.verts.iter().rev().copied().collect();
        let pts: Vec<V3> = q.iter().map(|&v| m.positions[v as usize]).collect();
        let mut patch = holes::triangulate_with(&pts, |i, j| {
            let (a, b) = (q[i], q[j]);
            edges.contains(&(a.min(b), a.max(b)))
        });
        if patch.duplicate_edges > 0 {
            // Every diagonal choice would duplicate an edge: a centre fan adds none.
            patch = holes::fan(&pts);
        }
        if matches!(mode, HoleFill::Small { .. }) && (patch.folded > 0 || patch.non_planarity > 0.5)
        {
            skipped += 1;
            continue;
        }
        folds += patch.folded;
        min_q = min_q.min(patch.min_quality);
        // Attribute: neighbour across a loop edge, else the loop's most common attribute.
        let edge_attr = |a: usize| -> u32 {
            let e = (2 * n - 2 - a) % n;
            m.tri_attr[lp.tris[e] as usize]
        };
        let mut counts: HashMap<u32, usize> = HashMap::new();
        for &t in &lp.tris {
            *counts.entry(m.tri_attr[t as usize]).or_insert(0) += 1;
        }
        let majority = counts
            .iter()
            .max_by(|a, b| a.1.cmp(b.1).then(b.0.cmp(a.0)))
            .map(|x| *x.0)
            .unwrap_or(0);
        let center_id = patch.center.map(|c| {
            m.positions.push(c);
            (m.positions.len() - 1) as u32
        });
        let mut new: Vec<([u32; 3], u32)> = Vec::with_capacity(patch.tris.len());
        for t in &patch.tris {
            let mut attr = None;
            for i in 0..3 {
                let (x, y) = (t[i] as usize, t[(i + 1) % 3] as usize);
                if x < n && y < n && y == (x + 1) % n {
                    attr = Some(edge_attr(x));
                    break;
                }
            }
            let map = |i: u32| {
                if i as usize == n {
                    center_id.unwrap()
                } else {
                    q[i as usize]
                }
            };
            new.push((t.map(map), attr.unwrap_or(majority)));
        }
        for (t, a) in new {
            m.triangles.push(t);
            m.tri_attr.push(a);
            *added += 1;
        }
        filled += 1;
    }
    (filled, skipped, open, folds, min_q)
}

fn has_intersections(m: &Mesh) -> bool {
    check::self_intersections(m, 0).count > 0
}

fn resolve_intersections(
    m: &mut Mesh,
    mode: &Intersections,
    kernel: Option<&dyn UnionKernel>,
    steps: &mut Vec<RepairStep>,
    notes: &mut Vec<String>,
) {
    if !has_intersections(m) {
        return;
    }
    let (use_union, voxel) = match mode {
        Intersections::Keep => return,
        Intersections::Union => (true, None),
        Intersections::Voxel(v) => (false, Some(v)),
        Intersections::UnionThenVoxel(v) => (true, Some(v)),
    };
    if use_union {
        match kernel {
            None => notes.push("union requested but no kernel given".into()),
            Some(k) => {
                let adj = topo::adjacency(m);
                let (comp, ncomp) = topo::components(m, &adj.opp);
                let mut parts = vec![Mesh::default(); ncomp];
                let mut maps: Vec<std::collections::HashMap<u32, u32>> =
                    vec![Default::default(); ncomp];
                for t in 0..m.triangles.len() {
                    let c = comp[t] as usize;
                    let (p, map) = (&mut parts[c], &mut maps[c]);
                    let tri = m.triangles[t].map(|v| {
                        *map.entry(v).or_insert_with(|| {
                            p.positions.push(m.positions[v as usize]);
                            (p.positions.len() - 1) as u32
                        })
                    });
                    p.triangles.push(tri);
                    p.tri_attr.push(m.tri_attr.get(t).copied().unwrap_or(0));
                }
                match k.union_all(&parts) {
                    Ok(u) => {
                        steps.push(RepairStep {
                            name: "union",
                            changed: ncomp,
                            note: format!("{ncomp} parts united, {} triangles", u.triangles.len()),
                        });
                        *m = u;
                        if m.tri_attr.len() != m.triangles.len() {
                            m.tri_attr = vec![0; m.triangles.len()];
                        }
                    }
                    Err(e) => notes.push(format!("union failed: {e}")),
                }
            }
        }
    }
    if let Some(v) = voxel {
        if has_intersections(m) {
            match crate::voxel::voxel_remesh(m, v) {
                Ok(r) => {
                    steps.push(RepairStep {
                        name: "voxel",
                        changed: r.mesh.triangles.len(),
                        note: format!(
                            "rebuilt with voxels of {:.3} mm (self-intersections)",
                            r.report.voxel_size
                        ),
                    });
                    *m = r.mesh;
                    if m.tri_attr.len() != m.triangles.len() {
                        m.tri_attr = vec![0; m.triangles.len()];
                    }
                }
                Err(e) => notes.push(format!("voxel rebuild failed: {e}")),
            }
        }
    }
}
