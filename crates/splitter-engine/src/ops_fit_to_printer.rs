//! Fit planning and execution through the kernel, preserving project and paint data.
use crate::{bed, caps, geometry, jobs, mesh_io, ops_add_connectors, project, ProgressSink};
use serde_json::{json, Value};
use splitter_3mf::{transform::Transform, Document};
use splitter_fit::{CutPlan, FitOptions, PlanWarning, PrinterSpec, Slicer};
use splitter_kernel::{CapAttr, FaceTag, GeomKernel, OwnPlaneKernel, Piece};
use splitter_mesh::Mesh;
use splitter_protocol::{
    add_connectors as wire, EngineError, ErrorKind, FitCapInfo, FitConnectorPlan, FitConnectors,
    FitObjectPlan, FitPartGeometry, FitPartInfo, FitToPrinterArgs, FitToPrinterResult, MAX_PARTS,
};
use std::{
    cell::RefCell,
    collections::BTreeMap,
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

fn failed(key: &str) -> EngineError {
    EngineError::new(ErrorKind::GeometryFailed).detail(key)
}

fn split(
    kernel: &dyn GeomKernel,
    piece: Piece,
    plane: &splitter_fit::Plane,
    cut: usize,
    next: &mut u32,
    attr: CapAttr,
) -> Result<splitter_kernel::PlaneSplit, splitter_fit::CutError> {
    let plane = splitter_kernel::Plane::from_point_normal(plane.point, plane.normal)
        .map_err(|_| splitter_fit::CutError::CapFailed)?;
    let raw = kernel
        .plane_split(&piece, &plane)
        .map_err(|_| splitter_fit::CutError::CapFailed)?;
    if raw.diagnostics.cap_conflicts != 0 {
        return Err(splitter_fit::CutError::CapFailed);
    }
    Ok(splitter_kernel::finish_split(raw, &plane, cut, next, attr))
}

struct PlannerSlicer<'a> {
    kernel: &'a dyn GeomKernel,
    cancel: &'a AtomicBool,
}
impl Slicer for PlannerSlicer<'_> {
    fn cut(
        &self,
        mesh: &Mesh,
        plane: &splitter_fit::Plane,
        cap_attr: u32,
    ) -> Result<(Mesh, Mesh), splitter_fit::CutError> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(splitter_fit::CutError::CapFailed);
        }
        let s = split(
            self.kernel,
            Piece::from_mesh(mesh.clone()),
            plane,
            0,
            &mut 1,
            CapAttr::Fixed(cap_attr),
        )?;
        Ok((s.below.mesh, s.above.mesh))
    }
}

