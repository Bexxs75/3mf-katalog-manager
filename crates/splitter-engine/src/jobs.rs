//! Long-running requests. Each one checks its cancel flag between steps and
//! reports progress; none of them ever puts a path into an error object.

use crate::geometry::{Backend, CutOptions, GeometryError};
use crate::{mesh_io, project, ProgressSink};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use splitter_protocol::{
    ChecksumResult, CutPartInfo, CutPlane, CutPlaneArgs, CutPlaneResult, EngineError, ErrorKind,
    OutputFormat, MAX_PARTS, MAX_PLANES,
};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

pub(crate) fn io_error(e: &io::Error) -> EngineError {
    match e.kind() {
        io::ErrorKind::NotFound => EngineError::new(ErrorKind::FileNotFound),
        io::ErrorKind::PermissionDenied => EngineError::new(ErrorKind::PermissionDenied),
        // The kind only: the OS message may quote the path.
        kind => EngineError::new(ErrorKind::Io).detail(format!("{kind:?}")),
    }
}

/// Opens an input file named by the catalog: absolute, a regular file, within the size limit.
pub(crate) fn open_input(path: &str, max_bytes: u64) -> Result<(File, u64), EngineError> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(EngineError::new(ErrorKind::PathNotAbsolute));
    }
    let metadata = std::fs::metadata(path).map_err(|e| io_error(&e))?;
    if !metadata.is_file() {
        return Err(EngineError::new(ErrorKind::NotAFile));
    }
    if metadata.len() > max_bytes {
        return Err(EngineError::new(ErrorKind::FileTooLarge)
            .param("size", metadata.len())
            .param("max", max_bytes));
    }
    let file = File::open(path).map_err(|e| io_error(&e))?;
    Ok((file, metadata.len()))
}

pub(crate) fn checksum(
    path: &str,
    max_bytes: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let (mut file, size) = open_input(path, max_bytes)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done = 0u64;
    progress.report(0, Some(size));
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::new(ErrorKind::Cancelled));
        }
        let read = match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(io_error(&e)),
        };
        done += read as u64;
        // A file that grows while it is read must not slip past the limit.
        if done > max_bytes {
            return Err(EngineError::new(ErrorKind::FileTooLarge)
                .param("size", done)
                .param("max", max_bytes));
        }
        hasher.update(&buffer[..read]);
        progress.report(done, Some(size.max(done)));
    }
    let sha256 = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok(json!(ChecksumResult { size: done, sha256 }))
}

/// Diagnostic job: waits `ms` milliseconds in small steps.
pub(crate) fn wait(
    ms: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let step = 10u64;
    let mut waited = 0u64;
    while waited < ms {
        if cancel.load(Ordering::Relaxed) {
            return Err(EngineError::new(ErrorKind::Cancelled));
        }
        std::thread::sleep(Duration::from_millis(step.min(ms - waited)));
        waited = (waited + step).min(ms);
        progress.report(waited, Some(ms));
    }
    Ok(json!({ "waited": ms }))
}

/// Adapter between a geometry backend and the protocol job.
struct ProtocolJob<'a, 'b> {
    separated: &'a mut [bool],
    cancel: &'a AtomicBool,
    progress: &'a mut ProgressSink<'b>,
}

impl crate::geometry::Job for ProtocolJob<'_, '_> {
    fn separated(&mut self, plane: usize) {
        self.separated[plane] = true;
    }

    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn progress(&mut self, done: u64, total: Option<u64>) {
        self.progress.report(done, total);
    }
}

/// The output folder must exist, be a folder and be empty: the engine only adds
/// files there, so it can never replace something the user owns.
pub(crate) fn check_output_dir(path: &str) -> Result<std::path::PathBuf, EngineError> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(EngineError::new(ErrorKind::PathNotAbsolute));
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => EngineError::new(ErrorKind::OutputUnusable).detail("missing"),
        _ => io_error(&e),
    })?;
    if !metadata.is_dir() {
        return Err(EngineError::new(ErrorKind::OutputUnusable).detail("not a folder"));
    }
    if std::fs::read_dir(path)
        .map_err(|e| io_error(&e))?
        .next()
        .is_some()
    {
        return Err(EngineError::new(ErrorKind::OutputUnusable).detail("not empty"));
    }
    Ok(path.to_path_buf())
}

