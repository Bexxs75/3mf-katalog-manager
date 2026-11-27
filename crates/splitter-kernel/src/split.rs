//! Kernel-independent part of the plane cut: cap regions, numbering, pairing of the two
//! matching faces, cap attributes, kernel selection with fallback.

use std::collections::{BTreeMap, HashMap};

use splitter_mesh::math::{length, sub, Vec3};
use splitter_mesh::{weld_vertices, Mesh, Topology};

use crate::holes::{fill_holes, HoleFillReport};
use crate::kernel::{BoolOp, GeomKernel, KernelError, RawSplit, SplitDiagnostics};
use crate::own::{OwnPlaneKernel, DEFAULT_SNAP};
use crate::{FaceTag, Piece, Plane, Side};

/// Attribute (`tri_attr`) given to cap triangles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CapAttr {
    /// Every cap triangle gets this value.
    Fixed(u32),
    /// Per cap region: the attribute that occurs most along the region's border (weighted by
    /// edge length, ties to the smaller value). Uncoloured input gives `0`.
    #[default]
    Majority,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitOptions {
    pub cap_attr: CapAttr,
    /// Weld bitwise equal positions before cutting (needed for STL soups).
    pub weld: bool,
    /// Close open boundary loops before cutting (kernel choices `Auto` and `Manifold`).
    pub fill_holes: bool,
    /// Snap tolerance of the own kernel, relative to the bounding-box diagonal.
    pub snap: f64,
}

impl Default for SplitOptions {
    fn default() -> Self {
        SplitOptions {
            cap_attr: CapAttr::Majority,
            weld: true,
            fill_holes: true,
            snap: DEFAULT_SNAP,
        }
    }
}

/// Which kernel to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KernelChoice {
    /// Manifold if built in and the input is accepted (after closing holes), otherwise the own
    /// cut with a warning.
    #[default]
    Auto,
    /// Only the own cut (tolerant, no booleans).
    Own,
    /// Only Manifold; rejected input is an error.
    #[cfg(feature = "manifold")]
    Manifold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelUsed {
    Own,
    #[cfg(feature = "manifold")]
    Manifold,
}

