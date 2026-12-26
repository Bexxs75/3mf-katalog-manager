//! Colour jobs share I2a's decoded world-space paint and project writer.
use crate::{jobs, mesh_io, project, ProgressSink};
use serde_json::Value;
use splitter_3mf::{document::BuildObject, Document};
use splitter_colorsplit as cs;
use splitter_protocol::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

pub(crate) fn read(
    input: &str,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<(Document, Vec<BuildObject>), EngineError> {
    jobs::check_cancel(cancel)?;
    if !Path::new(input)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("3mf"))
    {
        return Err(project::unsupported("requires_3mf"));
    }
    let (file, _) = jobs::open_input(input, max)?;
    progress.set_stage("read");
    progress.report(0, None);
    let limits = splitter_3mf::Limits {
        max_archive_bytes: max,
        max_triangles: mesh_io::MAX_TRIANGLES,
        max_resolved_triangles: mesh_io::MAX_TRIANGLES,
        ..Default::default()
    };
    let doc = Document::read_from(file, &limits).map_err(project::invalid)?;
    let objects = doc.build_objects().map_err(project::invalid)?;
    let mut seen = BTreeSet::new();
    for object in &objects {
        if !seen.insert(object.object_id) {
            return Err(project::unsupported("multiple_object_instances"));
        }
        if object.transform.inverse().is_none() {
            return Err(project::unsupported("singular_transform"));
        }
    }
    if objects.is_empty() {
        return Err(failed("empty_project"));
    }
    jobs::check_cancel(cancel)?;
    Ok((doc, objects))
}

pub(crate) fn mesh_cancellable(
    doc: &Document,
    object: &BuildObject,
    cancel: &AtomicBool,
) -> Result<splitter_mesh::Mesh, EngineError> {
    let mut mesh = project::to_shared(&project::painted_mesh_cancellable(doc, object, cancel)?);
    // Sculpted figures often consist of closed shells that touch along an edge or in a
    // point. The colour split needs a 2-manifold surface; separating the shells there changes
    // no position, so the parts still add up to the input exactly.
    cs::resolve_unpainted(&mut mesh, object.extruder.unwrap_or(1));
    splitter_repair::separate_shells(&mut mesh);
    // Sheets that meet along one edge and run into each other around both of its ends are
    // closed but not 2-manifold by index (four faces on that edge), so the split would pass
    // the whole piece through uncut. Only this path needs it: painting, smoothing and layers
    // depend on the triangle order of the file and use `common::mesh`.
    splitter_repair::split_double_edges(&mut mesh);
    if mesh.triangles.is_empty()
        || !mesh.is_valid_indexing()
        || mesh.positions.iter().flatten().any(|v| !v.is_finite())
    {
        return Err(failed("invalid_mesh"));
    }
    Ok(mesh)
}

/// `merge_below`: islands below this area (mm²) take their neighbour's colour, as the user
/// asked for; `0` keeps every painted area, never silently recolouring crumbs.
pub(crate) fn islands(mesh: &splitter_mesh::Mesh, merge_below: f64) -> cs::Islands {
    cs::find_islands(
        mesh,
        &if merge_below > 0.0 {
            cs::IslandConfig {
                min_island_area: merge_below,
                merge_crumbs: true,
                ..Default::default()
            }
        } else {
            cs::IslandConfig {
                merge_crumbs: false,
                ..Default::default()
            }
        },
    )
}

pub(crate) fn merge_below(value: f64) -> Result<f64, EngineError> {
    if !value.is_finite() || !(0.0..=10_000.0).contains(&value) {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_merge_area"));
    }
    Ok(value)
}
/// Colour and display name of every filament slot of the project, by 1-based number.
pub(crate) fn filament_looks(doc: &Document) -> BTreeMap<u32, (Option<String>, Option<String>)> {
    doc.filaments()
        .into_iter()
        .map(|f| {
            // Presets read "Bambu PLA Matte @BBL X1C": the part before the printer is the name.
            let name = f
                .settings_id
                .as_deref()
                .map(|s| s.split(" @").next().unwrap_or(s).trim())
                .filter(|s| !s.is_empty())
                .or(f
                    .material
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty()))
                .map(str::to_owned);
            let color = f
                .colour
                .filter(|c| c.starts_with('#') && matches!(c.len(), 7 | 9));
            (f.index, (color, name))
        })
        .collect()
}

