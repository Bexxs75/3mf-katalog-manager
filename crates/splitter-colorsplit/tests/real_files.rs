//! Colour split of real slicer projects. The projects are not part of the repository: set
//! `SPLITTER_COLORSPLIT_SAMPLES` to a folder with painted `.3mf` files to run it.

mod common;

use splitter_colorsplit::{
    assess, check_partition, estimate_savings, find_islands, split_by_color, IslandConfig,
    SavingsParams, SplitConfig, SuitabilityConfig, MERGE_ROUNDS,
};

#[test]
fn sample_projects_split_exactly() {
    let Some(folder) = std::env::var_os("SPLITTER_COLORSPLIT_SAMPLES") else {
        println!("SPLITTER_COLORSPLIT_SAMPLES is not set, real projects were NOT checked");
        return;
    };
    let mut paths: Vec<_> = std::fs::read_dir(&folder)
        .expect("sample folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("3mf")))
        .collect();
    paths.sort();
    assert!(!paths.is_empty(), "no .3mf in the sample folder");
    let cfg = SplitConfig {
        inlay_depth: 1.0,
        ..Default::default()
    };
    let (mut objects, mut parts, mut triangles, mut merged, mut gave_up) = (0, 0, 0, 0, 0);
    for path in &paths {
        for obj in common::real::painted_objects(path) {
            let place = format!("{} {}", path.display(), obj.name);
            let islands = find_islands(&obj.mesh, &IslandConfig::default());
            let _ = assess(&obj.mesh, &islands, &SuitabilityConfig::default());
            let r = split_by_color(&obj.mesh, &islands, &cfg)
                .unwrap_or_else(|e| panic!("{place}: {e}"));
            let c = check_partition(&obj.mesh, &islands, &r);
            assert_eq!(
                (
                    c.open_parts,
                    c.missing_outer,
                    c.duplicate_outer,
                    c.altered_outer,
                    c.unmatched_cut_triangles
                ),
                (0, 0, 0, 0, 0),
                "{place}: {c:?}"
            );
            assert!(
                c.volume_error < 1e-9 && c.area_error < 1e-9,
                "{place}: {c:?}"
            );
            if r.report.merge_rounds < MERGE_ROUNDS {
                assert_eq!(c.negative_parts, 0, "{place}: {c:?}");
            } else {
                gave_up += 1;
            }
            let s = estimate_savings(
                &obj.mesh,
                &islands.colors,
                &r.parts,
                &SavingsParams::default(),
            );
            assert!(s.before.print_time.is_finite() && s.after.print_time.is_finite());
            objects += 1;
            parts += r.parts.len();
            triangles += obj.mesh.triangles.len();
            merged += r.report.merged_islands.len();
        }
    }
    println!(
        "{} projects, {objects} painted objects, {triangles} triangles -> {parts} parts; {merged} islands kept with a neighbour, {gave_up} objects with inverted parts left",
        paths.len()
    );
}
