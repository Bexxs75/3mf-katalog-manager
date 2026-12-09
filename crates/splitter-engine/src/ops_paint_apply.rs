//! `paint_apply`: replays paint strokes on a 3MF and writes a new 3MF (the input stays as it is).

use crate::{jobs, ops_colorsplit as common, project, ProgressSink};
use serde_json::Value;
use splitter_paintops::{self as paint, Brush, FillOptions, HeightBand, Session, TriLocator};
use splitter_protocol::*;
use std::{path::Path, sync::atomic::AtomicBool};

const MAX_STROKES: usize = 5000;
const MAX_PATH_POINTS: usize = 4096;
const MAX_TOTAL_POINTS: usize = 50_000;

fn bad_strokes() -> EngineError {
    EngineError::new(ErrorKind::BadRequest).detail("invalid_paint_strokes")
}

fn finite3(v: &[f64; 3]) -> bool {
    v.iter().all(|x| x.is_finite())
}

fn colour_ok(c: u32) -> bool {
    (1..=32).contains(&c)
}

pub(crate) fn validate(args: &PaintApplyArgs) -> Result<(), EngineError> {
    if args.strokes.is_empty() || args.strokes.len() > MAX_STROKES {
        return Err(bad_strokes());
    }
    let mut points = 0usize;
    for stroke in &args.strokes {
        let ok = match stroke {
            PaintStroke::Brush {
                color,
                radius_mm,
                path,
                normal,
            } => {
                points += path.len();
                colour_ok(*color)
                    && radius_mm.is_finite()
                    && (0.05..=100.0).contains(radius_mm)
                    && (1..=MAX_PATH_POINTS).contains(&path.len())
                    && path.iter().all(finite3)
                    && normal.as_ref().is_none_or(finite3)
            }
            PaintStroke::Bucket {
                color,
                seed,
                normal,
            } => colour_ok(*color) && finite3(seed) && normal.as_ref().is_none_or(finite3),
            PaintStroke::Smart {
                color,
                seed,
                normal,
                max_edge_angle_deg,
            } => {
                colour_ok(*color)
                    && finite3(seed)
                    && normal.as_ref().is_none_or(finite3)
                    && max_edge_angle_deg.is_finite()
                    && (0.5..=90.0).contains(max_edge_angle_deg)
            }
            PaintStroke::HeightRange {
                color,
                z_min_mm,
                z_max_mm,
            } => {
                colour_ok(*color)
                    && z_min_mm.is_finite()
                    && z_max_mm.is_finite()
                    && z_min_mm < z_max_mm
            }
        };
        if !ok || points > MAX_TOTAL_POINTS {
            return Err(bad_strokes());
        }
    }
    for f in &args.filaments {
        let hex = f
            .color
            .strip_prefix('#')
            .is_some_and(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()));
        if !(1..=32).contains(&f.filament) || !hex {
            return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_filament_colour"));
        }
    }
    Ok(())
}