pub(crate) fn failed(key: &str) -> EngineError {
    EngineError::new(ErrorKind::GeometryFailed).detail(key)
}

/// Checks a split and returns the parts that go out, or why the split cannot be used.
///
/// The parts must add up to the input exactly and every part with cut faces must be a
/// closed, outward-facing solid. Pieces that could not be split (open or self-touching
/// leftovers) go out as they were in the input, like the slicer would have printed them.
/// Parts without volume cannot be printed and are left out: closed shells of the input
/// that enclose nothing (inner walls, inside-out crumbs) and flat colour areas whose cut
/// face lies on the surface.
///
/// `keyed_play`: keys were made smaller than their sockets on purpose, so key and socket faces
/// do not cancel; the volume check still accounts for the gap.
fn accept(
    mesh: &splitter_mesh::Mesh,
    islands: &cs::Islands,
    mut split: cs::SplitResult,
    keyed_play: bool,
) -> Result<(cs::SplitResult, Vec<String>), EngineError> {
    let mut check = cs::check_partition(mesh, islands, &split);
    if keyed_play {
        check.unmatched_cut_triangles = 0;
    }
    if !check.is_exact() {
        let reason = if check.open_parts > 0 {
            "open_parts"
        } else if check.missing_outer + check.duplicate_outer + check.altered_outer > 0 {
            "surface_changed"
        } else if check.unmatched_cut_triangles > 0 {
            "unmatched_cuts"
        } else if check.negative_parts > 0 {
            "inverted_parts"
        } else {
            "volume_mismatch"
        };
        return Err(failed("invalid_color_partition").param("reason", reason));
    }
    let mut warnings = Vec::new();
    let mut keep = Vec::with_capacity(split.parts.len());
    for p in &split.parts {
        if p.unsplit {
            keep.push(true);
            continue;
        }
        if !p.watertight || p.inverted || !p.volume.is_finite() {
            return Err(failed("invalid_color_partition").param(
                "reason",
                if p.inverted {
                    "inverted_parts"
                } else {
                    "open_parts"
                },
            ));
        }
        let flat = p.volume <= 0.0;
        if flat {
            warnings.push(if p.cut_ids.is_empty() {
                "empty_shells_dropped"
            } else {
                "flat_parts_dropped"
            });
        }
        keep.push(!flat);
    }
    if keep.iter().all(|&k| k) {
        return Ok((split, warnings.into_iter().map(String::from).collect()));
    }
    let mut renumber = vec![usize::MAX; keep.len()];
    let mut next = 0;
    for (i, &k) in keep.iter().enumerate() {
        if k {
            renumber[i] = next;
            next += 1;
        }
    }
    let mut index = 0;
    split.parts.retain(|_| {
        index += 1;
        keep[index - 1]
    });
    for p in &mut split.parts {
        p.neighbors.retain(|&n| keep[n]);
        for n in &mut p.neighbors {
            *n = renumber[*n];
        }
    }
    split.cuts.retain_mut(|c| {
        c.parts_b.retain(|&b| keep[b]);
        for b in &mut c.parts_b {
            *b = renumber[*b];
        }
        if !keep[c.part_a] || c.parts_b.is_empty() {
            return false;
        }
        c.part_a = renumber[c.part_a];
        true
    });
    warnings.sort_unstable();
    warnings.dedup();
    Ok((split, warnings.into_iter().map(String::from).collect()))
}
fn split_config() -> cs::SplitConfig {
    cs::SplitConfig {
        inlay_depth: 0.8,
        ..Default::default()
    }
}
fn warnings(result: &cs::SplitResult) -> Vec<String> {
    let mut out = Vec::new();
    if result.parts.iter().any(|p| p.mixed) {
        out.push("mixed_parts".into());
    }
    if !result.report.merged_islands.is_empty() {
        out.push("merged_inverted_islands".into());
    }
    if result.report.inlay_refused > 0 {
        out.push("inlay_refused".into());
    }
    if result.report.unverified_cuts > 0 {
        out.push("unverified_cuts".into());
    }
    if result.report.nonplanar_cuts > 0 {
        out.push("nonplanar_cuts".into());
    }
    if result.report.folded_fans > 0 {
        out.push("folded_fans".into());
    }
    for w in &result.report.warnings {
        out.push(
            match w {
                cs::SplitWarning::UnsplitComponent { .. } => "unsplit_component",
                cs::SplitWarning::NestedLoopsCappedSeparately { .. } => {
                    "nested_loops_capped_separately"
                }
                cs::SplitWarning::LooseCavity { .. } => "loose_cavity",
                cs::SplitWarning::FlatParts { .. } => "flat_parts",
                cs::SplitWarning::InvertedParts { .. } => "inverted_parts",
            }
            .into(),
        );
    }
    out
}
fn estimate(p: &cs::PrintEstimate) -> PrintEstimateInfo {
    PrintEstimateInfo {
        changes: p.filament_changes,
        time_seconds: p.print_time,
        filament_grams: p.total_filament(),
        waste_grams: p.waste_filament,
        cost: p.cost,
    }
}