// execute_plan carries only tri_attr. Intern (colour, face tag) pairs into that channel;
// decode before each kernel call, so majority caps always see real filament indices.
#[derive(Default)]
struct Attributes {
    values: Vec<(u32, FaceTag)>,
    ids: BTreeMap<(u32, FaceTag), u32>,
    cut: usize,
}
impl Attributes {
    fn encode(&mut self, piece: Piece) -> Mesh {
        let mut mesh = piece.mesh;
        for (attr, tag) in mesh.tri_attr.iter_mut().zip(piece.faces) {
            let key = (*attr, tag);
            let id = *self.ids.entry(key).or_insert_with(|| {
                let id = self.values.len() as u32;
                self.values.push(key);
                id
            });
            *attr = id;
        }
        mesh
    }
    fn decode(&self, mut mesh: Mesh) -> Piece {
        let mut faces = Vec::with_capacity(mesh.triangles.len());
        for attr in &mut mesh.tri_attr {
            let (colour, tag) = self.values[*attr as usize];
            *attr = colour;
            faces.push(tag);
        }
        Piece { mesh, faces }
    }
}
struct Executor<'a> {
    kernel: &'a dyn GeomKernel,
    cancel: &'a AtomicBool,
    plan: &'a CutPlan,
    attrs: RefCell<Attributes>,
}
impl Slicer for Executor<'_> {
    fn cut(
        &self,
        mesh: &Mesh,
        plane: &splitter_fit::Plane,
        _: u32,
    ) -> Result<(Mesh, Mesh), splitter_fit::CutError> {
        use splitter_fit::geom::{norm, sub};
        if self.cancel.load(Ordering::Relaxed) {
            return Err(splitter_fit::CutError::CapFailed);
        }
        let mut attrs = self.attrs.borrow_mut();
        let cut = attrs.cut;
        attrs.cut += 1;
        let mut next = self.plan.faces.len() as u32 + 1;
        let mut s = split(
            self.kernel,
            attrs.decode(mesh.clone()),
            plane,
            cut,
            &mut next,
            CapAttr::Majority,
        )?;
        let mut mapping = BTreeMap::new();
        for face in &s.faces {
            let target = self
                .plan
                .faces
                .iter()
                .filter(|f| f.cut == cut)
                .min_by(|a, b| {
                    norm(sub(a.centroid, face.centroid))
                        .total_cmp(&norm(sub(b.centroid, face.centroid)))
                })
                .ok_or(splitter_fit::CutError::CapFailed)?;
            if norm(sub(target.centroid, face.centroid)) > 1e-6 * target.area_mm2.sqrt().max(1.0)
                || (target.area_mm2 - face.area[0].max(face.area[1])).abs()
                    > 1e-6 * target.area_mm2.max(1.0)
            {
                return Err(splitter_fit::CutError::CapFailed);
            }
            mapping.insert(face.number, target.number);
        }
        if mapping.len() != self.plan.cuts[cut].faces.len()
            || mapping
                .values()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                != mapping.len()
        {
            return Err(splitter_fit::CutError::CapFailed);
        }
        for piece in [&mut s.below, &mut s.above] {
            for tag in &mut piece.faces {
                if let Some(number) = tag.cap_number().and_then(|n| mapping.get(&n)) {
                    *tag = FaceTag::cap(*number, tag.side().expect("numbered face"));
                }
            }
        }
        Ok((attrs.encode(s.below), attrs.encode(s.above)))
    }
}

fn validate_options(o: &FitOptions) -> Result<(), EngineError> {
    if o.max_parts == 0 || o.max_parts > MAX_PARTS {
        return Err(EngineError::new(ErrorKind::TooManyParts).param("max", MAX_PARTS));
    }
    let w = &o.weights;
    if !o.part_gap_mm.is_finite() || !(0.0..=100.0).contains(&o.part_gap_mm) {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_fit_options"));
    }
    if !(2..=4096).contains(&o.samples)
        || !o.min_part_mm.is_finite()
        || o.min_part_mm <= 0.0
        || [
            o.min_wall_mm,
            w.parts,
            w.cut_area,
            w.thin,
            w.height,
            w.balance,
            w.cut_face_down,
            w.tilted,
        ]
        .iter()
        .any(|x| !x.is_finite() || *x < 0.0)
    {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_fit_options"));
    }
    Ok(())
}

