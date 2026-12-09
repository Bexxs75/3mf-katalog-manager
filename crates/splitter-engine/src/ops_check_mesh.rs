use crate::{jobs, ops_mesh::Input, ProgressSink};
use serde_json::{json, Value};
use splitter_protocol::{
    CheckMeshArgs, CheckMeshResult, EngineError, ErrorKind, ObjectCheck, MAX_LINE_BYTES,
};
use std::sync::atomic::AtomicBool;

pub(crate) fn run(
    args: CheckMeshArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    progress.set_stage("read");
    progress.report(0, None);
    let source = Input::read(&args.input, max, cancel)?;
    let objects = source.selected(args.object_id)?;
    let mut reports = Vec::new();
    progress.set_stage("check");
    for (i, object) in objects.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        let report = splitter_repair::check(&source.mesh_cancellable(object, cancel)?, &Default::default());
        jobs::check_cancel(cancel)?;
        reports.push(ObjectCheck {
            object_id: object.object_id,
            report: json!(report),
        });
        progress.report(i as u64 + 1, Some(objects.len() as u64));
    }
    fit_to_line(json!(CheckMeshResult { objects: reports }))
}

/// Real projects can have dozens of objects with thousands of loose parts and defects; the whole
/// answer must fit one protocol line. Detail goes first (sample positions, then the part list), the
/// counts never do.
fn fit_to_line(mut value: Value) -> Result<Value, EngineError> {
    let budget = MAX_LINE_BYTES - 4096;
    let size = |v: &Value| serde_json::to_vec(v).map_or(usize::MAX, |b| b.len());
    for keep in [50, 10, 0] {
        if size(&value) <= budget {
            return Ok(value);
        }
        trim_samples(&mut value, keep);
    }
    if size(&value) > budget {
        for object in value["objects"].as_array_mut().into_iter().flatten() {
            let report = &mut object["report"];
            if let Some(parts) = report["parts"].as_array_mut() {
                let total = parts.len();
                parts.truncate(20);
                report["partCount"] = json!(total);
            }
        }
    }
    if size(&value) > budget {
        return Err(EngineError::new(ErrorKind::GeometryFailed).detail("result_too_large"));
    }
    Ok(value)
}

/// Keeps at most `keep` sample positions per finding and per hole outline.
fn trim_samples(value: &mut Value, keep: usize) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map.iter_mut() {
                match inner {
                    Value::Array(items) if key == "positions" || key == "outline" => {
                        items.truncate(keep)
                    }
                    _ => trim_samples(inner, keep),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(|v| trim_samples(v, keep)),
        _ => {}
    }
}
