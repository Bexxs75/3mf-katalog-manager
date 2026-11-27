use crate::{ops_mesh, ProgressSink};
use serde_json::{json, Value};
use splitter_protocol::{EngineError, SimplifyMeshArgs};
use std::sync::atomic::AtomicBool;

pub(crate) fn run(
    args: SimplifyMeshArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    if !args.keep_percent.is_finite()
        || args.keep_percent <= 0.0
        || args.keep_percent > 100.0
        || args.max_error.is_some_and(|v| !v.is_finite() || v < 0.0)
    {
        return Err(ops_mesh::bad("invalid_simplification"));
    }
    ops_mesh::edit(
        &args.input,
        &args.output_dir,
        args.object_id,
        max,
        cancel,
        progress,
        |mesh| {
            let result = splitter_repair::simplify(
                mesh,
                &splitter_repair::SimplifyOptions {
                    keep_ratio: args.keep_percent / 100.0,
                    max_error: args.max_error,
                    protect_attributes: true,
                    ..Default::default()
                },
            );
            let after = splitter_repair::check(&result.mesh, &Default::default());
            let before = splitter_repair::check(mesh, &Default::default());
            if before.watertight && !after.watertight {
                return Err(ops_mesh::failed("simplification_not_watertight"));
            }
            let change = if result.report.volume_before.abs() > 1e-12 {
                (result.report.volume_after.abs() - result.report.volume_before.abs())
                    / result.report.volume_before.abs()
                    * 100.0
            } else {
                0.0
            };
            let assessment = json!({
                "volume_before": result.report.volume_before, "volume_after": result.report.volume_after,
                "volume_change_percent": change, "triangles_before": result.report.triangles_before,
                "triangles_after": result.report.triangles_after, "watertight_after": after.watertight,
                "risky": !after.watertight || change.abs() > 5.0,
                "notes": if result.report.stopped_early { vec!["simplification_stopped_early"] } else { vec![] }
            });
            Ok((
                result.mesh,
                assessment,
                json!({"simplification": result.report, "after": after}),
            ))
        },
    )
}
