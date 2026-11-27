//! Colour split of real slicer projects, one line per painted object.
//!
//! `cargo run --release --example colorsplit_report -p splitter-colorsplit -- a.3mf b.3mf ...`

#[path = "../tests/common/real.rs"]
mod real;

use std::time::Instant;

use splitter_colorsplit::{
    assess, check_partition, estimate_savings, find_islands, split_by_color, IslandConfig,
    SavingsParams, SplitConfig, SuitabilityConfig,
};

fn main() {
    let cfg = SplitConfig {
        inlay_depth: 1.0,
        ..Default::default()
    };
    for path in std::env::args().skip(1) {
        let file = std::path::Path::new(&path)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        for obj in real::painted_objects(std::path::Path::new(&path)) {
            let t = Instant::now();
            let islands = find_islands(&obj.mesh, &IslandConfig::default());
            let suit = assess(&obj.mesh, &islands, &SuitabilityConfig::default());
            let result = match split_by_color(&obj.mesh, &islands, &cfg) {
                Ok(r) => r,
                Err(e) => {
                    println!("{file} {}: SPLIT ERROR {e}", obj.name);
                    continue;
                }
            };
            let secs = t.elapsed().as_secs_f64();
            let check = check_partition(&obj.mesh, &islands, &result);
            let s = estimate_savings(
                &obj.mesh,
                &islands.colors,
                &result.parts,
                &SavingsParams::default(),
            );
            let unsplit = result.parts.iter().filter(|p| p.unsplit).count();
            let r = &result.report;
            // Optional geometric spot check (slow): SPLITTER_WINDING=<max triangles>.
            if let Some(max) = std::env::var("SPLITTER_WINDING")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
            {
                if obj.mesh.triangles.len() <= max && unsplit == 0 {
                    let w = splitter_colorsplit::sample_winding(&obj.mesh, &result, 100, 5);
                    println!(
                        "    winding {} | inside_ok {} outside_ok {} skipped {} bad {}",
                        obj.name, w.inside_ok, w.outside_ok, w.skipped, w.bad
                    );
                }
            }
            println!(
                "{file} {} | {} tris | {:?} {:?} | colours {} islands {} (raw {}, crumbs merged {}) | parts {} unsplit {} | cuts planar {} fan {} inlay {} nonplanar {} folded {} | exact {} open {} inverted {} merged {} rounds {} | changes {} saved {:.0} min {:.1} g | {:.2} s",
                obj.name,
                obj.mesh.triangles.len(),
                suit.rating,
                suit.reasons.iter().map(|x| format!("{x:?}").split([' ', '{']).next().unwrap_or("").to_string()).collect::<Vec<_>>(),
                suit.metrics.colors,
                islands.islands.len(),
                islands.raw_island_count,
                islands.merged_crumbs,
                result.parts.len(),
                unsplit,
                r.planar_cuts,
                r.fan_cuts,
                r.inlay_cuts,
                r.nonplanar_cuts,
                r.folded_fans,
                check.is_exact(),
                check.open_parts,
                result.parts.iter().filter(|p| p.inverted).count(),
                r.merged_islands.len(),
                r.merge_rounds,
                s.before.filament_changes,
                s.saved_time / 60.0,
                s.saved_filament,
                secs
            );
            if !check.is_exact() {
                println!("    check {check:?}");
                for (i, p) in result.parts.iter().enumerate() {
                    if p.volume < 0.0 {
                        let kinds: Vec<_> = result
                            .cuts
                            .iter()
                            .filter(|c| p.cut_ids.contains(&c.id))
                            .map(|c| (c.kind, (c.planarity * 100.0).round() / 100.0, c.part_a == i))
                            .collect();
                        println!(
                            "    negative part {i}: volume {:.3} outer {:.1} mm² cut {:.1} mm² loops {} mixed {} cuts {kinds:?}",
                            p.volume, p.outer_area, p.cut_area, p.boundary_loops.len(), p.mixed
                        );
                    }
                }
            }
        }
    }
}
