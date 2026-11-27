//! Shared property checks for the end-to-end tests.
#![allow(dead_code)]

use splitter_fit::geom::{apply, dot, norm, sub};
use splitter_fit::mesh_ops::{is_closed, surface_area_where, volume_centroid};
use splitter_fit::printer::overlap_area;
use splitter_fit::*;
use splitter_mesh::Mesh;
use std::collections::BTreeSet;

pub const CAP: u32 = 999;

/// Plans, executes and checks every property; returns the plan.
pub fn check(model: &Mesh, spec: &PrinterSpec, opts: &FitOptions) -> CutPlan {
    let plan = plan_fit(model, spec, opts, &ReferenceSlicer).expect("plan");
    assert!(plan.all_fit, "not all parts fit: {:?}", plan.warnings);
    assert_eq!(plan.part_count, plan.parts.len());

    // Determinism and serialisation round trip.
    let again = plan_fit(model, spec, opts, &ReferenceSlicer).unwrap();
    assert_eq!(plan, again, "plan not deterministic");
    let json = serde_json::to_string(&plan).unwrap();
    let back: CutPlan = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&back).unwrap(), json);

    let parts = execute_plan(&plan, model, &ReferenceSlicer, CAP).expect("execute");
    assert_eq!(parts.len(), plan.parts.len());

    // Volume and surface coverage.
    let v0 = volume_centroid(model).0;
    let vs: f64 = parts.iter().map(|p| volume_centroid(p).0).sum();
    assert!(
        (vs - v0).abs() <= 1e-7 * v0.abs().max(1.0),
        "volume {vs} vs {v0}"
    );
    let a0 = surface_area_where(model, |_| true);
    let a_orig: f64 = parts
        .iter()
        .map(|p| surface_area_where(p, |a| a != CAP))
        .sum();
    assert!((a_orig - a0).abs() <= 1e-7 * a0, "surface {a_orig} vs {a0}");
    let a_cap: f64 = parts
        .iter()
        .map(|p| surface_area_where(p, |a| a == CAP))
        .sum();
    assert!(
        (a_cap - 2.0 * plan.total_cut_area_mm2).abs() <= 1e-6 * a_cap.max(1.0),
        "caps {a_cap} vs 2x{}",
        plan.total_cut_area_mm2
    );

    // Every part closed and on the bed.
    let (bw, bd) = match spec.bed {
        BedShape::Rect { width, depth } => (width, depth),
        BedShape::Circle { diameter } => (diameter, diameter),
    };
    for (i, (part, pp)) in parts.iter().zip(&plan.parts).enumerate() {
        assert!(is_closed(part), "part {i} not closed");
        assert!(volume_centroid(part).0 > 0.0);
        assert!(pp.triangle_count > 0);
        let pl = pp.placement.as_ref().unwrap();
        let mut lo = [f64::INFINITY; 3];
        let mut hi = [f64::NEG_INFINITY; 3];
        for &v in &part.positions {
            let b = apply(&pl.rotation, v);
            let b = [
                b[0] + pl.translation[0],
                b[1] + pl.translation[1],
                b[2] + pl.translation[2],
            ];
            for k in 0..3 {
                lo[k] = lo[k].min(b[k]);
                hi[k] = hi[k].max(b[k]);
            }
            match spec.bed {
                BedShape::Rect { .. } => {
                    assert!(
                        b[0] >= spec.margin - 1e-6 && b[0] <= bw - spec.margin + 1e-6,
                        "part {i} x {b:?}"
                    );
                    assert!(
                        b[1] >= spec.margin - 1e-6 && b[1] <= bd - spec.margin + 1e-6,
                        "part {i} y {b:?}"
                    );
                }
                BedShape::Circle { diameter } => {
                    assert!(
                        b[0].hypot(b[1]) <= diameter / 2.0 - spec.margin + 1e-6,
                        "part {i} {b:?}"
                    );
                }
            }
        }
        assert!(
            lo[2].abs() < 1e-6 && hi[2] <= spec.height + 1e-6,
            "part {i} z {lo:?} {hi:?}"
        );
        let r = [
            [lo[0] - spec.margin, lo[1] - spec.margin],
            [hi[0] + spec.margin, hi[1] + spec.margin],
        ];
        for k in &spec.keep_outs {
            assert!(
                overlap_area(&k.outline, r) < 1e-6,
                "part {i} overlaps a keep-out"
            );
        }
        if opts.orientation == OrientationMode::Fixed {
            assert!(norm(sub(pl.up, [0.0, 0.0, 1.0])) < 1e-9);
        }
    }

    // Numbering: faces 1..n, each with both sides, labels unique per (face, side, part).
    let mut seen = BTreeSet::new();
    for (i, f) in plan.faces.iter().enumerate() {
        assert_eq!(f.number as usize, i + 1);
        let sides: BTreeSet<Side> = f.labels.iter().map(|l| l.side).collect();
        assert_eq!(
            sides.len(),
            2,
            "face {} lacks a side: {:?}",
            f.number,
            f.labels
        );
        for l in &f.labels {
            assert!(seen.insert((l.face, l.side, l.part)), "duplicate label");
            let expect = format!("{}{}", if l.side == Side::A { "A" } else { "B" }, f.number);
            assert_eq!(l.label, expect);
            let s = if l.side == Side::A { 1.0 } else { -1.0 };
            assert!(dot(l.normal, f.normal) * s > 0.999, "label normal");
            assert!(plan.parts[l.part].faces.contains(&(l.face, l.side)));
            // Text frame is right-handed seen from outside.
            let c = splitter_fit::geom::cross(l.text_right, l.text_up);
            assert!(dot(c, l.normal) > 0.999);
            // The anchor lies on the cut plane.
            let cut = &plan.cuts[f.cut];
            assert!(cut.plane.signed_distance(l.anchor).abs() < 1e-6);
            assert!(l.clearance_mm > 0.0);
        }
    }
    let faces_from_cuts: usize = plan.cuts.iter().map(|c| c.faces.len()).sum();
    assert_eq!(faces_from_cuts, plan.faces.len());
    // Tree: every cut node has children on both sides; leaves are parts.
    for n in &plan.nodes {
        match n.cut {
            Some(_) => {
                assert!(n
                    .children
                    .iter()
                    .any(|&c| plan.nodes[c].side == Some(Side::A)));
                assert!(n
                    .children
                    .iter()
                    .any(|&c| plan.nodes[c].side == Some(Side::B)));
                assert!(n.part.is_none());
            }
            None => assert!(n.part.is_some() && n.children.is_empty()),
        }
    }
    plan
}

pub fn bed(w: f64, d: f64, h: f64) -> PrinterSpec {
    PrinterSpec::rect("test", w, d, h)
}
