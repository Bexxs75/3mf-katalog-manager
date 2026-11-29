use crate::{
    jobs,
    ops_mesh::{self, Input},
    project, ProgressSink,
};
use serde_json::{json, Value};
use splitter_3mf::document::BuildObject;
use splitter_connectors as c;
use splitter_mesh::{
    math::{dist, dot},
    Mesh,
};
use splitter_protocol::{add_connectors as wire, CapInfo, EngineError};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::AtomicBool,
};

/// Cap data is measured in double precision, the part files store single precision, so the same
/// face differs by a few 1e-6 mm after writing. Looser than that would confuse neighbouring faces.
fn cap_tolerance(area_mm2: f64) -> f64 {
    1e-4 * area_mm2.sqrt().max(1.0)
}

fn rim(r: &wire::RimSpec) -> Result<c::RimSpec, EngineError> {
    let spec = c::RimSpec {
        width_mm: r.width_mm,
        height_mm: r.height_mm,
        edge_distance_mm: r.edge_distance_mm,
        clearance_mm: r.clearance_mm,
        axial_clearance_mm: r.axial_clearance_mm.unwrap_or(r.clearance_mm),
    };
    spec.validate()
        .map_err(|_| ops_mesh::bad("invalid_rim_spec"))?;
    Ok(spec)
}

fn adapter_union(
    a: &splitter_adapters::ManifoldAdapter,
    x: &Mesh,
    y: &Mesh,
) -> Result<Mesh, EngineError> {
    c::BooleanOps::union(a, x, y).map_err(|_| ops_mesh::failed("rim_boolean_failed"))
}

fn adapter_difference(
    a: &splitter_adapters::ManifoldAdapter,
    x: &Mesh,
    y: &Mesh,
) -> Result<Mesh, EngineError> {
    c::BooleanOps::difference(a, x, y).map_err(|_| ops_mesh::failed("rim_boolean_failed"))
}

fn rim_failure(e: c::RimError) -> EngineError {
    match e {
        c::RimError::InvalidSpec => ops_mesh::bad("invalid_rim_spec"),
        c::RimError::FaceTooSmall => ops_mesh::failed("rim_face_too_small"),
        c::RimError::Boolean => ops_mesh::failed("rim_boolean_failed"),
    }
}

fn spec(s: &wire::ConnectorSpec) -> Result<c::ConnectorSpec, EngineError> {
    let axial = s.axial_clearance_mm.unwrap_or(s.clearance_mm);
    if !s.clearance_mm.is_finite() || s.clearance_mm < 0.0 || !axial.is_finite() || axial < 0.0 {
        return Err(ops_mesh::bad("invalid_connector_spec"));
    }
    if matches!(s.shape, wire::ConnectorShape::None) {
        return Ok(c::ConnectorSpec {
            shape: c::ConnectorShape::None,
            ..Default::default()
        });
    }
    let spec = c::ConnectorSpec {
        shape: match s.shape {
            wire::ConnectorShape::None => c::ConnectorShape::None,
            wire::ConnectorShape::TriangularPrism => c::ConnectorShape::TriangularPrism,
            wire::ConnectorShape::Cylinder => c::ConnectorShape::Cylinder,
            wire::ConnectorShape::Cuboid => c::ConnectorShape::Cuboid,
        },
        peg: match s.peg {
            wire::PegKind::Partial => c::PegKind::Partial,
            wire::PegKind::Body => c::PegKind::Body,
        },
        size_mm: s.size_mm,
        length_mm: s.length_mm,
        aspect: s.aspect,
        chamfer_mm: s.chamfer_mm,
        clearance: c::Clearance::lateral_axial(s.clearance_mm, axial),
        segments: s.segments,
    };
    spec.validate()
        .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?;
    Ok(spec)
}