pub(crate) fn run(
    args: FitToPrinterArgs,
    preview: bool,
    max_bytes: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let printer_json = args.printer.clone();
    let printer: PrinterSpec = serde_json::from_value(args.printer)
        .map_err(|_| EngineError::new(ErrorKind::BadRequest).detail("invalid_printer"))?;
    printer.validate().map_err(|e| {
        EngineError::new(ErrorKind::BadRequest).detail(match e {
            splitter_fit::SpecError::NoUsableArea => "placement_blocked",
            splitter_fit::SpecError::InvalidKeepOut(_) => "invalid_keep_out",
            _ => "invalid_printer_dimensions",
        })
    })?;
    let options: FitOptions = serde_json::from_value(args.options)
        .map_err(|_| EngineError::new(ErrorKind::BadRequest).detail("invalid_fit_options"))?;
    validate_options(&options)?;
    jobs::check_cancel(cancel)?;
    let output = if preview {
        None
    } else {
        Some(jobs::check_output_dir(
            args.output_dir.as_deref().ok_or_else(|| {
                EngineError::new(ErrorKind::BadRequest).detail("missing_output_dir")
            })?,
        )?)
    };
    let is_project = Path::new(&args.input)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
    // Connectors work on 3MF parts only, so a fit for them writes 3MF even for an STL source.
    let write_3mf = is_project || args.project_parts;
    let is_obj = Path::new(&args.input)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("obj"));
    if !is_project
        && !is_obj
        && !Path::new(&args.input)
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("stl"))
    {
        return Err(project::unsupported("input_format"));
    }
    let (file, size) = jobs::open_input(&args.input, max_bytes)?;
    progress.set_stage("read");
    progress.report(0, None);
    let doc = if is_project {
        Document::read_from(
            file,
            &splitter_3mf::Limits {
                max_archive_bytes: max_bytes,
                max_triangles: mesh_io::MAX_TRIANGLES,
                max_resolved_triangles: mesh_io::MAX_TRIANGLES,
                ..Default::default()
            },
        )
        .map_err(project::invalid)?
    } else if is_obj {
        let mesh = crate::ops_mesh::obj_mesh(file, max_bytes)?;
        Document::from_meshes(&[("Object", &mesh)]).map_err(project::invalid)?
    } else {
        let mesh = mesh_io::read_stl(file, size, &|| cancel.load(Ordering::Relaxed)).map_err(
            |e| match e {
                mesh_io::ReadError::Cancelled => EngineError::new(ErrorKind::Cancelled),
                _ => EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_stl"),
            },
        )?;
        Document::from_meshes(&[("Object", &project::to_shared(&mesh))])
            .map_err(project::invalid)?
    };
    let objects = doc.build_objects().map_err(project::invalid)?;
    let gap = options
        .part_gap_mm
        .max(crate::plate_layout::gap_for_document(&doc)?);
    if objects.is_empty() {
        return Err(EngineError::new(ErrorKind::MeshUnreadable).detail("empty"));
    }
    let mut seen = std::collections::BTreeSet::new();
    let kernel = OwnPlaneKernel::default();
    let planner = PlannerSlicer {
        kernel: &kernel,
        cancel,
    };
    let mut plans = Vec::new();
    let mut meshes = Vec::new();
    let mut total = 0;
    for object in &objects {
        jobs::check_cancel(cancel)?;
        if !seen.insert(object.object_id) {
            return Err(project::unsupported("multiple_object_instances"));
        }
        if object.transform.inverse().is_none() {
            return Err(project::unsupported("singular_transform"));
        }
        let mesh = project::to_shared(&project::painted_mesh_cancellable(&doc, object, cancel)?);
        progress.set_stage("plan");
        progress.report(plans.len() as u64, Some(objects.len() as u64));
        let mut plan = splitter_fit::plan_fit(&mesh, &printer, &options, &planner)
            .map_err(|_| failed("plan_failed"))?;
        jobs::check_cancel(cancel)?;
        for warning in &mut plan.warnings {
            if let PlanWarning::CutFailed { error, .. } = warning {
                *error = if error == "no cut candidate" {
                    "no_cut_candidate"
                } else {
                    "cut_failed"
                }
                .into();
            }
        }
        total += plan.parts.len();
        if total > options.max_parts
            || plan
                .warnings
                .iter()
                .any(|w| matches!(w, PlanWarning::PartLimitReached { .. }))
        {
            return Err(EngineError::new(ErrorKind::TooManyParts).param("max", options.max_parts));
        }
        // Preview retains the failed per-part fit checks; execution refuses partial output.
        if !preview {
            if let Some(part) = plan.parts.iter().find(|p| !p.fits) {
                return Err(failed(if printer.keep_outs.is_empty() {
                    "part_does_not_fit"
                } else {
                    "placement_blocked"
                })
                .param("objectId", object.object_id)
                .param("part", part.index));
            }
        }
        meshes.push(mesh);
        plans.push(plan);
    }
    // All parts of all objects on as few plates as needed, never overlapping (at least the
    // minimum gap apart, even when no gap is asked for).
    let plates = {
        let mut placed: Vec<&mut splitter_fit::Placement> = plans
            .iter_mut()
            .flat_map(|p| {
                p.parts
                    .iter_mut()
                    .filter_map(|part| part.placement.as_mut())
            })
            .collect();
        splitter_fit::arrange::arrange(&mut placed, &printer, gap)
    };
    let already_fits = plans.iter().all(|p| p.all_fit && p.cuts.is_empty());
    let run_id = jobs::new_run_id();
    let mut result = FitToPrinterResult {
        run_id: run_id.clone(),
        already_fits,
        parts: 0,
        plans: objects
            .iter()
            .zip(&plans)
            .map(|(o, p)| FitObjectPlan {
                object_id: o.object_id,
                plan: json!(p),
            })
            .collect(),
        files: vec![],
        connectors: None,
        plates,
    };
    if already_fits {
        return Ok(json!(result));
    }
    if preview {
        // Connectors need the real cut faces: cut in memory, write nothing.
        if let Some(connectors) = &args.connectors {
            if plans.iter().all(|p| p.all_fit) {
                let executed = execute(
                    &doc, &objects, meshes, &plans, &kernel, &printer, cancel, progress, &run_id,
                )?;
                let upright = options.orientation == splitter_fit::OrientationMode::Fixed;
                result.connectors = Some(plan_connectors(
                    &executed,
                    connectors,
                    printer_json,
                    upright,
                    cancel,
                )?);
            }
        }
        return Ok(json!(result));
    }
    let plates_of: Vec<usize> = plans
        .iter()
        .flat_map(|p| {
            p.parts
                .iter()
                .map(|part| part.placement.as_ref().map_or(0, |pl| pl.plate))
        })
        .collect();
    let Executed {
        split_parts,
        pieces,
        labels,
        placements,
    } = execute(
        &doc, &objects, meshes, &plans, &kernel, &printer, cancel, progress, &run_id,
    )?;
    let (mut split_doc, report) = splitter_3mf::split::apply_split(
        doc,
        &split_parts,
        &splitter_3mf::SplitOptions {
            run_id: Some(run_id),
            drop_to_bed: Some(false),
            // Each file holds parts only; the cover of the whole model would show on every one.
            keep_cover: false,
            ..Default::default()
        },
    )
    .map_err(|_| failed("project_split_failed"))?;
    // Meshes remain in source-local coordinates; compose source -> world -> bed.
    let transforms: BTreeMap<_, _> = report
        .parts
        .iter()
        .map(|p| (p.object_id, p.origin_transform.then(&placements[p.part])))
        .collect();
    project::set_transforms(&mut split_doc, &transforms)?;
    let generated = report.parts.iter().map(|p| p.object_id).collect();
    let output = output.expect("execution output");
    let mut created = Vec::new();
    progress.set_stage("write");
    let written = (|| {
        for (i, piece) in pieces.iter().enumerate() {
            jobs::check_cancel(cancel)?;
            let name = format!(
                "part-{:02}.{}",
                i + 1,
                if write_3mf { "3mf" } else { "stl" }
            );
            let mut placed = piece.mesh.clone();
            project::transform(&mut placed, placements[i]);
            let bytes = if write_3mf {
                let keep = report
                    .parts
                    .iter()
                    .filter(|p| p.part == i)
                    .map(|p| p.object_id)
                    .collect();
                project::select(&split_doc, &keep, &generated)?
            } else {
                let mut bytes = Vec::new();
                mesh_io::write_binary_stl(&mut bytes, &placed).map_err(|e| jobs::io_error(&e))?;
                bytes
            };
            jobs::check_cancel(cancel)?;
            let target = output.join(&name);
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(|e| jobs::io_error(&e))?;
            created.push(target);
            for chunk in bytes.chunks(256 * 1024) {
                jobs::check_cancel(cancel)?;
                f.write_all(chunk).map_err(|e| jobs::io_error(&e))?;
            }
            f.flush().map_err(|e| jobs::io_error(&e))?;
            let measures = mesh_io::measure(&placed);
            result.files.push(FitPartInfo {
                part: FitPartGeometry {
                    file: name,
                    part_id: Some(piece.part_id.clone()),
                    // The id the written part file uses, so later steps (connectors) find the object again.
                    object_id: write_3mf
                        .then(|| {
                            report
                                .parts
                                .iter()
                                .find(|p| p.part == i)
                                .map(|p| p.object_id)
                        })
                        .flatten(),
                    triangles: placed.triangles.len() as u64,
                    volume_mm3: measures.volume,
                    bbox_min: measures.bbox_min,
                    bbox_max: measures.bbox_max,
                    watertight: measures.watertight,
                },
                caps: piece
                    .caps
                    .iter()
                    .cloned()
                    .zip(&labels[i])
                    .map(|(cap, label)| FitCapInfo {
                        cap,
                        label: label.clone(),
                    })
                    .collect(),
                placement: placements[i].0,
                plate: plates_of[i],
            });
            progress.report(i as u64 + 1, Some(pieces.len() as u64));
        }
        jobs::check_cancel(cancel)?;
        result.parts = result.files.len();
        Ok(json!(result))
    })();
    if written.is_err() {
        let mut leftovers = Vec::new();
        for path in created {
            if let Err(e) = std::fs::remove_file(&path) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    leftovers.push(path.file_name().unwrap().to_string_lossy().into_owned());
                }
            }
        }
        if !leftovers.is_empty() {
            return Err(EngineError::new(ErrorKind::Io)
                .detail("output_cleanup_failed")
                .param("files", leftovers.join(",")));
        }
    }
    written
}

