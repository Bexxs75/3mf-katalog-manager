//! Manifold (C++, via `manifold-csg`) as [`GeomKernel`].
//!
//! Input: one vertex per triangle corner plus merge vectors for corners that share a position
//! index (the encoding that let Manifold accept and implicitly repair non-manifold edges in
//! spike S2). Attributes and tags travel as **runs**: the triangles are grouped by
//! `(tri_attr, FaceTag)`, every group becomes a run with its own reserved `originalID`, and the
//! output reports the run of every triangle. Triangles of an unknown run (the cutting half-space)
//! are new cap faces.
//!
//! Why runs and not vertex properties or `faceID`: Manifold groups coplanar triangles into faces
//! by geometry alone and collapses edges inside such a face, so triangles of different colours on
//! one flat face get merged and the colour of one is lost (spike S2 saw this as "Attribut falsch").
//! Triangles of different runs belong to different meshes for Manifold, and edges between them are
//! only collapsed along straight borders, which keeps every colour region intact. `faceID` cannot
//! be set through the C API, and without input face ids Manifold reports its internal
//! coplanar-group ids there.

use std::collections::{BTreeMap, HashMap};

use manifold_csg::{reserve_ids, Manifold, MeshGL64, MeshGL64Options};
use splitter_mesh::Mesh;

use crate::kernel::{BoolOp, GeomKernel, KernelError, RawSplit, SplitDiagnostics};
use crate::{FaceTag, Piece, Plane};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ManifoldKernel;

/// `originalID -> (tri_attr, tag)` of the runs of one or more inputs.
pub(crate) type RunMap = HashMap<u32, (u32, FaceTag)>;

pub(crate) fn to_manifold(p: &Piece, runs: &mut RunMap) -> Result<Manifold, KernelError> {
    let m = &p.mesh;
    let nt = m.triangles.len();
    let mut groups: BTreeMap<(u32, FaceTag), Vec<u32>> = BTreeMap::new();
    for t in 0..nt {
        groups
            .entry((m.tri_attr[t], p.faces[t]))
            .or_default()
            .push(t as u32);
    }
    let base = reserve_ids(groups.len() as u32);
    let mut props = Vec::with_capacity(nt * 9);
    let mut idx = Vec::with_capacity(nt * 3);
    let mut first: Vec<u64> = vec![u64::MAX; m.positions.len()];
    let mut mfrom = Vec::new();
    let mut mto = Vec::new();
    let mut run_index: Vec<u64> = Vec::with_capacity(groups.len() + 1);
    let mut run_ids: Vec<u32> = Vec::with_capacity(groups.len());
    for (g, (key, tris)) in groups.iter().enumerate() {
        run_index.push(idx.len() as u64);
        run_ids.push(base + g as u32);
        runs.insert(base + g as u32, *key);
        for &t in tris {
            for &v in &m.triangles[t as usize] {
                let pv = (props.len() / 3) as u64;
                props.extend_from_slice(&m.positions[v as usize]);
                idx.push(pv);
                if first[v as usize] == u64::MAX {
                    first[v as usize] = pv;
                } else {
                    mfrom.push(pv);
                    mto.push(first[v as usize]);
                }
            }
        }
    }
    run_index.push(idx.len() as u64);
    let gl = MeshGL64::new_with_options(
        &props,
        3,
        &idx,
        MeshGL64Options::new()
            .merge_vertices(&mfrom, &mto)
            .runs(&run_index, &run_ids),
    )
    .map_err(|e| KernelError::Rejected(format!("{e}")))?;
    let mf = Manifold::from_meshgl64(&gl).map_err(|e| KernelError::Rejected(format!("{e}")))?;
    if nt > 0 && mf.is_empty() {
        return Err(KernelError::Rejected(
            "Manifold produced an empty solid".into(),
        ));
    }
    Ok(mf)
}