/// Recover a uniquely identified connected planar region, including its holes.
fn region(mesh: &Mesh, cap: &CapInfo, frame: &c::Frame) -> Result<c::Region2, EngineError> {
    if !cap.area_mm2.is_finite()
        || cap.area_mm2 <= 0.0
        || cap
            .centroid
            .iter()
            .chain(&cap.normal)
            .any(|v| !v.is_finite())
        || (dot(cap.normal, cap.normal) - 1.0).abs() > 1e-6
    {
        return Err(ops_mesh::bad("invalid_cap"));
    }
    let tol = cap_tolerance(cap.area_mm2);
    let tris: Vec<_> = (0..mesh.triangles.len())
        .filter(|&i| {
            dot(mesh.triangle_normal(i), cap.normal) > 1.0 - 1e-7
                && mesh
                    .corners(i)
                    .iter()
                    .all(|&p| frame.to_local(p).1.abs() <= tol)
        })
        .map(|i| i as u32)
        .collect();
    let surface = splitter_mesh::submesh(mesh, &tris);
    let mut matches: Vec<_> = splitter_mesh::split_components(&surface)
        .into_iter()
        .filter(|m| {
            (m.surface_area() - cap.area_mm2).abs() <= 1e-5 * cap.area_mm2.max(1.0)
                && m.surface_centroid()
                    .is_some_and(|p| dist(p, cap.centroid) <= tol)
        })
        .collect();
    if matches.len() != 1 {
        return Err(ops_mesh::bad("cap_geometry_mismatch"));
    }
    let surface = matches.remove(0);
    let boundaries = splitter_mesh::Topology::build(&surface).boundary_loops();
    if boundaries.is_empty() || boundaries.iter().any(|l| !l.closed || !l.consistent) {
        return Err(ops_mesh::bad("invalid_cap_boundary"));
    }
    let mut loops: Vec<Vec<[f64; 2]>> = boundaries
        .iter()
        .map(|l| {
            l.vertices
                .iter()
                .map(|&v| frame.to_local(surface.positions[v as usize]).0)
                .collect()
        })
        .collect();
    loops.sort_by(|a, b| {
        c::geom2::signed_area(b)
            .abs()
            .total_cmp(&c::geom2::signed_area(a).abs())
    });
    let outer = loops.remove(0);
    let region =
        c::Region2::new(outer, loops).map_err(|_| ops_mesh::bad("invalid_cap_boundary"))?;
    if !region.is_simple() {
        return Err(ops_mesh::bad("invalid_cap_boundary"));
    }
    Ok(region)
}

/// The cap `id` and the index of the one part that holds it.
fn owner<'a>(
    parts: &'a [wire::ConnectorInput],
    id: &str,
) -> Result<(usize, &'a CapInfo), EngineError> {
    let found: Vec<_> = parts
        .iter()
        .enumerate()
        .flat_map(|(i, p)| {
            p.caps
                .iter()
                .filter(|c| c.cap_id == id)
                .map(move |c| (i, c))
        })
        .collect();
    if found.len() != 1 {
        return Err(ops_mesh::bad("cap_not_found"));
    }
    Ok(found[0])
}

/// The request's settings in the connector crate's terms, checked before any file is read.
struct Settings {
    spec: c::ConnectorSpec,
    rim: Option<c::RimSpec>,
    connectors: bool,
    params: c::PlacementParams,
}

fn settings(args: &wire::AddConnectorsArgs) -> Result<Settings, EngineError> {
    let ids: BTreeSet<_> = args.parts.iter().map(|p| p.part_id.as_str()).collect();
    if args.pairs.is_empty()
        || args.pairs.len() > 64
        || args.parts.len() < 2
        || args.parts.len() > splitter_protocol::MAX_PARTS
        || ids.len() != args.parts.len()
        || ids.contains("")
    {
        return Err(ops_mesh::bad("cap_pairs_required"));
    }
    if [args.min_wall_mm, args.min_spacing_mm]
        .iter()
        .any(|v| !v.is_finite() || *v < 0.0)
    {
        return Err(ops_mesh::bad("invalid_placement"));
    }
    let spec = spec(&args.spec)?;
    let rim = args.rim.as_ref().map(rim).transpose()?;
    let connectors = spec.shape != c::ConnectorShape::None;
    if !connectors && rim.is_none() {
        return Err(ops_mesh::bad("invalid_connector_spec"));
    }
    let count = match args.count {
        wire::ConnectorCount::Fixed { count } if count > 0 && count <= 64 => {
            c::CountRule::Fixed(count)
        }
        wire::ConnectorCount::Area { cm2 } if cm2.is_finite() && cm2 > 0.0 => {
            c::CountRule::AreaPerConnector { cm2 }
        }
        wire::ConnectorCount::Coverage { percent }
            if percent.is_finite() && percent > 0.0 && percent <= 100.0 =>
        {
            c::CountRule::Coverage { percent }
        }
        _ => return Err(ops_mesh::bad("invalid_connector_count")),
    };
    let params = c::PlacementParams {
        count,
        min_wall_mm: args.min_wall_mm,
        min_spacing_mm: args.min_spacing_mm,
        ..Default::default()
    };
    Ok(Settings {
        spec,
        rim,
        connectors,
        params,
    })
}