#[derive(Debug, Clone, PartialEq)]
pub enum EngineError {
    InvalidInput(String),
    Kernel(KernelError),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::InvalidInput(s) => write!(f, "invalid input mesh: {s}"),
            EngineError::Kernel(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for EngineError {}

impl From<KernelError> for EngineError {
    fn from(e: KernelError) -> Self {
        EngineError::Kernel(e)
    }
}

/// One numbered cut face: the cap on the piece below and its counterpart above.
#[derive(Debug, Clone, PartialEq)]
pub struct CutFace {
    /// Number shown to the user ("Schnittfläche 3"); both caps carry
    /// `FaceTag::cap(number, side)`.
    pub number: u32,
    /// Index of the plane in the cut list (0 for a single cut).
    pub cut: usize,
    pub plane: Plane,
    /// Cap area `[below, above]` in mm² (0 if that cap is missing).
    pub area: [f64; 2],
    /// Area-weighted centroid of the larger cap.
    pub centroid: Vec3,
    /// Cap triangles `[below, above]`.
    pub triangles: [usize; 2],
    /// `tri_attr` of the cap triangles `[below, above]`.
    pub attr: [Option<u32>; 2],
    /// Both caps exist and were matched through shared boundary points.
    pub paired: bool,
    /// Pieces carrying the cap `[below, above]`: in a [`PlaneSplit`] `0` = below, `1` = above;
    /// in a [`crate::CutTree`] the leaf node ids (a later cut may divide a cap).
    pub pieces: [Vec<usize>; 2],
}

/// Result of one plane cut.
#[derive(Debug, Clone)]
pub struct PlaneSplit {
    pub below: Piece,
    pub above: Piece,
    /// Cut faces of this cut, ordered by number.
    pub faces: Vec<CutFace>,
    pub diagnostics: SplitDiagnostics,
}

struct Region {
    tris: Vec<u32>,
    area: f64,
    centroid: Vec3,
    keys: Vec<[u64; 3]>,
    attr: u32,
}

fn key(p: Vec3) -> [u64; 3] {
    [
        (p[0] + 0.0).to_bits(),
        (p[1] + 0.0).to_bits(),
        (p[2] + 0.0).to_bits(),
    ]
}

fn find(uf: &mut [u32], mut x: u32) -> u32 {
    while uf[x as usize] != x {
        uf[x as usize] = uf[uf[x as usize] as usize];
        x = uf[x as usize];
    }
    x
}

/// Edge-connected regions of the `NEW_CAP` triangles of `piece`, in order of their first
/// triangle.
fn cap_regions(piece: &Piece, cap_attr: CapAttr) -> Vec<Region> {
    let m = &piece.mesh;
    let caps: Vec<u32> = piece.triangles_with(FaceTag::NEW_CAP);
    if caps.is_empty() {
        return Vec::new();
    }
    let mut edge: HashMap<(u32, u32), u32> = HashMap::with_capacity(caps.len() * 2);
    let mut uf: Vec<u32> = (0..caps.len() as u32).collect();
    for (i, &t) in caps.iter().enumerate() {
        let tv = m.triangles[t as usize];
        for k in 0..3 {
            let (u, v) = (tv[k], tv[(k + 1) % 3]);
            match edge.entry((u.min(v), u.max(v))) {
                std::collections::hash_map::Entry::Occupied(o) => {
                    let (a, b) = (find(&mut uf, i as u32), find(&mut uf, *o.get()));
                    let (a, b) = (a.min(b), a.max(b));
                    uf[b as usize] = a;
                }
                std::collections::hash_map::Entry::Vacant(v) => {
                    v.insert(i as u32);
                }
            }
        }
    }
    let mut groups: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for i in 0..caps.len() as u32 {
        let r = find(&mut uf, i);
        groups.entry(r).or_default().push(caps[i as usize]);
    }
    // attribute of the surface triangle on the far side of each cap border edge
    let mut is_cap_vertex = vec![false; m.positions.len()];
    for &t in &caps {
        for v in m.triangles[t as usize] {
            is_cap_vertex[v as usize] = true;
        }
    }
    let mut surf_edge: HashMap<(u32, u32), u32> = HashMap::new();
    if matches!(cap_attr, CapAttr::Majority) {
        for (t, tv) in m.triangles.iter().enumerate() {
            if piece.faces[t] == FaceTag::NEW_CAP {
                continue;
            }
            for k in 0..3 {
                let (u, v) = (tv[k], tv[(k + 1) % 3]);
                if is_cap_vertex[u as usize] && is_cap_vertex[v as usize] {
                    surf_edge
                        .entry((u.min(v), u.max(v)))
                        .or_insert(m.tri_attr[t]);
                }
            }
        }
    }
    groups
        .into_values()
        .map(|tris| {
            let mut area = 0.0;
            let mut c = [0.0; 3];
            let mut keys = Vec::with_capacity(tris.len() * 3);
            let mut ecount: HashMap<(u32, u32), u32> = HashMap::new();
            for &t in &tris {
                let a = m.triangle_area(t as usize);
                let p = m.corners(t as usize);
                area += a;
                for j in 0..3 {
                    c[j] += a * (p[0][j] + p[1][j] + p[2][j]) / 3.0;
                }
                let tv = m.triangles[t as usize];
                for k in 0..3 {
                    keys.push(key(m.positions[tv[k] as usize]));
                    let (u, v) = (tv[k], tv[(k + 1) % 3]);
                    *ecount.entry((u.min(v), u.max(v))).or_insert(0) += 1;
                }
            }
            if area > 0.0 {
                c = [c[0] / area, c[1] / area, c[2] / area];
            }
            keys.sort_unstable();
            keys.dedup();
            let attr = match cap_attr {
                CapAttr::Fixed(a) => a,
                CapAttr::Majority => {
                    let mut votes: BTreeMap<u32, f64> = BTreeMap::new();
                    let mut border: Vec<(u32, u32)> = ecount
                        .into_iter()
                        .filter(|(_, n)| *n == 1)
                        .map(|(e, _)| e)
                        .collect();
                    border.sort_unstable();
                    for e in border {
                        if let Some(&a) = surf_edge.get(&e) {
                            let l =
                                length(sub(m.positions[e.0 as usize], m.positions[e.1 as usize]));
                            *votes.entry(a).or_insert(0.0) += l;
                        }
                    }
                    votes
                        .iter()
                        .fold(
                            (0u32, -1.0f64),
                            |b, (&a, &w)| if w > b.1 { (a, w) } else { b },
                        )
                        .0
                }
            };
            Region {
                tris,
                area,
                centroid: c,
                keys,
                attr,
            }
        })
        .collect()
}

/// Numbers the fresh caps of a [`RawSplit`]: one [`CutFace`] per matched pair of cap regions
/// (unmatched regions get their own number with `paired == false`), numbers taken from
/// `next_number` in order of decreasing area. Retags the cap triangles and sets their attribute.
pub fn finish_split(
    raw: RawSplit,
    plane: &Plane,
    cut: usize,
    next_number: &mut u32,
    cap_attr: CapAttr,
) -> PlaneSplit {
    let RawSplit {
        mut below,
        mut above,
        diagnostics,
    } = raw;
    let rb = cap_regions(&below, cap_attr);
    let ra = cap_regions(&above, cap_attr);
    // Group regions of both sides that share boundary points: usually one region below and
    // one above, but where the surface touches the plane along an edge one side can have two
    // regions meeting the other side's single region.
    let nb = rb.len();
    let mut uf: Vec<u32> = (0..(nb + ra.len()) as u32).collect();
    let mut owner: HashMap<[u64; 3], u32> = HashMap::new();
    for (i, r) in rb.iter().enumerate() {
        for k in &r.keys {
            owner.entry(*k).or_insert(i as u32);
        }
    }
    // regions of one side touching at a point (kernel slivers) belong to the same face
    for (off, regs) in [(0usize, &rb), (nb, &ra)] {
        let mut first: HashMap<[u64; 3], u32> = HashMap::new();
        for (i, r) in regs.iter().enumerate() {
            let n = (off + i) as u32;
            for k in &r.keys {
                let o = *first.entry(*k).or_insert(n);
                if o != n {
                    let (x, y) = (find(&mut uf, o), find(&mut uf, n));
                    uf[x.max(y) as usize] = x.min(y);
                }
            }
        }
    }
    let mut linked = vec![false; nb + ra.len()];
    for (j, r) in ra.iter().enumerate() {
        let jn = (nb + j) as u32;
        for k in &r.keys {
            if let Some(&i) = owner.get(k) {
                let (x, y) = (find(&mut uf, i), find(&mut uf, jn));
                uf[x.max(y) as usize] = x.min(y);
                linked[i as usize] = true;
                linked[jn as usize] = true;
            }
        }
    }
    // Kernels may move points on the plane by a few ulp differently on the two sides, so a
    // pair can share no point bitwise: match the remaining singletons by centroid and area.
    for j in 0..ra.len() {
        if linked[nb + j] {
            continue;
        }
        let a = &ra[j];
        let tol = 1e-6 * a.area.sqrt().max(1e-3);
        let best = (0..nb)
            .filter(|&i| !linked[i])
            .map(|i| (i, length(sub(rb[i].centroid, a.centroid))))
            .filter(|&(i, d)| {
                d <= tol && (rb[i].area - a.area).abs() <= 1e-5 * a.area.max(rb[i].area)
            })
            .min_by(|x, y| x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));
        if let Some((i, _)) = best {
            linked[i] = true;
            linked[nb + j] = true;
            let (x, y) = (find(&mut uf, i as u32), find(&mut uf, (nb + j) as u32));
            uf[x.max(y) as usize] = x.min(y);
        }
    }
    let mut groups: BTreeMap<u32, (Vec<usize>, Vec<usize>)> = BTreeMap::new();
    for i in 0..nb + ra.len() {
        let r = find(&mut uf, i as u32);
        let g = groups.entry(r).or_default();
        if i < nb {
            g.0.push(i);
        } else {
            g.1.push(i - nb);
        }
    }
    struct Group {
        b: Vec<usize>,
        a: Vec<usize>,
        area: [f64; 2],
        centroid: Vec3,
    }
    let wcent = |rs: &[&Region]| -> Vec3 {
        let tot: f64 = rs.iter().map(|r| r.area).sum();
        let mut c = [0.0; 3];
        for r in rs {
            for (ck, rk) in c.iter_mut().zip(r.centroid) {
                *ck += rk * r.area;
            }
        }
        if tot > 0.0 {
            [c[0] / tot, c[1] / tot, c[2] / tot]
        } else {
            rs.first().map_or([0.0; 3], |r| r.centroid)
        }
    };
    let mut gs: Vec<Group> = groups
        .into_values()
        .map(|(b, a)| {
            let rbs: Vec<&Region> = b.iter().map(|&i| &rb[i]).collect();
            let ras: Vec<&Region> = a.iter().map(|&j| &ra[j]).collect();
            let area = [
                rbs.iter().map(|r| r.area).sum::<f64>(),
                ras.iter().map(|r| r.area).sum::<f64>(),
            ];
            let centroid = if area[0] >= area[1] {
                wcent(&rbs)
            } else {
                wcent(&ras)
            };
            Group {
                b,
                a,
                area,
                centroid,
            }
        })
        .collect();
    // Unpaired slivers (kernel round-off, area below 1e-6 of the largest face) join the nearest
    // face that has the same side, instead of becoming a face of their own.
    let max_area = gs
        .iter()
        .map(|g| g.area[0].max(g.area[1]))
        .fold(0.0, f64::max);
    let mut i = 0;
    while i < gs.len() {
        let g = &gs[i];
        let one_sided = g.b.is_empty() != g.a.is_empty();
        if one_sided && g.area[0].max(g.area[1]) <= 1e-6 * max_area {
            let below_side = !g.b.is_empty();
            let c = g.centroid;
            let target = (0..gs.len())
                .filter(|&j| {
                    j != i
                        && if below_side {
                            !gs[j].b.is_empty()
                        } else {
                            !gs[j].a.is_empty()
                        }
                })
                .min_by(|&x, &y| {
                    length(sub(gs[x].centroid, c))
                        .total_cmp(&length(sub(gs[y].centroid, c)))
                        .then(x.cmp(&y))
                });
            if let Some(j) = target {
                let g = gs.remove(i);
                let j = if j > i { j - 1 } else { j };
                gs[j].b.extend(g.b);
                gs[j].a.extend(g.a);
                gs[j].area[0] += g.area[0];
                gs[j].area[1] += g.area[1];
                continue;
            }
        }
        i += 1;
    }
    gs.sort_by(|x, y| {
        let (ax, ay) = (x.area[0].max(x.area[1]), y.area[0].max(y.area[1]));
        ay.total_cmp(&ax)
            .then(x.centroid[0].total_cmp(&y.centroid[0]))
            .then(x.centroid[1].total_cmp(&y.centroid[1]))
            .then(x.centroid[2].total_cmp(&y.centroid[2]))
            .then(x.b.cmp(&y.b))
            .then(x.a.cmp(&y.a))
    });
    let mut faces = Vec::with_capacity(gs.len());
    for g in &gs {
        let number = *next_number;
        *next_number += 1;
        let mut f = CutFace {
            number,
            cut,
            plane: *plane,
            area: g.area,
            centroid: g.centroid,
            triangles: [0; 2],
            attr: [None; 2],
            paired: !g.b.is_empty() && !g.a.is_empty(),
            pieces: [Vec::new(), Vec::new()],
        };
        for (side, regs, piece) in [
            (
                Side::Below,
                g.b.iter().map(|&i| &rb[i]).collect::<Vec<_>>(),
                &mut below,
            ),
            (
                Side::Above,
                g.a.iter().map(|&j| &ra[j]).collect::<Vec<_>>(),
                &mut above,
            ),
        ] {
            if regs.is_empty() {
                continue;
            }
            let s = side as usize;
            let tag = FaceTag::cap(number, side);
            let mut largest: Option<&Region> = None;
            for r in &regs {
                for &t in &r.tris {
                    piece.faces[t as usize] = tag;
                    piece.mesh.tri_attr[t as usize] = r.attr;
                }
                f.triangles[s] += r.tris.len();
                if largest.is_none_or(|l| r.area > l.area) {
                    largest = Some(r);
                }
            }
            f.attr[s] = largest.map(|r| r.attr);
            f.pieces[s] = vec![s];
        }
        faces.push(f);
    }
    PlaneSplit {
        below,
        above,
        faces,
        diagnostics,
    }
}

/// Front door of the engine: prepares the input, picks the kernel, cuts.
#[derive(Debug, Clone, Default)]
pub struct Splitter {
    pub choice: KernelChoice,
    pub options: SplitOptions,
}

/// Prepared input: welded/filled piece plus what was done to it.
#[derive(Debug, Clone)]
pub(crate) struct Prepared {
    pub piece: Piece,
    /// Open, non-manifold and inconsistently oriented edges of the prepared input.
    pub defects: usize,
    pub holes: HoleFillReport,
    pub warnings: Vec<String>,
}

/// Open + non-manifold + inconsistently oriented edges.
pub(crate) fn edge_defects(p: &Piece) -> usize {
    if p.is_empty() {
        return 0;
    }
    let t = Topology::build(&p.mesh);
    t.boundary_edges().len() + t.non_manifold_edges().len() + t.inconsistent_edges().len()
}

/// A kernel run that was accepted by [`Splitter::raw_split`].
pub(crate) struct CheckedSplit {
    pub raw: RawSplit,
    pub kernel: KernelUsed,
    /// [`edge_defects`] of `[below, above]`.
    pub defects: [usize; 2],
}

impl Splitter {
    pub fn new(choice: KernelChoice) -> Self {
        Splitter {
            choice,
            options: SplitOptions::default(),
        }
    }