pub(crate) fn analyze(
    args: AnalyzeColorsArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    let merge = merge_below(args.merge_below_mm2)?;
    let (doc, objects) = read(&args.input, max, cancel, progress)?;
    let looks = filament_looks(&doc);
    let mut result = Vec::new();
    progress.set_stage("analyze_colors");
    for (index, object) in objects.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        let mesh = mesh_cancellable(&doc, object, cancel)?;
        let islands = islands(&mesh, merge);
        let suitability = cs::assess(&mesh, &islands, &Default::default());
        let split = cs::split_by_color(&mesh, &islands, &split_config())
            .map_err(|_| failed("color_split_failed"))?;
        let mut warnings = warnings(&split);
        let accepted = accept(&mesh, &islands, split, false);
        if let Ok((_, dropped)) = &accepted {
            warnings.extend(dropped.iter().cloned());
        }
        let savings = if let Some((split, _)) = accepted
            .as_ref()
            .ok()
            .filter(|(s, _)| !s.parts.iter().any(|p| p.mixed || p.unsplit))
        {
            let s = cs::estimate_savings(&mesh, &islands.colors, &split.parts, &Default::default());
            if s.layers == 0 {
                None
            } else {
            Some(ColorSavings {
                before: estimate(&s.before),
                after: estimate(&s.after),
                plates: s.plates,
                saved_time_seconds: s.saved_time,
                saved_filament_grams: s.saved_filament,
                saved_cost: s.saved_cost,
            })
            }
        } else {
            None
        };
        if savings.is_none() { warnings.push("savings_unavailable".into()); }
        result.push(ColorObjectAnalysis {
            object_id: object.object_id,
            island_count: islands.islands.len(),
            filaments: {
                let mut totals = std::collections::BTreeMap::<u32, (usize, f64)>::new();
                for i in &islands.islands {
                    let t = totals.entry(i.color).or_default();
                    t.0 += 1;
                    t.1 += i.area;
                }
                totals
                    .into_iter()
                    .map(|(filament, (islands, area_mm2))| {
                        let (color, name) = looks.get(&filament).cloned().unwrap_or_default();
                        ColorFilamentInfo {
                            filament,
                            islands,
                            area_mm2,
                            color,
                            name,
                        }
                    })
                    .collect()
            },
            islands: islands
                .islands
                .iter()
                .map(|i| ColorIslandInfo {
                    island_id: i.id,
                    filament: i.color,
                    triangles: i.triangles,
                    area_mm2: i.area,
                    z_range_mm: i.z_range,
                })
                .collect(),
            rating: match suitability.rating {
                cs::Rating::Green => "green",
                cs::Rating::Yellow => "yellow",
                cs::Rating::Red => "red",
            }
            .into(),
            reasons: suitability
                .reasons
                .iter()
                .map(|r| {
                    match r {
                        cs::Reason::SingleColor => "single_color",
                        cs::Reason::NotClosed { .. } => "not_closed",
                        cs::Reason::ManyIslands { .. } => "many_islands",
                        cs::Reason::SmallIslands { .. } => "small_islands",
                        cs::Reason::DetailArea { .. } => "detail_area",
                        cs::Reason::LongBorders { .. } => "long_borders",
                        cs::Reason::JaggedBorders { .. } => "jagged_borders",
                        cs::Reason::CrumbsMerged { .. } => "crumbs_merged",
                    }
                    .into()
                })
                .collect(),
            savings,
            warnings,
        });
        progress.report(index as u64 + 1, Some(objects.len() as u64));
    }
    jobs::check_cancel(cancel)?;
    // Textured models can have hundreds of thousands of islands: keep the largest ones until the
    // answer fits one line (the per-filament totals stay complete).
    let mut keep = usize::MAX;
    loop {
        match response(&AnalyzeColorsResult {
            objects: result.clone(),
        }) {
            Err(_) if keep > 1 => {
                keep = result
                    .iter()
                    .map(|o| o.islands.len())
                    .max()
                    .unwrap_or(0)
                    .min(keep)
                    / 2;
                for object in &mut result {
                    object
                        .islands
                        .sort_by(|a, b| b.area_mm2.total_cmp(&a.area_mm2));
                    object.islands.truncate(keep);
                }
            }
            other => return other,
        }
    }
}

