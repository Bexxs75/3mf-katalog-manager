//! Checks against the shared reference models of `splitter-testkit`.
use proptest::prelude::*;
use splitter_layout::transform::apply;
use splitter_layout::verify::verify_packing;
use splitter_layout::*;
use splitter_testkit::check::assert_watertight;
use splitter_testkit::models;
use splitter_testkit::strategies::{arb_ref_model, arb_rigid_transform};

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

    /// Rigid transforms and lay-flat keep reference models watertight and their volume.
    #[test]
    fn rigid_and_lay_flat_keep_volume(model in arb_ref_model(), m in arb_rigid_transform()) {
        let v0 = model.mesh.signed_volume();
        let moved = apply(&model.mesh, &Mat4::from(m));
        assert_watertight(&moved);
        prop_assert!((moved.signed_volume() - v0).abs() <= 1e-6 * v0.abs().max(1.0));
        if let Ok((_, flat)) = best_rest(&moved, &RestOptions::default()) {
            assert_watertight(&flat.mesh);
            prop_assert!((flat.mesh.signed_volume() - v0).abs() <= 1e-6 * v0.abs().max(1.0));
            prop_assert!(flat.mesh.bounding_box().unwrap().0[2].abs() < 1e-9);
        }
    }
}

#[test]
fn pack_reference_models() {
    let meshes = [
        models::icosphere(12.0, 2),
        models::torus(15.0, 4.0, 24, 12),
        models::t_shape(),
        models::l_shape(),
        models::hollow_cube(20.0, 2.0),
        models::cylinder(8.0, 10.0, 32),
    ];
    let items: Vec<PackItem> = meshes
        .iter()
        .map(|m| PackItem {
            mesh: m,
            count: Count::Exact(4),
        })
        .collect();
    let bed = Bed::rect(200.0, 200.0, 200.0);
    let opts = PackOptions {
        rotation_step_deg: Some(45.0),
        max_plates: 3,
        ..PackOptions::default()
    };
    let r = pack(&items, &bed, &opts).unwrap();
    assert_eq!(r.placements.len(), 24, "{:?}", r.unplaced);
    assert!(verify_packing(&items, &bed, &opts, &r, 1e-6).is_empty());
    for p in &r.placements {
        let placed = apply(items[p.item].mesh, &p.matrix);
        assert_watertight(&placed);
    }
}
