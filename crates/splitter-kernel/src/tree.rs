//! Several cuts in a row: every plane is applied to every current leaf it passes through, the
//! result is a binary tree of pieces.

use std::collections::BTreeMap;

use splitter_mesh::Mesh;

use crate::holes::HoleFillReport;
use crate::kernel::SplitDiagnostics;
use crate::split::{finish_split, CutFace, EngineError, KernelUsed, Splitter};
use crate::{CutRegion, Piece, Plane, Side};

#[derive(Debug, Clone)]
pub struct CutNode {
    pub parent: Option<usize>,
    /// `[below, above]` children if a cut divided this node.
    pub children: Option<[usize; 2]>,
    /// Index of the plane that divided this node.
    pub cut: Option<usize>,
    /// Side of the parent's plane this node lies on (`None` for the root).
    pub side: Option<Side>,
    /// The mesh, kept for leaves only.
    pub piece: Option<Piece>,
    /// Signed volume in mm³ and triangle count of the node's piece.
    pub volume: f64,
    pub triangles: usize,
    /// Open/non-manifold/inconsistent edges of the node's piece.
    pub defects: usize,
    /// Kernel that divided this node.
    pub kernel: Option<KernelUsed>,
}

/// Result of [`Splitter::split_multi`].
#[derive(Debug, Clone)]
pub struct CutTree {
    /// Node 0 is the (prepared) input.
    pub nodes: Vec<CutNode>,
    pub planes: Vec<Plane>,
    /// All cut faces, ordered by number; areas and `pieces` refer to the final leaves.
    pub faces: Vec<CutFace>,
    pub holes: HoleFillReport,
    pub warnings: Vec<String>,
    pub diagnostics: SplitDiagnostics,
    /// Sections that crossed the edge of an `only_enclosed` region and stayed uncut.
    pub skipped_sections: usize,
}

impl CutTree {
    /// Leaf node ids in tree order (depth first, below before above).
    pub fn leaf_ids(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = vec![0usize];
        while let Some(n) = stack.pop() {
            match self.nodes[n].children {
                Some([b, a]) => {
                    stack.push(a);
                    stack.push(b);
                }
                None => out.push(n),
            }
        }
        out
    }

    /// `(node id, piece)` of all leaves in tree order.
    pub fn leaves(&self) -> Vec<(usize, &Piece)> {
        self.leaf_ids()
            .into_iter()
            .filter_map(|i| self.nodes[i].piece.as_ref().map(|p| (i, p)))
            .collect()
    }

    pub fn into_leaves(self) -> Vec<Piece> {
        let ids = self.leaf_ids();
        let mut nodes = self.nodes;
        ids.into_iter()
            .filter_map(|i| nodes[i].piece.take())
            .collect()
    }

    pub fn face(&self, number: u32) -> Option<&CutFace> {
        self.faces.iter().find(|f| f.number == number)
    }
}

fn node(parent: Option<usize>, side: Option<Side>, piece: Piece, defects: usize) -> CutNode {
    CutNode {
        parent,
        children: None,
        cut: None,
        side,
        defects,
        kernel: None,
        volume: piece.mesh.signed_volume(),
        triangles: piece.triangle_count(),
        piece: Some(piece),
    }
}

impl Splitter {
    /// Applies `planes` in order. A plane that does not pass through a leaf leaves it alone.
    /// Cut faces are numbered from 1 across all cuts.
    pub fn split_multi(&self, mesh: &Mesh, planes: &[Plane]) -> Result<CutTree, EngineError> {
        self.split_multi_regions(mesh, planes, &[])
    }

    /// As [`Splitter::split_multi`]; `regions[k]` (missing entries count as `None`) limits plane
    /// `k` to a region (see [`crate::region`]). A region needs the Manifold kernel and fails
    /// with [`KernelError::Unsupported`](crate::KernelError::Unsupported) otherwise. A bounded
    /// plane that separates nothing from a leaf leaves it alone; if it separates nothing from
    /// any leaf a warning says so.
    pub fn split_multi_regions(
        &self,
        mesh: &Mesh,
        planes: &[Plane],
        regions: &[Option<CutRegion>],
    ) -> Result<CutTree, EngineError> {
        let mut tree = self.split_object_regions(mesh, planes, regions)?;
        for (k, region) in regions.iter().take(planes.len()).enumerate() {
            if region.is_some() && !tree.nodes.iter().any(|node| node.cut == Some(k)) {
                tree.warnings
                    .push(format!("cut region of plane {} separated nothing", k + 1));
            }
        }
        Ok(tree)
    }

