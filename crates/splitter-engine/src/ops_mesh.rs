//! Shared bounded input and transactional output for mesh operations.
use crate::{jobs, mesh_io, project, ProgressSink};
use serde_json::Value;
use splitter_3mf::{document::BuildObject, Document};
use splitter_mesh::Mesh;
use splitter_protocol::{EngineError, ErrorKind, MeshEditObject, MeshEditResult};
use std::{
    collections::BTreeSet,
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) fn bad(key: &str) -> EngineError {
    EngineError::new(ErrorKind::BadRequest).detail(key)
}
pub(super) fn failed(key: &str) -> EngineError {
    EngineError::new(ErrorKind::GeometryFailed).detail(key)
}

pub(crate) fn obj_mesh(
    file: impl std::io::Read,
    max_bytes: u64,
) -> Result<splitter_mesh::Mesh, EngineError> {
    let options = splitter_mesh::io::ReadOptions {
        max_bytes,
        max_triangles: mesh_io::MAX_TRIANGLES as usize,
        ..Default::default()
    };
    splitter_mesh::io::read_obj(file, &options)
        .map(|data| data.mesh)
        .map_err(|error| match error {
            splitter_mesh::io::MeshIoError::Io(e) => jobs::io_error(&e),
            _ => EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_obj"),
        })
}

pub(super) struct Input {
    pub doc: Document,
    pub objects: Vec<BuildObject>,
}
impl Input {
    pub fn read(path: &str, max: u64, cancel: &AtomicBool) -> Result<Self, EngineError> {
        jobs::check_cancel(cancel)?;
        let (file, size) = jobs::open_input(path, max)?;
        let extension = Path::new(path)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("");
        let doc =
            if extension.eq_ignore_ascii_case("3mf") {
                Document::read_from(
                    file,
                    &splitter_3mf::Limits {
                        max_archive_bytes: max,
                        max_triangles: mesh_io::MAX_TRIANGLES,
                        max_resolved_triangles: mesh_io::MAX_TRIANGLES,
                        ..Default::default()
                    },
                )
                .map_err(project::invalid)?
            } else if extension.eq_ignore_ascii_case("stl") {
                let mesh = mesh_io::read_stl(file, size, &|| cancel.load(Ordering::Relaxed))
                    .map_err(|e| match e {
                        mesh_io::ReadError::Cancelled => EngineError::new(ErrorKind::Cancelled),
                        _ => EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_stl"),
                    })?;
                Document::from_meshes(&[("Object", &project::to_shared(&mesh))])
                    .map_err(project::invalid)?
            } else if extension.eq_ignore_ascii_case("obj") {
                let mesh = obj_mesh(file, max)?;
                Document::from_meshes(&[("Object", &mesh)]).map_err(project::invalid)?
            } else {
                return Err(project::unsupported("input_format"));
            };
        jobs::check_cancel(cancel)?;
        let objects = doc.build_objects().map_err(project::invalid)?;
        if objects.is_empty() {
            return Err(bad("no_objects"));
        }
        let mut ids = BTreeSet::new();
        for object in &objects {
            if !ids.insert(object.object_id) {
                return Err(project::unsupported("multiple_object_instances"));
            }
            if object.transform.inverse().is_none() {
                return Err(project::unsupported("singular_transform"));
            }
        }
        Ok(Self { doc, objects })
    }
    pub fn selected(&self, id: Option<u32>) -> Result<Vec<BuildObject>, EngineError> {
        let objects: Vec<_> = self
            .objects
            .iter()
            .filter(|o| id.is_none_or(|id| o.object_id == id))
            .cloned()
            .collect();
        if objects.is_empty() {
            return Err(bad("object_not_found"));
        }
        Ok(objects)
    }
    #[cfg(test)]
    pub fn mesh(&self, object: &BuildObject) -> Result<Mesh, EngineError> {
        self.mesh_cancellable(object, &AtomicBool::new(false))
    }
    pub fn mesh_cancellable(&self, object: &BuildObject, cancel: &AtomicBool) -> Result<Mesh, EngineError> {
        let mesh = project::to_shared(&project::painted_mesh_cancellable(&self.doc, object, cancel)?);
        if !mesh.is_valid_indexing() || mesh.positions.iter().flatten().any(|x| !x.is_finite()) {
            return Err(EngineError::new(ErrorKind::MeshUnreadable).detail("invalid_mesh"));
        }
        Ok(mesh)
    }
    pub fn encode(&self, replacements: &[(BuildObject, Mesh)]) -> Result<Vec<u8>, EngineError> {
        let parts = replacements
            .iter()
            .map(|(o, m)| project::split_part(&self.doc, o, &project::from_shared(m.clone())))
            .collect::<Result<Vec<_>, _>>()?;
        let (mut doc, report) = splitter_3mf::split::apply_split(
            self.doc.clone(),
            &parts,
            &splitter_3mf::SplitOptions {
                run_id: Some(jobs::new_run_id()),
                drop_to_bed: Some(false),
                ..Default::default()
            },
        )
        .map_err(|_| failed("project_update_failed"))?;
        retain_origins(&self.doc, &mut doc, &parts, &report, parts.len())?;
        doc.write().map_err(project::invalid)
    }
}

