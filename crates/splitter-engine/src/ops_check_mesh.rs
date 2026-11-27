use crate::{jobs, ops_mesh::Input, ProgressSink};
use serde_json::{json, Value};
use splitter_protocol::{CheckMeshArgs, CheckMeshResult, EngineError, ObjectCheck};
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
        let report = splitter_repair::check(&source.mesh(object)?, &Default::default());
        jobs::check_cancel(cancel)?;
        reports.push(ObjectCheck {
            object_id: object.object_id,
            report: json!(report),
        });
        progress.report(i as u64 + 1, Some(objects.len() as u64));
    }
    Ok(json!(CheckMeshResult { objects: reports }))
}
