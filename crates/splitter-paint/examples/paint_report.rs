//! Prints one line per 3MF file and paint attribute: what the paint holds and
//! whether decoding, subdividing and writing back hold up.
//!
//! `cargo run --release --example paint_report -- file.3mf [more.3mf ...]`
//!
//! The exit code is 1 when a paint value could not be decoded or did not
//! come back byte for byte.

use splitter_paint::report::{analyze_model, ModelReport};
use std::io::Read;

/// Triangle attributes that use the paint coding.
const ATTRIBUTES: [&str; 7] = [
    "paint_color",
    "paint_supports",
    "paint_seam",
    "paint_fuzzy_skin",
    "slic3rpe:mmu_segmentation",
    "slic3rpe:custom_supports",
    "slic3rpe:custom_seam",
];

fn add(total: &mut ModelReport, part: ModelReport, first: bool) {
    total.meshes += part.meshes;
    total.painted_meshes += part.painted_meshes;
    total.triangles += part.triangles;
    total.painted += part.painted;
    total.split += part.split;
    total.max_digits = total.max_digits.max(part.max_digits);
    total.max_depth = total.max_depth.max(part.max_depth);
    total.undecodable += part.undecodable;
    total.errors.extend(part.errors);
    total.errors.truncate(5);
    total.identical += part.identical;
    total.case_only += part.case_only;
    total.document_identical = (first || total.document_identical) && part.document_identical;
    for (sum, n) in total.splits_by_sides.iter_mut().zip(part.splits_by_sides) {
        *sum += n;
    }
    for (sum, n) in total.special_sides.iter_mut().zip(part.special_sides) {
        *sum += n;
    }
    total.duplicate_vertices += part.duplicate_vertices;
    total.leaves += part.leaves;
    total.flat_triangles += part.flat_triangles;
    total.t_junction_leaves += part.t_junction_leaves;
    total.open_edges_before += part.open_edges_before;
    total.open_edges_after += part.open_edges_after;
    total.non_manifold_before += part.non_manifold_before;
    total.non_manifold_after += part.non_manifold_after;
    total.meshes_opened += part.meshes_opened;
    total.area_error = total.area_error.max(part.area_error);
    total.state_area_error = total.state_area_error.max(part.state_area_error);
    for (state, area) in part.area_by_state {
        *total.area_by_state.entry(state).or_default() += area;
    }
    for (state, n) in part.islands_by_state {
        *total.islands_by_state.entry(state).or_default() += n;
    }
    total.tiny_islands += part.tiny_islands;
    total.border_edges += part.border_edges;
}

fn main() {
    let mut failed = false;
    for path in std::env::args().skip(1) {
        let name = std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut archive = match std::fs::File::open(&path)
            .map_err(|e| e.to_string())
            .and_then(|f| zip::ZipArchive::new(f).map_err(|e| e.to_string()))
        {
            Ok(archive) => archive,
            Err(error) => {
                println!("file={name}\terror={error}");
                failed = true;
                continue;
            }
        };
        let entries: Vec<String> = archive
            .file_names()
            .filter_map(Result::ok)
            .map(|n| n.into_owned())
            .filter(|n| n.to_ascii_lowercase().ends_with(".model"))
            .collect();
        let mut totals: Vec<(&str, ModelReport, usize)> = ATTRIBUTES
            .iter()
            .map(|a| (*a, ModelReport::default(), 0))
            .collect();
        for entry in &entries {
            let mut xml = String::new();
            if let Err(error) = archive
                .by_name(entry)
                .map_err(|e| e.to_string())
                .and_then(|mut f| f.read_to_string(&mut xml).map_err(|e| e.to_string()))
            {
                println!("file={name}\tentry={entry}\terror={error}");
                failed = true;
                continue;
            }
            for (attribute, total, parts) in &mut totals {
                if xml.contains(&format!(" {attribute}=")) {
                    add(total, analyze_model(&xml, attribute), *parts == 0);
                    *parts += 1;
                }
            }
        }
        for (attribute, r, parts) in &totals {
            if *parts == 0 {
                continue;
            }
            let ok = r.undecodable == 0 && r.identical == r.painted && r.document_identical;
            failed |= !ok;
            let states: Vec<String> = r
                .area_by_state
                .iter()
                .map(|(s, a)| format!("{s}:{a:.1}"))
                .collect();
            let islands: Vec<String> = r
                .islands_by_state
                .iter()
                .map(|(s, n)| format!("{s}:{n}"))
                .collect();
            println!(
                "file={name}\tattr={attribute}\tok={ok}\tentries={parts}\tmeshes={}\tpainted_meshes={}\ttriangles={}\tpainted={}\tsplit={}\tmax_digits={}\tmax_depth={}\tundecodable={}\tidentical={}\tcase_only={}\tdoc_identical={}\tsplits123={}/{}/{}\tspecial012={}/{}/{}\tdup_vertices={}\tleaves={}\tflat={}\ttjunction_leaves={}\topen={}>{}\tnonmanifold={}>{}\tmeshes_opened={}\tarea_err={:.2e}\tstate_area_err={:.2e}\tarea_mm2={}\tislands={}\ttiny_islands={}\tborder_edges={}\terrors={:?}",
                r.meshes, r.painted_meshes, r.triangles, r.painted, r.split, r.max_digits, r.max_depth, r.undecodable, r.identical, r.case_only,
                r.document_identical, r.splits_by_sides[1], r.splits_by_sides[2], r.splits_by_sides[3], r.special_sides[0], r.special_sides[1],
                r.special_sides[2], r.duplicate_vertices, r.leaves, r.flat_triangles, r.t_junction_leaves, r.open_edges_before, r.open_edges_after,
                r.non_manifold_before, r.non_manifold_after, r.meshes_opened, r.area_error, r.state_area_error, states.join(","), islands.join(","),
                r.tiny_islands, r.border_edges, r.errors,
            );
        }
        if totals.iter().all(|(_, _, parts)| *parts == 0) {
            println!("file={name}\tattr=-\tok=true\tentries=0");
        }
    }
    if failed {
        std::process::exit(1);
    }
}