    pub fn with_options(mut self, options: SplitOptions) -> Self {
        self.options = options;
        self
    }

    pub(crate) fn own(&self) -> OwnPlaneKernel {
        OwnPlaneKernel {
            snap: self.options.snap,
        }
    }

    pub(crate) fn kernel(&self, k: KernelUsed) -> Box<dyn GeomKernel> {
        match k {
            KernelUsed::Own => Box::new(self.own()),
            #[cfg(feature = "manifold")]
            KernelUsed::Manifold => Box::new(crate::ManifoldKernel),
        }
    }

    /// Kernels to try, in order. `Auto`: the own cut first for clean input (exact: vertices,
    /// attributes and faces lying in the plane stay untouched), Manifold first for defective
    /// input (it repairs non-manifold and wrongly oriented edges implicitly).
    fn order(&self, input_defects: usize) -> Vec<KernelUsed> {
        match self.choice {
            KernelChoice::Own => vec![KernelUsed::Own],
            #[cfg(feature = "manifold")]
            KernelChoice::Manifold => vec![KernelUsed::Manifold],
            #[cfg(feature = "manifold")]
            KernelChoice::Auto if input_defects == 0 => vec![KernelUsed::Own, KernelUsed::Manifold],
            #[cfg(feature = "manifold")]
            KernelChoice::Auto => vec![KernelUsed::Manifold, KernelUsed::Own],
            #[cfg(not(feature = "manifold"))]
            KernelChoice::Auto => {
                let _ = input_defects;
                vec![KernelUsed::Own]
            }
        }
    }