fn fits_placed(mesh: &geometry::Mesh, printer: &PrinterSpec) -> bool {
    let m = mesh_io::measure(mesh);
    bed::fits_box(m.bbox_min, m.bbox_max, printer)
}

/// The parts of every object's plan, cut in model coordinates, with numbered and paired caps.
struct Executed {
    split_parts: Vec<splitter_3mf::SplitPart>,
    pieces: Vec<geometry::Piece>,
    labels: Vec<Vec<String>>,
    /// Model -> bed, per part.
    placements: Vec<Transform>,
}

#[allow(clippy::too_many_arguments)]
fn execute(
    doc: &Document,
    objects: &[splitter_3mf::document::BuildObject],
    meshes: Vec<Mesh>,
    plans: &[CutPlan],
    kernel: &dyn GeomKernel,
    printer: &PrinterSpec,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
    run_id: &str,
) -> Result<Executed, EngineError> {
    let total: usize = plans.iter().map(|p| p.parts.len()).sum();
    let mut split_parts = Vec::new();
    let mut pieces = Vec::new();
    let mut placements = Vec::new();
    let mut labels = Vec::new();
    for ((object, mesh), plan) in objects.iter().zip(meshes).zip(plans) {
        progress.set_stage("cut");
        progress.report(pieces.len() as u64, Some(total as u64));
        jobs::check_cancel(cancel)?;
        let executor = Executor {
            kernel,
            cancel,
            plan,
            attrs: RefCell::new(Attributes::default()),
        };
        let encoded = executor.attrs.borrow_mut().encode(Piece::from_mesh(mesh));
        let execution = splitter_fit::execute_plan(plan, &encoded, &executor, 0);
        jobs::check_cancel(cancel)?;
        let executed = execution.map_err(|_| failed("execute_plan_failed"))?;
        let mut object_pieces = Vec::new();
        let mut sections = BTreeMap::<u32, Vec<_>>::new();
        for (i, mesh) in executed.into_iter().enumerate() {
            let piece = executor.attrs.borrow().decode(mesh);
            let mut regions = caps::regions_with(&piece, i, |n| {
                plan.faces
                    .iter()
                    .find(|f| f.number == n)
                    .expect("plan face")
                    .cut
            });
            let prefix = format!("{run_id}/{}", object.object_id);
            for (j, (number, cap)) in regions.iter_mut().enumerate() {
                sections.entry(*number).or_default().push((i, j));
                cap.cap_id = format!("{prefix}/{}", cap.cap_id);
            }
            let part_labels = regions
                .iter()
                .map(|(number, cap)| {
                    let face = plan.faces.iter().find(|f| f.number == *number).unwrap();
                    let side = if splitter_fit::geom::dot(cap.normal, face.normal) > 0.0 {
                        "A"
                    } else {
                        "B"
                    };
                    format!("{side}{number}")
                })
                .collect::<Vec<_>>();
            let mesh = project::from_shared(piece.mesh);
            split_parts.push(project::split_part(doc, object, &mesh)?);
            placements.push(bed::transform_of(
                plan.parts[i].placement.as_ref().expect("all parts fit"),
            ));
            let mut placed = mesh.clone();
            project::transform(&mut placed, *placements.last().expect("placement"));
            if !fits_placed(&placed, printer) {
                return Err(failed("part_does_not_fit")
                    .param("objectId", object.object_id)
                    .param("part", i));
            }
            labels.push(part_labels);
            object_pieces.push(geometry::Piece {
                part_id: format!("{prefix}/part-{i}"),
                caps: regions.into_iter().map(|(_, cap)| cap).collect(),
                mesh,
                sides: vec![],
            });
        }
        caps::pair(&mut object_pieces);
        for mut group in sections.into_values() {
            group.retain(|&(i, j)| object_pieces[i].caps[j].pair.is_none());
            if group.len() > 2 {
                pair_divided_face(&mut object_pieces, &mut labels[pieces.len()..], group);
            }
        }
        pieces.extend(object_pieces);
    }
    Ok(Executed {
        split_parts,
        pieces,
        labels,
        placements,
    })
}