fn part_id_of(run_id: &str, object_id: u32) -> impl Fn(usize) -> String + '_ {
    move |i| format!("{run_id}/{object_id}/p{i}")
}

/// Smallest cut face offered for connectors (mm²): below it no peg fits anyway.
const MIN_CAP_AREA_MM2: f64 = 25.0;

/// Flat cut faces between exactly two parts, measured on both parts like the caps of a plane
/// cut, so `add_connectors` can find them again in the part files. Keyed or sunk faces are not
/// flat and are left out; `first_plane` numbers the cuts after those of earlier objects.
fn connector_caps(
    split: &cs::SplitResult,
    first_plane: usize,
    part_id: &impl Fn(usize) -> String,
) -> BTreeMap<usize, Vec<CapInfo>> {
    let mut caps: BTreeMap<usize, Vec<CapInfo>> = BTreeMap::new();
    let measure = |part: &cs::ColorPart, cut: u32| -> Option<(f64, [f64; 3], [f64; 3])> {
        let (mut area, mut centre, mut normal) = (0.0, [0.0; 3], [0.0; 3]);
        let m = &part.mesh;
        for (k, &c) in part.cut_ids.iter().enumerate() {
            if c != cut {
                continue;
            }
            let t = part.outer_triangles + k;
            let a = m.triangle_area(t);
            let corners = m.corners(t);
            let n = m.triangle_normal(t);
            for j in 0..3 {
                centre[j] += a * (corners[0][j] + corners[1][j] + corners[2][j]) / 3.0;
                normal[j] += a * n[j];
            }
            area += a;
        }
        let len = normal.iter().map(|v| v * v).sum::<f64>().sqrt();
        (area >= MIN_CAP_AREA_MM2 && len > 0.0)
            .then(|| (area, centre.map(|v| v / area), normal.map(|v| v / len)))
    };
    for (index, cut) in split.cuts.iter().enumerate() {
        let [b] = cut.parts_b[..] else {
            continue;
        };
        let (pa, pb) = (&split.parts[cut.part_a], &split.parts[b]);
        if cut.kind != cs::CapKind::Planar || cut.folded || pa.unsplit || pb.unsplit {
            continue;
        }
        let (Some(a), Some(bm)) = (measure(pa, cut.id), measure(pb, cut.id)) else {
            continue;
        };
        let plane = first_plane + index;
        let cap_id = |side: &str| format!("{}/c{}{side}", part_id(cut.part_a), cut.id);
        let (id_a, id_b) = (cap_id("a"), cap_id("b"));
        caps.entry(cut.part_a).or_default().push(CapInfo {
            cap_id: id_a.clone(),
            plane,
            area_mm2: a.0,
            centroid: a.1,
            normal: a.2,
            pair: Some(CapPair {
                part_id: part_id(b),
                cap_id: id_b.clone(),
            }),
        });
        caps.entry(b).or_default().push(CapInfo {
            cap_id: id_b,
            plane,
            area_mm2: bm.0,
            centroid: bm.1,
            normal: bm.2,
            pair: Some(CapPair {
                part_id: part_id(cut.part_a),
                cap_id: id_a,
            }),
        });
    }
    caps
}