/// A part read from its file: the selected object and its welded mesh.
struct Part {
    input: Input,
    object: BuildObject,
    mesh: Mesh,
}

fn read_part(
    part: &wire::ConnectorInput,
    max: u64,
    cancel: &AtomicBool,
) -> Result<Part, EngineError> {
    let input = Input::read(&part.input, max, cancel)?;
    let mut objects = input.selected(part.object_id)?;
    if objects.len() != 1 {
        return Err(ops_mesh::bad("connector_object_ambiguous"));
    }
    let object = objects.remove(0);
    let mesh = splitter_mesh::weld_vertices(&input.mesh(&object)?, 0.0);
    Ok(Part {
        input,
        object,
        mesh,
    })
}

/// One selected face pair: the parts it joins (`a` carries the pegs) and both regions.
struct Face {
    a: usize,
    b: usize,
    frame: c::Frame,
    ra: c::Region2,
    rb: c::Region2,
}

/// Reads every part a selected pair touches and verifies all pairs before Boolean operations
/// alter any outline. The map holds the parts by their index in the request.
fn read_faces(
    args: &wire::AddConnectorsArgs,
    max: u64,
    cancel: &AtomicBool,
) -> Result<(BTreeMap<usize, Part>, Vec<Face>), EngineError> {
    if !args.parts.iter().all(|p| {
        std::path::Path::new(&p.input)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
    }) {
        return Err(project::unsupported("connector_requires_3mf"));
    }
    let mut seen = BTreeSet::new();
    let mut owners = Vec::new();
    for pair in &args.pairs {
        // A face belongs to one pair only; a second use would cut into the first one's pegs.
        if !seen.insert(&pair.cap_a) || !seen.insert(&pair.cap_b) {
            return Err(ops_mesh::bad("duplicate_cap_pair"));
        }
        let (ia, ca) = owner(&args.parts, &pair.cap_a)?;
        let (ib, cb) = owner(&args.parts, &pair.cap_b)?;
        let mutual = ia != ib
            && ca
                .pair
                .as_ref()
                .is_some_and(|p| p.part_id == args.parts[ib].part_id && p.cap_id == cb.cap_id)
            && cb
                .pair
                .as_ref()
                .is_some_and(|p| p.part_id == args.parts[ia].part_id && p.cap_id == ca.cap_id);
        if !mutual || ca.plane != cb.plane || dot(ca.normal, cb.normal) > -1.0 + 1e-7 {
            return Err(ops_mesh::bad("cap_pair_mismatch"));
        }
        owners.push((ia, ca, ib, cb));
    }
    let mut parts = BTreeMap::new();
    for &(ia, _, ib, _) in &owners {
        for i in [ia, ib] {
            if let std::collections::btree_map::Entry::Vacant(slot) = parts.entry(i) {
                let part = read_part(&args.parts[i], max, cancel)?;
                if !splitter_mesh::analyze(&part.mesh).is_clean() {
                    return Err(ops_mesh::failed("connector_input_not_watertight"));
                }
                slot.insert(part);
            }
        }
    }
    let mut faces = Vec::new();
    for (ia, ca, ib, cb) in owners {
        let frame = c::Frame::from_normal(ca.centroid, ca.normal)
            .ok_or_else(|| ops_mesh::bad("invalid_cap"))?;
        let ra = region(&parts[&ia].mesh, ca, &frame)?;
        let rb = region(&parts[&ib].mesh, cb, &frame)?;
        let tol = cap_tolerance(ca.area_mm2);
        if (ra.area() - rb.area()).abs() > tol * tol.max(1.0)
            || ra.loops().flatten().any(|&p| rb.boundary_distance(p) > tol)
            || rb.loops().flatten().any(|&p| ra.boundary_distance(p) > tol)
        {
            return Err(ops_mesh::bad("cap_pair_mismatch"));
        }
        faces.push(Face {
            a: ia,
            b: ib,
            frame,
            ra,
            rb,
        });
    }
    Ok((parts, faces))
}

