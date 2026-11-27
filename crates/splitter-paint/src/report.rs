//! Checks one `.model` document end to end and counts what it holds. Used by
//! the example and by the tests against real files, so both judge a file the
//! same way.

use crate::islands::islands;
use crate::model_text::{rewrite_paint, scan_objects};
use crate::subdivide::{subdivide, triangle_area, Mesh};
use crate::tree::{decode, encode, Node, State};
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelReport {
    /// Objects that have a mesh.
    pub meshes: usize,
    /// Meshes with at least one paint value.
    pub painted_meshes: usize,
    pub triangles: usize,
    /// Triangles with a paint value.
    pub painted: usize,
    /// Painted triangles whose tree has at least one split.
    pub split: usize,
    pub max_digits: usize,
    pub max_depth: usize,
    /// Paint values that could not be decoded, with the first few messages.
    pub undecodable: usize,
    pub errors: Vec<String>,
    /// Values that `encode(decode(v))` returns unchanged.
    pub identical: usize,
    /// Values that differ only in the case of their digits.
    pub case_only: usize,
    /// Rewriting every value left the whole document byte for byte.
    pub document_identical: bool,
    /// Splits of each kind (index = number of split sides), over all trees.
    pub splits_by_sides: [usize; 4],
    /// Three-side splits with a special side other than 0 cannot occur
    /// (decoding rejects them); one- and two-side splits per special side.
    pub special_sides: [usize; 3],
    /// Vertices that repeat the exact position of an earlier one.
    pub duplicate_vertices: usize,
    /// Triangles after subdivision, without and with closed T-junctions.
    pub leaves: usize,
    pub flat_triangles: usize,
    /// Leaves that had to be split because a neighbour had a midpoint on
    /// their side.
    pub t_junction_leaves: usize,
    /// Open and non-manifold edges before and after subdivision.
    pub open_edges_before: usize,
    pub open_edges_after: usize,
    pub non_manifold_before: usize,
    pub non_manifold_after: usize,
    /// Painted meshes that were closed before but not after subdivision.
    pub meshes_opened: usize,
    /// Largest relative difference between surface area before and after.
    pub area_error: f64,
    /// Largest difference between the area per state from the tree shares
    /// and from the subdivided triangles, relative to the mesh area.
    pub state_area_error: f64,
    /// Surface area per state in mm² (0 = not painted), painted meshes only.
    pub area_by_state: BTreeMap<State, f64>,
    /// Islands per state, painted meshes only.
    pub islands_by_state: BTreeMap<State, usize>,
    /// Islands smaller than 0.05 mm².
    pub tiny_islands: usize,
    pub border_edges: usize,
}

fn edge_census(triangles: &[[u32; 3]]) -> (usize, usize) {
    let mut uses: HashMap<(u32, u32), u32> = HashMap::with_capacity(triangles.len() * 3 / 2);
    for t in triangles {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *uses.entry(if a < b { (a, b) } else { (b, a) }).or_default() += 1;
        }
    }
    (
        uses.values().filter(|n| **n == 1).count(),
        uses.values().filter(|n| **n > 2).count(),
    )
}

fn count_splits(node: &Node, report: &mut ModelReport) {
    if let Node::Split { special, children } = node {
        report.splits_by_sides[children.len() - 1] += 1;
        if children.len() < 4 {
            report.special_sides[usize::from(*special)] += 1;
        }
        children.iter().for_each(|c| count_splits(c, report));
    }
}

/// Analyses the triangle attribute `paint_attribute` of one `.model` text.
pub fn analyze_model(xml: &str, paint_attribute: &str) -> ModelReport {
    let mut report = ModelReport::default();
    for object in scan_objects(xml, paint_attribute) {
        if object.mesh.triangles.is_empty() {
            continue;
        }
        report.meshes += 1;
        report.triangles += object.mesh.triangles.len();
        let mut trees: Vec<Option<Node>> = Vec::with_capacity(object.paint.len());
        for range in &object.paint {
            let Some(range) = range else {
                trees.push(None);
                continue;
            };
            let value = &xml[range.clone()];
            report.painted += 1;
            report.max_digits = report.max_digits.max(value.len());
            match decode(value) {
                Ok(tree) => {
                    let again = encode(&tree);
                    if again == value {
                        report.identical += 1;
                    } else if again.eq_ignore_ascii_case(value) {
                        report.case_only += 1;
                    }
                    if !tree.is_leaf() {
                        report.split += 1;
                        report.max_depth = report.max_depth.max(tree.depth());
                        count_splits(&tree, &mut report);
                    }
                    trees.push(Some(tree));
                }
                Err(error) => {
                    report.undecodable += 1;
                    if report.errors.len() < 5 {
                        let shown: String = value.chars().take(40).collect();
                        report
                            .errors
                            .push(format!("object {}: {error}: {shown}", object.id));
                    }
                    trees.push(None);
                }
            }
        }
        if trees.iter().all(Option::is_none) {
            continue;
        }
        report.painted_meshes += 1;
        let mesh: &Mesh = &object.mesh;
        report.duplicate_vertices += mesh.clone().weld();
        let (open, non_manifold) = edge_census(&mesh.triangles);
        report.open_edges_before += open;
        report.non_manifold_before += non_manifold;

        report.leaves += subdivide(mesh, &trees, false).triangles.len();
        let flat = subdivide(mesh, &trees, true);
        report.flat_triangles += flat.triangles.len();
        report.t_junction_leaves += flat.t_junction_leaves;
        let (open_after, non_manifold_after) = edge_census(&flat.triangles);
        report.open_edges_after += open_after;
        report.non_manifold_after += non_manifold_after;
        if open == 0 && non_manifold == 0 && (open_after != 0 || non_manifold_after != 0) {
            report.meshes_opened += 1;
        }

        let mut expected: BTreeMap<State, f64> = BTreeMap::new();
        let mut total = 0.0;
        for (i, t) in mesh.triangles.iter().enumerate() {
            let area = triangle_area(&mesh.vertices, *t);
            total += area;
            match &trees[i] {
                None => *expected.entry(0).or_default() += area,
                Some(tree) => {
                    for (state, share) in tree.area_shares() {
                        *expected.entry(state).or_default() += area * share;
                    }
                }
            }
        }
        let by_state = flat.area_by_state();
        let flat_total: f64 = by_state.iter().map(|(_, area)| area).sum();
        if total > 0.0 {
            report.area_error = report.area_error.max((flat_total - total).abs() / total);
            for (state, area) in &by_state {
                let want = expected.get(state).copied().unwrap_or(0.0);
                report.state_area_error = report.state_area_error.max((area - want).abs() / total);
            }
        }
        for (state, area) in by_state {
            *report.area_by_state.entry(state).or_default() += area;
        }
        let grouped = islands(&flat);
        report.border_edges += grouped.border_edges;
        for island in &grouped.islands {
            *report.islands_by_state.entry(island.state).or_default() += 1;
            if island.area < 0.05 {
                report.tiny_islands += 1;
            }
        }
    }
    let rewritten = rewrite_paint(xml, paint_attribute, |value| match decode(value) {
        Ok(tree) => encode(&tree),
        Err(_) => value.to_owned(),
    });
    report.document_identical = rewritten == xml;
    report
}