pub(crate) fn response(value: &impl serde::Serialize) -> Result<Value, EngineError> {
    let value = serde_json::to_value(value).map_err(|_| failed("result_serialization"))?;
    // Leave space for the line protocol envelope.
    if serde_json::to_vec(&value)
        .map_err(|_| failed("result_serialization"))?
        .len()
        > MAX_LINE_BYTES - 128
    {
        return Err(failed("result_too_large"));
    }
    Ok(value)
}

pub(crate) fn split(
    args: ColorSplitArgs,
    max: u64,
    cancel: &AtomicBool,
    progress: &mut ProgressSink<'_>,
) -> Result<Value, EngineError> {
    for (value, detail) in [
        (args.lateral_clearance_mm, "invalid_lateral_clearance"),
        (args.depth_clearance_mm, "invalid_depth_clearance"),
    ] {
        if !value.is_finite() || !(0.0..=1.0).contains(&value) {
            return Err(EngineError::new(ErrorKind::BadRequest).detail(detail));
        }
    }
    if args.method == "layer" {
        if args.rib_count > 64 {
            return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_rib_count"));
        }
        for (value, min, max, detail) in [
            (args.lip_mm, 0.1, 10.0, "invalid_lip"),
            (args.rib_spacing_mm, 1.0, 100.0, "invalid_rib_spacing_mm"),
            (args.rib_width_mm, 0.2, 10.0, "invalid_rib_width_mm"),
            (args.rib_thickness_mm, 0.2, 10.0, "invalid_rib_thickness_mm"),
            (args.rib_reach_mm, 0.1, 50.0, "invalid_rib_reach_mm"),
            (args.rib_clearance_mm, 0.0, 1.0, "invalid_rib_clearance_mm"),
            (args.rebate_width_mm, 0.1, 20.0, "invalid_rebate_width"),
            (
                args.rebate_clearance_mm,
                0.1,
                1.0,
                "invalid_rebate_clearance",
            ),
            (args.peg_diameter_mm, 0.5, 20.0, "invalid_peg_diameter"),
            (args.peg_length_mm, 0.2, 20.0, "invalid_peg_length"),
            (args.peg_clearance_mm, 0.0, 1.0, "invalid_peg_clearance"),
            (args.peg_spacing_mm, 1.0, 100.0, "invalid_peg_spacing"),
        ] {
            if !value.is_finite() || !(min..=max).contains(&value) {
                return Err(EngineError::new(ErrorKind::BadRequest).detail(detail));
            }
        }
    }
    let (depth, play) = (args.key_depth_mm, args.key_clearance_mm);
    // The same rule the AI plan check applies (splitter_protocol::check_key).
    match check_key(depth, play) {
        Ok(()) => {}
        Err(KeyIssue::Depth) => {
            return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_key_depth"))
        }
        Err(KeyIssue::Clearance) => {
            return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_key_clearance"))
        }
    }
    let method = match args.method.as_str() {
        "patch" => cs::CutMethod::Patch,
        "interlock" => cs::CutMethod::Interlock(cs::InterlockConfig {
            key_height: depth,
            clearance: play,
            ..Default::default()
        }),
        "layer" => return crate::ops_colorlayer::split(args, max, cancel, progress),
        _ => return Err(project::unsupported("color_split_method")),
    };
    let keyed_play = matches!(&method, cs::CutMethod::Interlock(k) if k.clearance > 0.0);
    if !args.inlay_depth_mm.is_finite() || args.inlay_depth_mm < 0.0 {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("invalid_inlay_depth"));
    }
    let merge = merge_below(args.merge_below_mm2)?;
    let dir = jobs::check_output_dir(&args.output_dir)?;
    let (doc, objects) = read(&args.input, max, cancel, progress)?;
    let refs = match &args.selection {
        ColorSelection::Island { island } => vec![island.clone()],
        ColorSelection::Islands { islands } => islands.clone(),
        _ => Vec::new(),
    };
    if matches!(&args.selection, ColorSelection::Islands { islands } if islands.is_empty())
        || refs
            .iter()
            .any(|r| !objects.iter().any(|o| o.object_id == r.object_id))
    {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("unknown_island"));
    }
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
    let mut output_parts = Vec::new();
    let looks = filament_looks(&doc);
    let mut unsplit = false;
    let mut matched = matches!(args.selection, ColorSelection::All);
    progress.set_stage("color_split");
    for (index, object) in objects.iter().enumerate() {
        jobs::check_cancel(cancel)?;
        let mesh = mesh_cancellable(&doc, object, cancel)?;
        let islands = islands(&mesh, merge);
        let selected = match &args.selection {
            ColorSelection::All => None,
            ColorSelection::Color { filament } => Some(islands.islands_of_color(*filament)),
            _ => Some(
                refs.iter()
                    .filter(|r| r.object_id == object.object_id)
                    .map(|r| r.island_id)
                    .collect(),
            ),
        };
        if let Some(ids) = &selected {
            if ids
                .iter()
                .any(|id| !islands.islands.iter().any(|i| i.id == *id))
            {
                return Err(EngineError::new(ErrorKind::BadRequest).detail("unknown_island"));
            }
            matched |= !ids.is_empty();
        }
        let config = cs::SplitConfig {
            grouping: selected.map_or(cs::Grouping::ByColor, cs::Grouping::Selected),
            method: method.clone(),
            inlay_depth: args.inlay_depth_mm,
            merge_inverted: args.merge_inverted,
            ..Default::default()
        };
        let split = cs::split_by_color(&mesh, &islands, &config)
            .map_err(|_| failed("color_split_failed"))?;
        jobs::check_cancel(cancel)?;
        let (split, dropped) = accept(&mesh, &islands, split, keyed_play)?;
        unsplit |= split.parts.iter().any(|p| p.unsplit && p.mixed);
        let caps = connector_caps(
            &split,
            result.cuts.len(),
            &part_id_of(&run_id, object.object_id),
        );
        result.warnings.extend(warnings(&split));
        result.warnings.extend(dropped);
        let part_id = part_id_of(&run_id, object.object_id);
        let cut_id = |i| format!("{run_id}/{}/c{i}", object.object_id);
        for c in &split.cuts {
            result.cuts.push(ColorCutInfo {
                cut_id: cut_id(c.id),
                part_a: part_id(c.part_a),
                parts_b: c.parts_b.iter().map(|&i| part_id(i)).collect(),
                kind: match c.kind {
                    cs::CapKind::Planar => "planar",
                    cs::CapKind::Fan => "fan",
                    cs::CapKind::Inlay => "inlay",
                    cs::CapKind::Interlock => "interlock",
                }
                .into(),
                planarity: c.planarity,
                folded: c.folded,
            });
        }
        for (i, p) in split.parts.into_iter().enumerate() {
            let mut out = project::split_part(&doc, object, &project::from_shared(p.mesh.clone()))?;
            out.filament = Some(p.color);
            output_parts.push(out);
            result.parts.push(ColorPartInfo {
                file: format!("part-{:02}.3mf", result.parts.len() + 1),
                part_id: part_id(i),
                object_id: object.object_id,
                filament: p.color,
                mixed: p.mixed,
                island_ids: p.island_ids,
                cut_ids: p
                    .cut_ids
                    .into_iter()
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .map(cut_id)
                    .collect(),
                triangles: p.mesh.triangles.len(),
                volume_mm3: p.volume,
                outer_area_mm2: p.outer_area,
                watertight: p.watertight,
                color: looks.get(&p.color).and_then(|l| l.0.clone()),
                name: looks.get(&p.color).and_then(|l| l.1.clone()),
                caps: caps.get(&i).cloned().unwrap_or_default(),
                role: None,
                solids: None,
                min_thickness_mm: None,
                thin_area_mm2: None,
                model_thin_area_mm2: None,
                object_name: None,
            });
        }
        if result.parts.len() > MAX_PARTS {
            return Err(EngineError::new(ErrorKind::TooManyParts).param("max", MAX_PARTS));
        }
        progress.report(index as u64 + 1, Some(objects.len() as u64));
    }
    if !matched {
        return Err(EngineError::new(ErrorKind::BadRequest).detail("unknown_color"));
    }
    if result.parts.len() < 2 {
        // Painted, but the colours sit on a piece that could not be cut: an open mesh.
        if unsplit {
            return Err(failed("color_mesh_open"));
        }
        return Err(EngineError::new(ErrorKind::NothingToCut));
    }
    result.warnings.sort();
    result.warnings.dedup();
    let answer = response(&result)?;
    jobs::check_cancel(cancel)?;
    let (doc, report) = splitter_3mf::split::apply_split(
        doc,
        &output_parts,
        &splitter_3mf::SplitOptions {
            run_id: Some(run_id),
            drop_to_bed: Some(false),
            // Each file holds parts only; the cover of the whole model would show on every one.
            keep_cover: false,
            ..Default::default()
        },
    )
    .map_err(|_| failed("project_split_failed"))?;
    let generated = report.parts.iter().map(|p| p.object_id).collect();
    progress.set_stage("write");
    let mut created = Vec::new();
    let outcome = (|| {
        for (index, part) in result.parts.iter().enumerate() {
            jobs::check_cancel(cancel)?;
            let keep = report
                .parts
                .iter()
                .filter(|p| p.part == index)
                .map(|p| p.object_id)
                .collect();
            let bytes = project::select(&doc, &keep, &generated)?;
            write_new(&dir.join(&part.file), &bytes, cancel, &mut created)?;
            progress.report(index as u64 + 1, Some(result.parts.len() as u64));
        }
        jobs::check_cancel(cancel)?;
        Ok(answer)
    })();
    cleanup(outcome, created)
}