    pub(crate) fn prepare(&self, mesh: &Mesh) -> Result<Prepared, EngineError> {
        if !mesh.is_valid_indexing() {
            return Err(EngineError::InvalidInput(
                "triangle index out of range".into(),
            ));
        }
        if !mesh.tri_attr.is_empty() && mesh.tri_attr.len() != mesh.triangles.len() {
            return Err(EngineError::InvalidInput(
                "tri_attr length differs from triangle count".into(),
            ));
        }
        if mesh
            .positions
            .iter()
            .any(|p| !p.iter().all(|c| c.is_finite()))
        {
            return Err(EngineError::InvalidInput("non-finite coordinates".into()));
        }
        let mut m = if self.options.weld {
            let mut src = mesh.clone();
            if src.tri_attr.len() != src.triangles.len() {
                src.tri_attr.resize(src.triangles.len(), 0);
            }
            weld_vertices(&src, 0.0)
        } else {
            mesh.clone()
        };
        if m.triangles.is_empty() {
            return Err(EngineError::InvalidInput("mesh has no triangles".into()));
        }
        let mut warnings = Vec::new();
        let mut holes = HoleFillReport::default();
        let want_fill = self.options.fill_holes && self.choice != KernelChoice::Own;
        if want_fill && !Topology::build(&m).boundary_edges().is_empty() {
            holes = fill_holes(&mut m);
            warnings.push(format!(
                "closed {} hole(s) before cutting ({} left open)",
                holes.filled(),
                holes.skipped
            ));
        }
        let piece = Piece::from_mesh(m);
        let defects = edge_defects(&piece);
        if defects > 0 {
            warnings.push(format!(
                "input has {defects} open, non-manifold or inconsistently oriented edge(s)"
            ));
        }
        Ok(Prepared {
            piece,
            defects,
            holes,
            warnings,
        })
    }

