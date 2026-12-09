//! `color_split` with `method: "layer"`: every colour a solid with depth, one file per colour.
//!
//! The geometry is `splitter_kernel::layer`; this module reads the project, places the solids on
//! the bed next to each other and writes the files.

use crate::{ops_colorsplit as common, ProgressSink};
use serde_json::Value;
use splitter_protocol::*;
use std::sync::atomic::AtomicBool;

#[cfg(any(feature = "manifold", test))]
fn clearance_warning(result: &mut ColorSplitResult, object_id: u32, reason: &str) {
    result.warnings.push("clearance_skipped".into());
    result.warning_details.push(ColorSplitWarning {
        code: "clearance_skipped".into(),
        object_id,
        reason: reason.into(),
    });
}

#[cfg(not(feature = "manifold"))]
pub(crate) fn split(
    _args: ColorSplitArgs,
    _max: u64,
    _cancel: &AtomicBool,
    _progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let _ = common::failed;
    Err(crate::project::unsupported("manifold_unavailable"))
}

#[cfg(feature = "manifold")]
pub(crate) use with_kernel::split;

#[cfg(feature = "manifold")]
mod with_kernel {
    use super::*;
    use crate::{jobs, project};
    use splitter_3mf::transform::Transform;
    use splitter_kernel::layer::{self, LayerConfig};
    use splitter_kernel::KernelError;
    use std::collections::{BTreeMap, BTreeSet};

    struct Solid {
        /// Index into the result's `parts`.
        info: usize,
        file: usize,
    }

    /// What one object contributes in one colour.
    struct ObjectPart {
        colour: u32,
        base: bool,
        /// Its solids, each a mesh of its own.
        pieces: Vec<splitter_mesh::Mesh>,
        volume: f64,
        outer_area: f64,
        /// Thinnest spot (mm), area below the smallest wall and the share of it where the model
        /// itself is that thin (mm²), when measured.
        thickness: Option<(f64, f64, f64)>,
    }

    fn watertight(mesh: &splitter_mesh::Mesh) -> bool {
        let topo = splitter_mesh::Topology::build(mesh);
        topo.boundary_edges().is_empty() && topo.non_manifold_edges().is_empty()
    }

    fn settle(mesh: splitter_mesh::Mesh) -> splitter_mesh::Mesh {
        match splitter_layout::settle_flat(&mesh) {
            Some(matrix) => splitter_layout::transform::apply(&mesh, &matrix),
            None => mesh,
        }
    }

