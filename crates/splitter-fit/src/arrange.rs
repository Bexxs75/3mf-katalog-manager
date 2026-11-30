//! Arranging the planned parts on build plates so that no two parts overlap.
//!
//! Every part was placed on its own (see [`crate::fit`]), all of them at the same spot. Here
//! the footprints (the axis-aligned rectangles around each part's convex outline on the bed)
//! are packed onto as few plates as needed, largest first, bottom-left first, every two
//! footprints on a plate at least the part gap apart. Because a part's outline lies inside its
//! footprint, parts on a plate never touch, whatever their shape.

use crate::fit::Placement;
use crate::printer::PrinterSpec;

/// The smallest gap kept between two parts on a plate, mm, whatever was asked for.
pub const MIN_PART_GAP_MM: f64 = 1.0;
/// The gap the interface starts with, mm.
pub const DEFAULT_PART_GAP_MM: f64 = 2.0;

/// The gap actually kept for a requested gap: never below [`MIN_PART_GAP_MM`].
pub fn effective_gap(requested: f64) -> f64 {
    if requested.is_finite() {
        requested.max(MIN_PART_GAP_MM)
    } else {
        MIN_PART_GAP_MM
    }
}

/// Moves every placement on the bed (X/Y only; orientation and height stay) and sets its
/// plate, so that footprints on a plate keep `gap` (at least [`MIN_PART_GAP_MM`]) apart.
/// Deterministic: larger footprints first, ties in the given order. Returns the plate count.
/// A placement that does not fit even alone on an empty plate keeps its position on a plate
/// of its own (the fit already found it a position, so this does not happen in practice).
pub fn arrange(placements: &mut [&mut Placement], spec: &PrinterSpec, gap: f64) -> usize {
    let gap = effective_gap(gap);
    let mut order: Vec<usize> = (0..placements.len()).collect();
    let area = |p: &Placement| p.footprint[0] * p.footprint[1];
    order.sort_by(|&a, &b| {
        area(placements[b])
            .total_cmp(&area(placements[a]))
            .then(a.cmp(&b))
    });
    let mut plates: Vec<Vec<[[f64; 2]; 2]>> = Vec::new();
    for i in order {
        let [w, d] = placements[i].footprint;
        let mut spot = None;
        for (k, plate) in plates.iter().enumerate() {
            if let Some(pos) = spec.place_among(w, d, plate, gap) {
                spot = Some((k, pos));
                break;
            }
        }
        let (k, pos) = match spot {
            Some(s) => s,
            None => {
                plates.push(Vec::new());
                let pos = spec
                    .place_among(w, d, &[], gap)
                    .unwrap_or(placements[i].position);
                (plates.len() - 1, pos)
            }
        };
        let p = &mut *placements[i];
        p.translation[0] += pos[0] - p.position[0];
        p.translation[1] += pos[1] - p.position[1];
        p.position = pos;
        p.plate = k;
        plates[k].push([pos, [pos[0] + w, pos[1] + d]]);
    }
    plates.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::{fit_points, BedRotation};
    use crate::testmodels::cuboid;
    use crate::KeepOut;

    fn placed(size: [f64; 3], spec: &PrinterSpec) -> Placement {
        let m = cuboid([0.0; 3], size);
        fit_points(
            &m.positions,
            spec,
            &[([0.0, 0.0, 1.0], 0.0)],
            BedRotation::AxisOnly,
        )
        .unwrap()
    }

    fn apart(a: &Placement, b: &Placement, gap: f64) -> bool {
        let (al, ah) = (
            a.position,
            [
                a.position[0] + a.footprint[0],
                a.position[1] + a.footprint[1],
            ],
        );
        let (bl, bh) = (
            b.position,
            [
                b.position[0] + b.footprint[0],
                b.position[1] + b.footprint[1],
            ],
        );
        a.plate != b.plate
            || al[0] >= bh[0] + gap - 1e-6
            || bl[0] >= ah[0] + gap - 1e-6
            || al[1] >= bh[1] + gap - 1e-6
            || bl[1] >= ah[1] + gap - 1e-6
    }

    #[test]
    fn parts_share_a_plate_without_touching_even_with_no_gap_asked() {
        let mut spec = PrinterSpec::rect("p", 200.0, 200.0, 200.0);
        spec.margin = 0.0;
        let mut ps: Vec<Placement> = (0..4).map(|_| placed([90.0, 90.0, 10.0], &spec)).collect();
        // All four were placed at the same corner on their own.
        assert!(ps.iter().all(|p| p.position == ps[0].position));
        let plates = arrange(&mut ps.iter_mut().collect::<Vec<_>>(), &spec, 0.0);
        assert_eq!(
            plates, 1,
            "four 90 mm squares with 1 mm gaps fit a 200 mm bed"
        );
        for i in 0..ps.len() {
            for j in i + 1..ps.len() {
                assert!(
                    apart(&ps[i], &ps[j], MIN_PART_GAP_MM),
                    "{i} {j}: {:?} {:?}",
                    ps[i].position,
                    ps[j].position
                );
            }
            let p = &ps[i];
            assert!(p.position[0] >= -1e-9 && p.position[0] + p.footprint[0] <= 200.0 + 1e-9);
            assert!(p.position[1] >= -1e-9 && p.position[1] + p.footprint[1] <= 200.0 + 1e-9);
            // The transform moved with the footprint: the box's corner lands on the position.
            assert!(
                (p.translation[0] - p.position[0]).abs() < 1e-9
                    && (p.translation[1] - p.position[1]).abs() < 1e-9
            );
        }
    }

    #[test]
    fn too_many_parts_go_on_more_plates_and_keep_outs_stay_free() {
        let mut spec = PrinterSpec::rect("p", 200.0, 200.0, 200.0);
        spec.margin = 2.0;
        spec.keep_outs.push(KeepOut::rect([0.0, 0.0], [40.0, 40.0]));
        let mut ps: Vec<Placement> = (0..5).map(|_| placed([95.0, 95.0, 10.0], &spec)).collect();
        let plates = arrange(&mut ps.iter_mut().collect::<Vec<_>>(), &spec, 5.0);
        assert!(plates >= 2, "{plates}");
        for i in 0..ps.len() {
            for j in i + 1..ps.len() {
                assert!(apart(&ps[i], &ps[j], 5.0));
            }
            let p = &ps[i];
            // Clear of the keep-out by the margin.
            assert!(
                p.position[0] >= 42.0 - 1e-6 || p.position[1] >= 42.0 - 1e-6,
                "{:?}",
                p.position
            );
        }
    }

    #[test]
    fn gap_is_never_below_the_minimum() {
        assert_eq!(effective_gap(0.0), MIN_PART_GAP_MM);
        assert_eq!(effective_gap(-3.0), MIN_PART_GAP_MM);
        assert_eq!(effective_gap(f64::NAN), MIN_PART_GAP_MM);
        assert_eq!(effective_gap(4.5), 4.5);
    }
}