/// Connector positions on one face pair, the same for planning and for the real run.
fn placements(
    face: &Face,
    pair: &wire::ConnectorPair,
    s: &Settings,
) -> Result<Vec<c::Placement>, EngineError> {
    // Connectors stay inside the ridge, so they are placed on the face without its rim zone.
    let (ra_c, rb_c) = match &s.rim {
        Some(r) => (
            c::offset_inward(&face.ra, r.reach_mm()).map_err(rim_failure)?,
            c::offset_inward(&face.rb, r.reach_mm()).map_err(rim_failure)?,
        ),
        None => (face.ra.clone(), face.rb.clone()),
    };
    let mut placements = Vec::new();
    if !s.connectors {
    } else if let Some(manual) = &pair.positions {
        if manual.is_empty() || manual.len() > 64 {
            return Err(ops_mesh::bad("invalid_connector_count"));
        }
        for p in manual {
            let candidate = c::Placement {
                pos: p.pos,
                rotation: p.rotation,
            };
            for region in [&ra_c, &rb_c] {
                c::check_manual(region, &s.spec, &s.params, &placements, candidate, &|_| {
                    true
                })
                .map_err(|e| match e {
                    c::PlacementError::TooCloseToConnector { .. } => {
                        ops_mesh::failed("connector_collision")
                    }
                    _ => ops_mesh::failed("connector_face_too_small"),
                })?;
            }
            placements.push(candidate);
        }
    } else {
        let placed = c::place_auto(&ra_c, &s.spec, &s.params)
            .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?;
        if placed.placements.len() != placed.requested || placed.placements.is_empty() {
            return Err(ops_mesh::failed("connector_face_too_small"));
        }
        placements = placed.placements;
        let mut checked = Vec::new();
        for &p in &placements {
            c::check_manual(&rb_c, &s.spec, &s.params, &checked, p, &|_| true)
                .map_err(|_| ops_mesh::failed("connector_face_too_small"))?;
            checked.push(p);
        }
    }
    Ok(placements)
}

/// Whether part B keeps enough material behind the groove of a rim.
fn rim_depth_fits(mb: &Mesh, frame: &c::Frame, r: &c::RimSpec, min_wall_mm: f64) -> bool {
    let behind = mb
        .positions
        .iter()
        .map(|&p| frame.to_local(p).1)
        .fold(f64::NEG_INFINITY, f64::max);
    behind >= r.groove_depth_mm() + min_wall_mm
}

/// Checks the request like `run` and returns where the connectors would go, without any
/// Boolean operation and without writing a file. Sockets that would break through another
/// face of a part and rims without material behind the groove are refused here already.
pub(crate) fn plan(
    args: wire::AddConnectorsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let s = settings(&args)?;
    progress.set_stage("read");
    progress.report(0, None);
    let (parts, faces) = read_faces(&args, max, cancel)?;
    let mut pairs = Vec::new();
    for (pair, face) in args.pairs.iter().zip(&faces) {
        jobs::check_cancel(cancel)?;
        let placements = placements(face, pair, &s)?;
        let (ma, mb) = (&parts[&face.a].mesh, &parts[&face.b].mesh);
        for p in &placements {
            let mut sides = vec![(c::Side::SocketPart, mb)];
            if s.spec.peg == c::PegKind::Body {
                sides.push((c::Side::PegPart, ma));
            }
            for (side, part) in sides {
                if !c::depth_clear(part, &face.frame, &s.spec, p, side, args.min_wall_mm)
                    .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?
                {
                    return Err(ops_mesh::failed("connector_collision"));
                }
            }
        }
        if let Some(r) = &s.rim {
            if !rim_depth_fits(mb, &face.frame, r, args.min_wall_mm) {
                return Err(ops_mesh::failed("rim_depth_collision"));
            }
        }
        pairs.push(wire::PlannedPair {
            cap_a: pair.cap_a.clone(),
            cap_b: pair.cap_b.clone(),
            points: placements
                .iter()
                .map(|p| face.frame.to_world(p.pos, 0.0))
                .collect(),
            normal: face.frame.n,
        });
    }
    Ok(json!(wire::PlanConnectorsResult { pairs }))
}