    fn bbox(mesh: &splitter_mesh::Mesh, t: &Transform) -> ([f64; 3], [f64; 3]) {
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for p in &mesh.positions {
            let q = t.apply(*p);
            for k in 0..3 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        (lo, hi)
    }

    type Prepared = Option<(
        splitter_colorsplit::Islands,
        splitter_mesh::Mesh,
        BTreeSet<u32>,
        bool,
    )>;

    /// At most this many objects are split at the same time (memory, and the cores are shared).
    const MAX_PARALLEL_OBJECTS: usize = 3;
    /// Objects are split side by side only while the triangles of those running together stay
    /// below this (a few GB of Manifold data); beyond it the biggest ones go one after another.
    const MAX_PARALLEL_TRIANGLES: usize = 4_000_000;

    /// How many of the objects (sizes in triangles, biggest first) are worked on at once.
    fn parallel_objects(sizes: &[usize]) -> usize {
        let mut total = 0;
        let mut count = 0;
        for &size in sizes.iter().take(MAX_PARALLEL_OBJECTS) {
            if count > 0 && total + size > MAX_PARALLEL_TRIANGLES {
                break;
            }
            total += size;
            count += 1;
        }
        count
    }

    /// Splits every wanted object; `None` for the others. The result of an object does not depend
    /// on the others or on timing; the caller reads them in object order.
    fn split_objects_parallel(
        prepared: &[Prepared],
        cfg: &LayerConfig,
        cancel: &AtomicBool,
        max_workers: Option<usize>,
    ) -> Vec<Option<Result<layer::LayerSplit, KernelError>>> {
        let wanted: Vec<usize> = (0..prepared.len())
            .filter(|&i| prepared[i].as_ref().is_some_and(|p| p.3))
            .collect();
        let slots: Vec<std::sync::Mutex<Option<Result<layer::LayerSplit, KernelError>>>> =
            (0..prepared.len()).map(|_| std::sync::Mutex::new(None)).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        // Biggest first: it is the long pole, so it gets the cores first and the small ones fill
        // the gaps of its sequential steps.
        let mut wanted = wanted;
        wanted.sort_by_key(|&i| {
            std::cmp::Reverse(prepared[i].as_ref().map_or(0, |p| p.1.triangles.len()))
        });
        let sizes: Vec<usize> = wanted
            .iter()
            .map(|&i| prepared[i].as_ref().map_or(0, |p| p.1.triangles.len()))
            .collect();
        let workers = max_workers
            .unwrap_or_else(|| parallel_objects(&sizes))
            .clamp(1, wanted.len().max(1));
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let k = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(&index) = wanted.get(k) else { break };
                    layer::set_thread_priority(k);
                    let painted = &prepared[index].as_ref().expect("prepared object").1;
                    let outcome = layer::split_color_layers_cancellable(painted, cfg, cancel);
                    *slots[index].lock().unwrap() = Some(outcome);
                });
            }
        });
        slots
            .into_iter()
            .map(|slot| slot.into_inner().unwrap())
            .collect()
    }

    pub(crate) fn split(
        args: ColorSplitArgs,
        max: u64,
        cancel: &AtomicBool,
        progress: &mut ProgressSink<'_>,
    ) -> Result<Value, EngineError> {
        let bad = |key: &str| EngineError::new(ErrorKind::BadRequest).detail(key);
        let (depth, wall, small) = (
            args.layer_depth_mm,
            args.min_wall_mm,
            args.min_part_volume_mm3,
        );
        if !depth.is_finite() || !(0.2..=20.0).contains(&depth) {
            return Err(bad("invalid_layer_depth"));
        }
        if !wall.is_finite() || !(0.0..=10.0).contains(&wall) {
            return Err(bad("invalid_min_wall"));
        }
        if !small.is_finite() || !(0.0..=100_000.0).contains(&small) {
            return Err(bad("invalid_min_part_volume"));
        }
        let by_island = match args.grouping.as_str() {
            "color" => false,
            "island" => true,
            _ => return Err(bad("invalid_grouping")),
        };
        let only = match &args.selection {
            ColorSelection::All => None,
            ColorSelection::Color { filament } => Some(*filament),
            // Islands are surface areas; a layer is cut per colour.
            _ => return Err(project::unsupported("color_split_method")),
        };
        let merge = common::merge_below(args.merge_below_mm2)?;
        let dir = jobs::check_output_dir(&args.output_dir)?;
        let (doc, objects) = common::read(&args.input, max, cancel, progress)?;
        let gap = crate::plate_layout::gap_for_document(&doc)?;
        let looks = common::filament_looks(&doc);
        let run_id = jobs::new_run_id();
        let mut result = ColorSplitResult {
            run_id: run_id.clone(),
            parts: Vec::new(),
            cuts: Vec::new(),
            warnings: Vec::new(),
            warning_details: Vec::new(),
            merged_small: 0,
            pegs_placed: None,
            pegs_islands_without: None,
            peg_diagnostics: Vec::new(),
            rebates_placed: None,
            ribs_placed: None,
            ribs_islands_without: None,
            added_volume: None,
            removed_volume: None,
            connection_by_island: Vec::new(),
        };
        if matches!(
            args.layer_connection(),
            LayerConnection::Auto | LayerConnection::Pegs
        ) {
            result.pegs_placed = Some(0);
            result.pegs_islands_without = Some(0);
        }
        if args.connection.is_some() {
            result.rebates_placed = Some(0);
            result.ribs_placed = Some(0);
            result.ribs_islands_without = Some(0);
        }
        result.added_volume = Some(0.0);
        result.removed_volume = Some(0.0);
        let mut output_parts = Vec::new();
        let mut solids: Vec<Solid> = Vec::new();
        // File per colour (or per solid), in the order of the filaments.
        let mut file_keys: Vec<(u32, usize)> = Vec::new();
        let mut matched = only.is_none();
        let mut cut_any = false;
        progress.set_stage("color_split");
        let mut tm = std::time::Instant::now();
        splitter_kernel::layer::phase("read input", &mut tm);
        // Per object: its islands and painted mesh. Objects whose colours are to be cut run in
        // parallel (the kernel work of one object is mostly sequential Boolean calls); every
        // result is consumed below in object order, so the output does not depend on timing.
            let cfg = LayerConfig {
                depth,
                min_wall: wall,
                min_volume: small,
                lateral_clearance: args.lateral_clearance_mm,
                depth_clearance: args.depth_clearance_mm,
                pegs: args.pegs,
                connection: args.connection.map(|c| match c {
                    LayerConnection::Auto => layer::Connection::Auto,
                    LayerConnection::Pegs => layer::Connection::Pegs,
                    LayerConnection::Rebate => layer::Connection::Rebate,
                    LayerConnection::Ribs => layer::Connection::Ribs,
                    LayerConnection::None => layer::Connection::None,
                }),
                lip_mm: args.lip_mm,
                rib_count: args.rib_count,
                rib_spacing_mm: args.rib_spacing_mm,
                rib_width_mm: args.rib_width_mm,
                rib_thickness_mm: args.rib_thickness_mm,
                rib_reach_mm: args.rib_reach_mm,
                rib_clearance_mm: args.rib_clearance_mm,

                rebate_width_mm: args.rebate_width_mm,
                rebate_clearance_mm: args.rebate_clearance_mm,
                peg_diameter: args.peg_diameter_mm,
                peg_length: args.peg_length_mm,
                peg_clearance: args.peg_clearance_mm,
                peg_spacing: args.peg_spacing_mm,
                only: only.map(|c| vec![c]),
                ..Default::default()
            };
        let mut prepared = Vec::with_capacity(objects.len());
        for object in &objects {
            jobs::check_cancel(cancel)?;
            let mesh = common::mesh_cancellable(&doc, object, cancel)?;
            let islands = common::islands(&mesh, merge);
            let painted = islands.painted_mesh(&mesh);
            let colours: BTreeSet<u32> = painted.tri_attr.iter().copied().collect();
            let wanted = colours.len() > 1 && only.is_none_or(|c| colours.contains(&c));
            prepared.push(Some((islands, painted, colours, wanted)));
        }
        let mut kernel_results = split_objects_parallel(&prepared, &cfg, cancel, None);
        for (index, object) in objects.iter().enumerate() {
            jobs::check_cancel(cancel)?;
            let (islands, painted, colours, wanted) =
                prepared[index].take().expect("prepared object");
            if islands.merged_crumbs > 0 {
                result.warnings.push("small_islands_merged".into());
            }
            matched |= only.is_some_and(|c| colours.contains(&c));
            let mut parts: Vec<ObjectPart> = Vec::new();
            if wanted {
                let split = kernel_results[index]
                    .take()
                    .expect("kernel result of a wanted object")
                    .map_err(|e| {
                        match e {
                            KernelError::Cancelled => EngineError::new(ErrorKind::Cancelled),
                            KernelError::ResourceLimit(reason) => {
                                common::failed("color_layer_too_many").param("reason", reason)
                            }
                            // Manifold takes closed solids only.
                            KernelError::Rejected(text) if text.contains("painted triangles") => {
                                common::failed("color_layer_too_many")
                            }
                            KernelError::Rejected(_) => common::failed("color_mesh_open"),
                            _ => common::failed("color_split_failed"),
                        }
                    })?;
                splitter_kernel::layer::phase(&format!("kernel split object {}", object.object_id), &mut tm);
                jobs::check_cancel(cancel)?;
                if let Some(reason) = split.clearance_skipped {
                    clearance_warning(&mut result, object.object_id, reason);
                }
                if matches!(
                    args.layer_connection(),
                    LayerConnection::Auto | LayerConnection::Pegs
                ) {
                    result
                        .peg_diagnostics
                        .extend(split.peg_diagnostics.iter().map(|d| {
                            PegDiagnostic {
                                object_id: object.object_id,
                                color: d.color,
                                island: d.island,
                                reason: d.reason.into(),
                                rejection_counts: d
                                    .rejection_counts
                                    .iter()
                                    .map(|(k, v)| (k.to_string(), *v))
                                    .collect(),
                                position: d.position,
                                base_thickness_mm: d.base_thickness_mm,
                                normal_deviation_deg: d.normal_deviation_deg,
                            }
                        }));
                    *result.pegs_placed.as_mut().unwrap() += split.pegs_placed;
                    *result.pegs_islands_without.as_mut().unwrap() += split.pegs_islands_without;
                    if let Some(reason) = split.pegs_skipped {
                        result.warnings.push("pegs_skipped".into());
                        result.warning_details.push(ColorSplitWarning {
                            code: "pegs_skipped".into(),
                            object_id: object.object_id,
                            reason: reason.into(),
                        });
                    }
                }
                *result.added_volume.as_mut().unwrap() += split.added_volume;
                *result.removed_volume.as_mut().unwrap() += split.removed_volume;
                if let Some(count) = result.ribs_placed.as_mut() {
                    *count += split.ribs_placed;
                }
                if let Some(count) = result.ribs_islands_without.as_mut() {
                    *count += split.ribs_islands_without;
                }
                if let Some(count) = result.rebates_placed.as_mut() {
                    *count += split.rebates_placed;
                }
                result
                    .connection_by_island
                    .extend(split.connection_by_island.iter().map(|c| IslandConnection {
                        object_id: object.object_id,
                        color: c.color,
                        island: c.island,
                        kind: c.kind.into(),
                        reason: c.reason.map(str::to_string),
                        access_check: c.access_check.map(str::to_string),
                    }));
                // Islands without any mechanical hold stay loose: tell the user to glue them.
                if (args.layer_connection() == LayerConnection::None
                    || split.connection_by_island.iter().any(|c| c.kind == "none")
                    || (split.connection_by_island.is_empty() && split.pegs_islands_without > 0))
                    && split.parts.iter().any(|p| !p.base)
                    && !result.warnings.iter().any(|w| w == "glue_recommended")
                {
                    result.warnings.push("glue_recommended".into());
                }
                for (code, reason) in &split.connection_warnings {
                    result.warnings.push((*code).into());
                    result.warning_details.push(ColorSplitWarning {
                        code: (*code).into(),
                        object_id: object.object_id,
                        reason: (*reason).into(),
                    });
                }
                let total: f64 = split.parts.iter().map(|p| p.volume).sum();
                // Account for measured pocket material as well as numerical dust.
                if (total + split.removed_volume - split.input_volume - split.added_volume).abs()
                    > (1e-3 * split.input_volume.abs()).max(0.5)
                {
                    return Err(common::failed("invalid_color_partition")
                        .param("reason", "volume_mismatch"));
                }
                result.merged_small += split.merged_small;
                for part in split.parts {
                    if (args.layer_connection() != LayerConnection::None
                        || args.lateral_clearance_mm > 0.0
                        || args.depth_clearance_mm > 0.0)
                        && !watertight(&part.piece.mesh)
                    {
                        return Err(common::failed("invalid_color_partition")
                            .param("reason", "not_watertight"));
                    }
                    if part.base && part.solid_volumes.len() > 1 {
                        result.warnings.push("base_in_pieces".into());
                    }
                    if !part.base && part.thickness.thinnest < wall {
                        result.warnings.push("thin_parts".into());
                    }
                    cut_any |= !part.base;
                    // A colour solid is a loose part: a roof side cut out of a house stands at
                    // the roof pitch, so it goes flat onto its broad side. Each solid turns as
                    // a whole; the model's own parts keep the orientation they were made in.
                    let pieces: Vec<splitter_mesh::Mesh> = layer::separate_solids(&part.piece)
                        .into_iter()
                        .map(|p| if part.base { p.mesh } else { settle(p.mesh) })
                        .collect();
                    parts.push(ObjectPart {
                        colour: part.color,
                        base: part.base,
                        pieces,
                        volume: part.volume,
                        outer_area: part.outer_area,
                        thickness: Some((
                            part.thickness.thinnest,
                            part.thickness.thin_area,
                            part.thickness.model_thin_area,
                        )),
                    });
                }
            } else {
                // One colour (or not the wanted one): the object goes out as it is.
                let colour = islands
                    .color_summary()
                    .into_iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or(object.extruder.unwrap_or(1), |c| c.0);
                let (volume, area) = (painted.signed_volume(), painted.surface_area());
                parts.push(ObjectPart {
                    colour,
                    base: true,
                    pieces: vec![painted],
                    volume,
                    outer_area: area,
                    thickness: None,
                });
            }
            splitter_kernel::layer::phase("post (watertight, separate, settle)", &mut tm);
            for part in parts {
                let ObjectPart {
                    colour,
                    base,
                    pieces,
                    volume,
                    outer_area,
                    thickness,
                } = part;
                let (color, name) = looks.get(&colour).cloned().unwrap_or_default();
                // One entry (and file) per colour, or per solid when every island goes alone.
                let sets: Vec<Vec<&splitter_mesh::Mesh>> = if by_island {
                    pieces.iter().map(|piece| vec![piece]).collect()
                } else {
                    vec![pieces.iter().collect()]
                };
                for own in sets {
                    let file = if by_island {
                        file_keys.push((colour, result.parts.len()));
                        file_keys.len() - 1
                    } else {
                        match file_keys.iter().position(|k| k.0 == colour) {
                            Some(i) => i,
                            None => {
                                file_keys.push((colour, 0));
                                file_keys.len() - 1
                            }
                        }
                    };
                    let info = result.parts.len();
                    result.parts.push(ColorPartInfo {
                        file: String::new(),
                        part_id: format!("{run_id}/{}/p{info}", object.object_id),
                        object_id: object.object_id,
                        filament: colour,
                        mixed: own.iter().any(|m| m.tri_attr.iter().any(|&a| a != colour)),
                        island_ids: Vec::new(),
                        cut_ids: Vec::new(),
                        triangles: own.iter().map(|m| m.triangles.len()).sum(),
                        volume_mm3: if by_island {
                            own[0].signed_volume()
                        } else {
                            volume
                        },
                        outer_area_mm2: if by_island {
                            own[0].surface_area()
                        } else {
                            outer_area
                        },
                        watertight: own.iter().all(|m| watertight(m)),
                        color: color.clone(),
                        name: name.clone(),
                        caps: Vec::new(),
                        role: Some(if base { "base" } else { "color" }.into()),
                        solids: Some(own.len()),
                        min_thickness_mm: thickness.map(|t| t.0),
                        thin_area_mm2: thickness.map(|t| t.1),
                        model_thin_area_mm2: thickness.map(|t| t.2),
                        object_name: object.name.clone(),
                    });
                    for mesh in own {
                        let mut out =
                            project::split_part(&doc, object, &project::from_shared(mesh.clone()))?;
                        out.filament = Some(colour);
                        if !base {
                            let source = object.name.clone().unwrap_or_default();
                            out.name = Some(
                                format!("{source} – Farbe {colour}")
                                    .trim_start_matches(" – ")
                                    .to_owned(),
                            );
                        }
                        output_parts.push(out);
                        solids.push(Solid { info, file });
                    }
                }
            }
            if output_parts.len() > MAX_PARTS {
                return Err(EngineError::new(ErrorKind::TooManyParts).param("max", MAX_PARTS));
            }
            splitter_kernel::layer::phase("assemble part entries (split_part)", &mut tm);
            progress.report(index as u64 + 1, Some(objects.len() as u64));
        }
        if !matched {
            return Err(bad("unknown_color"));
        }
        if !cut_any {
            // Painted, but every colour area was too small for a part of its own.
            if result.merged_small > 0 {
                return Err(common::failed("color_layers_too_small"));
            }
            return Err(EngineError::new(ErrorKind::NothingToCut));
        }
        if result.merged_small > 0 {
            result.warnings.push("small_parts_merged".into());
        }
        // Files in the order of the filaments (islands: as they came).
        let mut order: Vec<usize> = (0..file_keys.len()).collect();
        order.sort_by_key(|&i| (file_keys[i].0, file_keys[i].1, i));
        let mut file_name = vec![String::new(); file_keys.len()];
        for (n, &i) in order.iter().enumerate() {
            file_name[i] = format!("part-{:02}.3mf", n + 1);
        }
        for solid in &solids {
            result.parts[solid.info].file = file_name[solid.file].clone();
        }
        result.warnings.sort();
        result.warnings.dedup();
        let answer = common::response(&result)?;
        jobs::check_cancel(cancel)?;
        splitter_kernel::layer::phase("bookkeeping before apply_split", &mut tm);
        let (mut doc, report) = splitter_3mf::split::apply_split(
            doc,
            &output_parts,
            &splitter_3mf::SplitOptions {
                run_id: Some(run_id),
                drop_to_bed: Some(true),
                // One file per colour prints in that one filament: leftover crumbs of paint
                // would make the slicer ask for a second one.
                single_colour: true,
                keep_cover: false,
                ..Default::default()
            },
        )
        .map_err(|_| common::failed("project_split_failed"))?;
        splitter_kernel::layer::phase("apply_split", &mut tm);
        let generated: BTreeSet<u32> = report.parts.iter().map(|p| p.object_id).collect();
        let file_objects = |i: usize| -> BTreeSet<u32> {
            report
                .parts
                .iter()
                .filter(|p| solids[p.part].file == i)
                .map(|p| p.object_id)
                .collect()
        };
        if doc.structure() == splitter_3mf::document::Structure::Bambu {
            // Each file on the plates of the printer: parts that lie in each other or over the
            // plate edge move, plates the file does not use go.
            progress.set_stage("write");
            let mut created = Vec::new();
            let mut answer = answer;
            let outcome = (|| {
                for (n, &i) in order.iter().enumerate() {
                    jobs::check_cancel(cancel)?;
                    let keep = file_objects(i);
                    let mut own = doc.clone();
                    let layout = crate::plate_layout::place_on_plates(&mut own, &keep, gap)?;
                    if layout.is_some_and(|l| !l.too_large.is_empty()) {
                        // Alone on a plate of its own; the slicer will name it.
                        if let Some(list) = answer["warnings"].as_array_mut() {
                            if !list.iter().any(|w| w == "part_larger_than_bed") {
                                list.push("part_larger_than_bed".into());
                            }
                        }
                    }
                    let bytes = project::select(&own, &keep, &generated)?;
                    splitter_kernel::layer::phase(&format!("select file {n}"), &mut tm);
                    common::write_new(&dir.join(&file_name[i]), &bytes, cancel, &mut created)?;
                    splitter_kernel::layer::phase(&format!("write file {n}"), &mut tm);
                    progress.report(n as u64 + 1, Some(order.len() as u64));
                }
                jobs::check_cancel(cancel)?;
                Ok(answer)
            })();
            return common::cleanup(outcome, created);
        }
        // Without plates: solids of one file closer than the gap go side by side.
        let mut groups: BTreeMap<(usize, Option<u32>), Vec<usize>> = BTreeMap::new();
        for (k, written) in report.parts.iter().enumerate() {
            groups
                .entry((solids[written.part].file, written.plate))
                .or_default()
                .push(k);
        }
        let mut moved: BTreeMap<u32, Transform> = BTreeMap::new();
        for list in groups.values() {
            let boxes: Vec<([f64; 3], [f64; 3])> = list
                .iter()
                .map(|&k| {
                    let w = &report.parts[k];
                    bbox(&output_parts[w.part].mesh, &w.transform)
                })
                .collect();
            let overlap = (0..boxes.len()).any(|a| {
                (a + 1..boxes.len()).any(|b| {
                    (0..2).all(|k| {
                        boxes[a].0[k] < boxes[b].1[k] + gap - 1e-6
                            && boxes[b].0[k] < boxes[a].1[k] + gap - 1e-6
                    })
                })
            });
            if !overlap {
                continue;
            }
            // The largest keeps its place, the others follow in a row along X.
            let mut by_size: Vec<usize> = (0..list.len()).collect();
            let footprint = |b: &([f64; 3], [f64; 3])| (b.1[0] - b.0[0]) * (b.1[1] - b.0[1]);
            by_size.sort_by(|&a, &b| footprint(&boxes[b]).total_cmp(&footprint(&boxes[a])));
            let first = boxes[by_size[0]];
            let mut x = first.1[0] + gap;
            for &j in by_size.iter().skip(1) {
                let (lo, hi) = boxes[j];
                let written = &report.parts[list[j]];
                moved.insert(
                    written.object_id,
                    written
                        .transform
                        .translated([x - lo[0], first.0[1] - lo[1], 0.0]),
                );
                x += hi[0] - lo[0] + gap;
            }
        }
        if !moved.is_empty() {
            project::set_transforms(&mut doc, &moved)?;
        }
        progress.set_stage("write");
        let mut created = Vec::new();
        let outcome = (|| {
            for (n, &i) in order.iter().enumerate() {
                jobs::check_cancel(cancel)?;
                let keep = file_objects(i);
                let bytes = project::select(&doc, &keep, &generated)?;
                common::write_new(&dir.join(&file_name[i]), &bytes, cancel, &mut created)?;
                progress.report(n as u64 + 1, Some(order.len() as u64));
            }
            jobs::check_cancel(cancel)?;
            Ok(answer)
        })();
        common::cleanup(outcome, created)
    }
    #[cfg(test)]
    mod parallel_tests {
        use super::*;
        use splitter_kernel::layer::LayerSplit;

        /// A sphere with its upper cap in colour 2; `detail` makes the objects differ in size.
        fn object(detail: u32) -> Prepared {
            let mut mesh = splitter_testkit::models::icosphere(10.0, detail);
            mesh.tri_attr = vec![1; mesh.triangles.len()];
            for t in 0..mesh.triangles.len() {
                let [a, b, c] = mesh.corners(t);
                mesh.tri_attr[t] = if (a[2] + b[2] + c[2]) / 3.0 > 4.0 { 2 } else { 1 };
            }
            let islands = common::islands(&mesh, 0.0);
            let painted = islands.painted_mesh(&mesh);
            let colours: BTreeSet<u32> = painted.tri_attr.iter().copied().collect();
            Some((islands, painted, colours, true))
        }

        fn summary(list: Vec<Option<Result<LayerSplit, KernelError>>>) -> Vec<Vec<(bool, usize, u64)>> {
            list.into_iter()
                .map(|r| {
                    r.expect("wanted").expect("split").parts.iter()
                        .map(|p| (p.base, p.piece.mesh.triangles.len(), p.volume.to_bits()))
                        .collect()
                })
                .collect()
        }

        #[test]
        fn objects_split_side_by_side_give_the_results_of_one_after_another() {
            let prepared = vec![object(2), object(3), object(2), object(1)];
            let cfg = LayerConfig {
                lateral_clearance: 0.15,
                depth_clearance: 0.15,
                ..Default::default()
            };
            let cancel = AtomicBool::new(false);
            let one = summary(split_objects_parallel(&prepared, &cfg, &cancel, Some(1)));
            let three = summary(split_objects_parallel(&prepared, &cfg, &cancel, Some(3)));
            assert_eq!(one.len(), 4);
            assert!(one.iter().all(|parts| parts.len() == 2), "{one:?}");
            assert_eq!(one, three);
        }

        #[test]
        fn parallel_objects_are_capped_by_count_and_by_triangles() {
            assert_eq!(parallel_objects(&[]), 0);
            assert_eq!(parallel_objects(&[100, 100, 100, 100]), 3);
            assert_eq!(parallel_objects(&[1_900_000, 1_900_000, 1_900_000]), 2);
            assert_eq!(parallel_objects(&[5_000_000, 10]), 1);
        }
    }
}

#[cfg(test)]
mod warning_tests {
    use super::*;

    #[test]
    fn clearance_warning_keeps_old_results_readable_and_exposes_the_reason() {
        let mut result: ColorSplitResult = serde_json::from_value(serde_json::json!({
            "runId": "r", "parts": [], "cuts": [], "warnings": []
        }))
        .unwrap();
        assert!(serde_json::to_value(&result)
            .unwrap()
            .get("warningDetails")
            .is_none());
        clearance_warning(&mut result, 42, "face_limit");
        let wire = serde_json::to_value(result).unwrap();
        assert_eq!(wire["warnings"], serde_json::json!(["clearance_skipped"]));
        assert_eq!(
            wire["warningDetails"],
            serde_json::json!([
                { "code": "clearance_skipped", "objectId": 42, "reason": "face_limit" }
            ])
        );
    }
}