    /// Runs the kernels in [`Splitter::order`] and checks the pieces (open, non-manifold,
    /// inconsistent edges, cap conflicts). The first clean result wins; if none
    /// is clean, the one with the fewest defects is returned with a warning.
    pub(crate) fn raw_split(
        &self,
        piece: &Piece,
        plane: &Plane,
        input_defects: usize,
        warnings: &mut Vec<String>,
    ) -> Result<CheckedSplit, EngineError> {
        let mut best: Option<(CheckedSplit, usize)> = None;
        let mut last_err = None;
        for k in self.order(input_defects) {
            match self.kernel(k).plane_split(piece, plane) {
                Ok(raw) => {
                    let defects = [edge_defects(&raw.below), edge_defects(&raw.above)];
                    let score = defects[0] + defects[1] + raw.diagnostics.cap_conflicts;
                    let c = CheckedSplit {
                        raw,
                        kernel: k,
                        defects,
                    };
                    if score == 0 {
                        return Ok(c);
                    }
                    if best.as_ref().is_none_or(|(_, b)| score < *b) {
                        best = Some((c, score));
                    }
                }
                Err(e) => last_err = Some(e),
            }
        }
        match best {
            Some((c, _)) => {
                let d = c.raw.diagnostics;
                warnings.push(format!(
                    "cut with kernel {:?} is not clean: {} defective edge(s) below, {} above, \
                     {} cap conflict(s)",
                    c.kernel, c.defects[0], c.defects[1], d.cap_conflicts
                ));
                Ok(c)
            }
            None => Err(last_err
                .unwrap_or(KernelError::Failed("no kernel available".into()))
                .into()),
        }
    }