/// A part file with its loose dowels: built together so their origin count and part ids agree.
/// Returns the part's file followed by one file per dowel.
fn encode_with_dowels(part: &Part, dowels: &[&Mesh]) -> Result<Vec<Vec<u8>>, EngineError> {
    if dowels.is_empty() {
        return Ok(vec![part
            .input
            .encode(&[(part.object.clone(), part.mesh.clone())])?]);
    }
    let doc0 = &part.input.doc;
    let mut pieces = vec![project::split_part(
        doc0,
        &part.object,
        &project::from_shared(part.mesh.clone()),
    )?];
    for (i, m) in dowels.iter().enumerate() {
        let mut piece =
            project::split_part(doc0, &part.object, &project::from_shared((*m).clone()))?;
        piece.name = Some(format!("Dowel {}", i + 1));
        pieces.push(piece);
    }
    let (mut doc, report) = splitter_3mf::split::apply_split(
        doc0.clone(),
        &pieces,
        &splitter_3mf::SplitOptions {
            run_id: Some(jobs::new_run_id()),
            drop_to_bed: Some(false),
            ..Default::default()
        },
    )
    .map_err(|_| ops_mesh::failed("project_update_failed"))?;
    ops_mesh::retain_origins(doc0, &mut doc, &pieces, &report, 1)?;
    let generated: BTreeSet<_> = report.parts.iter().map(|p| p.object_id).collect();
    let all: BTreeSet<_> = doc
        .build_objects()
        .map_err(project::invalid)?
        .iter()
        .map(|o| o.object_id)
        .collect();
    let mut files = Vec::new();
    for i in 0..pieces.len() {
        let keep = report
            .parts
            .iter()
            .filter(|p| p.part == i)
            .map(|p| p.object_id)
            .collect();
        // The part keeps the other objects of its file; a dowel file holds the dowel only.
        files.push(project::select(
            &doc,
            &keep,
            if i == 0 { &generated } else { &all },
        )?);
    }
    Ok(files)
}