/// A later cut can divide just one side of a numbered face. Give the
/// undivided cap one selectable pair per opposite section. Keep its actual
/// measurements so the connector step can verify it against the part file.
fn pair_divided_face(
    pieces: &mut [geometry::Piece],
    labels: &mut [Vec<String>],
    mut group: Vec<(usize, usize)>,
) {
    use splitter_protocol::CapPair;
    group.sort_by(|&(i, a), &(j, b)| {
        pieces[i].caps[a]
            .area_mm2
            .total_cmp(&pieces[j].caps[b].area_mm2)
    });
    let (i, j) = group.pop().unwrap();
    let whole = pieces[i].caps[j].clone();
    let area: f64 = group.iter().map(|&(p, c)| pieces[p].caps[c].area_mm2).sum();
    if (area - whole.area_mm2).abs() > 1e-5 * whole.area_mm2
        || group.iter().any(|&(p, c)| {
            p == i || splitter_mesh::math::dot(whole.normal, pieces[p].caps[c].normal) > -0.999999
        })
    {
        return;
    }
    let mesh = |p: usize| splitter_mesh::weld_vertices(&project::to_shared(&pieces[p].mesh), 0.0);
    let meshes: Vec<_> = group.iter().map(|&(p, _)| mesh(p)).collect();
    let sections: Vec<_> = group
        .iter()
        .zip(&meshes)
        .map(|(&(p, c), mesh)| (mesh, &pieces[p].caps[c]))
        .collect();
    if !ops_add_connectors::sections_pairable((&mesh(i), &whole), &sections) {
        return;
    }
    for (n, (p, c)) in group.into_iter().enumerate() {
        let mut section = whole.clone();
        section.cap_id = format!("{}/section-{n}", whole.cap_id);
        section.pair = Some(CapPair {
            part_id: pieces[p].part_id.clone(),
            cap_id: pieces[p].caps[c].cap_id.clone(),
        });
        pieces[p].caps[c].pair = Some(CapPair {
            part_id: pieces[i].part_id.clone(),
            cap_id: section.cap_id.clone(),
        });
        if n == 0 {
            pieces[i].caps[j] = section;
        } else {
            pieces[i].caps.push(section);
            let label = labels[i][j].clone();
            labels[i].push(label);
        }
    }
}

