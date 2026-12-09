//! The figures of a file: listing them, and writing a 3MF with only some of them so the other
//! operations can work on single figures (see `splitter_protocol::objects`).
use crate::{jobs, ops_mesh::Input, project, ProgressSink};
use serde_json::{json, Value};
use splitter_protocol::{
    EngineError, ErrorKind, ListObjectsArgs, ListObjectsResult, ObjectInfo, SelectObjectsArgs,
    SelectObjectsResult, SELECTED_FILE,
};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;

fn is_3mf(path: &str) -> bool {
    Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
}

pub(crate) fn list(
    args: ListObjectsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    progress.set_stage("read");
    progress.report(0, None);
    // A mesh file is one figure; reading it whole would only cost time.
    if !is_3mf(&args.input) {
        jobs::open_input(&args.input, max)?;
        return Ok(json!(ListObjectsResult {
            objects: vec![ObjectInfo {
                object_id: 1,
                name: None,
                plate: None,
                triangles: None,
                modifier_volumes: None,
                negative_volumes: None,
            }],
        }));
    }
    let input = Input::read(&args.input, max, cancel)?;
    Ok(json!(ListObjectsResult {
        objects: input
            .objects
            .iter()
            .map(|o| {
                jobs::check_cancel(cancel)?;
                // The figure as the operations read it; a figure that cannot be resolved is still
                // listed, just without a count (the operation reports why).
                let resolved = input.doc.resolve_object_in_cancellable(&o.model_path, o.object_id, &|| cancel.load(std::sync::atomic::Ordering::Relaxed)).ok();
                jobs::check_cancel(cancel)?;
                let count = |negative: bool| {
                    let n = resolved.as_ref().map_or(0, |r| {
                        r.skipped
                            .iter()
                            .filter(|s| s.is_negative() == negative)
                            .count()
                    });
                    (n > 0).then_some(n as u32)
                };
                Ok(ObjectInfo {
                    object_id: o.object_id,
                    name: o.name.clone(),
                    plate: o.plate,
                    triangles: resolved.as_ref().map(|r| r.mesh.triangles.len() as u64),
                    modifier_volumes: count(false),
                    negative_volumes: count(true),
                })
            })
            .collect::<Result<Vec<_>, EngineError>>()?,
    }))
}

pub(crate) fn select(
    args: SelectObjectsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    progress.set_stage("read");
    progress.report(0, None);
    if !is_3mf(&args.input) {
        return Err(project::unsupported("input_format"));
    }
    let dir = jobs::check_output_dir(&args.output_dir)?;
    let keep: BTreeSet<u32> = args.object_ids.iter().copied().collect();
    if keep.is_empty() {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("no_objects"));
    }
    let input = Input::read(&args.input, max, cancel)?;
    if keep
        .iter()
        .any(|id| !input.objects.iter().any(|o| o.object_id == *id))
    {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("object_not_found"));
    }
    jobs::check_cancel(cancel)?;
    let doc = splitter_3mf::select::retain_objects(input.doc, &keep).map_err(project::invalid)?;
    let bytes = doc
        .write()
        .map_err(|_| EngineError::new(ErrorKind::Io).detail("project_write_failed"))?;
    jobs::check_cancel(cancel)?;
    progress.set_stage("write");
    let path = dir.join(SELECTED_FILE);
    let io = |e: std::io::Error| EngineError::new(ErrorKind::Io).detail(format!("{:?}", e.kind()));
    // Only a file this request created is removed again.
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(io)?;
    if let Err(e) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = std::fs::remove_file(&path);
        return Err(io(e));
    }
    Ok(json!(SelectObjectsResult {
        file: SELECTED_FILE.into(),
        objects: keep.len(),
    }))
}
