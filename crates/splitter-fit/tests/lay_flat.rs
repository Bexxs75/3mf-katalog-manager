//! Parts lie flat on their largest stable face; tilted only when nothing flat fits.

mod common;

use common::{bed, check};
use splitter_fit::fit::fit_part;
use splitter_fit::geom::{mul, normalize, rot_z, rotation_between};
use splitter_fit::testmodels::*;
use splitter_fit::*;

fn heights(p: &CutPlan) -> Vec<f64> {
    p.parts
        .iter()
        .map(|part| part.placement.as_ref().expect("fits").height)
        .collect()
}

fn none_tilted(p: &CutPlan) -> bool {
    p.parts
        .iter()
        .all(|part| !part.placement.as_ref().expect("fits").tilted)
}

#[test]
fn slabs_lie_flat_after_cutting() {
    let spec = bed(200.0, 200.0, 200.0);
    for (name, m, t) in [
        ("plate", cuboid([0.0; 3], [300.0, 300.0, 10.0]), 10.0),
        ("strip", cuboid([0.0; 3], [300.0, 150.0, 20.0]), 20.0),
        (
            "pentagon",
            extrude(
                &[
                    [0.0, 0.0],
                    [330.0, 40.0],
                    [300.0, 200.0],
                    [120.0, 260.0],
                    [-20.0, 150.0],
                ],
                0.0,
                25.0,
            ),
            25.0,
        ),
    ] {
        let p = check(&m, &spec, &FitOptions::default());
        assert!(none_tilted(&p), "{name}");
        // Before, pentagon halves stood on their 25 mm edge (heights 137 and 200 mm). Now
        // every large part lies on the slab face; a narrow strip may lie on a cut face of
        // about the same area.
        let hs = heights(&p);
        let flat = hs.iter().filter(|h| (**h - t).abs() < 1e-6).count();
        assert!(flat * 2 > hs.len(), "{name}: {hs:?}");
        assert!(hs.iter().all(|h| *h <= 3.0 * t), "{name}: {hs:?}");
    }
}

#[test]
fn turned_slab_lies_on_its_face_not_on_the_world_axes() {
    let spec = bed(200.0, 200.0, 200.0);
    let r = mul(
        &rot_z(0.4),
        &rotation_between([0.0, 0.0, 1.0], normalize([0.2, 0.1, 1.0])),
    );
    let m = transformed(&cuboid([0.0; 3], [300.0, 180.0, 15.0]), &r, [0.0; 3]);
    let p = check(&m, &spec, &FitOptions::default());
    assert!(none_tilted(&p));
    for h in heights(&p) {
        assert!((h - 15.0).abs() < 1e-6, "{h}");
    }
    // Straight on the bed: the footprint is the part's own rectangle (no diagonal waste).
    for part in &p.parts {
        let fp = part.placement.as_ref().unwrap().footprint;
        assert!(fp[0] * fp[1] <= 180.0 * 152.0, "{fp:?}");
    }
}

#[test]
fn a_part_that_only_fits_on_edge_is_marked_tilted() {
    let mut spec = PrinterSpec::rect("p", 200.0, 200.0, 400.0);
    spec.margin = 0.0;
    let m = cuboid([0.0; 3], [300.0, 150.0, 5.0]);
    let p = fit_part(
        &m,
        &spec,
        &[],
        0.25,
        &[([1.0, 0.0, 0.0], 0.0)],
        BedRotation::Free,
    )
    .expect("fits standing");
    assert!(p.tilted);
    assert!((p.height - 300.0).abs() < 1e-6);
    // The same plate on a big bed lies flat and is not tilted.
    let big = PrinterSpec::rect("big", 400.0, 400.0, 400.0);
    let p = fit_part(&m, &big, &[], 0.25, &[], BedRotation::Free).unwrap();
    assert!(!p.tilted && (p.height - 5.0).abs() < 1e-6);
}

#[test]
fn a_model_that_fits_whole_is_not_cut_to_lie_flatter() {
    let mut spec = bed(1.0, 1.0, 300.0);
    spec.bed = BedShape::Circle { diameter: 200.0 };
    let m = cuboid([0.0; 3], [300.0, 30.0, 30.0]);
    let p = check(&m, &spec, &FitOptions::default());
    assert_eq!(p.part_count, 1);
    assert!(p.cuts.is_empty());
    // It stands on its 30 mm end, which the interface points out.
    assert!(p.parts[0].placement.as_ref().unwrap().tilted);
}

#[test]
fn arranged_parts_never_overlap() {
    let spec = bed(200.0, 200.0, 200.0);
    let p = check(
        &cuboid([0.0; 3], [300.0, 300.0, 10.0]),
        &spec,
        &FitOptions::default(),
    );
    let mut placements: Vec<Placement> = p
        .parts
        .iter()
        .map(|part| part.placement.clone().unwrap())
        .collect();
    let plates = arrange::arrange(&mut placements.iter_mut().collect::<Vec<_>>(), &spec, 0.0);
    // Four 150 mm squares: one per plate on a 200 mm bed.
    assert_eq!(plates, 4);
    let mut seen: Vec<usize> = placements.iter().map(|p| p.plate).collect();
    seen.sort();
    assert_eq!(seen, vec![0, 1, 2, 3]);
}
