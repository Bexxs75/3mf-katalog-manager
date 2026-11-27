//! Property tests: whatever the paint, the parts put together are the input again.

mod common;

use common::keep_all;
use proptest::prelude::*;
use splitter_colorsplit::{
    check_partition, find_islands, sample_winding, split_by_color, CutMethod, Grouping,
    InterlockConfig, IslandConfig, SplitConfig,
};
use splitter_mesh::Mesh;
use splitter_testkit::models;
use splitter_testkit::strategies::arb_painted_mesh;

fn configs() -> impl Strategy<Value = SplitConfig> {
    (
        prop_oneof![Just(Grouping::ByColor), Just(Grouping::ByIsland)],
        any::<bool>(),
        prop_oneof![Just(0.0), Just(0.5)],
    )
        .prop_map(|(grouping, interlock, inlay_depth)| SplitConfig {
            grouping,
            method: if interlock {
                CutMethod::Interlock(InterlockConfig {
                    min_key_radius: 0.3,
                    key_height: 0.5,
                    ..Default::default()
                })
            } else {
                CutMethod::Patch
            },
            inlay_depth,
            ..Default::default()
        })
}

fn assert_partition(mesh: &Mesh, cfg: &SplitConfig, crumbs: bool) {
    let icfg = if crumbs {
        IslandConfig::default()
    } else {
        keep_all()
    };
    let islands = find_islands(mesh, &icfg);
    let r = split_by_color(mesh, &islands, cfg).expect("split never fails on closed input");
    let c = check_partition(mesh, &islands, &r);
    assert_eq!(
        (
            c.open_parts,
            c.missing_outer,
            c.duplicate_outer,
            c.altered_outer,
            c.unmatched_cut_triangles
        ),
        (0, 0, 0, 0, 0),
        "{c:?}\n{:?}",
        r.report
    );
    assert!(c.volume_error < 1e-9 && c.area_error < 1e-9, "{c:?}");
    // Inverted parts are only left when merging gave up.
    if r.report.merge_rounds < splitter_colorsplit::MERGE_ROUNDS {
        assert!(r.parts.iter().all(|p| !p.inverted), "{:?}", r.report);
    }
    let outer: usize = r.parts.iter().map(|p| p.outer_triangles).sum();
    assert_eq!(outer, mesh.triangles.len());
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 96, ..ProptestConfig::default() })]

    /// Random colour per triangle: the hardest case (T-shaped borders everywhere, loops
    /// that touch themselves, crumbs).
    #[test]
    fn random_paint_partitions_exactly(mesh in arb_painted_mesh(3), cfg in configs(), crumbs in any::<bool>()) {
        assert_partition(&mesh, &cfg, crumbs);
    }

    /// A random plane through a sphere: two convex halves, the cut face stays inside.
    #[test]
    fn plane_cut_of_a_sphere_is_solid(
        n in (-1.0..1.0f64, -1.0..1.0f64, -1.0..1.0f64),
        d in -6.0..6.0f64,
        sub in 2u32..=3,
    ) {
        let len = (n.0 * n.0 + n.1 * n.1 + n.2 * n.2).sqrt();
        prop_assume!(len > 0.1);
        let mesh = common::paint(models::icosphere(10.0, sub), |c| {
            1 + u32::from((c[0] * n.0 + c[1] * n.1 + c[2] * n.2) / len > d)
        });
        assert_partition(&mesh, &SplitConfig::default(), false);
        let islands = find_islands(&mesh, &keep_all());
        let r = split_by_color(&mesh, &islands, &SplitConfig::default()).unwrap();
        let w = sample_winding(&mesh, &r, 150, 11);
        prop_assert_eq!(w.bad, 0, "{:?}", w);
    }
}