pub(crate) fn run(
    args: wire::AddConnectorsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    jobs::check_output_dir(&args.output_dir)?;
    let s = settings(&args)?;
    progress.set_stage("read");
    progress.report(0, None);
    let (mut parts, faces) = read_faces(&args, max, cancel)?;
    // Loose dowels with the index of the part that carries their pegs' side A.
    let mut dowels: Vec<(usize, Mesh)> = Vec::new();
    progress.set_stage("connectors");
    for (i, (pair, face)) in args.pairs.iter().zip(&faces).enumerate() {
        jobs::check_cancel(cancel)?;
        let placements = placements(face, pair, &s)?;
        if s.connectors
            && s.spec.peg == c::PegKind::Body
            && dowels.len() + placements.len() + args.parts.len() > splitter_protocol::MAX_PARTS
        {
            return Err(EngineError::new(splitter_protocol::ErrorKind::TooManyParts));
        }
        if s.connectors {
            let (ma, mb) = (&parts[&face.a].mesh, &parts[&face.b].mesh);
            let applied = c::apply_connectors(
                &splitter_adapters::ManifoldAdapter,
                ma,
                mb,
                &face.frame,
                &s.spec,
                &placements,
                &c::ApplyOptions {
                    min_wall_mm: args.min_wall_mm,
                    attr_a: ma.attr(0),
                    attr_b: mb.attr(0),
                    ..Default::default()
                },
            )
            .map_err(|e| match e {
                c::ApplyError::DepthCollision { .. } => ops_mesh::failed("connector_collision"),
                c::ApplyError::Boolean(splitter_adapters::AdapterError::Unavailable) => {
                    project::unsupported("manifold_unavailable")
                }
                c::ApplyError::Boolean(_) => ops_mesh::failed("connector_boolean_failed"),
                c::ApplyError::Spec(_) => ops_mesh::bad("invalid_connector_spec"),
            })?;
            parts.get_mut(&face.a).expect("read").mesh = applied.part_a;
            parts.get_mut(&face.b).expect("read").mesh = applied.part_b;
            dowels.extend(applied.dowels.into_iter().map(|m| (face.a, m)));
        }
        if let Some(r) = &s.rim {
            let adapter = splitter_adapters::ManifoldAdapter;
            let (ridge, groove) =
                c::build_rim(&adapter, &face.ra, &face.frame, r).map_err(rim_failure)?;
            // The groove must stay inside part B: deep enough material behind it, and everything
            // the cutter should remove really was part B (a breakthrough removes less).
            let depth = r.groove_depth_mm();
            let mb = &parts[&face.b].mesh;
            if !rim_depth_fits(mb, &face.frame, r, args.min_wall_mm) {
                return Err(ops_mesh::failed("rim_depth_collision"));
            }
            let before = mb.signed_volume().abs();
            let new_a = adapter_union(&adapter, &parts[&face.a].mesh, &ridge)?;
            let new_b = adapter_difference(&adapter, mb, &groove)?;
            let wanted = groove.signed_volume().abs() * depth / (depth + c::rim::OVERLAP_MM);
            if before - new_b.signed_volume().abs() < 0.98 * wanted {
                return Err(ops_mesh::failed("rim_depth_collision"));
            }
            parts.get_mut(&face.a).expect("read").mesh = new_a;
            parts.get_mut(&face.b).expect("read").mesh = new_b;
        }
        jobs::check_cancel(cancel)?;
        progress.report(i as u64 + 1, Some(args.pairs.len() as u64));
    }
    if parts
        .values()
        .map(|p| &p.mesh)
        .chain(dowels.iter().map(|(_, m)| m))
        .any(|m| m.is_empty() || !splitter_mesh::analyze(m).is_clean())
    {
        return Err(ops_mesh::failed("connector_result_not_watertight"));
    }
    // Every part in request order, then all dowels; untouched parts keep their file as it is.
    let mut files = Vec::new();
    let mut results = Vec::new();
    let mut dowel_files = Vec::new();
    let mut dowel_results = Vec::new();
    for (k, input) in args.parts.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        if let Some(part) = parts.get(&k) {
            let own: Vec<&Mesh> = dowels
                .iter()
                .filter(|(o, _)| *o == k)
                .map(|(_, m)| m)
                .collect();
            let mut encoded = encode_with_dowels(part, &own)?.into_iter();
            files.push(encoded.next().expect("part file"));
            results.push((
                Some(part.object.object_id),
                false,
                true,
                part.mesh.signed_volume(),
            ));
            dowel_files.extend(encoded);
            dowel_results.extend(own.iter().map(|m| (None, true, true, m.signed_volume())));
        } else {
            let part = read_part(input, max, cancel)?;
            files.push(std::fs::read(&input.input).map_err(|e| jobs::io_error(&e))?);
            let clean = splitter_mesh::analyze(&part.mesh).is_clean();
            results.push((
                Some(part.object.object_id),
                false,
                clean,
                part.mesh.signed_volume(),
            ));
        }
    }
    files.extend(dowel_files);
    results.extend(dowel_results);
    let names = ops_mesh::write_files(&args.output_dir, &files, cancel, progress)?;
    let parts = names
        .into_iter()
        .zip(results)
        .map(
            |(file, (object_id, dowel, watertight, volume))| wire::ConnectorPartResult {
                file,
                object_id,
                dowel,
                watertight,
                volume_mm3: volume.abs(),
            },
        )
        .collect();
    Ok(json!(wire::AddConnectorsResult { parts }))
}