pub(crate) fn cut_plane(
    args: CutPlaneArgs,
    backend: &dyn Backend,
    max_bytes: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    if args.planes.is_empty() || args.planes.len() > MAX_PLANES {
        return Err(EngineError::new(ErrorKind::TooManyPlanes)
            .param("count", args.planes.len())
            .param("max", MAX_PLANES));
    }
    let planes: Vec<CutPlane> = args
        .planes
        .iter()
        .enumerate()
        .map(|(i, p)| {
            p.normalized().ok_or_else(|| {
                let error = EngineError::new(ErrorKind::InvalidPlane).param("plane", i + 1);
                if p.region.is_some_and(|r| !r.is_valid()) {
                    error.detail("invalid_region")
                } else {
                    error
                }
            })
        })
        .collect::<Result<_, _>>()?;
    if planes.iter().any(|p| p.region.is_some()) && !backend.supports_cut_region() {
        return Err(EngineError::new(ErrorKind::Unsupported).detail("cut_region"));
    }
    let output_dir = check_output_dir(&args.output_dir)?;
    let (file, size) = open_input(&args.input, max_bytes)?;

    progress.set_stage("read");
    progress.report(0, None);
    let is_project = Path::new(&args.input)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"));
    let format = args.output_format.unwrap_or(if is_project {
        OutputFormat::ThreeMf
    } else {
        OutputFormat::Stl
    });
    let mut raw_mesh = None;
    let doc = if is_project {
        let limits = splitter_3mf::Limits {
            max_archive_bytes: max_bytes,
            max_triangles: mesh_io::MAX_TRIANGLES,
            max_resolved_triangles: mesh_io::MAX_TRIANGLES,
            ..Default::default()
        };
        Some(splitter_3mf::Document::read_from(file, &limits).map_err(project::invalid)?)
    } else {
        let mesh =
            if Path::new(&args.input)
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("obj"))
            {
                let options = splitter_mesh::io::ReadOptions {
                    max_bytes,
                    max_triangles: mesh_io::MAX_TRIANGLES as usize,
                    ..Default::default()
                };
                splitter_mesh::io::read_obj(file, &options)
                    .map_err(|_| EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_obj"))?
                    .mesh
            } else {
                let mesh = mesh_io::read_stl(file, size, &|| cancel.load(Ordering::Relaxed))
                    .map_err(|e| match e {
                        mesh_io::ReadError::Cancelled => EngineError::new(ErrorKind::Cancelled),
                        mesh_io::ReadError::TooManyTriangles(n) => {
                            EngineError::new(ErrorKind::MeshUnreadable)
                                .param("triangles", n)
                                .param("max", mesh_io::MAX_TRIANGLES)
                        }
                        mesh_io::ReadError::Empty => {
                            EngineError::new(ErrorKind::MeshUnreadable).detail("empty")
                        }
                        mesh_io::ReadError::Malformed(_) => {
                            EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_stl")
                        }
                    })?;
                project::to_shared(&mesh)
            };
        let doc = if format == OutputFormat::ThreeMf {
            Some(
                splitter_3mf::Document::from_meshes(&[("Object", &mesh)])
                    .map_err(project::invalid)?,
            )
        } else {
            None
        };
        raw_mesh = Some(project::from_shared(mesh));
        doc
    };
    check_cancel(cancel)?;
    let objects = if let Some(doc) = &doc {
        doc.build_objects().map_err(project::invalid)?
    } else {
        vec![splitter_3mf::document::BuildObject {
            item_index: 0,
            object_id: 1,
            model_path: String::new(),
            instance_id: 0,
            name: Some("Object".into()),
            transform: splitter_3mf::transform::Transform::IDENTITY,
            printable: true,
            plate: None,
            extruder: None,
        }]
    };
    let mut seen = std::collections::BTreeSet::new();
    for object in &objects {
        if !seen.insert(object.object_id) {
            return Err(project::unsupported("multiple_object_instances"));
        }
        if object.transform.inverse().is_none() {
            return Err(project::unsupported("singular_transform"));
        }
    }
    let run_id = new_run_id();
    let mut pieces = Vec::new();
    let mut split_parts = Vec::new();
    let mut object_ids = Vec::new();
    let bounded = planes.iter().all(|p| p.region.is_some());
    let mut group_keys = Vec::new();
    let mut exact = true;
    let mut capped = true;
    let mut skipped_sections = 0u32;
    let mut separated = vec![false; planes.len()];
    let mut did_cut = false;
    for object in &objects {
        check_cancel(cancel)?;
        let mesh = if let Some(mesh) = raw_mesh.take() {
            mesh
        } else {
            project::painted_mesh_cancellable(doc.as_ref().expect("project input"), object, cancel)?
        };
        progress.set_stage("cut");
        let options = CutOptions {
            cap: args.cap,
            separate_pieces: args.separate_pieces,
        };
        let outcome = match backend.cut_plane(
            &mesh,
            &planes,
            options,
            &mut ProtocolJob {
                cancel,
                progress,
                separated: &mut separated,
            },
        ) {
            Ok(outcome) => {
                // A single piece can carry skipped sections without any separation.
                did_cut |= outcome.pieces.len() > 1;
                outcome
            }
            Err(GeometryError::NothingToCut) => crate::geometry::CutOutcome {
                pieces: vec![crate::geometry::Piece {
                    sides: planes
                        .iter()
                        .map(|p| {
                            crate::geometry::uncut_side(
                                p,
                                &mesh,
                                mesh.positions.first().copied().unwrap_or_default(),
                            )
                        })
                        .collect(),
                    mesh,
                    part_id: "whole".into(),
                    caps: vec![],
                }],
                exact: true,
                capped: true,
                skipped_sections: 0,
            },
            Err(e) => {
                return Err(match e {
                    GeometryError::Unsupported => EngineError::new(ErrorKind::Unsupported),
                    GeometryError::Cancelled => EngineError::new(ErrorKind::Cancelled),
                    GeometryError::NothingToCut => unreachable!(),
                    GeometryError::Failed(_) => {
                        EngineError::new(ErrorKind::GeometryFailed).detail("cut_failed")
                    }
                })
            }
        };
        exact &= outcome.exact;
        capped &= outcome.capped;
        skipped_sections += outcome.skipped_sections;
        // Compare bounded cuts by their order within each object, ignoring
        // planes that only cut other objects. All remainders share the empty key.
        let active: Vec<_> = (0..planes.len())
            .filter(|&k| {
                !bounded
                    || outcome
                        .pieces
                        .iter()
                        .any(|p| !p.mesh.triangles.is_empty() && p.sides[k] == 1)
            })
            .collect();
        for mut piece in outcome
            .pieces
            .into_iter()
            .filter(|p| !p.mesh.triangles.is_empty())
        {
            let prefix = format!("{run_id}/{}", object.object_id);
            piece.part_id = format!("{prefix}/{}", piece.part_id);
            for cap in &mut piece.caps {
                cap.cap_id = format!("{prefix}/{}", cap.cap_id);
                if let Some(pair) = &mut cap.pair {
                    pair.part_id = format!("{prefix}/{}", pair.part_id);
                    pair.cap_id = format!("{prefix}/{}", pair.cap_id);
                }
            }
            if format == OutputFormat::ThreeMf {
                split_parts.push(project::split_part(
                    doc.as_ref().expect("3mf source"),
                    object,
                    &piece.mesh,
                )?);
            }
            let key: Vec<_> = if bounded && !piece.sides.contains(&1) {
                Vec::new()
            } else {
                active.iter().map(|&k| piece.sides[k]).collect()
            };
            group_keys.push(key);
            object_ids.push(object.object_id);
            pieces.push(piece);
        }
        if pieces.len() > MAX_PARTS {
            return Err(EngineError::new(ErrorKind::TooManyParts)
                .param("count", pieces.len())
                .param("max", MAX_PARTS));
        }
    }
    for (k, plane) in planes.iter().enumerate() {
        if plane.region.is_some() && !separated[k] {
            eprintln!("kernel: cut region of plane {} separated nothing", k + 1);
        }
    }
    if !did_cut || pieces.len() < 2 {
        let mut error = EngineError::new(ErrorKind::NothingToCut);
        if skipped_sections > 0 {
            error = error.param("skipped", skipped_sections);
        }
        return Err(error);
    }
    progress.set_stage("write");
    progress.report(0, Some(pieces.len() as u64));
    check_cancel(cancel)?;
    let split_doc = if format == OutputFormat::ThreeMf {
        let options = splitter_3mf::SplitOptions {
            run_id: Some(run_id.clone()),
            drop_to_bed: Some(false),
            // Each file holds parts only; the cover of the whole model would show on every one.
            keep_cover: false,
            ..Default::default()
        };
        Some(
            splitter_3mf::split::apply_split(doc.expect("3mf source"), &split_parts, &options)
                .map_err(|_| EngineError::new(ErrorKind::Io).detail("project_split_failed"))?,
        )
    } else {
        None
    };
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for i in 0..pieces.len() {
        if format == OutputFormat::ThreeMf {
            if let Some(group) = groups
                .iter_mut()
                .find(|group| group_keys[group[0]] == group_keys[i])
            {
                group.push(i);
                continue;
            }
        }
        groups.push(vec![i]);
    }
    let total = groups.len() as u64;
    let width = groups.len().to_string().len().max(2);
    let mut created = Vec::new();
    let result = (|| {
        let mut parts = Vec::new();
        for (index, group) in groups.iter().enumerate() {
            check_cancel(cancel)?;
            let extension = if format == OutputFormat::ThreeMf {
                "3mf"
            } else {
                "stl"
            };
            let name = format!("part-{:0width$}.{extension}", index + 1);
            let bytes = if let Some((doc, report)) = &split_doc {
                let generated = report.parts.iter().map(|p| p.object_id).collect();
                let keep = report
                    .parts
                    .iter()
                    .filter(|p| group.contains(&p.part))
                    .map(|p| p.object_id)
                    .collect();
                project::select(doc, &keep, &generated)?
            } else {
                let mut bytes = Vec::new();
                mesh_io::write_binary_stl(&mut bytes, &pieces[group[0]].mesh)
                    .map_err(|e| io_error(&e))?;
                bytes
            };
            check_cancel(cancel)?;
            let target = output_dir.join(&name);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&target)
                .map_err(|e| io_error(&e))?;
            created.push(target);
            for chunk in bytes.chunks(256 * 1024) {
                check_cancel(cancel)?;
                file.write_all(chunk).map_err(|e| io_error(&e))?;
            }
            file.flush().map_err(|e| io_error(&e))?;
            for &i in group {
                let piece = &pieces[i];
                let measures = mesh_io::measure(&piece.mesh);
                // Only the closure flag uses file precision. Keep dimensions and
                // volume in the original world coordinates.
                let written = split_doc.as_ref().and_then(|(doc, report)| {
                    report.parts.iter().find(|p| p.part == i).map(|p| (doc, p))
                });
                let mut file_mesh = if let Some((doc, part)) = written {
                    // split_part already applied the inverse build transform.
                    // XML preserves f64, including the conversion to project units.
                    let mut local = std::mem::take(&mut split_parts[i].mesh);
                    let unit = doc.root_model().unit().to_mm();
                    let mut transform = part.transform;
                    if unit != 1.0 {
                        for v in &mut transform.0[9..12] {
                            *v = (*v / unit) * unit;
                        }
                    }
                    for p in &mut local.positions {
                        *p = transform.apply(p.map(|v| (v / unit) * unit));
                    }
                    local
                } else {
                    let mut stl = project::to_shared(&piece.mesh);
                    for p in &mut stl.positions {
                        *p = p.map(|v| v as f32 as f64);
                    }
                    stl
                };
                file_mesh = splitter_mesh::weld_vertices(&file_mesh, 0.0);
                let watertight = mesh_io::measure(&project::from_shared(file_mesh)).watertight;
                parts.push(CutPartInfo {
                    file: name.clone(),
                    part_id: Some(piece.part_id.clone()),
                    // The id the written file uses, so later steps (connectors) find the object again.
                    object_id: is_project
                        .then(|| written.map_or(object_ids[i], |(_, p)| p.object_id)),
                    caps: piece.caps.clone(),
                    triangles: piece.mesh.triangles.len() as u64,
                    volume_mm3: measures.volume,
                    bbox_min: measures.bbox_min,
                    bbox_max: measures.bbox_max,
                    sides: piece.sides.clone(),
                    watertight,
                });
            }
            progress.report(index as u64 + 1, Some(total));
        }
        check_cancel(cancel)?;
        let info = backend.info();
        Ok(json!(CutPlaneResult {
            run_id: Some(run_id),
            parts,
            backend: format!("{} {}", info.name, info.version),
            exact,
            capped,
            skipped_sections
        }))
    })();
    if result.is_err() {
        let mut leftovers = Vec::new();
        for path in created {
            if let Err(e) = std::fs::remove_file(&path) {
                if e.kind() != io::ErrorKind::NotFound {
                    leftovers.push(
                        path.file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .into_owned(),
                    );
                }
            }
        }
        if !leftovers.is_empty() {
            return Err(EngineError::new(ErrorKind::Io)
                .detail("output_cleanup_failed")
                .param("files", leftovers.join(",")));
        }
    }
    result
}

pub(crate) fn check_cancel(cancel: &AtomicBool) -> Result<(), EngineError> {
    if cancel.load(Ordering::Relaxed) {
        Err(EngineError::new(ErrorKind::Cancelled))
    } else {
        Ok(())
    }
}

pub(crate) fn new_run_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!(
        "{time:x}-{:x}-{:x}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}