pub(super) fn write_files(
    output: &str,
    files: &[Vec<u8>],
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Vec<String>, EngineError> {
    write_outputs(output, cancel, progress, Some(files.len()), |emit| {
        for (i, bytes) in files.iter().enumerate() {
            emit(i, Output::Bytes(bytes))?;
        }
        Ok(())
    })
}

pub(super) enum Output<'a> {
    Bytes(&'a [u8]),
    Copy(&'a str),
}

/// Reserve each numbered path exclusively. A producer can discover more outputs
/// as it goes, and a failure in either production or writing rolls back the batch.
pub(super) fn write_outputs(
    output: &str,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
    total: Option<usize>,
    produce: impl FnOnce(
        &mut dyn FnMut(usize, Output<'_>) -> Result<(), EngineError>,
    ) -> Result<(), EngineError>,
) -> Result<Vec<String>, EngineError> {
    let dir = jobs::check_output_dir(output)?;
    let mut created = Vec::new();
    let result = (|| {
        let mut names = std::collections::BTreeMap::new();
        progress.set_stage("write");
        produce(&mut |i, data| {
            jobs::check_cancel(cancel)?;
            let name = format!("part-{:02}.3mf", i + 1);
            let path = dir.join(&name);
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| jobs::io_error(&e))?;
            created.push(path.clone());
            match data {
                Output::Bytes(bytes) => {
                    for chunk in bytes.chunks(256 * 1024) {
                        jobs::check_cancel(cancel)?;
                        file.write_all(chunk).map_err(|e| jobs::io_error(&e))?;
                    }
                    file.flush().map_err(|e| jobs::io_error(&e))?;
                }
                Output::Copy(source) => {
                    let mut input = std::fs::File::open(source).map_err(|e| jobs::io_error(&e))?;
                    std::io::copy(&mut input, &mut file).map_err(|e| jobs::io_error(&e))?;
                }
            }
            names.insert(i, name);
            progress.report(names.len() as u64, total.map(|n| n as u64));
            jobs::check_cancel(cancel)
        })?;
        if total.is_none() {
            progress.report(names.len() as u64, Some(names.len() as u64));
        }
        jobs::check_cancel(cancel)?;
        Ok(names.into_values().collect())
    })();
    if result.is_err() {
        let leftovers: Vec<_> = created
            .iter()
            .filter(|p| {
                std::fs::remove_file(p).is_err_and(|e| e.kind() != std::io::ErrorKind::NotFound)
            })
            .filter_map(|p| p.file_name())
            .map(|s| s.to_string_lossy())
            .collect();
        if !leftovers.is_empty() {
            return Err(EngineError::new(ErrorKind::Io)
                .detail("output_cleanup_failed")
                .param("files", leftovers.join(",")));
        }
    }
    result
}

pub(super) fn edit(
    input: &str,
    output: &str,
    id: Option<u32>,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
    mut operation: impl FnMut(&Mesh) -> Result<(Mesh, Value, Value), EngineError>,
) -> Result<Value, EngineError> {
    jobs::check_output_dir(output)?;
    progress.set_stage("read");
    progress.report(0, None);
    let source = Input::read(input, max, cancel)?;
    let objects = source.selected(id)?;
    let mut replacements = Vec::new();
    let mut reports = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        let mesh = source.mesh_cancellable(object, cancel)?;
        progress.set_stage("process");
        progress.report(i as u64, Some(objects.len() as u64));
        let (mesh, assessment, report) = operation(&mesh)?;
        jobs::check_cancel(cancel)?;
        if mesh.is_empty() {
            return Err(failed("empty_result"));
        }
        replacements.push((object.clone(), mesh));
        reports.push(MeshEditObject {
            object_id: object.object_id,
            assessment,
            report,
        });
    }
    let bytes = source.encode(&replacements)?;
    jobs::check_cancel(cancel)?;
    let files = write_files(output, &[bytes], cancel, progress)?;
    Ok(serde_json::json!(MeshEditResult {
        files,
        objects: reports
    }))
}

/// Retain assembly identity for one-to-one edits; only the geometry fingerprint changes.
pub(super) fn retain_origins(
    source: &Document,
    out: &mut Document,
    parts: &[splitter_3mf::SplitPart],
    report: &splitter_3mf::split::SplitReport,
    retained: usize,
) -> Result<(), EngineError> {
    use splitter_3mf::{
        model::ObjectChild,
        origin::{self, OriginCheck, OriginRecord},
        xml::{XmlElement, XmlNode},
    };
    fn replace(e: &mut XmlElement, old: &str, new: &str) {
        for (_, v) in &mut e.attrs {
            if v == old {
                *v = new.to_owned();
            }
        }
        for n in &mut e.children {
            match n {
                XmlNode::Element(e) => replace(e, old, new),
                XmlNode::Text(t) | XmlNode::CData(t) if t == old => *t = new.to_owned(),
                _ => {}
            }
        }
    }
    let root = out.root_model_path().to_owned();
    for written in &report.parts {
        let mut record = if written.part < retained {
            let Some((_, text)) =
                origin::object_origin(source, written.source_object).map_err(project::invalid)?
            else {
                continue;
            };
            OriginRecord::parse(&text).ok_or_else(|| bad("invalid_origin"))?
        } else {
            let mut r =
                OriginRecord::parse(&written.origin).ok_or_else(|| bad("invalid_origin"))?;
            r.model.push_str("/dowels");
            r.index = (written.part - retained) as u32;
            r.count = (parts.len() - retained) as u32;
            r.part = format!("p{}", r.index);
            r
        };
        record.check = OriginCheck::of(&parts[written.part].mesh);
        let text = record.to_json();
        for object in out.model_mut(&root).expect("root model").objects_mut() {
            if object.id() == Some(written.object_id) {
                for child in &mut object.children {
                    if let ObjectChild::Other(XmlNode::Element(e)) = child {
                        replace(e, &written.origin, &text);
                    }
                }
            }
        }
        for name in [
            splitter_3mf::bambu::MODEL_SETTINGS,
            splitter_3mf::bambu::PRUSA_MODEL_CONFIG,
        ] {
            if let Some(mut config) = out.xml_entry(name).map_err(project::invalid)? {
                replace(&mut config.root, &written.origin, &text);
                out.package.set(name, splitter_3mf::xml::write(&config));
            }
        }
    }
    let records = origin::origin_parts(out)
        .map_err(project::invalid)?
        .into_iter()
        .filter_map(|p| p.record.map(|r| r.to_json()))
        .collect::<Vec<_>>();
    out.model_mut(&root).expect("root model").set_metadata(
        origin::ORIGIN_COLLECTION_KEY,
        &format!("[{}]", records.join(",")),
    );
    Ok(())
}

#[test]
fn obj_disconnect_is_io_but_malformed_data_is_unreadable() {
    struct Disconnected;
    impl std::io::Read for Disconnected {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::ErrorKind::ConnectionReset.into())
        }
    }
    use std::io::Read;
    let interrupted = b"v 0 0 0\n".as_slice().chain(Disconnected);
    assert_eq!(obj_mesh(interrupted, 1024).unwrap_err().code, ErrorKind::Io);
    assert_eq!(
        obj_mesh(b"v oops\n".as_slice(), 1024).unwrap_err().code,
        ErrorKind::MeshUnreadable
    );
}
