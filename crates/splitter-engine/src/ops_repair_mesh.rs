use crate::{ops_mesh, project, ProgressSink};
use serde_json::{json, Value};
use splitter_protocol::{EngineError, HoleFill, Intersections, RepairMeshArgs};
use std::sync::atomic::AtomicBool;

pub(crate) fn run(
    args: RepairMeshArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    if args
        .min_part_volume
        .is_some_and(|v| !v.is_finite() || v < 0.0)
    {
        return Err(ops_mesh::bad("invalid_min_part_volume"));
    }
    let options = splitter_repair::RepairOptions {
        fill_holes: match args.hole_fill {
            HoleFill::None => splitter_repair::HoleFill::None,
            HoleFill::All => splitter_repair::HoleFill::All,
            HoleFill::Small => splitter_repair::HoleFill::Small {
                max_edges: 100,
                max_length: None,
            },
        },
        min_part_volume: args.min_part_volume,
        self_intersections: match args.intersections {
            Intersections::Keep => splitter_repair::Intersections::Keep,
            Intersections::Union => splitter_repair::Intersections::Union,
            Intersections::Voxel => splitter_repair::Intersections::Voxel(Default::default()),
            Intersections::UnionThenVoxel => {
                splitter_repair::Intersections::UnionThenVoxel(Default::default())
            }
        },
        ..Default::default()
    };
    ops_mesh::edit(
        &args.input,
        &args.output_dir,
        args.object_id,
        max,
        cancel,
        progress,
        |mesh| {
            // Finish local repair before deciding whether a Boolean backend is needed.
            let unavailable = !cfg!(feature = "manifold")
                && matches!(
                    args.intersections,
                    Intersections::Union | Intersections::UnionThenVoxel
                );
            let mut effective = options.clone();
            if unavailable {
                effective.self_intersections = splitter_repair::Intersections::Keep;
            }
            let mut result = splitter_repair::repair_with(
                mesh,
                &effective,
                Some(&splitter_adapters::ManifoldAdapter),
            );
            if result
                .after
                .self_intersections
                .as_ref()
                .is_some_and(|f| f.count > 0)
            {
                if unavailable {
                    return Err(project::unsupported("manifold_unavailable"));
                }
                result.assessment.risky = true;
                result
                    .assessment
                    .notes
                    .push("self_intersections_remain".into());
            }
            Ok((
                result.mesh,
                json!(result.assessment),
                json!({"before": result.before, "after": result.after, "steps": result.steps}),
            ))
        },
    )
}