/// Converts back; triangles of runs not in `runs` become [`FaceTag::NEW_CAP`].
pub(crate) fn from_manifold(mf: &Manifold, runs: &RunMap) -> Result<Piece, KernelError> {
    mf.status()
        .map_err(|e| KernelError::Failed(format!("{e}")))?;
    if mf.is_empty() {
        return Ok(Piece::default());
    }
    let gl = mf.to_meshgl64();
    let np = gl.num_prop();
    let vp = gl.vert_properties();
    let tv = gl.tri_verts();
    let run_index = gl.run_index();
    let run_orig = gl.run_original_id();
    let ntri = tv.len() / 3;
    let mut mesh = Mesh {
        positions: vp.chunks(np).map(|c| [c[0], c[1], c[2]]).collect(),
        triangles: tv
            .chunks(3)
            .map(|t| [t[0] as u32, t[1] as u32, t[2] as u32])
            .collect(),
        tri_attr: Vec::with_capacity(ntri),
    };
    let mut faces = Vec::with_capacity(ntri);
    let mut run = 0usize;
    for t in 0..ntri {
        while run + 1 < run_index.len() && run_index[run + 1] as usize <= 3 * t {
            run += 1;
        }
        let (attr, tag) = run_orig
            .get(run)
            .and_then(|o| runs.get(o))
            .copied()
            .unwrap_or((0, FaceTag::NEW_CAP));
        mesh.tri_attr.push(attr);
        faces.push(tag);
    }
    // Merge the vertices Manifold split per run, through its own merge vectors. (Welding by
    // position would also merge coincident but topologically distinct vertices.)
    let (mfrom, mto) = (gl.merge_from_vert(), gl.merge_to_vert());
    let mut to: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    for (f, t) in mfrom.iter().zip(&mto) {
        to[*f as usize] = *t as u32;
    }
    for t in &mut mesh.triangles {
        for v in t.iter_mut() {
            *v = to[*v as usize];
        }
    }
    let keep: Vec<u32> = (0..mesh.triangles.len() as u32)
        .filter(|&t| {
            let v = mesh.triangles[t as usize];
            v[0] != v[1] && v[1] != v[2] && v[0] != v[2]
        })
        .collect();
    let faces: Vec<FaceTag> = keep.iter().map(|&t| faces[t as usize]).collect();
    let mesh = splitter_mesh::submesh(&mesh, &keep);
    Ok(drop_flat_shells(Piece { mesh, faces }))
}

/// First triangle whose corners all lie within `1e-9 · bbox diagonal` of the plane.
fn in_plane_triangle(p: &Piece, plane: &Plane) -> Option<usize> {
    let (lo, hi) = p.mesh.bounding_box()?;
    let diag = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
    let eps = 1e-9 * diag;
    let near: Vec<bool> = p
        .mesh
        .positions
        .iter()
        .map(|q| plane.distance(*q).abs() <= eps)
        .collect();
    p.mesh
        .triangles
        .iter()
        .position(|t| t.iter().all(|&v| near[v as usize]))
}

/// Removes closed components without volume (zero-thickness sheets Manifold can leave where a
/// face of the input lies in the cutting plane).
fn drop_flat_shells(p: Piece) -> Piece {
    let Some((lo, hi)) = p.mesh.bounding_box() else {
        return p;
    };
    let diag = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
    let comps = splitter_mesh::Topology::build(&p.mesh).components();
    if comps.count < 2 && p.mesh.signed_volume().abs() > 1e-12 * diag.powi(3) {
        return p;
    }
    let per = comps.triangles_per_component();
    let keep: Vec<u32> = per
        .into_iter()
        .filter(|tris| {
            let v: f64 = tris
                .iter()
                .map(|&t| {
                    let [a, b, c] = p.mesh.corners(t as usize);
                    splitter_mesh::math::dot(a, splitter_mesh::math::cross(b, c))
                })
                .sum::<f64>()
                / 6.0;
            v.abs() > 1e-12 * diag.powi(3)
        })
        .flatten()
        .collect();
    if keep.len() == p.faces.len() {
        return p;
    }
    let mut keep = keep;
    keep.sort_unstable();
    let mesh = splitter_mesh::submesh(&p.mesh, &keep);
    let faces = keep.iter().map(|&t| p.faces[t as usize]).collect();
    Piece { mesh, faces }
}

impl GeomKernel for ManifoldKernel {
    fn name(&self) -> &'static str {
        "manifold"
    }

    fn plane_split(&self, piece: &Piece, plane: &Plane) -> Result<RawSplit, KernelError> {
        if let Some(t) = in_plane_triangle(piece, plane) {
            return Err(KernelError::Rejected(format!(
                "input triangle {t} lies in the cutting plane; Manifold would relabel such \
                 faces as cap (lose their colour) or leave zero-thickness sheets"
            )));
        }
        let mut runs = RunMap::new();
        let mf = to_manifold(piece, &mut runs)?;
        let (above, below) = mf.split_by_plane(plane.normal, plane.offset);
        Ok(RawSplit {
            below: from_manifold(&below, &runs)?,
            above: from_manifold(&above, &runs)?,
            diagnostics: SplitDiagnostics::default(),
        })
    }

    fn boolean(&self, a: &Piece, b: &Piece, op: BoolOp) -> Result<Piece, KernelError> {
        let mut runs = RunMap::new();
        let ma = to_manifold(a, &mut runs)?;
        let mb = to_manifold(b, &mut runs)?;
        let r = match op {
            BoolOp::Union => ma.union(&mb),
            BoolOp::Difference => ma.difference(&mb),
            BoolOp::Intersection => ma.intersection(&mb),
        };
        from_manifold(&r, &runs)
    }
}