    /// Cut one object of a multi-object job. The caller summarizes missed regions
    /// after collecting the cut indices from all objects' nodes.
    pub fn split_object_regions(
        &self,
        mesh: &Mesh,
        planes: &[Plane],
        regions: &[Option<CutRegion>],
    ) -> Result<CutTree, EngineError> {
        let p = self.prepare(mesh)?;
        let mut warnings = p.warnings;
        let mut nodes = vec![node(None, None, p.piece, p.defects)];
        let mut leaves = vec![0usize];
        let mut faces: Vec<CutFace> = Vec::new();
        let mut next = 1u32;
        let mut diag = SplitDiagnostics::default();
        let mut skipped = 0usize;
        for (k, plane) in planes.iter().enumerate() {
            let mut new_leaves = Vec::with_capacity(leaves.len() * 2);
            let region = regions.get(k).copied().flatten();
            for &leaf in &leaves {
                let piece = nodes[leaf].piece.take().expect("leaf has a piece");
                let c = match &region {
                    None => {
                        Some(self.raw_split(&piece, plane, nodes[leaf].defects, &mut warnings)?)
                    }
                    Some(r) => self.region_split(
                        &piece,
                        plane,
                        r,
                        nodes[leaf].defects,
                        &mut warnings,
                        &mut skipped,
                    )?,
                };
                let Some(c) = c.filter(|c| !c.raw.below.is_empty() && !c.raw.above.is_empty())
                else {
                    nodes[leaf].piece = Some(piece);
                    new_leaves.push(leaf);
                    continue;
                };
                diag.cap_conflicts += c.raw.diagnostics.cap_conflicts;
                diag.shell_fallbacks += c.raw.diagnostics.shell_fallbacks;
                let s = finish_split(c.raw, plane, k, &mut next, self.options.cap_attr);
                let b = nodes.len();
                nodes.push(node(Some(leaf), Some(Side::Below), s.below, c.defects[0]));
                nodes.push(node(Some(leaf), Some(Side::Above), s.above, c.defects[1]));
                nodes[leaf].children = Some([b, b + 1]);
                nodes[leaf].cut = Some(k);
                nodes[leaf].kernel = Some(c.kernel);
                new_leaves.extend([b, b + 1]);
                faces.extend(s.faces);
            }
            leaves = new_leaves;
        }
        let mut tree = CutTree {
            nodes,
            planes: planes.to_vec(),
            faces,
            holes: p.holes,
            warnings,
            diagnostics: diag,
            skipped_sections: skipped,
        };
        refresh_faces(&mut tree);
        Ok(tree)
    }
}

/// Per cut face: area, triangle count and leaf ids, each `[below, above]`.
type FaceAcc = ([f64; 2], [usize; 2], [Vec<usize>; 2]);

/// Recomputes area, triangle count and pieces of every cut face from the final leaves.
fn refresh_faces(tree: &mut CutTree) {
    let mut acc: BTreeMap<u32, FaceAcc> = BTreeMap::new();
    for (id, piece) in tree.leaves() {
        let mut per: BTreeMap<(u32, usize), (f64, usize)> = BTreeMap::new();
        for (t, tag) in piece.faces.iter().enumerate() {
            if let (Some(n), Some(s)) = (tag.cap_number(), tag.side()) {
                let e = per.entry((n, s as usize)).or_insert((0.0, 0));
                e.0 += piece.mesh.triangle_area(t);
                e.1 += 1;
            }
        }
        for ((n, s), (a, c)) in per {
            let e = acc.entry(n).or_default();
            e.0[s] += a;
            e.1[s] += c;
            e.2[s].push(id);
        }
    }
    for f in &mut tree.faces {
        let (area, tris, pieces) = acc.remove(&f.number).unwrap_or_default();
        f.area = area;
        f.triangles = tris;
        f.pieces = pieces;
    }
    tree.faces.sort_by_key(|f| f.number);
}