/// Plans connectors on every shared cut face of the executed parts, as `add_connectors` would
/// set them on the written files. A reason they cannot be set this way is part of the answer.
fn plan_connectors(
    executed: &Executed,
    settings: &FitConnectors,
    printer: Value,
    upright: bool,
    cancel: &AtomicBool,
) -> Result<FitConnectorPlan, EngineError> {
    let pieces = &executed.pieces;
    let mut pairs = Vec::new();
    for (i, piece) in pieces.iter().enumerate() {
        for cap in &piece.caps {
            let Some(other) = &cap.pair else { continue };
            if pieces
                .iter()
                .position(|p| p.part_id == other.part_id)
                .is_some_and(|j| j > i)
            {
                pairs.push(wire::ConnectorPair {
                    cap_a: cap.cap_id.clone(),
                    cap_b: other.cap_id.clone(),
                    positions: None,
                });
            }
        }
    }
    let args = wire::AddConnectorsArgs {
        parts: pieces
            .iter()
            .zip(&executed.placements)
            .map(|(p, t)| wire::ConnectorInput {
                input: String::new(),
                object_id: None,
                part_id: p.part_id.clone(),
                caps: p.caps.clone(),
                placement: Some(t.0),
            })
            .collect(),
        output_dir: String::new(),
        pairs,
        spec: settings.spec.clone(),
        count: settings.count.clone(),
        min_wall_mm: settings.min_wall_mm,
        min_spacing_mm: settings.min_spacing_mm,
        rim: settings.rim.clone(),
        printer: Some(printer),
        upright,
        axis: Default::default(),
        tilt_deg: None,
        // Only the plan is checked here; nothing is laid out.
        part_gap_mm: splitter_fit::arrange::DEFAULT_PART_GAP_MM,
    };
    let meshes = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            (
                i,
                splitter_mesh::weld_vertices(&project::to_shared(&p.mesh), 0.0),
            )
        })
        .collect();
    match ops_add_connectors::plan_parts(&args, &meshes, cancel) {
        Ok(pairs) => Ok(FitConnectorPlan {
            pairs,
            ..Default::default()
        }),
        Err(e) if e.code == ErrorKind::Cancelled => Err(e),
        Err(e) => Ok(FitConnectorPlan {
            pairs: vec![],
            error: Some(e.detail.unwrap_or_else(|| e.message_key.clone())),
            error_part: e.params.get("part").and_then(|p| p.parse().ok()),
        }),
    }
}