    /// Cuts `mesh` once. Cut faces are numbered from 1.
    pub fn split(&self, mesh: &Mesh, plane: &Plane) -> Result<SplitOutcome, EngineError> {
        let mut p = self.prepare(mesh)?;
        let c = self.raw_split(&p.piece, plane, p.defects, &mut p.warnings)?;
        let mut next = 1;
        let split = finish_split(c.raw, plane, 0, &mut next, self.options.cap_attr);
        Ok(SplitOutcome {
            split,
            kernel: c.kernel,
            defects: c.defects,
            holes: p.holes,
            warnings: p.warnings,
        })
    }

    /// Boolean of two meshes through the kernel (Manifold; the own kernel has none).
    pub fn boolean(&self, a: &Mesh, b: &Mesh, op: BoolOp) -> Result<Piece, EngineError> {
        let pa = self.prepare(a)?;
        let pb = self.prepare(b)?;
        let k = match self.choice {
            KernelChoice::Own => KernelUsed::Own,
            #[cfg(feature = "manifold")]
            _ => KernelUsed::Manifold,
            #[cfg(not(feature = "manifold"))]
            _ => KernelUsed::Own,
        };
        Ok(self.kernel(k).boolean(&pa.piece, &pb.piece, op)?)
    }
}

/// [`Splitter::split`] result.
#[derive(Debug, Clone)]
pub struct SplitOutcome {
    pub split: PlaneSplit,
    pub kernel: KernelUsed,
    /// Open/non-manifold/inconsistent edges of `[below, above]` (0 = watertight).
    pub defects: [usize; 2],
    pub holes: HoleFillReport,
    pub warnings: Vec<String>,
}
