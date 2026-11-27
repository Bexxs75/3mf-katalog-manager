//! Builds the assembled multi-colour mesh from placed parts.

use crate::check::{analyze_fit, FitReport, Tolerance, Warning};
use crate::faces::{extract_planar_faces, FaceOptions, PlanarFace};
use crate::math::{dist, dot, sub, Transform, V3};
use crate::part::Part;
use crate::topo::{mesh_topology, surface_area, topology, Topology, Welder};
use splitter_mesh::Mesh;
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// How the parts end up in the result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyMode {
    /// Every part stays a closed body of its own inside the one object (target for multi-colour
    /// printing: one object, several bodies / colour groups).
    #[default]
    SeparateBodies,
    /// Coincident seam faces are removed and the parts are stitched into one shell.
    WeldSeams,
}

/// Where the per-triangle colour index comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ColorBy {
    /// `Part::filament`, or part index + 1 if a part has none.
    #[default]
    Filament,
    /// Part index + 1.
    PartIndex,
    /// Existing `tri_attr` of the part meshes where non-zero, otherwise as `Filament`.
    KeepAttributes,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BuildOptions {
    pub mode: BodyMode,
    pub color: ColorBy,
    /// Vertices of different parts closer than this are merged when welding, mm.
    pub weld_tol: f64,
    /// Smallest seam face that is looked for when welding, mm².
    pub seam_min_area: f64,
    /// If a weld does not end up watertight, return separate bodies instead (with a warning).
    pub fallback_to_bodies: bool,
    /// Run the gap / overlap check on the placed parts.
    pub check_fit: Option<Tolerance>,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self {
            mode: BodyMode::SeparateBodies,
            color: ColorBy::Filament,
            weld_tol: 0.005,
            seam_min_area: 0.25,
            fallback_to_bodies: true,
            check_fit: Some(Tolerance::default()),
        }
    }
}

/// One source part inside the assembled mesh.
#[derive(Debug, Clone, PartialEq)]
pub struct Body {
    pub part: usize,
    /// Triangles of the assembled mesh that come from this part.
    pub triangles: Range<usize>,
    pub color: u32,
    /// Volume of the source part, mm³.
    pub volume: f64,
    /// Topology of the source part on its own.
    pub topology: Topology,
}

/// The assembled model.
#[derive(Debug, Clone, PartialEq)]
pub struct Assembled {
    /// One mesh; `tri_attr` holds the colour index of every triangle.
    pub mesh: Mesh,
    /// Source part of every triangle.
    pub tri_part: Vec<u32>,
    pub bodies: Vec<Body>,
    /// Mode actually used (differs from the request after a fallback).
    pub mode: BodyMode,
    /// Topology of the whole mesh (`WeldSeams`), or the sum over the bodies (`SeparateBodies`).
    pub topology: Topology,
    pub volume: f64,
    pub area: f64,
    /// Seam triangles removed by welding.
    pub removed_triangles: usize,
    pub fit: Option<FitReport>,
    pub warnings: Vec<Warning>,
}

impl Assembled {
    pub fn is_watertight(&self) -> bool {
        self.topology.is_watertight() && !self.bodies.is_empty()
    }
}

fn color_of(parts: &[Part], i: usize, by: ColorBy) -> u32 {
    match by {
        ColorBy::PartIndex => i as u32 + 1,
        _ => parts[i].filament.unwrap_or(i as u32 + 1),
    }
}

struct Tri {
    v: [u32; 3],
    part: u32,
    attr: u32,
    alive: bool,
}