#[cfg(test)]
mod divided_face_tests {
    use super::*;
    use splitter_testkit::models::extrude_polygon;

    /// A slab with a cap at z = 0, on which two blocks from x = 0 to 10 and 10 to 30 stand.
    fn paired(slab: &[[f64; 2]], right_height: f64) -> bool {
        let piece = |id: &str, outline: &[[f64; 2]], up: bool| {
            let mut mesh = extrude_polygon(outline, 5.0);
            if up {
                mesh.translate([0.0, 0.0, -5.0]);
            }
            let normal = [0.0, 0.0, if up { 1.0 } else { -1.0 }];
            let cap: Vec<u32> = (0..mesh.triangles.len() as u32)
                .filter(|&t| mesh.triangle_normal(t as usize)[2] * normal[2] > 0.9)
                .collect();
            let cap = splitter_mesh::submesh(&mesh, &cap);
            geometry::Piece {
                part_id: id.into(),
                sides: vec![],
                caps: vec![splitter_protocol::CapInfo {
                    cap_id: format!("{id}-cap"),
                    plane: 0,
                    area_mm2: cap.surface_area(),
                    centroid: cap.surface_centroid().unwrap(),
                    normal,
                    pair: None,
                }],
                mesh: project::from_shared(mesh),
            }
        };
        let block = |x0: f64, x1: f64, h: f64| [[x0, 0.0], [x1, 0.0], [x1, h], [x0, h]];
        let mut pieces = [
            piece("slab", slab, true),
            piece("left", &block(0.0, 10.0, 30.0), false),
            piece("right", &block(10.0, 30.0, right_height), false),
        ];
        let mut labels = vec![vec!["A1".to_string()]; 3];
        pair_divided_face(&mut pieces, &mut labels, vec![(0, 0), (1, 0), (2, 0)]);
        let paired = pieces[1].caps[0].pair.is_some();
        assert_eq!(pieces[0].caps.len(), if paired { 2 } else { 1 });
        assert!(pieces
            .iter()
            .flat_map(|p| &p.caps)
            .all(|c| c.pair.is_some() == paired));
        paired
    }