pub(crate) fn write_new(
    path: &Path,
    bytes: &[u8],
    cancel: &AtomicBool,
    created: &mut Vec<PathBuf>,
) -> Result<(), EngineError> {
    jobs::check_cancel(cancel)?;
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|e| jobs::io_error(&e))?;
    created.push(path.to_owned());
    for chunk in bytes.chunks(256 * 1024) {
        jobs::check_cancel(cancel)?;
        file.write_all(chunk).map_err(|e| jobs::io_error(&e))?;
    }
    file.flush().map_err(|e| jobs::io_error(&e))?;
    jobs::check_cancel(cancel)
}
pub(crate) fn cleanup(
    result: Result<Value, EngineError>,
    created: Vec<PathBuf>,
) -> Result<Value, EngineError> {
    if result.is_err() {
        let mut leftovers = Vec::new();
        for p in created {
            if let Err(e) = std::fs::remove_file(&p) {
                if e.kind() != std::io::ErrorKind::NotFound {
                    leftovers.push(
                        p.file_name()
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

#[test]
fn drops_a_doubled_triangle_far_from_origin_but_keeps_a_thin_plate() {
    // Different starting corners leave a positive rounding residue in world coordinates.
    let mut face = splitter_mesh::Mesh::new(
        vec![
            [100.1, 100.2, 100.3],
            [100.2, 100.2, 100.3],
            [100.1, 100.3, 100.3],
        ],
        vec![[0, 2, 1], [1, 2, 0]],
    );
    face.tri_attr = vec![1; 2];
    let mut plate = splitter_testkit::models::cuboid([10.0, 10.0, 0.05]);
    plate.tri_attr = vec![2; plate.triangles.len()];
    let mesh = splitter_mesh::merge(&[face, plate]);
    let islands = islands(&mesh, 0.0);
    let split = cs::split_by_color(&mesh, &islands, &split_config()).unwrap();
    let (accepted, _) = accept(&mesh, &islands, split, false).unwrap();
    assert_eq!(accepted.parts.len(), 1);
    assert_eq!(accepted.parts[0].mesh.triangles.len(), 12);
    assert!((accepted.parts[0].volume - 5.0).abs() < 1e-10);
}
