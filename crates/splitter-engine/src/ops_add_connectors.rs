use crate::{
    jobs,
    ops_mesh::{self, Input},
    project, ProgressSink,
};
use serde_json::{json, Value};
use splitter_connectors as c;
use splitter_mesh::{
    math::{dist, dot},
    Mesh,
};
use splitter_protocol::{add_connectors as wire, CapInfo, EngineError};
use std::{collections::BTreeSet, sync::atomic::AtomicBool};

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

fn selected_cap<'a>(part: &'a wire::ConnectorInput, id: &str) -> Result<&'a CapInfo, EngineError> {
    let caps: Vec<_> = part.caps.iter().filter(|c| c.cap_id == id).collect();
    if caps.len() != 1 {
        return Err(ops_mesh::bad("cap_not_found"));
    }
    Ok(caps[0])
}

pub(crate) fn run(
    args: wire::AddConnectorsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    jobs::check_output_dir(&args.output_dir)?;
    if args.pairs.is_empty()
        || args.pairs.len() > 64
        || args.parts[0].part_id == args.parts[1].part_id
        || args
            .parts
            .iter()
            .any(|p| p.part_id.is_empty() || p.caps.is_empty())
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
    progress.set_stage("read");
    progress.report(0, None);
    let a = Input::read(&args.parts[0].input, max, cancel)?;
    let b = Input::read(&args.parts[1].input, max, cancel)?;
    if !args.parts.iter().all(|p| {
        std::path::Path::new(&p.input)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
    }) {
        return Err(project::unsupported("connector_requires_3mf"));
    }
    let oa = a.selected(args.parts[0].object_id)?;
    let ob = b.selected(args.parts[1].object_id)?;
    if oa.len() != 1 || ob.len() != 1 {
        return Err(ops_mesh::bad("connector_object_ambiguous"));
    }
    let mut ma = splitter_mesh::weld_vertices(&a.mesh(&oa[0])?, 0.0);
    let mut mb = splitter_mesh::weld_vertices(&b.mesh(&ob[0])?, 0.0);
    if !splitter_mesh::analyze(&ma).is_clean() || !splitter_mesh::analyze(&mb).is_clean() {
        return Err(ops_mesh::failed("connector_input_not_watertight"));
    }
    // Verify all original regions before Boolean operations alter their outlines.
    let mut regions = Vec::new();
    let mut seen_a = BTreeSet::new();
    let mut seen_b = BTreeSet::new();
    for pair in &args.pairs {
        if !seen_a.insert(&pair.cap_a) || !seen_b.insert(&pair.cap_b) {
            return Err(ops_mesh::bad("duplicate_cap_pair"));
        }
        let ca = selected_cap(&args.parts[0], &pair.cap_a)?;
        let cb = selected_cap(&args.parts[1], &pair.cap_b)?;
        let mutual = ca
            .pair
            .as_ref()
            .is_some_and(|p| p.part_id == args.parts[1].part_id && p.cap_id == cb.cap_id)
            && cb
                .pair
                .as_ref()
                .is_some_and(|p| p.part_id == args.parts[0].part_id && p.cap_id == ca.cap_id);
        if !mutual || ca.plane != cb.plane || dot(ca.normal, cb.normal) > -1.0 + 1e-7 {
            return Err(ops_mesh::bad("cap_pair_mismatch"));
        }
        let frame = c::Frame::from_normal(ca.centroid, ca.normal)
            .ok_or_else(|| ops_mesh::bad("invalid_cap"))?;
        let ra = region(&ma, ca, &frame)?;
        let rb = region(&mb, cb, &frame)?;
        let tol = cap_tolerance(ca.area_mm2);
        if (ra.area() - rb.area()).abs() > tol * tol.max(1.0)
            || ra.loops().flatten().any(|&p| rb.boundary_distance(p) > tol)
            || rb.loops().flatten().any(|&p| ra.boundary_distance(p) > tol)
        {
            return Err(ops_mesh::bad("cap_pair_mismatch"));
        }
        regions.push((frame, ra, rb));
    }
    let mut dowels = Vec::new();
    progress.set_stage("connectors");
    for (i, (pair, (frame, ra, rb))) in args.pairs.iter().zip(regions).enumerate() {
        jobs::check_cancel(cancel)?;
        // Connectors stay inside the ridge, so they are placed on the face without its rim zone.
        let (ra_c, rb_c) = match &rim {
            Some(r) => (
                c::offset_inward(&ra, r.reach_mm()).map_err(rim_failure)?,
                c::offset_inward(&rb, r.reach_mm()).map_err(rim_failure)?,
            ),
            None => (ra.clone(), rb.clone()),
        };
        let mut placements = Vec::new();
        if !connectors {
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
                    c::check_manual(region, &spec, &params, &placements, candidate, &|_| true)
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
            let placed = c::place_auto(&ra_c, &spec, &params)
                .map_err(|_| ops_mesh::bad("invalid_connector_spec"))?;
            if placed.placements.len() != placed.requested || placed.placements.is_empty() {
                return Err(ops_mesh::failed("connector_face_too_small"));
            }
            placements = placed.placements;
            let mut checked = Vec::new();
            for &p in &placements {
                c::check_manual(&rb_c, &spec, &params, &checked, p, &|_| true)
                    .map_err(|_| ops_mesh::failed("connector_face_too_small"))?;
                checked.push(p);
            }
        }
        if connectors
            && spec.peg == c::PegKind::Body
            && dowels.len() + placements.len() + 2 > splitter_protocol::MAX_PARTS
        {
            return Err(EngineError::new(splitter_protocol::ErrorKind::TooManyParts));
        }
        if connectors {
            let applied = c::apply_connectors(
                &splitter_adapters::ManifoldAdapter,
                &ma,
                &mb,
                &frame,
                &spec,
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
            ma = applied.part_a;
            mb = applied.part_b;
            dowels.extend(applied.dowels);
        }
        if let Some(r) = &rim {
            let adapter = splitter_adapters::ManifoldAdapter;
            let (ridge, groove) = c::build_rim(&adapter, &ra, &frame, r).map_err(rim_failure)?;
            // The groove must stay inside part B: deep enough material behind it, and everything
            // the cutter should remove really was part B (a breakthrough removes less).
            let depth = r.groove_depth_mm();
            let behind = mb
                .positions
                .iter()
                .map(|&p| frame.to_local(p).1)
                .fold(f64::NEG_INFINITY, f64::max);
            if behind < depth + args.min_wall_mm {
                return Err(ops_mesh::failed("rim_depth_collision"));
            }
            let before = mb.signed_volume().abs();
            ma = adapter_union(&adapter, &ma, &ridge)?;
            mb = adapter_difference(&adapter, &mb, &groove)?;
            let wanted = groove.signed_volume().abs() * depth / (depth + c::rim::OVERLAP_MM);
            if before - mb.signed_volume().abs() < 0.98 * wanted {
                return Err(ops_mesh::failed("rim_depth_collision"));
            }
        }
        jobs::check_cancel(cancel)?;
        progress.report(i as u64 + 1, Some(args.pairs.len() as u64));
    }
    if std::iter::once(&ma)
        .chain(std::iter::once(&mb))
        .chain(&dowels)
        .any(|m| m.is_empty() || !splitter_mesh::analyze(m).is_clean())
    {
        return Err(ops_mesh::failed("connector_result_not_watertight"));
    }
    // Build A and its loose dowels together so their origin count and part ids agree.
    let mut parts_a = vec![project::split_part(
        &a.doc,
        &oa[0],
        &project::from_shared(ma.clone()),
    )?];
    for (i, m) in dowels.iter().enumerate() {
        let mut part = project::split_part(&a.doc, &oa[0], &project::from_shared(m.clone()))?;
        part.name = Some(format!("Dowel {}", i + 1));
        parts_a.push(part);
    }
    let (mut doc, report) = splitter_3mf::split::apply_split(
        a.doc.clone(),
        &parts_a,
        &splitter_3mf::SplitOptions {
            run_id: Some(jobs::new_run_id()),
            drop_to_bed: Some(false),
            ..Default::default()
        },
    )
    .map_err(|_| ops_mesh::failed("project_update_failed"))?;
    ops_mesh::retain_origins(&a.doc, &mut doc, &parts_a, &report, 1)?;
    let generated: BTreeSet<_> = report.parts.iter().map(|p| p.object_id).collect();
    let keep = report
        .parts
        .iter()
        .filter(|p| p.part == 0)
        .map(|p| p.object_id)
        .collect();
    let mut files = vec![
        project::select(&doc, &keep, &generated)?,
        b.encode(&[(ob[0].clone(), mb.clone())])?,
    ];
    let all: BTreeSet<_> = doc
        .build_objects()
        .map_err(project::invalid)?
        .iter()
        .map(|o| o.object_id)
        .collect();
    for i in 0..dowels.len() {
        let keep = report
            .parts
            .iter()
            .filter(|p| p.part == i + 1)
            .map(|p| p.object_id)
            .collect();
        files.push(project::select(&doc, &keep, &all)?);
    }
    let names = ops_mesh::write_files(&args.output_dir, &files, cancel, progress)?;
    let parts = names
        .into_iter()
        .zip(
            std::iter::once(&ma)
                .chain(std::iter::once(&mb))
                .chain(&dowels),
        )
        .enumerate()
        .map(|(i, (file, m))| wire::ConnectorPartResult {
            file,
            object_id: match i {
                0 => Some(oa[0].object_id),
                1 => Some(ob[0].object_id),
                _ => None,
            },
            dowel: i > 1,
            watertight: true,
            volume_mm3: m.signed_volume().abs(),
        })
        .collect();
    Ok(json!(wire::AddConnectorsResult { parts }))
}
