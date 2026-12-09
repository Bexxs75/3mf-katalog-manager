use crate::{jobs, ops_colorsplit as common, project, ProgressSink};
use serde_json::Value;
use splitter_paintops as paint;
use splitter_protocol::*;
use std::{path::Path, sync::atomic::AtomicBool};

pub(crate) fn smooth(
    args: SmoothPaintArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    if !args.strength.is_finite()
        || !(0.0..=1.0).contains(&args.strength)
        || !args.max_move_mm.is_finite()
        || args.max_move_mm <= 0.0
    {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_smoothing_options"));
    }
    let output = Path::new(&args.output);
    if !output.is_absolute() {
        return Err(EngineError::new(ErrorKind::PathNotAbsolute));
    }
    if !output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
    {
        return Err(project::unsupported("requires_3mf"));
    }
    if output.try_exists().map_err(|e| jobs::io_error(&e))? {
        return Err(EngineError::new(ErrorKind::OutputUnusable).detail("output_exists"));
    }
    let (doc, objects) = common::read(&args.input, max, cancel, progress)?;
    let run_id = jobs::new_run_id();
    let mut parts = Vec::new();
    let mut infos = Vec::new();
    progress.set_stage("smooth_paint");
    for (index, object) in objects.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        let mut mesh = common::mesh_cancellable(&doc, object, cancel)?;
        let before = paint::measure(&mesh);
        if !before.watertight {
            return Err(common::failed("not_watertight"));
        }
        if args.strength > 0.0 {
            let options = paint::SmoothOptions {
                band: paint::Band::Mm(args.max_move_mm / 0.8),
                max_displacement_mm: Some(args.max_move_mm),
                lambda: 0.5 * args.strength,
                mu: -0.53 * args.strength,
                method: match args.method {
                    PaintSmoothMethod::Laplace => paint::SmoothMethod::Laplace,
                    PaintSmoothMethod::Taubin => paint::SmoothMethod::Taubin,
                },
                ..Default::default()
            };
            paint::smooth_boundaries(&mut mesh, &options).map_err(|_| {
                EngineError::new(ErrorKind::BadRequest).detail("invalid_smoothing_options")
            })?;
        }
        jobs::check_cancel(cancel)?;
        if mesh.triangles.len() > crate::mesh_io::MAX_TRIANGLES as usize {
            return Err(common::failed("paint_triangle_limit"));
        }
        let after = paint::measure(&mesh);
        let color_error = before
            .area_by_color
            .keys()
            .chain(after.area_by_color.keys())
            .map(|c| {
                (before.area_by_color.get(c).unwrap_or(&0.0)
                    - after.area_by_color.get(c).unwrap_or(&0.0))
                .abs()
                    / before.total_area.max(f64::MIN_POSITIVE)
            })
            .fold(0.0, f64::max);
        let relative = |a: f64, b: f64| (a - b).abs() / a.abs().max(f64::MIN_POSITIVE);
        if !after.watertight
            || !after.total_area.is_finite()
            || !after.signed_volume.is_finite()
            || relative(before.total_area, after.total_area) > 1e-9
            || relative(before.signed_volume, after.signed_volume) > 1e-9
            || color_error > 2e-3
        {
            return Err(common::failed("smoothing_balance_failed"));
        }
        parts.push(project::split_part(
            &doc,
            object,
            &project::from_shared(mesh),
        )?);
        infos.push(SmoothObjectInfo {
            object_id: object.object_id,
            triangles: after.triangles,
            volume_mm3: after.signed_volume,
            area_mm2: after.total_area,
            boundary_before_mm: before.boundary.length_mm,
            boundary_after_mm: after.boundary.length_mm,
            max_color_area_error: color_error,
        });
        progress.report(index as u64 + 1, Some(objects.len() as u64));
    }
    let answer = common::response(&SmoothPaintResult {
        run_id: run_id.clone(),
        file: output
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        objects: infos,
    })?;
    jobs::check_cancel(cancel)?;
    let (doc, _) = splitter_3mf::split::apply_split(
        doc,
        &parts,
        &splitter_3mf::SplitOptions {
            run_id: Some(run_id),
            drop_to_bed: Some(false),
            ..Default::default()
        },
    )
    .map_err(|_| common::failed("project_split_failed"))?;
    let bytes = doc
        .write()
        .map_err(|_| common::failed("project_write_failed"))?;
    progress.set_stage("write");
    let mut created = Vec::new();
    let result = common::write_new(output, &bytes, cancel, &mut created).and_then(|()| {
        progress.report(1, Some(1));
        jobs::check_cancel(cancel)?;
        Ok(answer)
    });
    common::cleanup(result, created)
}