    #[test]
    fn only_a_convex_cap_is_paired_with_its_sections() {
        let square = [[0.0, 0.0], [30.0, 0.0], [30.0, 30.0], [0.0, 30.0]];
        assert!(paired(&square, 30.0));
        // The connector step refuses an L-shaped cap, and with it the whole request.
        let l = [
            [0.0, 0.0],
            [30.0, 0.0],
            [30.0, 10.0],
            [10.0, 10.0],
            [10.0, 30.0],
            [0.0, 30.0],
        ];
        assert!(!paired(&l, 10.0));
    }
}

#[cfg(all(test, feature = "manifold"))]
mod manifold_tests {
    use super::*;
    #[test]
    fn manifold_slicer_executes_coloured_plan() {
        let kernel = splitter_kernel::ManifoldKernel;
        let cancel = AtomicBool::new(false);
        let mut mesh = splitter_testkit::models::cuboid([2.0, 1.0, 1.0]);
        mesh.tri_attr = vec![7; mesh.triangles.len()];
        let mut printer = PrinterSpec::rect("test", 1.1, 1.1, 1.1);
        printer.margin = 0.0;
        let options = FitOptions {
            min_part_mm: 0.1,
            min_wall_mm: 0.01,
            search_orientation: false,
            ..Default::default()
        };
        let plan = splitter_fit::plan_fit(
            &mesh,
            &printer,
            &options,
            &PlannerSlicer {
                kernel: &kernel,
                cancel: &cancel,
            },
        )
        .unwrap();
        assert!(plan.all_fit);
        let executor = Executor {
            kernel: &kernel,
            cancel: &cancel,
            plan: &plan,
            attrs: RefCell::new(Attributes::default()),
        };
        let input = executor.attrs.borrow_mut().encode(Piece::from_mesh(mesh));
        let parts = splitter_fit::execute_plan(&plan, &input, &executor, 0).unwrap();
        assert_eq!(parts.len(), 2);
        let mut volume = 0.0;
        for mesh in parts {
            let piece = executor.attrs.borrow().decode(mesh);
            splitter_testkit::assert_watertight(&piece.mesh);
            assert!(piece.mesh.tri_attr.iter().all(|&a| a == 7));
            assert!(piece.faces.iter().any(|t| t.is_cap()));
            volume += splitter_fit::mesh_ops::volume_centroid(&piece.mesh).0;
        }
        assert!((volume - 2.0).abs() < 1e-7);
    }
}