/// Assembles the placed parts (`transforms[i] == None` = left out) into one mesh.
pub fn build(parts: &[Part], transforms: &[Option<Transform>], opts: &BuildOptions) -> Assembled {
    let mut warnings = Vec::new();
    let placed: Vec<usize> = (0..parts.len())
        .filter(|&i| transforms.get(i).copied().flatten().is_some())
        .collect();
    let mut bodies = Vec::new();
    for &i in &placed {
        let topo = mesh_topology(&parts[i].mesh, 1e-7);
        if !topo.is_watertight() {
            warnings.push(Warning::OpenMesh {
                part: i,
                boundary_edges: topo.boundary_edges,
            });
        }
        if transforms[i].is_some_and(|t| t.mirrors()) {
            warnings.push(Warning::Mirrored { part: i });
        }
        bodies.push(Body {
            part: i,
            triangles: 0..0,
            color: color_of(parts, i, opts.color),
            volume: parts[i].mesh.signed_volume(),
            topology: topo,
        });
    }
    let fit = opts
        .check_fit
        .map(|tol| analyze_fit(parts, transforms, &tol));
    if let Some(f) = &fit {
        warnings.extend(f.warnings.iter().cloned());
    }
    let attr_of = |i: usize, t: usize, color: u32| -> u32 {
        match opts.color {
            ColorBy::KeepAttributes if parts[i].mesh.attr(t) != 0 => parts[i].mesh.attr(t),
            _ => color,
        }
    };

    if opts.mode == BodyMode::WeldSeams {
        let welded = weld_build(parts, transforms, &placed, &bodies, opts, &attr_of);
        let topo = topology(&welded.0.triangles);
        if topo.is_watertight() || !opts.fallback_to_bodies {
            if !topo.is_watertight() {
                warnings.push(Warning::WeldIncomplete {
                    boundary_edges: topo.boundary_edges,
                    nonmanifold_edges: topo.nonmanifold_edges,
                });
            }
            let (mesh, tri_part, ranges, removed) = welded;
            for (b, r) in bodies.iter_mut().zip(ranges) {
                b.triangles = r;
            }
            let (volume, area) = (mesh.signed_volume(), surface_area(&mesh));
            return Assembled {
                mesh,
                tri_part,
                bodies,
                mode: BodyMode::WeldSeams,
                topology: topo,
                volume,
                area,
                removed_triangles: removed,
                fit,
                warnings,
            };
        }
        warnings.push(Warning::WeldIncomplete {
            boundary_edges: topo.boundary_edges,
            nonmanifold_edges: topo.nonmanifold_edges,
        });
        warnings.push(Warning::WeldFellBack);
    }

    let mut mesh = Mesh::default();
    let mut tri_part = Vec::new();
    let mut total = Topology::default();
    for b in &mut bodies {
        let (i, t) = (b.part, transforms[b.part].expect("placed"));
        let flip = t.mirrors();
        let o = mesh.positions.len() as u32;
        let start = mesh.triangles.len();
        mesh.positions
            .extend(parts[i].mesh.positions.iter().map(|&p| t.apply(p)));
        for (ti, tri) in parts[i].mesh.triangles.iter().enumerate() {
            let [a, bb, c] = *tri;
            mesh.triangles.push(if flip {
                [a + o, c + o, bb + o]
            } else {
                [a + o, bb + o, c + o]
            });
            mesh.tri_attr.push(attr_of(i, ti, b.color));
            tri_part.push(i as u32);
        }
        b.triangles = start..mesh.triangles.len();
        total.boundary_edges += b.topology.boundary_edges;
        total.nonmanifold_edges += b.topology.nonmanifold_edges;
        total.flipped_edges += b.topology.flipped_edges;
        total.degenerate_triangles += b.topology.degenerate_triangles;
    }
    let (volume, area) = (mesh.signed_volume(), surface_area(&mesh));
    Assembled {
        mesh,
        tri_part,
        bodies,
        mode: BodyMode::SeparateBodies,
        topology: total,
        volume,
        area,
        removed_triangles: 0,
        fit,
        warnings,
    }
}