pub(crate) fn apply(
    args: PaintApplyArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    validate(&args)?;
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
    let mut sessions = Vec::new();
    for object in &objects {
        jobs::check_cancel(cancel)?;
        sessions.push(Session::new(common::mesh_cancellable(&doc, object, cancel)?));
    }
    let mut locators: Vec<TriLocator> =
        sessions.iter().map(|s| TriLocator::new(s.mesh())).collect();
    // Seeds of bucket fills must hit the surface: 1 mm or 1 % of the model diagonal.
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for s in &sessions {
        for p in &s.mesh().positions {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let diagonal = (0..3).map(|k| (hi[k] - lo[k]).powi(2)).sum::<f64>().sqrt();
    let seed_reach = if diagonal.is_finite() {
        (0.01 * diagonal).max(1.0)
    } else {
        1.0
    };
    let mut warnings: Vec<String> = Vec::new();
    let warn = |w: &str, list: &mut Vec<String>| {
        if !list.iter().any(|x| x == w) {
            list.push(w.to_owned());
        }
    };
    progress.set_stage("paint");
    let total = args.strokes.len() as u64;
    for (done, stroke) in args.strokes.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        match stroke {
            PaintStroke::Brush {
                color,
                radius_mm,
                path,
                normal,
            } => {
                for (session, locator) in sessions.iter_mut().zip(&mut locators) {
                    let mut seeds: Vec<u32> = Vec::new();
                    for p in path {
                        if let Some((t, _)) =
                            locator.nearest(session.mesh(), *p, *radius_mm, *normal)
                        {
                            if seeds.last() != Some(&t) {
                                seeds.push(t);
                            }
                        }
                    }
                    if seeds.is_empty() {
                        continue;
                    }
                    seeds.sort_unstable();
                    seeds.dedup();
                    let brush = Brush::stroke(path.clone(), *radius_mm, *color)
                        .fine()
                        .on_surface(seeds);
                    session.brush(&brush);
                }
            }
            PaintStroke::Bucket {
                color,
                seed,
                normal,
            }
            | PaintStroke::Smart {
                color,
                seed,
                normal,
                ..
            } => {
                let mut best: Option<(usize, u32, f64)> = None;
                for (i, (session, locator)) in sessions.iter().zip(&mut locators).enumerate() {
                    if let Some((t, d)) =
                        locator.nearest(session.mesh(), *seed, seed_reach, *normal)
                    {
                        if best.is_none_or(|(_, _, bd)| d < bd) {
                            best = Some((i, t, d));
                        }
                    }
                }
                match best {
                    Some((i, t, _)) => {
                        let options = match stroke {
                            PaintStroke::Smart {
                                max_edge_angle_deg, ..
                            } => FillOptions::smart(*max_edge_angle_deg),
                            _ => FillOptions::same_color(),
                        };
                        sessions[i].fill(t, *color, &options);
                    }
                    None => warn("seed_missed", &mut warnings),
                }
            }
            PaintStroke::HeightRange {
                color,
                z_min_mm,
                z_max_mm,
            } => {
                for session in &mut sessions {
                    session.height_band(&HeightBand::mm(*z_min_mm, *z_max_mm, *color));
                }
            }
        }
        progress.report(done as u64 + 1, Some(total));
    }
    let mut parts = Vec::new();
    let mut infos = Vec::new();
    for (object, session) in objects.iter().zip(sessions) {
        jobs::check_cancel(cancel)?;
        let mesh = session.into_mesh();
        if mesh.triangles.len() > crate::mesh_io::MAX_TRIANGLES as usize {
            return Err(common::failed("paint_triangle_limit"));
        }
        infos.push(PaintObjectInfo {
            object_id: object.object_id,
            triangles: mesh.triangles.len(),
            filaments: paint::area_by_color(&mesh)
                .into_iter()
                .map(|(filament, area_mm2)| PaintAreaInfo { filament, area_mm2 })
                .collect(),
        });
        parts.push(project::split_part(
            &doc,
            object,
            &project::from_shared(mesh),
        )?);
    }
    jobs::check_cancel(cancel)?;
    let (mut doc, _) = splitter_3mf::split::apply_split(
        doc,
        &parts,
        &splitter_3mf::SplitOptions {
            run_id: Some(run_id.clone()),
            drop_to_bed: Some(false),
            ..Default::default()
        },
    )
    .map_err(|_| common::failed("project_split_failed"))?;
    if !args.filaments.is_empty() {
        let colours: Vec<(u32, String)> = args
            .filaments
            .iter()
            .map(|f| (f.filament, f.color.clone()))
            .collect();
        if doc.set_filament_colours(&colours) {
            // Colours went into the project's own list.
        } else if doc.add_filament_list(&colours) {
            // A plain 3MF gets a list of its own; slicers that only take project settings
            // from their own files still ask for the colours, which the panel says.
            warn("filament_list_created", &mut warnings);
        } else {
            warn("filament_colours_not_written", &mut warnings);
        }
    }
    let answer = common::response(&PaintApplyResult {
        run_id,
        file: output
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        objects: infos,
        filaments: doc
            .filaments()
            .into_iter()
            .map(|f| PaintFilament {
                filament: f.index,
                color: f.colour.unwrap_or_default(),
            })
            .collect(),
        warnings,
    })?;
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