fn seg_param(p: V3, a: V3, b: V3) -> (f64, f64) {
    let ab = sub(b, a);
    let l2 = dot(ab, ab);
    let t = if l2 > 0.0 {
        dot(sub(p, a), ab) / l2
    } else {
        0.0
    };
    let q = [
        a[0] + ab[0] * t.clamp(0.0, 1.0),
        a[1] + ab[1] * t.clamp(0.0, 1.0),
        a[2] + ab[2] * t.clamp(0.0, 1.0),
    ];
    (t, dist(p, q))
}

/// True if every loop vertex of `a` lies on the outline of `b` (within `tol`).
fn outline_on(a: &PlanarFace, b: &PlanarFace, tol: f64) -> bool {
    a.loops.iter().flat_map(|l| l.points.iter()).all(|&p| {
        b.loops.iter().any(|l| {
            let n = l.points.len();
            (0..n).any(|i| seg_param(p, l.points[i], l.points[(i + 1) % n]).1 <= tol)
        })
    })
}

/// Removes pairs of coincident planar faces of different parts whose outlines agree, and records
/// the T-junctions of their outlines in `splits`. With `only_shared` only triangles whose three
/// vertices are also used by another part are looked at (cheap clean-up pass without area limit).
#[allow(clippy::too_many_arguments)]
fn seam_pass(
    tris: &mut [Tri],
    pts: &[V3],
    placed: &[usize],
    only_shared: bool,
    min_area: f64,
    opts: &BuildOptions,
    exact_parts: &HashSet<(u32, u32)>,
    splits: &mut HashMap<(u32, u32), Vec<(f64, u32)>>,
    id_of: &dyn Fn(V3) -> Option<u32>,
) -> usize {
    let fopts = FaceOptions {
        min_area,
        min_rel_area: 0.0,
        min_rel_largest: 0.0,
        max_faces: 4096,
        dist_tol: FaceOptions::default().dist_tol.max(opts.weld_tol),
        ..FaceOptions::default()
    };
    let shared: Vec<bool> = if only_shared {
        let mut first = vec![u32::MAX; pts.len()];
        let mut multi = vec![false; pts.len()];
        for t in tris.iter().filter(|t| t.alive) {
            for &v in &t.v {
                if first[v as usize] == u32::MAX {
                    first[v as usize] = t.part;
                } else if first[v as usize] != t.part {
                    multi[v as usize] = true;
                }
            }
        }
        multi
    } else {
        Vec::new()
    };
    struct PartFaces {
        faces: Vec<PlanarFace>,
        tri_ids: Vec<usize>,
    }
    let part_faces: Vec<PartFaces> = placed
        .iter()
        .map(|&i| {
            let tri_ids: Vec<usize> = (0..tris.len())
                .filter(|&t| {
                    tris[t].alive
                        && tris[t].part == i as u32
                        && (!only_shared || tris[t].v.iter().all(|&v| shared[v as usize]))
                })
                .collect();
            if tri_ids.is_empty() {
                return PartFaces {
                    faces: Vec::new(),
                    tri_ids,
                };
            }
            let part_mesh = Mesh::new(pts.to_vec(), tri_ids.iter().map(|&t| tris[t].v).collect());
            PartFaces {
                faces: extract_planar_faces(&part_mesh, &fopts),
                tri_ids,
            }
        })
        .collect();
    let tol = 2.0 * opts.weld_tol;
    let mut removed = 0;
    let mut by_part: HashMap<u32, Vec<usize>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate().filter(|(_, t)| t.alive) {
        by_part.entry(t.part).or_default().push(ti);
    }
    for &i in placed {
        by_part.entry(i as u32).or_default();
    }
    let mut face_done: Vec<Vec<bool>> = part_faces
        .iter()
        .map(|p| vec![false; p.faces.len()])
        .collect();
    for x in 0..part_faces.len() {
        for y in x + 1..part_faces.len() {
            for (fi, fa) in part_faces[x].faces.iter().enumerate() {
                for (fj, fb) in part_faces[y].faces.iter().enumerate() {
                    if face_done[x][fi] || face_done[y][fj] {
                        continue;
                    }
                    let same_plane = dot(fa.normal, fb.normal) < -0.999
                        && dot(sub(fb.centroid, fa.centroid), fa.normal).abs()
                            <= fopts.dist_tol + tol;
                    if !same_plane
                        || fa.loops.len() != fb.loops.len()
                        || (fa.area - fb.area).abs()
                            > 1e-3 * fa.area.max(fb.area) + tol * fa.perimeter
                    {
                        continue;
                    }
                    if !outline_on(fa, fb, tol) || !outline_on(fb, fa, tol) {
                        continue;
                    }
                    face_done[x][fi] = true;
                    face_done[y][fj] = true;
                    for (pf, f) in [(&part_faces[x], fa), (&part_faces[y], fb)] {
                        for &t in &f.triangles {
                            tris[pf.tri_ids[t as usize]].alive = false;
                            removed += 1;
                        }
                    }
                    // Seam triangles that are not part of the face region (slivers hanging on a
                    // vertex, folded-over slivers of a sloppy cap) would stay behind on one side
                    // only: remove everything of both parts that lies in the seam plane inside the
                    // seam outline.
                    let outline: Vec<Vec<[f64; 2]>> = fa
                        .loops
                        .iter()
                        .map(|l| l.points.iter().map(|&p| fa.to_plane(p)).collect())
                        .collect();
                    for px in [placed[x] as u32, placed[y] as u32] {
                        for &ti in &by_part[&px] {
                            if !tris[ti].alive {
                                continue;
                            }
                            let c = tris[ti].v.map(|v| pts[v as usize]);
                            if c.iter().any(|&p| {
                                dot(sub(p, fa.centroid), fa.normal).abs() > fopts.dist_tol + tol
                            }) {
                                continue;
                            }
                            let n2 = crate::math::tri_normal2(&c);
                            let len = crate::math::norm(n2);
                            // Either orientation: sloppy caps contain folded-over slivers.
                            if len > 1e-12 && dot(n2, fa.normal).abs() < 0.99 * len {
                                continue;
                            }
                            let m = fa.to_plane([
                                (c[0][0] + c[1][0] + c[2][0]) / 3.0,
                                (c[0][1] + c[1][1] + c[2][1]) / 3.0,
                                (c[0][2] + c[1][2] + c[2][2]) / 3.0,
                            ]);
                            if inside_or_near(m, &outline, tol) {
                                tris[ti].alive = false;
                                removed += 1;
                            }
                        }
                    }
                    // T-junctions: vertices of one outline inside an edge of the other. Between
                    // exactly placed parts only vertices that really lie on the edge count.
                    let (px, py) = (placed[x] as u32, placed[y] as u32);
                    let t_tol = if exact_parts.contains(&(px.min(py), px.max(py))) {
                        EXACT
                    } else {
                        opts.weld_tol
                    };
                    for (f, g) in [(fa, fb), (fb, fa)] {
                        // Only vertices the outline of `f` does not have itself can be T-junctions.
                        let own: HashSet<u32> = f
                            .loops
                            .iter()
                            .flat_map(|l| l.points.iter())
                            .filter_map(|&p| id_of(p))
                            .collect();
                        let other: Vec<(u32, V3)> = g
                            .loops
                            .iter()
                            .flat_map(|l| l.points.iter())
                            .filter_map(|&p| id_of(p))
                            .filter(|i| !own.contains(i))
                            .map(|i| (i, pts[i as usize]))
                            .collect();
                        for l in &f.loops {
                            let n = l.points.len();
                            for k in 0..n {
                                let (Some(a), Some(b)) =
                                    (id_of(l.points[k]), id_of(l.points[(k + 1) % n]))
                                else {
                                    continue;
                                };
                                if a == b {
                                    continue;
                                }
                                let (lo, hi) = (a.min(b), a.max(b));
                                for &(m, pm) in &other {
                                    if m == a || m == b {
                                        continue;
                                    }
                                    let (t, d) = seg_param(pm, pts[lo as usize], pts[hi as usize]);
                                    if d <= t_tol && t > 0.0 && t < 1.0 {
                                        let e = splits.entry((lo, hi)).or_default();
                                        if !e.iter().any(|s| s.1 == m) {
                                            e.push((t, m));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    removed
}

/// Even-odd point-in-polygon over all loops, or within `tol` of an outline edge.
fn inside_or_near(p: [f64; 2], loops: &[Vec<[f64; 2]>], tol: f64) -> bool {
    let mut inside = false;
    for l in loops {
        let n = l.len();
        for i in 0..n {
            let (a, b) = (l[i], l[(i + 1) % n]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
            {
                inside = !inside;
            }
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l2 = dx * dx + dy * dy;
            let t = if l2 > 0.0 {
                (((p[0] - a[0]) * dx + (p[1] - a[1]) * dy) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if (p[0] - a[0] - dx * t).hypot(p[1] - a[1] - dy * t) <= tol {
                return true;
            }
        }
    }
    inside
}

/// Vertices of two parts closer than this are the same vertex beyond doubt, mm.
const EXACT: f64 = 1e-6;

type Welded = (Mesh, Vec<u32>, Vec<Range<usize>>, usize);

fn weld_build(
    parts: &[Part],
    transforms: &[Option<Transform>],
    placed: &[usize],
    bodies: &[Body],
    opts: &BuildOptions,
    attr_of: &dyn Fn(usize, usize, u32) -> u32,
) -> Welded {
    // 1. Vertices: exact duplicates inside a part; across parts, vertices within `weld_tol` are
    //    clustered closest pair first, and a cluster never holds two vertices of the same part.
    //    So no edge of a part can collapse and close-by seam vertices cannot be mixed up.
    let mut verts: Vec<(V3, u32)> = Vec::new(); // (world position, part)
    let mut part_ids: Vec<Vec<u32>> = Vec::new(); // per placed part: mesh vertex -> index into `verts`
    for &i in placed {
        let t = transforms[i].expect("placed");
        let mut own = Welder::new(1e-9);
        let base = verts.len() as u32;
        part_ids.push(
            parts[i]
                .mesh
                .positions
                .iter()
                .map(|&p| base + own.insert(t.apply(p)))
                .collect(),
        );
        verts.extend(own.points.iter().map(|&p| (p, i as u32)));
    }
    let cell = 2.0 * opts.weld_tol.max(1e-9);
    let key = |p: V3| {
        [
            (p[0] / cell).floor() as i64,
            (p[1] / cell).floor() as i64,
            (p[2] / cell).floor() as i64,
        ]
    };
    let mut grid: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for (vi, (p, _)) in verts.iter().enumerate() {
        grid.entry(key(*p)).or_default().push(vi as u32);
    }
    let mut pairs: Vec<(f64, u32, u32)> = Vec::new();
    for (vi, &(p, part)) in verts.iter().enumerate() {
        let mut seen: Vec<[i64; 3]> = Vec::with_capacity(8);
        for corner in 0..8 {
            let h = opts.weld_tol;
            let k = key([
                p[0] + if corner & 1 == 0 { -h } else { h },
                p[1] + if corner & 2 == 0 { -h } else { h },
                p[2] + if corner & 4 == 0 { -h } else { h },
            ]);
            if seen.contains(&k) {
                continue;
            }
            seen.push(k);
            for &o in grid.get(&k).map(|v| v.as_slice()).unwrap_or(&[]) {
                if o as usize > vi && verts[o as usize].1 != part {
                    let d = dist(p, verts[o as usize].0);
                    if d <= opts.weld_tol {
                        pairs.push((d, vi as u32, o));
                    }
                }
            }
        }
    }
    // Two parts that already share exact seam vertices are placed exactly; between them the coarse
    // tolerance would only mix up distinct vertices that happen to lie close together.
    let mut exact: HashMap<(u32, u32), usize> = HashMap::new();
    let part_pair = |a: u32, b: u32| {
        let (pa, pb) = (verts[a as usize].1, verts[b as usize].1);
        (pa.min(pb), pa.max(pb))
    };
    for &(d, a, b) in &pairs {
        if d <= EXACT {
            *exact.entry(part_pair(a, b)).or_default() += 1;
        }
    }
    pairs.retain(|&(d, a, b)| d <= EXACT || exact.get(&part_pair(a, b)).copied().unwrap_or(0) < 3);
    let exact_parts: HashSet<(u32, u32)> = exact
        .iter()
        .filter(|(_, &c)| c >= 3)
        .map(|(k, _)| *k)
        .collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut root: Vec<u32> = (0..verts.len() as u32).collect();
    let mut members: HashMap<u32, Vec<u32>> = HashMap::new(); // root -> parts in the cluster (if merged)
    fn find_root(root: &mut [u32], mut x: u32) -> u32 {
        while root[x as usize] != x {
            root[x as usize] = root[root[x as usize] as usize];
            x = root[x as usize];
        }
        x
    }
    for &(_, a, b) in &pairs {
        let (ra, rb) = (find_root(&mut root, a), find_root(&mut root, b));
        if ra == rb {
            continue;
        }
        let pa = members
            .remove(&ra)
            .unwrap_or_else(|| vec![verts[ra as usize].1]);
        let pb = members
            .remove(&rb)
            .unwrap_or_else(|| vec![verts[rb as usize].1]);
        if pa.iter().any(|x| pb.contains(x)) {
            members.insert(ra, pa);
            members.insert(rb, pb);
            continue;
        }
        let (keep, drop) = (ra.min(rb), ra.max(rb));
        root[drop as usize] = keep;
        members.insert(keep, pa.into_iter().chain(pb).collect());
    }
    let mut global_of: HashMap<u32, u32> = HashMap::new();
    let mut pts: Vec<V3> = Vec::new();
    let mut tris: Vec<Tri> = Vec::new();
    for (bi, &i) in placed.iter().enumerate() {
        let flip = transforms[i].expect("placed").mirrors();
        let ids: Vec<u32> = part_ids[bi]
            .iter()
            .map(|&v| {
                let r = find_root(&mut root, v);
                *global_of.entry(r).or_insert_with(|| {
                    pts.push(verts[r as usize].0);
                    (pts.len() - 1) as u32
                })
            })
            .collect();
        for (ti, tri) in parts[i].mesh.triangles.iter().enumerate() {
            let [a, b, c] = [
                ids[tri[0] as usize],
                ids[tri[1] as usize],
                ids[tri[2] as usize],
            ];
            let v = if flip { [a, c, b] } else { [a, b, c] };
            if v[0] != v[1] && v[1] != v[2] && v[2] != v[0] {
                tris.push(Tri {
                    v,
                    part: i as u32,
                    attr: attr_of(i, ti, bodies[bi].color),
                    alive: true,
                });
            }
        }
    }

    // 2. Planar seam faces with equal outlines (any triangulation on either side).
    let mut lookup = Welder::new(1e-6);
    let lookup_ids: Vec<u32> = pts.iter().map(|&p| lookup.insert(p)).collect();
    let mut rep_to_global: HashMap<u32, u32> = HashMap::new();
    for (g, &l) in lookup_ids.iter().enumerate() {
        rep_to_global.entry(l).or_insert(g as u32);
    }
    let id_of = |p: V3| -> Option<u32> {
        lookup
            .find(p, None)
            .and_then(|l| rep_to_global.get(&l).copied())
    };
    let mut splits: HashMap<(u32, u32), Vec<(f64, u32)>> = HashMap::new();
    let mut removed = seam_pass(
        &mut tris,
        &pts,
        placed,
        false,
        opts.seam_min_area,
        opts,
        &exact_parts,
        &mut splits,
        &id_of,
    );

    // 3. Identical triangles of two parts with opposite orientation cancel out (non-planar seams,
    //    seams that are shared between more than two parts).
    let canon = |v: [u32; 3]| -> ([u32; 3], bool) {
        let k = (0..3).min_by_key(|&k| v[k]).unwrap();
        let r = [v[k], v[(k + 1) % 3], v[(k + 2) % 3]];
        if r[1] < r[2] {
            (r, true)
        } else {
            ([r[0], r[2], r[1]], false)
        }
    };
    let mut by_key: HashMap<[u32; 3], Vec<(usize, bool)>> = HashMap::new();
    for (ti, t) in tris.iter().enumerate().filter(|(_, t)| t.alive) {
        let (k, dir) = canon(t.v);
        by_key.entry(k).or_default().push((ti, dir));
    }
    for group in by_key.values() {
        if let [(x, dx), (y, dy)] = group[..] {
            if dx != dy && tris[x].part != tris[y].part {
                tris[x].alive = false;
                tris[y].alive = false;
                removed += 2;
            }
        }
    }

    // 4. Small planar leftovers between parts (for example quads split along different diagonals).
    removed += seam_pass(
        &mut tris,
        &pts,
        placed,
        true,
        0.0,
        opts,
        &exact_parts,
        &mut splits,
        &id_of,
    );
    for s in splits.values_mut() {
        s.sort_by(|a, b| a.0.total_cmp(&b.0));
    }

    // 5. Emit, splitting triangles at T-junctions so both sides share all seam vertices.
    let mut mesh = Mesh::default();
    let mut tri_part = Vec::new();
    let mut ranges = Vec::new();
    let mut remap: HashMap<u32, u32> = HashMap::new();
    for &i in placed {
        let start = mesh.triangles.len();
        for t in tris.iter().filter(|t| t.alive && t.part == i as u32) {
            let mut work = vec![t.v];
            while let Some(v) = work.pop() {
                let hit = (0..3).find_map(|k| {
                    let (a, b) = (v[k], v[(k + 1) % 3]);
                    splits.get(&(a.min(b), a.max(b))).map(|s| (k, s))
                });
                match hit {
                    None => {
                        let out = v.map(|g| {
                            *remap.entry(g).or_insert_with(|| {
                                mesh.positions.push(pts[g as usize]);
                                (mesh.positions.len() - 1) as u32
                            })
                        });
                        mesh.triangles.push(out);
                        mesh.tri_attr.push(t.attr);
                        tri_part.push(t.part);
                    }
                    Some((k, s)) => {
                        let (a, b, r) = (v[k], v[(k + 1) % 3], v[(k + 2) % 3]);
                        let mut chain: Vec<u32> = s.iter().map(|x| x.1).collect();
                        if a > b {
                            chain.reverse();
                        }
                        let mut prev = a;
                        for m in chain.into_iter().chain([b]) {
                            if m != prev && m != r && prev != r {
                                work.push([prev, m, r]);
                            }
                            prev = m;
                        }
                    }
                }
            }
        }
        ranges.push(start..mesh.triangles.len());
    }
    (mesh, tri_part, ranges, removed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::refslice::{cut_plane, models};

    fn halves() -> (Mesh, Vec<Part>) {
        let m = models::blob(15.0, 3);
        let (a, b) = cut_plane(&m, [0.3, 0.1, 1.7], [0.2, -0.1, 0.97]);
        let mut pa = Part::new("a", a);
        pa.filament = Some(2);
        let mut pb = Part::new("b", b);
        pb.filament = Some(5);
        (m, vec![pa, pb])
    }

    #[test]
    fn separate_bodies_keep_parts_and_colours() {
        let (m, parts) = halves();
        let id = [Some(Transform::IDENTITY); 2];
        let r = build(&parts, &id, &BuildOptions::default());
        assert!(
            r.is_watertight() && r.warnings.is_empty(),
            "{:?}",
            r.warnings
        );
        assert_eq!(r.bodies.len(), 2);
        assert!((r.volume - m.signed_volume()).abs() < 1e-6);
        assert!(r.mesh.tri_attr[r.bodies[0].triangles.clone()]
            .iter()
            .all(|&c| c == 2));
        assert!(r.mesh.tri_attr[r.bodies[1].triangles.clone()]
            .iter()
            .all(|&c| c == 5));
        assert_eq!(r.mesh.tri_attr.len(), r.mesh.triangles.len());
        assert!(r.fit.unwrap().pairs[0].contact_area > 100.0);
    }

    #[test]
    fn weld_restores_the_original_surface() {
        let (m, parts) = halves();
        let id = [Some(Transform::IDENTITY); 2];
        let r = build(
            &parts,
            &id,
            &BuildOptions {
                mode: BodyMode::WeldSeams,
                fallback_to_bodies: false,
                ..Default::default()
            },
        );
        assert_eq!(r.mode, BodyMode::WeldSeams);
        assert!(r.is_watertight(), "{:?} {:?}", r.topology, r.warnings);
        assert!((r.volume - m.signed_volume()).abs() < 1e-6);
        assert!(
            (r.area - surface_area(&m)).abs() < 1e-6,
            "{} vs {}",
            r.area,
            surface_area(&m)
        );
        assert!(r.removed_triangles > 0);
        let colours: std::collections::BTreeSet<u32> = r.mesh.tri_attr.iter().copied().collect();
        assert_eq!(colours.into_iter().collect::<Vec<_>>(), vec![2, 5]);
    }

    #[test]
    fn weld_stitches_differently_tessellated_seams() {
        // Two boxes sharing a face; one has an extra vertex on a seam edge.
        let a = models::cuboid([0.0; 3], [10.0, 10.0, 10.0]);
        let b0 = models::cuboid([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]);
        // Cutting b0 parallel to the seam leaves the seam intact; cutting it across adds vertices on the seam outline.
        let (b1, b2) = cut_plane(&b0, [0.0, 0.0, 4.3], [0.0, 0.0, 1.0]);
        let parts = vec![Part::new("a", a), Part::new("b1", b1), Part::new("b2", b2)];
        let id = [Some(Transform::IDENTITY); 3];
        let r = build(
            &parts,
            &id,
            &BuildOptions {
                mode: BodyMode::WeldSeams,
                ..Default::default()
            },
        );
        // a's seam face faces two smaller faces: not a 1:1 seam, so only b1/b2 can be welded and the
        // result is not one closed shell -> fallback.
        assert_eq!(r.mode, BodyMode::SeparateBodies);
        assert!(r.warnings.contains(&Warning::WeldFellBack));
        assert!(r.is_watertight());
        // 1:1 seam with T-junction vertices: weld b1+b2 first into one box (keeps the extra seam vertices).
        let b = build(
            &parts[1..],
            &id[..2],
            &BuildOptions {
                mode: BodyMode::WeldSeams,
                fallback_to_bodies: false,
                ..Default::default()
            },
        );
        assert!(b.is_watertight(), "{:?}", b.topology);
        let parts2 = vec![parts[0].clone(), Part::new("b", b.mesh)];
        let r2 = build(
            &parts2,
            &id[..2],
            &BuildOptions {
                mode: BodyMode::WeldSeams,
                fallback_to_bodies: false,
                ..Default::default()
            },
        );
        assert!(r2.is_watertight(), "{:?} {:?}", r2.topology, r2.warnings);
        assert!(
            (r2.volume - 2000.0).abs() < 1e-9 && (r2.area - 1000.0).abs() < 1e-9,
            "{} {}",
            r2.volume,
            r2.area
        );
    }
}
